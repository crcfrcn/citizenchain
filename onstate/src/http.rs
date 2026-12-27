//! 链上中国宿主与业务进程装配，负责 HTTPS、路由、授权接入及模块生命周期。

use chrono::Utc;
use axum::routing::{get, post};
use nodeon::{api_error, cid, chain_runtime, institutions, response};
use nodeon::{
    AppState, Db, authentication, assemble_routes, disable_core_dumps, lan,
    parent_shutdown, platform_routes, platform_url, shutdown_signal, tls, transactions,
    ModuleRequest, PLATFORM_HOST, PLATFORM_PORT,
};
use client::{catalog, indexer};
use client::indexer::{init_chain_genesis_hash_blocking, log_gov_projection_report};
use onpsql::database_url_targets_local_host_only;
use std::{net::SocketAddr, sync::Arc};
use tracing::{info, warn};

// 宿主和同机模块只通过统一公信 HTTPS 提供服务；证书任务跟随所属进程退出。 / The host and the same-machine module only provide services through unified public HTTPS; the certificate task exits with the process to which it belongs.
#[cfg(test)]
include!("tests/client.rs");

pub mod client;
use nodeon::modules as module_api;
use modules::InstalledModules;

fn required_env(key: &str) -> String {
    match std::env::var(key) {
        Ok(value) if !value.trim().is_empty() => value.trim().to_string(),
        _ => panic!("{key} is required and must be non-empty"),
    }
}

fn report_startup_error(error: &str) {
    // 标准输出是本产品公开诊断通道；只交付已去除机密的产品错误。 / The standard output is the public diagnosis channel of this product; only product errors that have been removed from confidentiality are delivered.
    println!("{}", serde_json::json!({"onstate_error": error}));
}
async fn serve_console(
    listener: std::net::TcpListener,
    app: axum::Router,
    config: axum_server::tls_rustls::RustlsConfig,
    host: bool,
    stop: tokio::sync::watch::Sender<bool>,
    mut cancel: tokio::sync::watch::Receiver<bool>,
) {
    listener
        .set_nonblocking(true)
        .unwrap_or_else(|_| panic!("HTTPS listener nonblocking configuration failed"));
    let service = app.into_make_service_with_connect_info::<SocketAddr>();
    let handle = axum_server::Handle::new();
    let shutdown = handle.clone();
    let mut renewal = tokio::spawn(tls::maintain(config.clone(), host, cancel.clone()));
    let signal = tokio::spawn(async move {
        tls::cancelled(&mut cancel).await;
        shutdown.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
    });
    let server = axum_server::from_tcp_rustls(listener, config)
        .unwrap_or_else(|error| panic!("HTTPS listener failed: {error}"))
        .handle(handle.clone())
        .serve(service);
    tokio::pin!(server);
    // 预留 TCP 端口不代表 HTTPS 就绪；只在证书、数据库、模块及监听都就绪后回传地址。 / Reserving the TCP port does not mean that HTTPS is ready; the address is only sent back after the certificate, database, module and listening are ready.
    let mut report_address = host && std::env::var_os("ONSTATE_PARENT_PIPE").is_some();
    let result = loop {
        tokio::select! {
            result = &mut server => break result.map_err(|_| "链上中国 HTTPS 服务异常退出".to_string()),
            result = &mut renewal => {
                handle.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
                let _ = server.await;
                break result.unwrap_or_else(|_| Err("HTTPS 证书管理任务异常退出".into()));
            }
            address = handle.listening(), if report_address => {
                report_address = false;
                if let Some(address) = address {
                    println!("{}", serde_json::json!({"onstate_listening": address}));
                }
            }
        }
    };
    let _ = stop.send(true);
    if !renewal.is_finished() {
        let _ = renewal.await;
    }
    signal.abort();
    if let Err(error) = result {
        report_startup_error(&error);
    }
}

async fn start_requested(
    mut requests: tokio::sync::mpsc::Receiver<ModuleRequest>,
    catalog: Arc<InstalledModules>,
    database_url: String,
    mut stop: tokio::sync::watch::Receiver<bool>,
) {
    let mut starts = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _ = tls::cancelled(&mut stop) => break,
            Some(result) = starts.join_next(), if !starts.is_empty() => {
                if let Err(error) = result {
                    tracing::error!(%error, "module startup task failed");
                }
            }
            request = requests.recv() => {
                let Some(request) = request else { break; };
                let (catalog, database_url) = (catalog.clone(), database_url.clone());
                starts.spawn(async move {
                    match request {
                        ModuleRequest::Start(start) => {
                            let failure = catalog.start(&start.module, &database_url).await.err()
                                .map(|error| serde_json::json!({"stage": error.stage, "reason": error.reason}));
                            println!("{}", serde_json::json!({
                                "onstate_module": start.module, "request": start.request, "failure": failure,
                            }));
                        }
                        ModuleRequest::Update(update) => {
                            let error = catalog.replace(&update.module, &update.version, &database_url).await
                                .err().map(|error| error.chars().filter(|c| !c.is_control()).take(512).collect::<String>());
                            println!("{}", serde_json::json!({
                                "onstate_update": update.request, "error": error,
                            }));
                        }
                    }
                });
            }
        }
    }
    starts.shutdown().await;
}

pub fn serve_modules(
    local: Option<Arc<dyn module_api::model::ModuleBusiness>>,
    product_routes: fn() -> Vec<module_api::model::ModuleRoute>,
) {
    if std::env::args().nth(1).as_deref() == Some("--describe") {
        let value = match &local {
            Some(module) => serde_json::to_value(module.describe()),
            None => serde_json::to_value(serde_json::json!({
                "id":"platform", "interface_version":module_api::model::MODULE_INTERFACE_VERSION,
                "module_directory":modules::module_directory().unwrap_or_else(|e| panic!("{e}")),
                "deployment": { "host": PLATFORM_HOST, "port": PLATFORM_PORT, "url": platform_url() }
            })),
        }
        .unwrap_or_else(|e| panic!("describe backend failed: {e}"));
        println!("{value}");
        return;
    }
    disable_core_dumps();
    if local.is_none() {
        let operation = match std::env::args().nth(1).as_deref() {
            Some("tls-key-status") => Some(tls::host_key_configured().map(|configured| {
                println!("{}", if configured { "configured" } else { "missing" });
            })),
            Some("import-tls-key") if std::env::args().len() == 2 => {
                Some(tls::import_host_key_from_stdin())
            }
            Some("import-tls-key") => Some(Err("HTTPS 私钥只接受标准输入".into())),
            _ => None,
        };
        if let Some(result) = operation {
            if let Err(error) = result {
                eprintln!("{error}");
                std::process::exit(1);
            }
            return;
        }
    }
    if local.is_none() && std::env::args().nth(1).as_deref() == Some("authorize-tls") {
        if std::env::args().len() != 2 {
            eprintln!("办证授权只接受主机终端隐藏输入，禁止通过命令参数传递");
            std::process::exit(1);
        }
        tls::authorize().unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(1)
        });
        return;
    }
    tracing_subscriber::fmt()
        .with_env_filter("info")
        .with_target(false)
        .compact()
        .with_writer(std::io::stderr)
        .init();
    let command = parse_backend_command();
    let is_host = local.is_none();
    let (requests, module_requests) = (is_host && std::env::var_os("ONSTATE_PARENT_PIPE").is_some())
        .then(|| tokio::sync::mpsc::channel(16))
        .map_or((None, None), |(send, receive)| (Some(send), Some(receive)));
    let parent = parent_shutdown(requests);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| panic!("build tokio runtime failed: {e}"));
    let (stop, cancel) = tokio::sync::watch::channel(false);
    let signal_sender = stop.clone();
    let signal_parent = parent.clone();
    runtime.spawn(async move {
        shutdown_signal(signal_parent).await;
        let _ = signal_sender.send(true);
    });
    // 先选择并绑定监听地址，再准备证书；启动失败不初始化数据库或链任务。 / Select and bind the listening address first, and then prepare the certificate; if the startup fails, the database or chain task will not be initialized.
    let listener = if matches!(command, BackendCommand::Serve) {
        let address = if is_host && std::env::var_os("ONSTATE_PARENT_PIPE").is_some() {
            SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0))
        } else if is_host {
            lan::listen_address(PLATFORM_PORT).unwrap_or_else(|error| {
                report_startup_error(&error);
                std::process::exit(1)
            })
        } else {
            let address: SocketAddr = required_env("ONSTATE_MODULE_BIND")
                .parse()
                .unwrap_or_else(|_| panic!("invalid module bind"));
            assert!(
                address.ip().is_loopback(),
                "module listener must be loopback"
            );
            address
        };
        let listener = std::net::TcpListener::bind(address).unwrap_or_else(|error| {
            let detail = match error.kind() {
                std::io::ErrorKind::AddrInUse => format!("链上中国监听地址 {address} 已被占用"),
                std::io::ErrorKind::AddrNotAvailable => {
                    format!("链上中国监听地址 {address} 已不可用，请检查网络后重试")
                }
                _ => format!("无法监听链上中国地址 {address}：{}", error.kind()),
            };
            report_startup_error(&detail);
            std::process::exit(1)
        });
        Some(listener)
    } else {
        None
    };
    let tls_config = if listener.is_some() {
        match runtime.block_on(tls::prepare(is_host, cancel.clone())) {
            Ok(config) => Some(config),
            Err(error) => {
                if *cancel.borrow() {
                    return;
                }
                report_startup_error(&error);
                std::process::exit(1)
            }
        }
    } else {
        None
    };

    let database_url = required_env("DATABASE_URL");
    if database_url
        .to_ascii_lowercase()
        .contains("sslmode=disable")
    {
        panic!("DATABASE_URL must not use sslmode=disable");
    }
    let db_is_local =
        database_url_targets_local_host_only(&database_url).unwrap_or_else(|e| panic!("{e}"));
    if !db_is_local {
        panic!("工作台只允许访问本机节点管理的 PostgreSQL 实例");
    }
    let db = Db::open(&database_url).unwrap_or_else(|e| panic!("init database failed: {e}"));
    let catalog = Arc::new(module_api::ModuleCatalog::new(local.clone()).with_admin_policy(access::admin_policy()));
    let installed = Arc::new(InstalledModules::new(catalog.clone()));
    let state = AppState::with_modules(db, catalog);
    if *parent.borrow() {
        return;
    }
    if is_host && matches!(command, BackendCommand::AuditChainCatalog) {
        modules::run_module_command("registry", "audit-chain-catalog", &database_url)
            .unwrap_or_else(|e| panic!("{e}"));
        return;
    }
    if run_gov_chain_projection_command(&state, command) {
        return;
    }
    init_chain_genesis_hash_blocking()
        .unwrap_or_else(|e| panic!("init chain genesis hash failed: {e}"));
    if is_host {
        let frontend = std::path::PathBuf::from(required_env("ONSTATE_FRONTEND_DIST"));
        if !frontend.is_absolute() || !frontend.join("index.html").is_file() {
            panic!("链上中国宿主缺少明确的前端发布目录");
        }
        // 首次启动无需等管理员登录。公开索引只使用创世联邦注册局的 registry 库。
        catalog::public_index(&state.db).unwrap_or_else(|e| panic!("联邦注册局公开索引初始化失败: {e}"));
        if std::env::var("ONSTATE_GOV_CHAIN_AUDIT")
            .map(|v| v != "0")
            .unwrap_or(true)
        {
            catalog::startup_sample_audit_blocking()
                .unwrap_or_else(|e| panic!("创世机构目录链上对账失败(fail-closed): {e}"));
        } else {
            warn!("ONSTATE_GOV_CHAIN_AUDIT=0,已跳过创世机构目录链上对账(仅限开发)");
        }
    }
    if *parent.borrow() {
        return;
    }
    runtime.block_on(async {
        if is_host {
            let reserved = platform_routes()
                .into_iter().chain(product_routes())
                .map(|r| r.description)
                .collect::<Vec<_>>();
            let stopped = tokio::select! {
                biased;
                _ = shutdown_signal(parent.clone()) => true,
                result = async {
                    installed.discover(&reserved).await?;
                    if module_requests.is_none() {
                        installed.start_installed(&database_url).await;
                    }
                    Ok::<(), String>(())
                } => {
                    result.unwrap_or_else(|e| panic!("module discovery failed: {e}"));
                    false
                }
            };
            if stopped {
                while let Err(error) = state.modules.stop_all() {
                    tracing::error!(%error, "modules still stopping");
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                return;
            }
        }
        if let Some(module) = &local { module.start_service(); }
        tokio::spawn(institution_workers(state.clone()));
        let routes = public_index_routes(&state, product_routes());
        let app = assemble_routes(state.clone(), routes);
        let activation = module_requests.map(|requests| {
            tokio::spawn(start_requested(requests, installed.clone(), database_url, cancel.clone()))
        });
        serve_console(
            listener.expect("服务命令必须持有监听"),
            app,
            tls_config.expect("服务命令必须准备公信证书"),
            is_host,
            stop,
            cancel,
        )
        .await;
        if let Some(activation) = activation {
            let _ = activation.await;
        }
        // 没有确认子模块退出就不退出宿主；节点超时只返回失败，不能误报可替换文件。 / If the submodule exits without confirmation, it will not exit the host; the node timeout will only return failure and cannot misreport the replaceable file.
        while let Err(error) = state.modules.stop_all() {
            tracing::error!(%error, "modules still stopping");
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    });
    // 后台任务清理期间保留数据库连接池，最后由同步线程释放。 / The database connection pool is retained during the background task cleaning, and finally released by the synchronous thread.
    drop(runtime);
    drop(state);
}

#[derive(Debug, Clone)]
pub(crate) enum BackendCommand {
    Serve,
    SyncGov,
    PurgeLegacyCid {
        dry_run: bool,
    },
    PurgeOrphanInstitutions {
        dry_run: bool,
        backup_path: Option<String>,
    },
    /// 创世机构目录全量链上双向比对(部署验收,注册与创世目录)。 / Two-way comparison on the full chain of Genesis institution catalog (deployment acceptance, registration and Genesis catalog).
    AuditChainCatalog,
}

pub(crate) fn parse_backend_command() -> BackendCommand {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let Some(command) = args.first().map(String::as_str) else {
        return BackendCommand::Serve;
    };
    match command {
        "serve" => BackendCommand::Serve,
        "sync-gov" => BackendCommand::SyncGov,
        "audit-chain-catalog" => BackendCommand::AuditChainCatalog,
        "purge-legacy-cid" => BackendCommand::PurgeLegacyCid {
            dry_run: args.iter().any(|arg| arg == "--dry-run"),
        },
        "purge-orphan-institutions" => {
            // 默认 dry-run(只回报不删);必须显式 --apply 才落库,--apply 与 / Default dry-run (only return without deletion); must be explicitly --apply to be dropped into the library,--apply and
            // --dry-run 同时出现按 dry-run 处理(更安全)。--backup <path> 可覆盖默认备份文件名。 / --Dry-run is processed by dry-run at the same time (more secure). --backup <path> can override the default backup file name.
            let apply = args.iter().any(|arg| arg == "--apply");
            let dry_run = !apply || args.iter().any(|arg| arg == "--dry-run");
            BackendCommand::PurgeOrphanInstitutions {
                dry_run,
                backup_path: parse_cli_option(&args, "--backup"),
            }
        }
        other => panic!("unknown onstate command: {other}"),
    }
}

fn parse_cli_option(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].trim().to_string())
        .filter(|v| !v.is_empty())
}


pub(crate) fn run_purge_legacy_cid(state: &AppState, dry_run: bool) {
    let report = state
        .db
        .purge_legacy_cid_rows(dry_run)
        .unwrap_or_else(|e| panic!("purge-legacy-cid failed: {e}"));
    let per_table = report
        .per_table_deleted
        .iter()
        .map(|(table, count)| format!("{table}={count}"))
        .collect::<Vec<_>>()
        .join(", ");
    info!(
        dry_run = report.dry_run,
        legacy_count = report.legacy_count,
        private_permanently_deleted = report.private_count,
        citizen_permanently_deleted = report.citizen_count,
        per_table = %per_table,
        "cid legacy purge finished"
    );
    if report.dry_run {
        info!("purge-legacy-cid dry-run: no rows changed; re-run without --dry-run to apply");
        return;
    }
    if report.legacy_count == 0 {
        info!("purge-legacy-cid: no legacy cid rows; skip chain projection sync");
        return;
    }
    if report.private_count > 0 || report.citizen_count > 0 {
        warn!(
            private_permanently_deleted = report.private_count,
            citizen_permanently_deleted = report.citizen_count,
            "purge-legacy-cid removed user-created PRIVATE/CITIZEN rows; they must be re-created/re-bound to get new-scheme cid"
        );
    }
    init_chain_genesis_hash_blocking()
        .unwrap_or_else(|e| panic!("purge-legacy-cid init chain genesis hash failed: {e}"));
    let projection = indexer::db::government::sync_gov_chain_projection_blocking(&state.db)
        .unwrap_or_else(|e| panic!("purge-legacy-cid chain projection sync failed: {e}"));
    log_gov_projection_report("purge-legacy-cid", &projection);
}

// 一条孤儿机构记录(subjects 行 town_code 指向 china.sqlite 已退役/不存在的镇)。 / An orphanage record (subjects line town_code points to china.sqlite retired/non-existent town).
// 清理孤儿机构 CLI。 / Clean up the orphanage CLI.
// `purge-orphan-institutions [--dry-run|--apply] [--backup <path>]`,默认 dry-run。 / `purge-orphan-institutions [--dry-run|--apply] [--backup <path>]`, default dry-run.
// 孤儿 = subjects.town_code 非空 + (province_code,city_code,town_code) 不在 china.sqlite 内存树。 / Orphan = subjects.town_code non-empty + (province_code,city_code,town_code) is not in the china.sqlite memory tree.
//   - dry-run:只打印孤儿清单(onstate/town/town_code/category/institution_code/原因)+ 总数, / - dry-run: Only print the orphan list (onstate/town/town_code/category/institution_code/reason) + the total number,
//     供人工核对无一命中冻结常量号(储委会/部委)。 / For manual verification of no hit frozen constant number (preservation committee/ministry).
//   - apply:先把待删行导出到 purge_orphan_backup_<...>.sql(删除唯一回滚保证), / - apply: First export the line to be deleted to purge_orphan_backup_<... >.sql (delete the unique rollback guarantee),
//     再逐省单事务级联删(accounts→docs→audit→gov|private→ids→subjects)。 / Then delete the accounts→docs→audit→gov|private→ids→subjects.
// 红线:绝不动 cid_number;绝不删空 town_code 行(已在扫描层白名单过滤);不碰号生成/链/省市码。 / Red line: never move cid_number; never delete the empty town_code line (it has been filtered in the white list of the scanning layer); do not touch the number to generate/chain/provincial city code.
pub(crate) fn run_purge_orphan_institutions(state: &AppState, dry_run: bool, backup_path: Option<&str>) {
    let orphans = state
        .db
        .scan_orphan_institutions()
        .unwrap_or_else(|e| panic!("purge-orphan-institutions scan failed: {e}"));

    if orphans.is_empty() {
        info!(
            dry_run,
            "purge-orphan-institutions: no orphan institutions found; nothing to do"
        );
        return;
    }

    // 打印孤儿清单(dry-run 与 apply 都先打,apply 时即删除前留痕)。 / Print the orphan list (dry-run and apply are typed first, and leave a mark before deleting when applying).
    for o in &orphans {
        info!(
            cid_number = %o.cid_number,
            kind = %o.kind,
            province_code = %o.province_code,
            city_code = %o.city_code,
            town_code = %o.town_code,
            town_name = %o.town_name,
            category = %o.category,
            institution_code = %o.institution_code,
            reason = "town (province_code,city_code,town_code) not found in china.sqlite (retired/reused town code)",
            "orphan institution"
        );
    }
    info!(
        dry_run,
        orphan_total = orphans.len(),
        "purge-orphan-institutions scan finished"
    );

    if dry_run {
        info!(
            "purge-orphan-institutions dry-run: no rows changed; review the list above (verify no frozen-constant cid e.g. reserve-committee/ministry is hit) then re-run with --apply to delete"
        );
        return;
    }

    // 按省分组 + 按 kind 拆 gov/private,供逐省事务级联删与备份导出复用。 / Group by province + divide gov/private by kind, for provincial transaction cascal deletion and backup export reuse.
    let mut gov_by_province: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    let mut private_by_province: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    let mut all_by_province: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    for o in &orphans {
        all_by_province
            .entry(o.province_code.clone())
            .or_default()
            .push(o.cid_number.clone());
        match o.kind.as_str() {
            "PRIVATE" => private_by_province
                .entry(o.province_code.clone())
                .or_default()
                .push(o.cid_number.clone()),
            // PUBLIC 及其它(默认按公权机构 gov 表处理)。 / PUBLIC and others (defaultly handled according to the gov form of the public authority).
            _ => gov_by_province
                .entry(o.province_code.clone())
                .or_default()
                .push(o.cid_number.clone()),
        }
    }

    // 1. 删除前导出待删行(删除唯一回滚保证)。 / 1. Export the line to be deleted before deleting (delete the unique rollback guarantee).
    let resolved_backup = backup_path.map(str::to_string).unwrap_or_else(|| {
        format!(
            "purge_orphan_backup_{}.sql",
            Utc::now().format("%Y%m%d%H%M%S")
        )
    });
    state
        .db
        .export_orphan_backup(&all_by_province, &resolved_backup)
        .unwrap_or_else(|e| panic!("purge-orphan-institutions backup failed: {e}"));
    info!(
        backup = %resolved_backup,
        provinces = all_by_province.len(),
        orphan_total = orphans.len(),
        "purge-orphan-institutions backup written before delete"
    );

    // 2. 逐省单事务级联删(禁止跨省一条 SQL)。 / 2. Provincial single transaction casced deletion (cross-provincial one SQL is prohibited).
    let mut deleted_total: u64 = 0;
    for province in all_by_province.keys() {
        let gov_cids = gov_by_province.get(province).cloned().unwrap_or_default();
        let private_cids = private_by_province
            .get(province)
            .cloned()
            .unwrap_or_default();
        let deleted = state
            .db
            .delete_orphan_institutions_by_province(province, &gov_cids, &private_cids)
            .unwrap_or_else(|e| panic!("purge-orphan-institutions delete failed: {e}"));
        info!(
            province_code = %province,
            gov_deleted = gov_cids.len(),
            private_deleted = private_cids.len(),
            subjects_deleted = deleted,
            "purge-orphan-institutions province purged"
        );
        deleted_total += deleted;
    }
    warn!(
        orphan_total = orphans.len(),
        subjects_deleted = deleted_total,
        backup = %resolved_backup,
        "purge-orphan-institutions applied: orphan institutions removed (rollback only via backup file)"
    );
}


// 后台任务不继承 HTTP task-local；每个机构工作器携带固定的数据库连接。
async fn institution_workers(state: AppState) {
    use onpsql::institution::Application;
    let mut active = std::collections::BTreeSet::new();
    let modules = match state.modules.local_description() {
        Some(local) => match Application::from_module(&local.id) {
            Ok(app) => vec![app],
            Err(error) => { warn!(%error, "未知工作器模块"); return; }
        },
        None => vec![Application::Registry, Application::Courtyard, Application::Judicial, Application::Legislation,
                     Application::Public],
    };
    loop {
        for &module in &modules {
            let store = state.db.store().clone();
            match tokio::task::spawn_blocking(move || store.subjects(module)).await {
                Ok(Ok(cids)) => {
                    for cid in cids {
                        let job = (module.module(), cid.clone());
                        if active.contains(&job) { continue; }
                        let db = state.db.clone();
                        let key = cid.clone();
                        let Ok(Ok(db)) = tokio::task::spawn_blocking(move || db.worker_database(&key, module)).await else {
                            warn!("机构数据库工作器暂未就绪");
                            continue;
                        };
                        let mut scoped = state.clone();
                        scoped.db = db;
                        if let Some(local) = &scoped.modules.local {
                            let setup = scoped.clone();
                            let service = local.clone();
                            if !matches!(tokio::task::spawn_blocking(move || service.startup(&setup)).await, Ok(Ok(()))) {
                                warn!("模块主体初始化失败，稍后重试");
                                continue;
                            }
                            local.spawn_workers(&scoped);
                        } else {
                            // 全链目录和交易流只由联邦注册局工作器追赶。其余模块只刷新自身绑定。
                            if matches!(module, Application::Registry)
                                && cid == genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID
                            {
                                let index = scoped.db.clone();
                                if !matches!(tokio::task::spawn_blocking(move || -> Result<(), String> {
                                    if !indexer::db::government::chain_projection_matches_current_head_blocking(&index)? {
                                        let report = indexer::db::government::sync_gov_chain_projection_blocking(&index)?;
                                        log_gov_projection_report("federal-registry", &report);
                                    }
                                    Ok(())
                                }).await, Ok(Ok(()))) {
                                    warn!("联邦注册局公开索引尚未就绪，稍后重试");
                                    continue;
                                }
                                tokio::spawn(indexer::indexer_worker(scoped.db.clone()));
                            }
                            tokio::spawn(indexer::bound_institution_projection_worker(scoped.db.clone()));
                            tokio::spawn(authentication::login::revoke_stale_admin_sessions_loop(
                                scoped.db.clone(),
                            ));
                        }
                        if !matches!(module, Application::CitizenPay) {
                            tokio::spawn(transactions::handler::recover_chain_sessions_loop(scoped));
                        }
                        active.insert(job);
                    }
                }
                Ok(Err(error)) => warn!(%error, "机构数据库工作器目录暂不可用"),
                Err(error) => warn!(%error, "无法获取主体模块数据库目录"),
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    }
}

pub(crate) fn run_gov_chain_projection_command(state: &AppState, command: BackendCommand) -> bool {
        match command {
        BackendCommand::Serve => false,
        BackendCommand::AuditChainCatalog => {
            init_chain_genesis_hash_blocking()
                .unwrap_or_else(|e| panic!("init chain genesis hash failed: {e}"));
            state
                .modules
                .local
                .as_ref()
                .map(|module| module.audit_catalog())
                .unwrap_or_else(|| Err("catalog audit requires its module".into()))
                .unwrap_or_else(|e| panic!("audit-chain-catalog failed: {e}"));
            true
        }
        BackendCommand::SyncGov => {
            init_chain_genesis_hash_blocking()
                .unwrap_or_else(|e| panic!("init chain genesis hash failed: {e}"));
            let index = catalog::public_index(&state.db).unwrap_or_else(|e| panic!("打开联邦注册局索引失败: {e}"));
            let report = indexer::db::government::sync_gov_chain_projection_blocking(&index)
                .unwrap_or_else(|e| panic!("sync-gov failed: {e}"));
            log_gov_projection_report("sync-gov", &report);
            true
        }
        BackendCommand::PurgeLegacyCid { dry_run } => {
            run_purge_legacy_cid(state, dry_run);
            true
        }
        BackendCommand::PurgeOrphanInstitutions {
            dry_run,
            backup_path,
        } => {
            run_purge_orphan_institutions(state, dry_run, backup_path.as_deref());
            true
        }
    }
}

/// 储备机构共用的 HTTP 适配。模块登记路由、机构范围和动作，Node 负责验签与执行。
pub mod governance {
    use axum::{
        Extension, Json,
        extract::{Query, State},
        http::{HeaderMap, StatusCode},
        response::{IntoResponse, Response},
    };
    use nodeon::{
        AppState, api_error,
        authentication::login::{AdminAuthContext, require_admin_any},
        governance::{self as node, Kind, KeyOperation, ListQuery, OptionsQuery, Prepare, ReceiptQuery},
        modules::model::{HistoricalBallotDeclaration, HistoricalBallotRoute, SigningDeclaration},
        transactions::session::ChainSignSession,
    };
    use serde_json::Value;

    #[derive(Clone, Copy)]
    pub struct Workspace {
        pub module_id: &'static str,
        pub institution_code: &'static str,
        pub purpose: &'static str,
        pub operations: &'static [Kind],
    }

    impl Workspace {
        pub fn signing_declaration(self) -> SigningDeclaration {
            let routes = [("POST", "prepare"), ("POST", "recover"), ("GET", "receipt")]
                .into_iter()
                .map(|(method, endpoint)| HistoricalBallotRoute {
                    method: method.into(),
                    path: format!("/api/onstate/{}/governance/{endpoint}", self.module_id),
                })
                .collect();
            SigningDeclaration {
                receipt_purposes: vec![self.purpose.into()],
                historical_ballot: Some(HistoricalBallotDeclaration {
                    purpose: self.purpose.into(),
                    routes,
                }),
            }
        }

        pub fn allows_operation(self, kind: Kind) -> bool {
            self.operations.contains(&kind)
        }

        pub fn allows_subject(self, code: &str, cid: &str, private: bool) -> bool {
            !private && code == self.institution_code
                && genesis::cid::code::institution_code_from_str(code).is_some_and(|code|
                    entitybase::institution::fixed_institution_by_identity(code, cid.as_bytes()).is_some())
        }

        fn authorize(self, ctx: &AdminAuthContext, kind: Option<Kind>) -> Result<(), Response> {
            if !self.allows_subject(&ctx.institution_code, &ctx.institution_cid_number, ctx.private_application)
                || kind.is_some_and(|kind| !self.allows_operation(kind))
            {
                return Err(forbidden());
            }
            Ok(())
        }

        pub fn owns_session(self, ctx: &AdminAuthContext, session: &ChainSignSession) -> bool {
            session.purpose == self.purpose
                && session.context["cid_number"] == ctx.institution_cid_number
                && session.context["origin_institution_cid"] == ctx.institution_cid_number
        }

        fn actor(self, state: &AppState, headers: &HeaderMap, kind: Option<Kind>) -> Result<AdminAuthContext, Response> {
            let ctx = require_admin_any(state, headers)?;
            self.authorize(&ctx, kind)?;
            Ok(ctx)
        }

        /// 首次准备与提交沿用同一模块许可。终态回写仍由统一提交管道处理。
        pub async fn recheck(self, state: &AppState, ctx: &AdminAuthContext, session: &ChainSignSession) -> Result<(), Response> {
            if !self.owns_session(ctx, session) {
                return Err(forbidden());
            }
            let kind = serde_json::from_value(session.context["kind"].clone())
                .map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "未知治理用途"))?;
            self.authorize(ctx, Some(kind))?;
            node::recheck(state, ctx, session).await
        }
    }

    fn forbidden() -> Response {
        api_error(StatusCode::FORBIDDEN, 1003, "当前机构或岗位无权办理此项业务")
    }

    fn reply(result: Result<Value, Response>) -> Response {
        match result {
            Ok(data) => Json(nodeon::ApiResponse { code: 0, message: "ok".into(), data }).into_response(),
            Err(response) => response,
        }
    }

    pub async fn public(
        Extension(workspace): Extension<Workspace>, Query(input): Query<node::PublicQuery>,
    ) -> Response {
        reply(node::read_public(workspace.module_id, input).await)
    }

    pub async fn activate_role(
        Extension(workspace): Extension<Workspace>, Query(input): Query<ActivationScope>,
        Json(action): Json<node::RoleActivation>,
    ) -> Response {
        reply(node::activate_role(workspace.module_id, input.cid, action).await)
    }

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct ActivationScope { cid: String }

    pub async fn list(
        State(state): State<AppState>, Extension(workspace): Extension<Workspace>,
        headers: HeaderMap, Query(input): Query<ListQuery>,
    ) -> Response {
        reply(async {
            let ctx = workspace.actor(&state, &headers, None)?;
            node::read_proposals(&state, &ctx, input).await
        }.await)
    }

    pub async fn options(
        State(state): State<AppState>, Extension(workspace): Extension<Workspace>,
        headers: HeaderMap, Query(input): Query<OptionsQuery>,
    ) -> Response {
        reply(async {
            let ctx = workspace.actor(&state, &headers, Some(input.kind))?;
            node::read_options(&state, &ctx, input).await
        }.await)
    }

    pub async fn prepare(
        State(state): State<AppState>, Extension(workspace): Extension<Workspace>,
        headers: HeaderMap, Json(input): Json<Prepare>,
    ) -> Response {
        reply(async {
            let ctx = workspace.actor(&state, &headers, Some(input.kind))?;
            node::prepare_governance(&state, &ctx, &headers, workspace.purpose, input).await
        }.await)
    }

    pub async fn restore(
        State(state): State<AppState>, Extension(workspace): Extension<Workspace>,
        headers: HeaderMap, Json(record): Json<Value>,
    ) -> Response {
        reply(async {
            let ctx = workspace.actor(&state, &headers, Some(Kind::Vote))?;
            node::recover_vote(&state, &ctx, &headers, workspace.purpose, record).await
        }.await)
    }

    pub async fn key(
        State(state): State<AppState>, Extension(workspace): Extension<Workspace>,
        headers: HeaderMap, Json(input): Json<KeyOperation>,
    ) -> Response {
        reply(async {
            let ctx = workspace.actor(&state, &headers, Some(Kind::Grandpa))?;
            node::operate_grandpa(&state, &ctx, &headers, input).await
        }.await)
    }

    pub async fn receipt(
        State(state): State<AppState>, Extension(workspace): Extension<Workspace>,
        headers: HeaderMap, Query(input): Query<ReceiptQuery>,
    ) -> Response {
        reply(async {
            let ctx = workspace.actor(&state, &headers, None)?;
            node::read_receipt(&state, &ctx, workspace.purpose, input).await
        }.await)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[tokio::test]
        async fn public_directory_needs_no_session_but_rejects_another_institution_type() {
            use axum::{Router, body::Body, http::Request, routing::get};
            use tower::ServiceExt;

            let workspace = Workspace {
                module_id: "prc", institution_code: "PRC",
                purpose: "PRC_WORKSPACE_GOVERNANCE", operations: &[Kind::Vote],
            };
            let router = Router::new().route("/public", get(public).layer(Extension(workspace)));
            let request = |uri: &str| Request::get(uri).body(Body::empty()).unwrap();
            let directory = router.clone().oneshot(request("/public?view=institutions")).await.unwrap();
            assert_eq!(directory.status(), StatusCode::OK);
            let bytes = axum::body::to_bytes(directory.into_body(), 64 * 1024).await.unwrap();
            let data: Value = serde_json::from_slice(&bytes).unwrap();
            assert!(data["data"].as_array().unwrap().len() > 1);
            let foreign = "/public?view=proposal&cid=invalid&id=7";
            assert_eq!(router.clone().oneshot(request(foreign)).await.unwrap().status(), StatusCode::FORBIDDEN);
            let mutation = Request::post("/public?view=institutions").body(Body::empty()).unwrap();
            assert_eq!(router.oneshot(mutation).await.unwrap().status(), StatusCode::METHOD_NOT_ALLOWED);
        }

        #[tokio::test]
        async fn public_activation_rejects_another_institution_and_a_client_selected_wallet() {
            use axum::{Router, body::Body, http::Request, routing::post};
            use tower::ServiceExt;

            let workspace = Workspace {
                module_id: "nrc", institution_code: "NRC",
                purpose: "NRC_WORKSPACE_GOVERNANCE", operations: &[Kind::Vote],
            };
            let router = Router::new().route("/activation", post(activate_role).layer(Extension(workspace)));
            let request = |cid: &str, body: &'static str| Request::post(format!("/activation?cid={cid}"))
                .header("content-type", "application/json").body(Body::from(body)).unwrap();
            let foreign = router.clone().oneshot(request("ZS001-PRC0E-016974075-2026",
                r#"{"action":"begin","person":"fixture"}"#)).await.unwrap();
            assert_eq!(foreign.status(), StatusCode::FORBIDDEN);
            let wallet = router.oneshot(request("LN001-NRC0G-944805165-2026",
                r#"{"action":"begin","person":"fixture","account":"client-picked"}"#)).await.unwrap();
            assert_eq!(wallet.status(), StatusCode::UNPROCESSABLE_ENTITY);
        }

        #[tokio::test]
        async fn governance_prepare_extracts_a_five_mib_encoded_wasm_before_checking_the_session() {
            use axum::{Router, body::Body, http::Request, routing::post};
            use tower::ServiceExt;

            let workspace = Workspace {
                module_id: "nrc",
                institution_code: "NRC",
                purpose: "NRC_WORKSPACE_GOVERNANCE",
                operations: &[Kind::Upgrade],
            };
            let state = AppState::with_modules(
                nodeon::Db::empty_for_route_test(),
                std::sync::Arc::new(nodeon::modules::ModuleCatalog::new(None)),
            );
            let path = "/api/onstate/nrc/governance/prepare";
            let handler = post(prepare).layer(Extension(workspace));
            let router = Router::new()
                .route(path, handler.clone().layer(nodeon::upload_body_limit()))
                .with_state(state.clone());
            let default_router = Router::new().route(path, handler).with_state(state);
            let request = |wasm: &str| Request::post(path)
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&serde_json::json!({
                    "kind": "upgrade", "role": "COMMITTEE_MEMBER", "input": {"wasm": wasm}
                })).unwrap())).unwrap();

            // 五 MiB 的零填充文件编码为 Base64 后超过默认 JSON 上限。
            let bytes: usize = 5 * 1024 * 1024;
            let wasm = "A".repeat((bytes * 4).div_ceil(3)) + &"=".repeat((3 - bytes % 3) % 3);
            assert_eq!(default_router.oneshot(request(&wasm)).await.unwrap().status(), StatusCode::PAYLOAD_TOO_LARGE);
            assert_eq!(router.clone().oneshot(request(&wasm)).await.unwrap().status(), StatusCode::UNAUTHORIZED);
            let oversized = "A".repeat(nodeon::MAX_REQUEST_BYTES);
            assert_eq!(router.oneshot(request(&oversized)).await.unwrap().status(), StatusCode::PAYLOAD_TOO_LARGE);
        }

        #[test]
        fn governance_submission_cannot_switch_to_another_province_of_the_same_kind() {
            let workspace = Workspace {
                module_id: "prc",
                institution_code: "PRC",
                purpose: "PRC_WORKSPACE_GOVERNANCE",
                operations: &[Kind::Vote, Kind::Transfer],
            };
            let cid = "ZS001-PRC0E-016974075-2026";
            let other = "LN001-PRC05-773405642-2026";
            let ctx = AdminAuthContext {
                private_application: false, wallet_epoch: "1".into(), person_cid: "person".into(),
                roles: Vec::new(), account_id: format!("0x{}", "11".repeat(32)),
                institution_cid_number: cid.into(), institution_code: "PRC".into(),
                admin_level: None, family_name: String::new(), given_name: String::new(),
                scope_province_name: None, scope_city_name: None, scope_town_name: None, short_name: None,
            };
            let mut session = ChainSignSession {
                request_id: "original".into(), purpose: workspace.purpose.into(),
                account_id: ctx.account_id.clone(), call_data: Vec::new(), nonce: 0,
                signing_hash: String::new(), expires_at: chrono::Utc::now(), consumed_at: None,
                context: serde_json::json!({"cid_number":cid,"origin_institution_cid":cid}),
            };
            assert!(workspace.allows_subject("PRC", other, false));
            assert!(workspace.owns_session(&ctx, &session));
            assert!(workspace.authorize(&ctx, Some(Kind::Vote)).is_ok());
            assert!(workspace.authorize(&ctx, Some(Kind::SafetyFund)).is_err());
            session.context["origin_institution_cid"] = serde_json::json!(other);
            assert!(!workspace.owns_session(&ctx, &session));
            session.context = serde_json::json!({"cid_number":other,"origin_institution_cid":cid});
            assert!(!workspace.owns_session(&ctx, &session));
            session.context = serde_json::json!({"cid_number":cid,"origin_institution_cid":cid});
            session.purpose = "NRC_WORKSPACE_GOVERNANCE".into();
            assert!(!workspace.owns_session(&ctx, &session));
        }
    }

}

pub fn product_routes() -> Vec<nodeon::modules::model::ModuleRoute> {
    vec![
        nodeon::modules::model::ModuleRoute::new("institution", "/api/onstate/host/local-roles",
            &["GET"], get(crate::local_roles::list)),
        nodeon::modules::model::ModuleRoute::new("institution", "/api/onstate/host/local-roles/review",
            &["POST"], post(crate::local_roles::review)),
        nodeon::modules::model::ModuleRoute::new("institution", "/api/onstate/host/local-roles/sign",
            &["POST"], post(crate::local_roles::sign)),
        nodeon::modules::model::ModuleRoute::new("institution", "/api/onstate/host/local-roles/apply",
            &["POST"], post(crate::local_roles::apply)),
        nodeon::modules::model::ModuleRoute::new(
            "app",
            "/api/onstate/host/accounts/{account_id}/transactions",
            &["GET"],
            get(client::indexer::api::account_transactions),
        ),
        nodeon::modules::model::ModuleRoute::new(
            "app",
            "/api/onstate/host/institutions/search",
            &["GET"],
            get(client::chain_multisig_info::app_search_institutions),
        ),
        nodeon::modules::model::ModuleRoute::new(
            "app",
            "/api/onstate/host/institutions/{cid_number}",
            &["GET"],
            get(client::chain_multisig_info::app_get_institution),
        ),
        nodeon::modules::model::ModuleRoute::new(
            "app",
            "/api/onstate/host/institutions/{cid_number}/accounts",
            &["GET"],
            get(client::chain_multisig_info::app_list_accounts),
        ),
        nodeon::modules::model::ModuleRoute::new(
            "app",
            "/api/onstate/host/public-institutions",
            &["GET"],
            get(client::public_institution::list_public_institutions),
        ),
        nodeon::modules::model::ModuleRoute::new(
            "app",
            "/api/onstate/host/public-institutions/version",
            &["GET"],
            get(client::public_institution::public_institutions_version),
        ),
    ]
}

fn public_index_routes(
    state: &AppState, mut routes: Vec<nodeon::modules::model::ModuleRoute>,
) -> Vec<nodeon::modules::model::ModuleRoute> {
    for route in routes.iter_mut().filter(|route| route.description.group == "app") {
        route.handler = std::mem::take(&mut route.handler).layer(
            axum::middleware::from_fn_with_state(state.clone(), catalog::scope_public_index),
        );
    }
    routes
}

#[cfg(test)]
mod route_tests {
    host_http_tests!(routes);
}

pub mod access {
    //! 链上中国工作台的模块业务授权及会话资料。

    use axum::{
        http::{Method, StatusCode},
        response::Response,
    };
    use nodeon::authentication::login::{AdminAuthContext, permission_context, refresh_admin_context};
    use nodeon::authorization::rules::VisibleScope;
    use nodeon::modules::AdminPolicy;
    use nodeon::{AppState, api_error};

    /// 注册局人员及机构办理以当前有效任职为准。
    pub async fn registry_business_context(
        state: &AppState,
        ctx: &AdminAuthContext,
        requested: Option<&str>,
    ) -> Result<AdminAuthContext, axum::response::Response> {
        ensure_registry_business(ctx)?;
        if requested.is_some_and(|code| !ctx.roles.iter().any(|role| role.code == code && is_business_role(ctx, code))) {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "原办理岗位已失效"));
        }
        let current = refresh_admin_context(state, ctx).await?;
        let roles: Vec<_> = current
            .roles
            .iter()
            .filter(|role| {
                requested.is_none_or(|code| code == role.code)
                    && ctx
                        .roles
                        .iter()
                        .any(|candidate| candidate.code == role.code)
                    && is_business_role(&current, &role.code)
            })
            .cloned()
            .collect();
        if roles.is_empty() {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "当前人员没有有效的注册局业务任职",
            ));
        }
        Ok(current.with_roles(roles))
    }

    async fn authorize_request(
        state: &AppState,
        context: AdminAuthContext,
        method: &Method,
        path: &str,
    ) -> Result<AdminAuthContext, Response> {
        let citizen_write = !matches!(method.as_str(), "GET" | "HEAD" | "OPTIONS")
            && path.starts_with("/api/onstate/registry/citizens/")
            && (path.ends_with("/edit") || path.contains("/documents"));
        let institution_write =
            registry_write_routes().requires_precheck(method.as_str(), path);
        if citizen_write || institution_write {
            let permission = if citizen_write || matches!(context.institution_code.as_str(), "FRG" | "CREG")
            {
                registry_business_context(state, &context, None).await
            } else {
                permission_context(
                    state,
                    &context,
                    None,
                    Some(entitybase::business_action::ACTION_INSTITUTION_GOVERNANCE),
                    None,
                )
                .await
            };
            return permission;
        }
        Ok(context)
    }

    pub fn is_registry_context(ctx: &AdminAuthContext) -> bool {
        nodeon::chain_runtime::is_tier1_registry(&ctx.institution_code)
            || nodeon::chain_runtime::is_subordinate_registry(&ctx.institution_code)
    }

    fn is_business_role(ctx: &AdminAuthContext, role: &str) -> bool {
        use genesis::cid::{code, number};
        let cid = ctx.institution_cid_number.as_bytes();
        !ctx.private_application
            && number::parse_cid_number_parts_bytes(cid).is_ok_and(|parts| {
                code::institution_code_text(&parts.institution) == Some(ctx.institution_code.as_str())
            })
            && entitybase::roles::is_registry_business_role(cid, role.as_bytes())
    }

    pub fn ensure_registry_business(ctx: &AdminAuthContext) -> Result<(), Response> {
        if ctx.roles.iter().any(|role| is_business_role(ctx, &role.code)) {
            Ok(())
        } else {
            Err(api_error(StatusCode::FORBIDDEN, 1003, "当前人员没有有效的注册局业务任职"))
        }
    }

    pub fn registry_business_scope(ctx: &AdminAuthContext) -> VisibleScope {
        if ensure_registry_business(ctx).is_err() {
            return VisibleScope::own(&ctx.institution_cid_number);
        }
        if nodeon::chain_runtime::is_tier1_registry(&ctx.institution_code) {
            return VisibleScope::national();
        }
        scope_city_or_empty(ctx)
    }

    pub fn has_commissioner_role(ctx: &AdminAuthContext) -> bool {
        is_registry_context(ctx)
            && ctx.roles.iter().any(|role| {
                entitybase::roles::is_registry_commissioner_role(
                    ctx.institution_cid_number.as_bytes(),
                    role.code.as_bytes(),
                )
            })
    }

    /// 地理范围与办理对象的登记归属分别核验。
    pub fn get_visible_scope(ctx: &AdminAuthContext) -> VisibleScope {
        if !has_commissioner_role(ctx) {
            return VisibleScope::own(&ctx.institution_cid_number);
        }
        if nodeon::chain_runtime::is_tier1_registry(&ctx.institution_code) {
            return VisibleScope::national();
        }
        scope_city_or_empty(ctx)
    }

    fn scope_city_or_empty(ctx: &AdminAuthContext) -> VisibleScope {
        let (Some(province), Some(city)) =
            (ctx.scope_province_name.clone(), ctx.scope_city_name.clone())
        else {
            return VisibleScope::empty();
        };
        VisibleScope::city(province, city)
    }

    fn can_review_external_governance(
        ctx: &AdminAuthContext,
        institution: &nodeon::institutions::Institution,
    ) -> bool {
        let code = institution.institution_code.as_str();
        let cid = institution.cid_number.as_str();
        use entitybase::institution::{is_federal_government_institution, presidential_office_cid};
        use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT};
        let government = code != "CREG"
            && (is_federal_government_institution(cid.as_bytes())
                || genesis::cid::code::institution_code_from_str(code)
                    .is_some_and(|code| genesis::cid::code::is_government_appointment_code(&code)));
        let presidential = government
            && ctx.institution_cid_number.as_bytes() == presidential_office_cid()
            && ctx.roles.iter().any(|role| {
                matches!(
                    role.code.as_bytes(),
                    ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_PRESIDENT
                )
            });
        let has_role = |expected: &str| ctx.roles.iter().any(|role| role.code == expected);
        let provincial_scope =
            genesis::cid::number::cid_scope_codes(ctx.institution_cid_number.as_bytes())
                .ok()
                .zip(genesis::cid::number::cid_scope_codes(cid.as_bytes()).ok())
                .is_some_and(|(actor, target)| actor.0 == target.0);
        let government_personnel = government
            && match ctx.institution_code.as_str() {
                "NRP" => has_role("REPRESENTATIVE"),
                "NSN" => has_role("SENATOR"),
                "JOS" => has_role("CHIEF_OF_GENERAL_STAFF"),
                "PRP" => provincial_scope && has_role("REPRESENTATIVE"),
                "PSN" => provincial_scope && has_role("SENATOR"),
                "PGV" => provincial_scope && has_role("GOVERNOR"),
                _ => false,
            };
        let federal_appoints_city = code == "CREG"
            && ctx.institution_cid_number == genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID
            && ctx.roles.iter().any(|role| {
                matches!(
                    role.code.as_bytes(),
                    ROLE_CODE_LEGAL_REPRESENTATIVE | entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR
                )
            });
        let federal_appoints_presidential_office = cid.as_bytes() == presidential_office_cid()
            && ctx.roles.iter().any(|role| {
                role.code.as_bytes() == entitybase::roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER
            });
        presidential
            || government_personnel
            || federal_appoints_city
            || federal_appoints_presidential_office
    }

    fn can_update_registered_names(
        ctx: &AdminAuthContext,
        institution: &nodeon::institutions::Institution,
    ) -> bool {
        let Some(code) = genesis::cid::code::institution_code_from_str(&institution.institution_code) else {
            return false;
        };
        registry_business_scope(ctx).can_write
            && ctx.roles.iter().any(|role| entitybase::roles::registry_role_in_scope(
                ctx.institution_cid_number.as_bytes(),
                role.code.as_bytes(),
                institution.cid_number.as_bytes(),
                code,
            ))
    }

    mod registry_appointment {
        //! 宿主与业务进程共用的注册局任免策略接入。签名域和门槛由原有链上规则提供。

        use codec::Encode;
        use entitybase::appointments::RegistryAppointmentAuthority;
        use entitybase::roles::{
            ROLE_CODE_CITY_REGISTRY_COMMISSIONER, ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
        };
        use entitybase::roles::{ROLE_NAME_CITY_REGISTRY_COMMISSIONER, is_registry_commissioner_role};
        use entitybase::{InstitutionRole, InstitutionRoleStatus};
        use nodeon::institutions::{
            AppointmentPolicy, GovernanceRole, SpecializedRolePolicy,
        };

        const FEDERAL: AppointmentPolicy = AppointmentPolicy {
            actor_role: ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
            approval_action: genesis::sign::QR_ACTION_FEDERAL_REGISTRY_APPROVAL,
            approval_payload: |genesis, _, cid, request, signer| (genesis, cid, request, signer).encode(),
            message: |genesis, actor, cid, request, role, person| {
                RegistryAppointmentAuthority::Federal.message(genesis, actor, cid, request, role, person)
            },
            quorum: |signed| RegistryAppointmentAuthority::Federal.quorum(signed),
        };

        const CITY: AppointmentPolicy = AppointmentPolicy {
            actor_role: ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
            approval_action: genesis::sign::QR_ACTION_CITY_REGISTRY_APPROVAL,
            approval_payload: |genesis, actor, cid, request, signer| {
                (genesis, actor, cid, request, signer).encode()
            },
            message: |genesis, actor, cid, request, role, person| {
                RegistryAppointmentAuthority::City.message(genesis, actor, cid, request, role, person)
            },
            quorum: |signed| RegistryAppointmentAuthority::City.quorum(signed),
        };

        pub fn appointment_policy(actor: &[u8], target: &[u8]) -> Option<&'static AppointmentPolicy> {
            match RegistryAppointmentAuthority::for_actor(actor, target)? {
                RegistryAppointmentAuthority::Federal => Some(&FEDERAL),
                RegistryAppointmentAuthority::City => Some(&CITY),
            }
        }

        pub const REGISTRY_ROLES: SpecializedRolePolicy = SpecializedRolePolicy {
            missing_assignment_role: |snapshot, role, configuration| {
                if role != ROLE_CODE_CITY_REGISTRY_COMMISSIONER {
                    return Ok(None);
                }
                if !configuration || snapshot.institution.institution_code != *b"CREG" {
                    return Err("市注册局专员任职须由本机构共签办理".into());
                }
                Ok(Some(InstitutionRole {
                    cid_number: snapshot.cid_number.clone(),
                    role_code: ROLE_CODE_CITY_REGISTRY_COMMISSIONER.to_vec(),
                    role_name: ROLE_NAME_CITY_REGISTRY_COMMISSIONER.to_vec(),
                    term_required: true,
                    role_status: InstitutionRoleStatus::Active,
                    seats: snapshot.max_seats,
                }))
            },
            validate_assignment_role: |snapshot, role| {
                if role == ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER
                    && snapshot.cid_number
                        == genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes()
                {
                    return Err("联邦注册局专员任职方式尚未确定".into());
                }
                Ok(())
            },
            assignment_locked: |snapshot, role| {
                (snapshot.institution.institution_code == *b"CREG"
                    && role == ROLE_CODE_CITY_REGISTRY_COMMISSIONER)
                    || (snapshot.cid_number
                        == genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes()
                        && role == ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER)
            },
            append_catalog_roles: |snapshot, roles| {
                if snapshot.institution.institution_code == *b"CREG"
                    && !roles
                        .iter()
                        .any(|role| role.role_code.as_bytes() == ROLE_CODE_CITY_REGISTRY_COMMISSIONER)
                {
                    roles.push(GovernanceRole {
                        role_code: String::from_utf8_lossy(ROLE_CODE_CITY_REGISTRY_COMMISSIONER)
                            .into_owned(),
                        role_name: String::from_utf8_lossy(ROLE_NAME_CITY_REGISTRY_COMMISSIONER)
                            .into_owned(),
                        term_required: true,
                        seats: snapshot.max_seats,
                        active: true,
                        fixed: true,
                        assignment_locked: true,
                        catalog_only: false,
                        min_assignments: 0,
                        max_assignments: snapshot.max_seats,
                        permissions: vec![],
                        assignments: vec![],
                    });
                }
            },
            system_appointment_allowed: |cid| {
                [
                    ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
                    ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
                ]
                .into_iter()
                .any(|role| is_registry_commissioner_role(cid, role))
            },
        };

        #[cfg(test)]
        mod tests {
            host_http_tests!(registry_quorum);
        }
    }

    #[derive(serde::Deserialize)]
    pub struct RegistryWriteRoutes {
        pub institution: String,
        pub documents: String,
        pub document: String,
        pub photo: String,
        pub trade_name_proof: String,
    }

    pub fn registry_write_routes() -> &'static RegistryWriteRoutes {
        static ROUTES: std::sync::OnceLock<RegistryWriteRoutes> = std::sync::OnceLock::new();
        ROUTES.get_or_init(|| {
            let manifest: toml::Value = toml::from_str(include_str!("../registry/Cargo.toml"))
                .expect("注册局模块声明必须是有效的 TOML");
            manifest["package"]["metadata"]["onstate"]["registry-write-routes"]
                .clone()
                .try_into()
                .expect("注册局模块必须声明写入路由")
        })
    }

    impl RegistryWriteRoutes {
        pub fn requires_precheck(&self, method: &str, path: &str) -> bool {
            let matches_path = |template: &str| {
                let mut parts = path.split('/');
                template.split('/').all(|segment| match parts.next() {
                    Some(value) if segment.starts_with('{') && segment.ends_with('}') => !value.is_empty(),
                    Some(value) => segment == value,
                    None => false,
                }) && parts.next().is_none()
            };
            match method {
                "PATCH" => matches_path(&self.institution),
                "POST" => path == self.photo || path == self.trade_name_proof || matches_path(&self.documents),
                "DELETE" => matches_path(&self.document),
                _ => false,
            }
        }
    }

    pub fn admin_policy() -> AdminPolicy {
        AdminPolicy {
            specialized_roles: Some(&registry_appointment::REGISTRY_ROLES),
            appointment_policy: registry_appointment::appointment_policy,
            allows_application_route: |audience, method, path| {
                use nodeon::modules::ApplicationRoutes;
                static ROUTES: std::sync::OnceLock<Result<ApplicationRoutes, String>> = std::sync::OnceLock::new();
                ROUTES.get_or_init(|| ApplicationRoutes::from_manifest(include_str!("../citizenpay/Cargo.toml")))
                    .as_ref().is_ok_and(|routes| routes.allows(audience, method, path))
            },
            external_configuration: Some(&configuration::PRESIDENTIAL_CONFIGURATION),
            can_review_external_governance,
            can_update_registered_names,
            visible_scope: get_visible_scope,
            authorize_registrar: ensure_registry_business,
            authorize_request: |state, context, method, path| {
                Box::pin(authorize_request(state, context, method, path))
            },
            profile_roles: |state, context| {
                Box::pin(async move {
                    registry_business_context(state, context, None)
                        .await
                        .ok()
                        .filter(|current| registry_business_scope(current).can_write)
                        .map(|current| current.roles)
                        .unwrap_or_default()
                })
            },
        }
    }

    pub mod configuration {
        //! 总统府对外配置的链上审阅与签署策略。

        use axum::{http::StatusCode, response::Response};
        use codec::Encode;
        use entitybase::configuration::{
            ConfigurationRequest, ConfigurationSigner, ConfigurationState, InstitutionConfiguration,
        };
        use nodeon::{
            api_error, authentication::login::AdminAuthContext, chain_runtime::FinalizedChainView,
            institutions::ExternalConfiguration,
        };

        pub const PRESIDENTIAL_CONFIGURATION: ExternalConfiguration = ExternalConfiguration {
            purpose: "presidential_configuration",
            call: [30, 7],
            approval_action: genesis::sign::QR_ACTION_PRESIDENTIAL_CONFIGURATION_APPROVAL,
            role: |ctx| {
                ctx.roles
                    .iter()
                    .find(|role| matches!(role.code.as_str(), "LR" | "PRESIDENT"))
                    .map(|role| role.code.as_bytes())
            },
            review: |view, ctx, cid, role| {
                Box::pin(presidential_configuration_review_at(view, ctx, cid, role))
            },
            validate_change,
            digest: |genesis, cid, request: &ConfigurationRequest, signer: &ConfigurationSigner| {
                let payload = (genesis, cid, request, signer).encode();
                sp_crypto_hashing::blake2_256(
                    &[
                        genesis::sign::PRESIDENTIAL_CONFIGURATION_DOMAIN.as_slice(),
                        &payload,
                    ]
                    .concat(),
                )
            },
            has_quorum: |state, signed| state.signers.len() == 2 && signed == 2,
        };

        fn input_error(message: String) -> Response {
            api_error(StatusCode::BAD_REQUEST, 1001, &message)
        }

        fn read_error(error: String) -> Response {
            tracing::warn!(%error, "read finalized institution roles failed");
            api_error(StatusCode::BAD_GATEWAY, 5002, "机构链状态读取失败")
        }

        fn validate_change(change: &InstitutionConfiguration) -> Result<(), Response> {
            use entitybase::InstitutionRoleMutation;
            if !change.assignment_changes.is_empty()
                || change.policy.as_ref().is_some_and(|policy| policy.threshold.is_some())
                || change.role_mutations.iter().any(|mutation|
                    matches!(mutation, InstitutionRoleMutation::Create { assignments, .. } if !assignments.is_empty()))
            {
                return Err(input_error("总统府对外配置仅办理自建岗位及其权限".into()));
            }
            Ok(())
        }
        async fn presidential_configuration_review_at(
            view: &FinalizedChainView,
            ctx: &AdminAuthContext,
            cid: &[u8],
            role: &[u8],
        ) -> Result<Option<ConfigurationState>, axum::response::Response> {
            use codec::DecodeAll;
            if cid == ctx.institution_cid_number.as_bytes()
                || ctx.institution_cid_number.as_bytes()
                    != entitybase::institution::presidential_office_cid()
                || !ctx.roles.iter().any(|known| known.code.as_bytes() == role)
                || view
                    .metadata()
                    .runtime_api_trait_by_name("InstitutionApi")
                    .and_then(|api| api.method_by_name("presidential_configuration_review"))
                    .is_none()
            {
                return Ok(None);
            }
            let who = nodeon::parse_account_id_bytes(&ctx.account_id)
                .ok_or_else(|| input_error("提交账户无效".into()))?;
            let payload = (cid, ctx.institution_cid_number.as_bytes(), role, who).encode();
            let raw = view
                .runtime_call("InstitutionApi_presidential_configuration_review", &payload)
                .await
                .map_err(|error| read_error(error.to_string()))?;
            Option::<ConfigurationState>::decode_all(&mut raw.as_slice())
                .map_err(|_| input_error("总统府配置审阅结果无效".into()))
        }
    }
}

mod local_roles {
    //! 链上中国节点岗位的查询、联署及修改。

    use axum::{extract::State, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}, Json};
    use chrono::Utc;
    use codec::Encode;
    use entitybase::institution_governance::{ConfigurationSigner, RoleApproval};
    use manage::approval::{approval_signers, configuration_quorum, configuration_threshold};
    use serde::{Deserialize, Serialize};
    use uuid::Uuid;
    use nodeon::{
        api_error, authentication::{login::{require_admin_any, AdminAuthContext}, repo},
        chain_runtime::FinalizedChainView, ApiResponse, AppState, Db,
    };
    use nodeon::local_roles::permissions;
    use onpsql::institution::roles::{self as storage, LocalRole, LocalRoleChange};

    const DOMAIN: &[u8] = b"onstate-local-role";
    use qr_protocol::sign::QR_ACTION_LOCAL_ROLE_APPROVAL;
    const VIEW_ROLES: &str = "VIEW_LOCAL_ROLES";
    const VIEW_PROFILE: &str = "VIEW_INSTITUTION_PROFILE";


    #[derive(Clone, Serialize, Deserialize)]
    #[serde(
        tag = "kind",
        rename_all = "camelCase",
        rename_all_fields = "camelCase",
        deny_unknown_fields
    )]
    pub(crate) enum Change {
        Save { role: LocalRole, create: bool },
        Delete { code: String },
    }

    #[derive(Clone, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Draft {
        change: Change,
        binding_id: String,
        revision: i64,
        roster_hash: String,
        expires_at: u64,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct SignInput {
        draft: Draft,
        role_code: String,
        person_cid: String,
        account_id: Option<String>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Proof {
        role_code: String,
        account_id: String,
        signature: String,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct ApplyInput {
        draft: Draft,
        role_code: String,
        approvals: Vec<Proof>,
    }

    fn response(data: serde_json::Value) -> Response {
        Json(ApiResponse {
            code: 0,
            message: "ok".into(),
            data,
        })
        .into_response()
    }

    fn denied() -> Response {
        api_error(StatusCode::FORBIDDEN, 1003, "本节点岗位权限不足")
    }

    fn conflict() -> Response {
        api_error(
            StatusCode::CONFLICT,
            1007,
            "本节点绑定、联署名册或岗位版本已变化",
        )
    }

    fn invalid() -> Response {
        api_error(StatusCode::BAD_REQUEST, 1001, "本节点岗位变更内容无效")
    }

    fn unavailable(error: String) -> Response {
        tracing::warn!(%error, "local role operation failed");
        api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "本节点岗位暂不可用")
    }

    fn valid_code(code: &str) -> bool {
        code.strip_prefix("LOCAL_").is_some_and(|id| {
            id.len() == 32
                && id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
    }

    fn validate_change(change: &Change, cid: &str) -> bool {
        match change {
            Change::Delete { code } => valid_code(code),
            Change::Save { role, .. } => {
                valid_code(&role.code)
                    && !role.name.is_empty()
                    && role.name.len() <= 128
                    && role.name.trim() == role.name
                    && !entitybase::roles::for_institution(cid.as_bytes()).any(|spec| {
                        [
                            spec.role_name,
                            spec.role_name_zh,
                            spec.role_name_en,
                            spec.role_code,
                        ]
                        .contains(&role.name.as_str())
                    })
                    && !role.permissions.is_empty()
                    && role
                        .permissions
                        .iter()
                        .all(|p| matches!(p.as_str(), VIEW_ROLES | VIEW_PROFILE))
                    && role
                        .permissions
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        == role.permissions.len()
                    && role.people.len() <= 1989
                    && role
                        .people
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        == role.people.len()
                    && role.people.iter().all(|person| {
                        genesis::cid::number::parse_cid_number_parts(person)
                            .is_ok_and(|parts| matches!(&parts.institution, b"CTZN" | b"NATP"))
                            && person.trim() == person
                    })
            }
        }
    }

    pub(crate) async fn list(State(state): State<AppState>, headers: HeaderMap) -> Response {
        let result = (|| {
            let ctx = require_admin_any(&state, &headers)?;
            use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
            if !ctx.roles.iter().any(|r| matches!(r.code.as_bytes(),
                ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_SYSTEM_ADMINISTRATOR))
                && !permissions(&state.db, &ctx)
                    .map_err(unavailable)?
                    .iter()
                    .any(|p| p == VIEW_ROLES)
            {
                return Err(denied());
            }
            let binding = bound(&state.db, &ctx)?;
            let roles = state
                .db
                .with_client(|conn| storage::list(conn, &binding, &ctx.institution_cid_number))
                .map_err(unavailable)?;
            Ok(response(serde_json::json!(roles)))
        })();
        result.unwrap_or_else(|error| error)
    }

    fn bound(db: &Db, ctx: &AdminAuthContext) -> Result<String, Response> {
        repo::active_node_binding(db)
            .map_err(unavailable)?
            .filter(|binding| binding.institution_cid_number == ctx.institution_cid_number)
            .map(|binding| binding.binding_id)
            .ok_or_else(denied)
    }

    use onpsql::institution::roles::revision;

    async fn governance(
        ctx: &AdminAuthContext,
        view: &FinalizedChainView,
    ) -> Result<entitybase::institution_governance::ConfigurationState, Response> {
        let roster = nodeon::institutions::configuration_state_at(&ctx.institution_cid_number, view)
            .await
            .map_err(unavailable)?
            .ok_or_else(denied)?;
        if configuration_threshold(&roster.signers).is_none()
            || !roster.signers.iter().any(|signer| {
                signer.person == ctx.person_cid.as_bytes()
                    && ctx
                        .roles
                        .iter()
                        .any(|role| role.code.as_bytes() == signer.role)
            })
        {
            return Err(denied());
        }
        Ok(roster)
    }

    fn verify_draft(
        db: &Db,
        ctx: &AdminAuthContext,
        draft: &Draft,
        roster: &[u8; 32],
    ) -> Result<(), Response> {
        let now = Utc::now().timestamp() as u64;
        if draft.expires_at <= now
            || draft.expires_at > now + 600
            || !validate_change(&draft.change, &ctx.institution_cid_number)
        {
            return Err(invalid());
        }
        if bound(db, ctx)? != draft.binding_id
            || hex::encode(roster) != draft.roster_hash
            || db
                .with_client(|conn| revision(conn, &draft.binding_id, &ctx.institution_cid_number))
                .map_err(unavailable)?
                != draft.revision
        {
            return Err(conflict());
        }
        Ok(())
    }

    fn signing_payload(
        genesis: &[u8; 32],
        cid: &str,
        draft: &Draft,
        signer: &ConfigurationSigner,
    ) -> Result<Vec<u8>, Response> {
        let detail = serde_json::to_string(&serde_json::json!({
            "节点绑定": draft.binding_id, "本地岗位版本": draft.revision, "机构签署状态": draft.roster_hash, "变更": draft.change,
        })).map_err(|_| invalid())?;
        if detail.len() > 16_384 {
            return Err(invalid());
        }
        Ok((
            genesis,
            cid.as_bytes(),
            detail.as_bytes(),
            draft.expires_at,
            signer,
        )
            .encode())
    }

    pub(crate) async fn review(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(change): Json<Change>,
    ) -> Response {
        let result = async {
            let ctx = require_admin_any(&state, &headers)?;
            let binding_id = bound(&state.db, &ctx)?;
            if !validate_change(&change, &ctx.institution_cid_number) { return Err(invalid()) }
            let view = FinalizedChainView::connect().await.map_err(unavailable)?;
            let roster = governance(&ctx, &view).await?;
            let revision = state.db.with_client(|conn| revision(conn, &binding_id, &ctx.institution_cid_number))
                .map_err(unavailable)?;
            let draft = Draft { binding_id, revision, roster_hash: hex::encode(roster.hash), change,
                expires_at: Utc::now().timestamp() as u64 + 600 };
            signing_payload(&view.genesis(), &ctx.institution_cid_number, &draft, &roster.signers[0])?;
            let signers = roster.signers.iter().map(|s| serde_json::json!({
                "personCid": String::from_utf8_lossy(&s.person), "roleCode": String::from_utf8_lossy(&s.role)
            })).collect::<Vec<_>>();
            Ok(response(serde_json::json!({ "draft": draft, "signers": signers, "minimumAdministrators": entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS })))
        }.await;
        result.unwrap_or_else(|error| error)
    }

    pub(crate) async fn sign(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<SignInput>,
    ) -> Response {
        let result = async {
            use nodeon::{authentication::login::parse_account_id_bytes, chain_identity};
            let ctx = require_admin_any(&state, &headers)?;
            let view = FinalizedChainView::connect().await.map_err(unavailable)?;
            let roster = governance(&ctx, &view).await?;
            verify_draft(&state.db, &ctx, &input.draft, &roster.hash)?;
            let signer = ConfigurationSigner {
                role: input.role_code.into_bytes(),
                person: input.person_cid.as_bytes().to_vec(),
            };
            if !roster.signers.contains(&signer) {
                return Err(denied());
            }
            let wallet = match input.account_id {
                Some(account) => parse_account_id_bytes(&account).ok_or_else(invalid)?,
                None => {
                    chain_identity::read_active_cid_account_id_at(&view.storage(), &input.person_cid)
                        .await
                        .map_err(unavailable)?
                        .ok_or_else(denied)?
                }
            };
            if chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), wallet)
                .await
                .map_err(unavailable)?
                != Some(signer.person.clone())
            {
                return Err(denied());
            }
            let payload = signing_payload(
                &view.genesis(),
                &ctx.institution_cid_number,
                &input.draft,
                &signer,
            )?;
            let request_id = Uuid::new_v4().to_string();
            let sign_request = nodeon::qr::build_sign_request_bytes(
                &request_id,
                Utc::now().timestamp(),
                input.draft.expires_at as i64,
                &format!("0x{}", hex::encode(wallet)),
                &payload,
                QR_ACTION_LOCAL_ROLE_APPROVAL,
            )?;
            Ok(response(
                serde_json::json!({"requestId":request_id,"signRequest":sign_request}),
            ))
        }
        .await;
        result.unwrap_or_else(|error| error)
    }

    pub(crate) async fn apply(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<ApplyInput>,
    ) -> Response {
        let result = async {
            use nodeon::{
                authentication::login::{parse_account_id_bytes, verify_admin_signature_bytes},
                chain_identity,
            };
            let ctx = require_admin_any(&state, &headers)?;
            let view = FinalizedChainView::connect().await.map_err(unavailable)?;
            let roster = governance(&ctx, &view).await?;
            verify_draft(&state.db, &ctx, &input.draft, &roster.hash)?;
            if input.approvals.len() > roster.signers.len() {
                return Err(invalid());
            }
            let mut approvals = Vec::new();
            let mut wallets = std::collections::BTreeMap::new();
            for approval in input.approvals {
                if approval.signature.len() > 16_386 {
                    return Err(invalid());
                }
                let signer = parse_account_id_bytes(&approval.account_id).ok_or_else(invalid)?;
                let person =
                    chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), signer)
                        .await
                        .map_err(unavailable)?
                        .ok_or_else(denied)?;
                wallets.insert(signer, person);
                approvals.push(RoleApproval {
                    role: approval.role_code.into_bytes(),
                    signer,
                    signature: hex::decode(approval.signature.strip_prefix("0x").ok_or_else(invalid)?)
                        .map_err(|_| invalid())?,
                });
            }
            let cid = &ctx.institution_cid_number;
            let genesis = view.genesis();
            let sender = parse_account_id_bytes(&ctx.account_id).ok_or_else(denied)?;
            let signed = approval_signers(
                &roster.signers,
                &approvals,
                &sender,
                input.role_code.as_bytes(),
                |wallet| wallets.get(wallet).cloned(),
                |wallet, signer, signature| {
                    signing_payload(&genesis, cid, &input.draft, signer).is_ok_and(|payload| {
                        let digest =
                            sp_crypto_hashing::blake2_256(&[DOMAIN, payload.as_slice()].concat());
                        verify_admin_signature_bytes(
                            &format!("0x{}", hex::encode(wallet)),
                            &digest,
                            &hex::encode(signature),
                        )
                    })
                },
            )
            .filter(|signed| configuration_quorum(&roster.signers, signed));
            if signed.is_none() {
                return Err(denied());
            }
            if let Change::Save { role, .. } = &input.draft.change {
                for person in &role.people {
                    if chain_identity::read_active_cid_account_id_at(&view.storage(), person)
                        .await
                        .map_err(unavailable)?
                        .is_none()
                    {
                        return Err(invalid());
                    }
                }
            }
            if input.draft.expires_at <= Utc::now().timestamp() as u64 {
                return Err(conflict());
            }
            let _proof = nodeon::authentication::passkey::require_passkey_assertion(
                &state,
                &headers,
                &ctx.account_id,
            )?;
            let changed = write_change(&state.db, cid, input.draft).map_err(unavailable)?;
            if !changed {
                return Err(conflict());
            }
            Ok(response(serde_json::json!({"saved":true})))
        }
        .await;
        result.unwrap_or_else(|error| error)
    }

    fn write_change(db: &Db, cid: &str, draft: Draft) -> Result<bool, String> {
        let change = match draft.change {
            Change::Save { role, create: true } => LocalRoleChange::Create(role),
            Change::Save { role, create: false } => LocalRoleChange::Update(role),
            Change::Delete { code } => LocalRoleChange::Delete(code),
        };
        db.with_client(|conn| storage::write_change(conn, cid, &draft.binding_id, draft.revision, change))
    }

    #[cfg(test)]
    mod tests {
        host_http_tests!(local_roles);
    }
}

mod modules {
    //! 链上中国模块的安装、独立启动和版本替换。

    use nodeon::modules::{
        model::{ModuleDescription, RouteDescription},
        compare_package_versions, route_keys, valid_id, validate_description, Frontend, ModuleCatalog,
        ModuleProcess, RemoteModule,
    };
    use sha2::{Digest, Sha256};
    use std::{
        collections::{BTreeMap, BTreeSet},
        io::Read,
        net::{Ipv4Addr, TcpListener},
        path::{Path, PathBuf},
        process::{Command, Stdio},
        sync::{Arc, Mutex, OnceLock},
        time::{Duration, Instant},
    };

    const MODULE_CONCURRENCY: usize = 4;

    pub(crate) struct InstalledModules {
        catalog: Arc<ModuleCatalog>,
        installed: OnceLock<BTreeMap<String, PreparedModule>>,
        selected: Mutex<BTreeMap<String, Arc<PreparedModule>>>,
        starts: tokio::sync::Semaphore,
    }

    struct PreparedModule {
        start: tokio::sync::Mutex<()>,
        description: ModuleDescription,
        executable: PathBuf,
        frontend: Frontend,
        bundled_version: Option<String>,
    }

    impl PreparedModule {
        fn require_newer(&self, version: &str) -> Result<(), String> {
            // A developer-run host may only have an activity directory.
            if let Some(bundled) = &self.bundled_version {
                if !compare_package_versions(version, bundled)?.is_gt() {
                    return Err(format!("独立包版本 {version} 必须高于整包内置版本 {bundled}"));
                }
            } else {
                compare_package_versions(version, version)?;
            }
            Ok(())
        }
    }

    #[derive(Debug)]
    pub struct StartError {
        pub stage: &'static str,
        pub reason: String,
    }

    impl StartError {
        fn new(stage: &'static str, reason: impl Into<String>) -> Self {
            Self { stage, reason: reason.into() }
        }
    }

    impl std::fmt::Display for StartError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}: {}", self.stage, self.reason)
        }
    }

    impl InstalledModules {
        pub(crate) fn new(catalog: Arc<ModuleCatalog>) -> Self {
            Self {
                catalog,
                installed: OnceLock::new(),
                selected: Mutex::new(BTreeMap::new()),
                starts: tokio::sync::Semaphore::new(MODULE_CONCURRENCY),
            }
        }

        /// 验证已安装模块的路由声明，服务进程只在收到独立请求时启动。
        pub async fn discover(&self, reserved: &[RouteDescription]) -> Result<(), String> {
            const REQUIRED_BUNDLED_MODULES: &[&str] = &["registry", "legislation", "judicial", "citizenpay", "courtyard"];
            // 单独更新宿主时，旧整包没有这三个模块的版本条目，仍可按模块安装。
            const OPTIONAL_BUNDLED_MODULES: &[&str] = &["nrc", "prc", "prb"];
            let directory = module_directory()?;
            let bundle = std::env::var_os("ONSTATE_BUNDLE_DIR").map(PathBuf::from);
            initialize_modules(&directory, bundle.as_deref())?;
            if !directory.exists() {
                return Ok(());
            }
            let mut occupied = route_keys(reserved)?;
            let mut purposes: BTreeSet<String> = nodeon::transactions::handler::builtin_purposes()
                .into_iter()
                .map(str::to_string)
                .collect();
            let mut actions = BTreeSet::from([
                nodeon::authentication::operation_auth::AdminActionType::NodeBindingUnbind
                    .as_str()
                    .to_string(),
            ]);
            let mut descriptions = tokio::task::JoinSet::new();
            let permits = Arc::new(tokio::sync::Semaphore::new(MODULE_CONCURRENCY));
            let versions = bundled_versions()?;
            if !versions.is_empty() && REQUIRED_BUNDLED_MODULES.iter().any(|id| !versions.contains_key(*id)) {
                return Err("整包模块版本目录缺少已声明的模块".into());
            }
            for (id, sources) in module_sources(&directory, bundle.as_deref(), &versions)? {
                // 只识别本产品可安装的模块，避免从其他产品或未知目录启动程序。
                if !id.to_str().is_some_and(|id| {
                    REQUIRED_BUNDLED_MODULES.contains(&id) || OPTIONAL_BUNDLED_MODULES.contains(&id)
                }) {
                    continue;
                }
                let permits = permits.clone();
                descriptions.spawn(async move {
                    let permit = permits.acquire_owned().await.map_err(|e| e.to_string())?;
                    // Keep synchronous module inspection off the HTTPS executor.
                    tokio::task::spawn_blocking(move || {
                        let _permit = permit;
                        (id, sources.prepare())
                    })
                    .await
                    .map_err(|e| e.to_string())
                });
            }
            let mut ordered = BTreeMap::new();
            while let Some(result) = descriptions.join_next().await {
                match result {
                    Ok(Ok((id, Some(prepared)))) => {
                        ordered.insert(id, prepared);
                    }
                    Ok(Ok((_, None))) => {}
                    Ok(Err(error)) => tracing::error!(%error, "module description task failed"),
                    Err(error) => tracing::error!(%error, "module description task failed"),
                }
            }
            // 按模块 ID 稳定校验路由和操作归属，通过校验后保留声明供按需启动。
            let mut catalog = BTreeMap::new();
            for prepared in ordered.into_values() {
                let keys = route_keys(&prepared.description.routes)?;
                if !occupied.is_disjoint(&keys)
                    || prepared
                        .description
                        .purposes
                        .iter()
                        .any(|v| purposes.contains(v))
                    || prepared
                        .description
                        .actions
                        .iter()
                        .any(|v| actions.contains(v))
                {
                    tracing::error!(module = %prepared.executable.display(), "module route or ownership conflict");
                    continue;
                }
                occupied.extend(keys);
                purposes.extend(prepared.description.purposes.iter().cloned());
                actions.extend(prepared.description.actions.iter().cloned());
                catalog.insert(prepared.description.id.clone(), prepared);
            }
            self.catalog.install_descriptions(catalog.iter().map(|(id, module)| (id.clone(), module.description.clone())).collect())?;
            self.installed
                .set(catalog)
                .map_err(|_| "module catalog already initialized".to_string())
        }

        pub async fn start(&self, id: &str, database_url: &str) -> Result<(), StartError> {
            let module = self.installed.get().and_then(|installed| installed.get(id))
                .ok_or_else(|| StartError::new("load", "module was not accepted into the installed catalog"))?;
            let _starting = module.start.lock().await;
            if self.catalog.available(id) {
                return Ok(());
            }
            let _permit = self.starts.acquire().await.map_err(|_| StartError::new("load", "startup queue closed"))?;
            let selected = self.selected_package(id, module)
                .map_err(|error| StartError::new("load", error))?;
            let remote = Self::start_one(selected.as_deref().unwrap_or(module), database_url).await?;
            self.catalog.publish_remote(remote).map_err(|reason| StartError::new("publish", reason))?;
            if let Some(selected) = selected {
                self.selected.lock().map_err(|_| StartError::new("load", "module selection unavailable"))?.insert(id.into(), selected);
            }
            Ok(())
        }

        pub async fn replace(&self, id: &str, version: &str, database_url: &str) -> Result<(), String> {
            let module = self.installed.get().and_then(|installed| installed.get(id))
                .ok_or_else(|| format!("module {id} is not installed"))?;
            let _starting = module.start.lock().await;
            let software_version = version.split_once('-').filter(|_| valid_package_version(version))
                .ok_or("模块版本标识无效")?.0;
            module.require_newer(software_version)?;
            let directory = public_packages(id)?;
            let path = package_path(&directory, id, version)?;
            let module_id = id.to_owned();
            let selection = version.to_owned();
            let candidate = tokio::task::spawn_blocking(move || prepare_package(&path, &module_id, &selection))
                .await.map_err(|e| e.to_string())??;
            validate_update(&module.description, &candidate.description)?;
            let previous = self.selected_package(id, module)?;
            let running = self.catalog.remote(id);
            if let Some(remote) = &running {
                stop_remote(remote).await?;
            }
            let result = async {
                let candidate_remote = Self::start_one(&candidate, database_url).await.map_err(|error| error.to_string())?;
                if let Err(error) = private::write_secret_bytes_atomic(&directory.join("current"), version.as_bytes()) {
                    stop_remote(&candidate_remote).await?;
                    return Err(format!("保存模块版本失败: {error}"));
                }
                self.catalog.publish_remote(candidate_remote)?;
                self.selected.lock().map_err(|_| "module selection lock poisoned")?
                    .insert(id.into(), Arc::new(candidate));
                Ok(())
            }.await;
            if let Err(error) = result {
                if running.is_some() {
                    let old = Self::start_one(previous.as_deref().unwrap_or(module), database_url)
                        .await.map_err(|restore| format!("模块更新失败: {error}; 原版本恢复失败: {restore}"))?;
                    self.catalog.publish_remote(old)?;
                }
                return Err(error);
            }
            Ok(())
        }

        fn selected_package(&self, id: &str, base: &PreparedModule) -> Result<Option<Arc<PreparedModule>>, String> {
            let cached = self.selected.lock().map_err(|_| "module selection lock poisoned")?.get(id).cloned();
            if let Some(cached) = cached.filter(|candidate| base.require_newer(&candidate.description.version).is_ok()) {
                return Ok(Some(cached));
            }
            match configured_module(base) {
                Ok(selected) => Ok(selected),
                Err(error) => {
                    tracing::warn!(module = id, %error, "independent module ignored");
                    Ok(None)
                }
            }
        }

        // 独立启动链上中国宿主的部署继续沿用安装目录中的模块。
        pub async fn start_installed(self: &Arc<Self>, database_url: &str) {
            let mut starts = tokio::task::JoinSet::new();
            for id in self.installed.get().into_iter().flat_map(|modules| modules.keys()) {
                let (catalog, id, database_url) = (self.clone(), id.clone(), database_url.to_owned());
                starts.spawn(async move { catalog.start(&id, &database_url).await });
            }
            while let Some(result) = starts.join_next().await {
                match result {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => tracing::error!(%error, "module not loaded"),
                    Err(error) => tracing::error!(%error, "module startup task failed"),
                }
            }
        }

        fn prepare_one(directory: &Path) -> Result<PreparedModule, String> {
            let metadata = std::fs::symlink_metadata(directory).map_err(|e| e.to_string())?;
            if !metadata.is_dir() || metadata.file_type().is_symlink() {
                return Err("module must be an actual directory".into());
            }
            let id = directory
                .file_name()
                .and_then(|v| v.to_str())
                .ok_or("invalid module directory")?;
            if !valid_id(id) {
                return Err("invalid module id".into());
            }
            prepare_files(id, directory.join(format!("onstate-{id}{}", std::env::consts::EXE_SUFFIX)),
                directory.join("frontend"))
        }

        async fn start_one(
            prepared: &PreparedModule,
            database_url: &str,
        ) -> Result<RemoteModule, StartError> {
            let PreparedModule { description, executable, frontend, .. } = prepared;
            let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .map_err(|error| StartError::new("bind", error.kind().to_string()))?;
            let address = socket.local_addr().map_err(|error| StartError::new("bind", error.kind().to_string()))?;
            drop(socket);
            let client = reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .https_only(true)
                .resolve(nodeon::PLATFORM_HOST, address)
                .connect_timeout(Duration::from_secs(5))
                .build()
                .map_err(|_| StartError::new("health", "unable to create HTTPS client"))?;
            let mut command = Command::new(executable);
            if !matches!(description.id.as_str(), "nrc" | "prc" | "prb") {
                command.env_remove("ONSTATE_GOVERNANCE_NODE_ADDRESS").env_remove("ONSTATE_GOVERNANCE_NODE_TOKEN");
            }
            let mut child = ModuleProcess(
                command
                    .env("DATABASE_URL", database_url)
                    .env("ONSTATE_MODULE_BIND", address.to_string())
                    .env("ONSTATE_TLS_DIR", nodeon::tls::tls_dir().map_err(|_| StartError::new("spawn", "TLS directory unavailable"))?)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::inherit())
                    .spawn()
                    .map_err(|error| StartError::new("spawn", error.kind().to_string()))?,
            );
            let endpoint = format!("https://{}:{}", nodeon::PLATFORM_HOST, address.port());
            let start = Instant::now();
            let mut health_reason = "module did not respond to the HTTPS health check";
            loop {
                if let Some(status) = child.try_wait()
                    .map_err(|error| StartError::new("exit", error.kind().to_string()))?
                {
                    return Err(StartError::new("exit", status.to_string()));
                }
                if start.elapsed() > Duration::from_secs(120) {
                    return Err(StartError::new("health", health_reason));
                }
                if let Ok(response) = client
                    .get(format!("{endpoint}/api/node/modules/health"))
                    .timeout(Duration::from_secs(2))
                    .send()
                    .await
                {
                    health_reason = "module returned an invalid HTTPS health response";
                    if response.status().is_success() {
                        if let Ok(value) = response.json::<serde_json::Value>().await {
                            let id = value.pointer("/data/module_id").and_then(serde_json::Value::as_str);
                            let version = value.pointer("/data/module_version").and_then(serde_json::Value::as_str);
                            if id != Some(description.id.as_str()) || version != Some(description.version.as_str()) {
                                health_reason = "module HTTPS health identity or version did not match";
                            } else {
                                match value.pointer("/data/status").and_then(serde_json::Value::as_str) {
                                    Some("UP") => break,
                                    Some("DEGRADED") => health_reason = "module responded over HTTPS but its database health check failed",
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Ok(RemoteModule {
                description: description.clone(),
                client,
                endpoint,
                frontend: frontend.clone(),
                child: Mutex::new(child),
            })
        }
    }

    fn prepare_files(id: &str, executable: PathBuf, directory: PathBuf) -> Result<PreparedModule, String> {
        let metadata = std::fs::symlink_metadata(&executable).map_err(|e| e.to_string())?;
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err("module executable must be a regular file".into());
        }
        let description = read_description(&executable)?;
        validate_description(&description)?;
        if description.id != id {
            return Err("module directory and description mismatch".into());
        }
        let frontend = verify_frontend(&directory, &description)?;
        Ok(PreparedModule {
            start: tokio::sync::Mutex::new(()), description, executable, frontend, bundled_version: None,
        })
    }

    fn public_packages(id: &str) -> Result<PathBuf, String> {
        if !valid_id(id) { return Err("模块标识无效".into()); }
        let root = std::env::var_os("ONSTATE_PACKAGE_DIR").map(PathBuf::from)
            .filter(|path| path.is_absolute()).ok_or("未提供链上中国模块安装目录")?;
        Ok(root.join(id))
    }

    fn valid_package_version(version: &str) -> bool {
        let Some((number, serial)) = version.split_once('-') else { return false; };
        version.len() <= 80 && serial.len() == 32 && serial.bytes().all(|byte| byte.is_ascii_hexdigit())
            && compare_package_versions(number, number).is_ok()
    }

    fn package_path(directory: &Path, id: &str, version: &str) -> Result<PathBuf, String> {
        if !valid_package_version(version) { return Err("模块版本标识无效".into()); }
        let name = if cfg!(target_os = "macos") { format!("{id}.app") } else { id.to_owned() };
        Ok(directory.join("versions").join(version).join(name))
    }

    fn prepare_package(path: &Path, id: &str, selection: &str) -> Result<PreparedModule, String> {
        let root = path.join("Contents");
        let resources = private::Directory::open(&root.join("Resources"), false)?;
        #[cfg(target_os = "macos")]
        {
            let requirement = format!(r#"-R=identifier "macOS.citizenchain.{id}" and anchor apple generic and certificate leaf[subject.OU] = "MHYMVRN6FC""#);
            let status = Command::new("/usr/bin/codesign")
                .args(["--verify", "--deep", "--strict", "--all-architectures", &requirement])
                .arg(path).status().map_err(|error| error.to_string())?;
            if !status.success() { return Err("链上中国模块签名无效".into()); }
        }
        let expected = selection.split_once('-').ok_or("模块版本标识无效")?.0;
        let manifest = resources.open_file("module.json")?.ok_or("缺少模块安装清单")?;
        let fields: serde_json::Value = serde_json::from_reader(manifest.take(8193))
            .map_err(|error| format!("模块安装清单无效：{error}"))?;
        if fields["id"] != id || fields["version"] != expected {
            return Err("模块安装清单的标识或版本与安装目录不一致".into());
        }
        let bin = if cfg!(target_os = "macos") { "MacOS" } else { "bin" };
        let executable = format!("onstate-{id}{}", std::env::consts::EXE_SUFFIX);
        let module = prepare_files(id, root.join(bin).join(executable), root.join("Resources/frontend"))?;
        if module.description.version != expected {
            return Err("模块程序声明版本与安装清单不一致".into());
        }
        Ok(module)
    }

    fn validate_update(current: &ModuleDescription, candidate: &ModuleDescription) -> Result<(), String> {
        let mut old = current.clone();
        old.version = candidate.version.clone();
        if serde_json::to_value(&old).map_err(|error| error.to_string())?
            != serde_json::to_value(candidate).map_err(|error| error.to_string())?
        {
            return Err("独立模块与宿主的路由或权限合同不兼容".into());
        }
        Ok(())
    }

    #[cfg(test)]
    mod update_tests {
        host_http_tests!(updates);
    }

    fn configured_module(base: &PreparedModule) -> Result<Option<Arc<PreparedModule>>, String> {
        configured_package(base, &public_packages(&base.description.id)?)
    }

    fn configured_package(base: &PreparedModule, directory: &Path) -> Result<Option<Arc<PreparedModule>>, String> {
        if !directory.try_exists().map_err(|error| error.to_string())? { return Ok(None); }
        let directory_handle = private::Directory::open(directory, false)?;
        let Some(file) = directory_handle.open_file("current")? else { return Ok(None); };
        let mut version = String::new();
        std::io::Read::read_to_string(&mut std::io::Read::take(file, 81), &mut version).map_err(|error| error.to_string())?;
        let selection = version.trim();
        let path = package_path(directory, &base.description.id, selection)?;
        let software_version = selection.split_once('-').ok_or("模块版本标识无效")?.0;
        if base.require_newer(software_version).is_err() {
            return Ok(None);
        }
        let module = prepare_package(&path, &base.description.id, selection)?;
        validate_update(&base.description, &module.description)?;
        Ok(Some(Arc::new(module)))
    }

    async fn stop_remote(remote: &RemoteModule) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(12);
        drop(remote.child.lock().map_err(|_| "module process lock poisoned")?.stdin.take());
        loop {
            {
                let mut child = remote.child.lock().map_err(|_| "module process lock poisoned")?;
                if child.try_wait().map_err(|error| error.to_string())?.is_some() {
                    return Ok(());
                }
                if Instant::now() >= deadline {
                    child.kill().map_err(|error| error.to_string())?;
                    child.wait().map_err(|error| error.to_string())?;
                    return Ok(());
                }
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    #[derive(serde::Deserialize)]
    struct BundledVersion {
        id: String,
        group: String,
        version: String,
    }

    fn bundled_versions() -> Result<BTreeMap<String, String>, String> {
        let Some(path) = std::env::var_os("ONSTATE_BUNDLE_VERSIONS").map(PathBuf::from) else {
            return Ok(BTreeMap::new());
        };
        let parent = path.parent().ok_or("整包模块版本目录无效")?;
        let directory = private::Directory::open(parent, false)?;
        let name = path.file_name().and_then(std::ffi::OsStr::to_str).ok_or("整包模块版本目录无效")?;
        let file = directory.open_file(name)?.ok_or("缺少整包模块版本目录")?;
        let rows: Vec<BundledVersion> = serde_json::from_reader(file.take(65537))
            .map_err(|error| format!("整包模块版本目录无效：{error}"))?;
        let mut versions = BTreeMap::new();
        for row in rows.into_iter().filter(|row| row.group == "onstate") {
            compare_package_versions(&row.version, &row.version)?;
            if !valid_id(&row.id) || versions.insert(row.id, row.version).is_some() {
                return Err("整包模块版本目录的模块标识无效".into());
            }
        }
        if versions.is_empty() {
            return Err("整包模块版本目录缺少链上中国模块".into());
        }
        Ok(versions)
    }

    #[derive(Default)]
    struct ModuleSources {
        installed: Option<PathBuf>,
        bundled: Option<PathBuf>,
        bundled_version: Option<String>,
    }

    impl ModuleSources {
        fn prepare(self) -> Option<PreparedModule> {
            let prepare = |path: PathBuf| match InstalledModules::prepare_one(&path) {
                Ok(module) => Some(module),
                Err(error) => {
                    tracing::error!(module = %path.display(), %error, "module candidate rejected");
                    None
                }
            };
            let installed = self.installed.and_then(prepare);
            let bundled = self.bundled.and_then(prepare);
            let floor = self.bundled_version.or_else(|| bundled.as_ref().map(|module| module.description.version.clone()));
            let bundled = bundled.filter(|module| floor.as_deref() == Some(&module.description.version));
            let installed = installed.filter(|module| floor.as_ref().is_none_or(|version| {
                compare_package_versions(&module.description.version, version).is_ok_and(|order| order.is_gt())
            }));
            let mut selected = installed.or(bundled)?;
            selected.bundled_version = floor;
            Some(selected)
        }
    }

    fn module_sources(
        directory: &Path,
        bundle: Option<&Path>,
        versions: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<std::ffi::OsString, ModuleSources>, String> {
        let mut sources = BTreeMap::<_, ModuleSources>::new();
        if directory.try_exists().map_err(|e| e.to_string())? {
            for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                sources.entry(entry.file_name()).or_default().installed = Some(entry.path());
            }
        }
        if let Some(bundle) = bundle {
            let bundle = separate_module_bundle(directory, bundle)?;
            for entry in std::fs::read_dir(bundle).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                sources.entry(entry.file_name()).or_default().bundled = Some(entry.path());
            }
        }
        for (id, sources) in &mut sources {
            sources.bundled_version = id.to_str().and_then(|id| versions.get(id)).cloned();
        }
        Ok(sources)
    }

    fn separate_module_bundle(directory: &Path, bundle: &Path) -> Result<PathBuf, String> {
        let metadata = std::fs::symlink_metadata(bundle).map_err(|e| e.to_string())?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err("bundle must be a separate actual directory".into());
        }
        let actual_directory = if directory.exists() {
            directory.canonicalize().map_err(|e| e.to_string())?
        } else {
            let parent = directory.parent().ok_or("module parent missing")?;
            parent
                .canonicalize()
                .map_err(|e| e.to_string())?
                .join(directory.file_name().ok_or("module root name missing")?)
        };
        let bundle = bundle.canonicalize().map_err(|e| e.to_string())?;
        if actual_directory.starts_with(&bundle) || bundle.starts_with(&actual_directory) {
            return Err("bundle and activity roots overlap through their actual parents".into());
        }
        Ok(bundle)
    }

    /// Seed the independent module directory on first start without overwriting it.
    fn initialize_modules(directory: &Path, bundle: Option<&Path>) -> Result<(), String> {
        // 检查实际模块目录及祖先，不能只检查国家根目录。 / Check the actual module directory and ancestors, not just its national root.
        let _activity = if directory.exists() {
            Some(private::Directory::open(directory, false)?)
        } else {
            let parent = directory.parent().ok_or("module parent missing")?;
            Some(private::Directory::open(parent, true)?)
        };
        if !directory.is_absolute() || bundle.is_some_and(|path| !path.is_absolute()) {
            return Err("module directories must be absolute".into());
        }
        if let Ok(metadata) = std::fs::symlink_metadata(directory) {
            return if metadata.is_dir() && !metadata.file_type().is_symlink() {
                Ok(())
            } else {
                Err("module root must be an actual directory".into())
            };
        }
        let Some(bundle) = bundle else {
            return Ok(());
        };
        let bundle = separate_module_bundle(directory, bundle)?;
        let parent = directory.parent().ok_or("module parent missing")?;
        let parent = parent.canonicalize().map_err(|e| e.to_string())?;
        let actual_target = parent.join(directory.file_name().ok_or("module root name missing")?);
        let lock = parent.join(format!(
            ".{}-initializing",
            directory
                .file_name()
                .ok_or("module root name missing")?
                .to_string_lossy()
        ));
        std::fs::create_dir(&lock)
            .map_err(|e| format!("module initialization already owned or unavailable: {e}"))?;
        // 独立临时根与活动根同盘；完整校验后一次rename，失败只清理本次临时根。 / The independent temporary root is in the same disk as the active root; after a complete verification, one rename, and only this temporary root will be cleaned up if it fails.
        let staging = parent.join(format!(".onstate-modules-{}", uuid::Uuid::new_v4()));
        let result = (|| {
            std::fs::create_dir(&staging).map_err(|e| e.to_string())?;
            copy_module_files(&bundle, &staging)?;
            let entries = std::fs::read_dir(&staging)
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            if entries.is_empty() {
                return Err("module bundle is empty".into());
            }
            for entry in entries {
                InstalledModules::prepare_one(&entry.path())?;
            }
            // 其他初始化者已提交时拒绝覆盖，不能替换已有活动模块。 / When other initializers have been submitted, they refuse to overwrite and cannot replace existing active modules.
            if actual_target.try_exists().map_err(|e| e.to_string())? {
                return Err("module root appeared during initialization".into());
            }
            std::fs::rename(&staging, &actual_target).map_err(|e| e.to_string())
        })();
        let cleanup = if result.is_err() && staging.exists() {
            std::fs::remove_dir_all(&staging)
                .map_err(|e| format!("module initialization cleanup failed: {e}"))
        } else {
            Ok(())
        };
        std::fs::remove_dir(&lock)
            .map_err(|e| format!("module initialization lock cleanup failed: {e}"))?;
        cleanup?;
        result
    }

    /// 仅复制普通文件及真实目录，禁止通过链接逃逸随包来源。 / Only copy ordinary files and real directories, and it is forbidden to escape from the source of the package through the link.
    fn copy_module_files(source: &Path, target: &Path) -> Result<(), String> {
        for entry in std::fs::read_dir(source).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let destination = target.join(entry.file_name());
            if kind.is_dir() {
                std::fs::create_dir(&destination).map_err(|e| e.to_string())?;
                copy_module_files(&entry.path(), &destination)?;
            } else if kind.is_file() {
                std::fs::copy(entry.path(), destination).map_err(|e| e.to_string())?;
            } else {
                return Err("module bundle contains a link or special file".into());
            }
        }
        Ok(())
    }

    pub fn module_directory() -> Result<PathBuf, String> {
        if let Some(value) = std::env::var_os("ONSTATE_MODULE_DIR") {
            let path = PathBuf::from(value);
            if !path.is_absolute() {
                return Err("ONSTATE_MODULE_DIR must be absolute".into());
            }
            return Ok(path);
        }
        Ok(private::national_data_dir(genesis::core_const::CHAIN_ID)?.join("modules"))
    }
    fn read_description(path: &Path) -> Result<ModuleDescription, String> {
        let mut child = ModuleProcess(
            Command::new(path)
                .arg("--describe")
                .env_remove("ONSTATE_GOVERNANCE_NODE_ADDRESS")
                .env_remove("ONSTATE_GOVERNANCE_NODE_TOKEN")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?,
        );
        let stdout = child
            .stdout
            .take()
            .ok_or("module description pipe missing")?;
        let reader = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            stdout
                .take(1024 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map(|_| bytes)
                .map_err(|e| e.to_string())
        });
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            if start.elapsed() > Duration::from_secs(10) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err("module description timed out".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let bytes = reader
            .join()
            .map_err(|_| "module description reader failed")??;
        if !status.success() || bytes.len() > 1024 * 1024 {
            return Err("module description failed or exceeded limit".into());
        }
        serde_json::from_slice(&bytes).map_err(|e| format!("invalid module description: {e}"))
    }
    fn verify_frontend(directory: &Path, module: &ModuleDescription) -> Result<Frontend, String> {
        let metadata = std::fs::symlink_metadata(directory).map_err(|e| e.to_string())?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err("module frontend must be an actual directory".into());
        }
        let verify_asset = |name: &str| -> Result<String, String> {
            let script = directory.join(name);
            let metadata = std::fs::symlink_metadata(&script).map_err(|e| e.to_string())?;
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                return Err("module frontend must be a regular file".into());
            }
            let text = std::fs::read_to_string(script).map_err(|e| e.to_string())?;
            let line = text
                .lines()
                .next()
                .ok_or("module frontend header missing")?;
            let json = line
                .strip_prefix("/*onstate:")
                .and_then(|v| v.strip_suffix("*/"))
                .ok_or("module frontend header invalid")?;
            let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
            if value["id"] != module.id
                || value["version"] != module.version
                || value
                    .get("interface_version")
                    .or_else(|| value.get("interfaceVersion"))
                    != Some(&serde_json::Value::from(module.interface_version))
            {
                return Err("module backend/frontend versions mismatch".into());
            }
            Ok(hex::encode(Sha256::digest(text.as_bytes())))
        };
        Ok(Frontend {
            directory: directory.to_owned(),
            script_hash: verify_asset("module.js")?,
            stylesheet_hash: verify_asset("module.css")?,
        })
    }
    /// 旧显式维护入口由所属模块执行；启动宿主不调用这些维护命令。 / The old explicit maintenance entrance is executed by the affiliated module; the startup host does not call these maintenance commands.
    pub fn run_module_command(
        id: &str,
        command: &str,
        database_url: &str,
    ) -> Result<(), String> {
        if !valid_id(id) {
            return Err("invalid module id".into());
        }
        let directory = module_directory()?;
        let bundle = std::env::var_os("ONSTATE_BUNDLE_DIR").map(PathBuf::from);
        let versions = bundled_versions()?;
        let base = module_sources(&directory, bundle.as_deref(), &versions)?
            .remove(std::ffi::OsStr::new(id))
            .and_then(ModuleSources::prepare)
            .ok_or("module maintenance executable unavailable")?;
        let active = configured_module(&base).unwrap_or_else(|error| {
            tracing::warn!(module = id, %error, "independent module ignored");
            None
        });
        let executable = &active.as_deref().unwrap_or(&base).executable;
        let status = Command::new(executable)
            .arg(command)
            .env("DATABASE_URL", database_url)
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("module maintenance failed".into())
        }
    }

    #[cfg(test)]
    mod tests {
        host_http_tests!(modules);
    }
}
