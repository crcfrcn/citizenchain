//! 装配并运行节点桌面应用及原生命令。 / Assemble and run node desktop applications and native commands.

use crate::lifecycle::cleanup_on_exit;
use crate::lifecycle::cleanup_on_startup;
use hickory_proto::{
    op::{Message, MessageType, OpCode, ResponseCode},
    rr::{DNSClass, RData, Record, RecordType, rdata::A},
};
use nodecontrol::state::AppState;
#[cfg(target_os = "macos")]
use nodedesktop::publication::publish_desktop_rpc_certificate;
use std::collections::{BTreeSet, HashMap};
use std::io::{self, Cursor};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU64, Ordering}};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    sync::{Semaphore, oneshot, watch},
    task::JoinSet,
};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;
use nodedesktop::security::{national_data_dir, read_text, write_text_atomic};
use serde::{Deserialize, Serialize};

// 默认启动配置、安装监听和版本校验由节点统一管理，产品只提供各自的模块目录。
pub(crate) const NODE_AUTOSTART: &str = "citizenchain";
static SETTINGS: Mutex<()> = Mutex::new(());
#[derive(Serialize)]
pub(crate) struct ModuleAutostart {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) enabled: bool,
    pub(crate) fixed: bool,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    pub(crate) autostart: BTreeSet<String>,
}

pub(crate) fn settings(path: &Path) -> Result<Settings, String> {
    read_text(path)?.map_or_else(
        || Ok(Settings::default()),
        |contents| {
            serde_json::from_str(&contents)
                .map_err(|error| format!("模块自启设置无效: {error}"))
        },
    )
}

#[tauri::command]
pub(crate) fn get_module_autostart(app: AppHandle) -> Result<Vec<ModuleAutostart>, String> {
    let preferences = settings(&national_data_dir(&app)?.join("onapp.json"))?;
    let node_enabled = app.autolaunch().is_enabled().unwrap_or_else(|error| {
        eprintln!("[默认启动] 无法读取公民链登录项: {error}");
        false
    });
    Ok(autostart_options(crate::onapp::catalog(&crate::onapp::bundled(&app)?)?, &preferences, node_enabled))
}

pub(crate) fn autostart_options(
    modules: Vec<crate::onapp::Module>,
    preferences: &Settings,
    node_enabled: bool,
) -> Vec<ModuleAutostart> {
    let enabled = |id: &str| preferences.autostart.contains(id);
    let mut options = modules
        .into_iter()
        .map(|module| ModuleAutostart {
            enabled: enabled(&module.id),
            id: module.id,
            name: module.name,
            fixed: false,
        })
        .collect::<Vec<_>>();
    options.push(ModuleAutostart {
        id: NODE_AUTOSTART.into(),
        name: "公民链".into(),
        enabled: node_enabled,
        fixed: false,
    });
    options.extend(crate::onstate::MODULES.map(|(id, name, fixed)| ModuleAutostart {
        id: id.into(),
        name: name.into(),
        enabled: fixed || enabled(id),
        fixed,
    }));
    options
}

#[tauri::command]
pub(crate) fn set_module_autostart(
    app: AppHandle,
    module_id: String,
    enabled: bool,
) -> Result<(), String> {
    // 公民链的登录启动由操作系统管理。业务模块仍在节点就绪后按机构设置启动。
    if module_id == NODE_AUTOSTART {
        let _guard = SETTINGS.lock().map_err(|_| "无法获取默认启动设置锁")?;
        let startup = app.autolaunch();
        if startup.is_enabled().ok() != Some(enabled) {
            if enabled {
                startup.enable()
            } else {
                startup.disable()
            }
            .map_err(|error| error.to_string())?;
        }
        if startup.is_enabled().map_err(|error| error.to_string())? != enabled {
            return Err("系统未应用公民链登录启动设置".into());
        }
        return Ok(());
    }
    match crate::onstate::MODULES.iter().find(|(id, _, _)| *id == module_id.as_str()) {
        Some((_, _, true)) => return Err("公民付随节点启停".into()),
        Some(_) => {}
        None => {
            crate::onapp::module(&crate::onapp::bundled(&app)?, &module_id)?;
        }
    }
    let path = national_data_dir(&app)?.join("onapp.json");
    // 自启设置的读改写独立串行，启动等待不占用设置锁。
    let _guard = SETTINGS.lock().map_err(|_| "无法获取默认启动设置锁")?;
    set_autostart(&path, module_id, enabled)
}

pub(crate) fn set_autostart(path: &Path, id: String, enabled: bool) -> Result<(), String> {
    let mut preferences = settings(path)?;
    if enabled {
        preferences.autostart.insert(id);
    } else {
        preferences.autostart.remove(&id);
    }
    let json = serde_json::to_string(&preferences).map_err(|error| error.to_string())?;
    write_text_atomic(path, &json)
}

pub(crate) fn default_modules(app: &AppHandle) -> Result<BTreeSet<String>, String> {
    Ok(settings(&national_data_dir(app)?.join("onapp.json"))?.autostart)
}

pub(crate) fn version_dir(version: &str) -> Result<&str, String> {
    nodecontrol::module::valid_selection(version).then_some(version).ok_or_else(|| "模块版本目录无效".into())
}

#[cfg(windows)]
pub(crate) use nodecontrol::module::watch_local as listen_for_module_install;

#[cfg(unix)]
pub(crate) fn listen_for_module_install(
    app: AppHandle,
    id: String,
    path: PathBuf,
    install: fn(&AppHandle, &str, &str) -> Result<(), String>,
) -> Result<(), String> {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::fs::FileTypeExt;
    use std::os::unix::net::{UnixListener, UnixStream};

    private::Directory::open(&path, true)?;
    let socket = path.join("install");
    match std::fs::symlink_metadata(&socket) {
        Ok(meta) if meta.file_type().is_socket() => match UnixStream::connect(&socket) {
            Ok(_) => return Err("已有节点监听模块安装".into()),
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
                std::fs::remove_file(&socket).map_err(|e| e.to_string())?;
            }
            Err(error) => return Err(error.to_string()),
        },
        Ok(_) => return Err("模块安装套接字路径无效".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
    std::thread::Builder::new()
        .name("module-install".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                if stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .is_err()
                    || stream
                        .set_write_timeout(Some(Duration::from_secs(3)))
                        .is_err()
                {
                    continue;
                }
                let mut request = String::new();
                let read = BufReader::new(&stream).take(82).read_line(&mut request);
                let ack = match (read, request.strip_suffix('\n')) {
                    (Ok(_), Some("status")) => {
                        serde_json::json!({"ready": crate::on::current(crate::on::node_epoch())})
                    }
                    (Ok(_), Some(version)) => match nodecontrol::module::begin(&id).and_then(|_busy| install(&app, &id, version)) {
                        Ok(()) => serde_json::json!({"installed": version}),
                        Err(error) => serde_json::json!({"error": error}),
                    },
                    _ => serde_json::json!({"error": "模块安装请求无效"}),
                };
                let _ = writeln!(&mut stream, "{ack}");
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(())
}



#[tauri::command]
async fn check_application_updates(
    app: tauri::AppHandle,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    nodecontrol::module::available(&app).await
}

#[tauri::command]
async fn update_application(
    app: tauri::AppHandle, module_id: String, progress: tauri::ipc::Channel<nodecontrol::module::Progress>,
) -> Result<(), String> {
    let _update = nodecontrol::module::begin(&module_id)?;
    let entry = nodecontrol::module::catalog(&app)?.into_iter().find(|item| item.id == module_id)
        .ok_or("未知模块")?;
    let epoch = node_epoch();
    if !current(epoch) { return Err("公民链节点尚未就绪".into()); }
    let selection = nodecontrol::module::download(&app, &module_id, &progress).await?;
    let desktop = app.clone();
    let id = module_id.clone();
    let group = entry.group.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if !current(epoch) { return Err("节点正在停止".into()); }
        if group == "onstate" {
            crate::onstate::install_module(&desktop, &id, &selection)
        } else {
            crate::onapp::install_package(&desktop, &id, &selection)
        }
    }).await.map_err(|error| error.to_string())??;

    let opened = match module_id.as_str() {
        "onapp" | "onstate" | "citizenpay" => Ok(()),
        _ if entry.group == "onstate" => crate::onstate::open_onstate_module(app, module_id.clone()).await,
        _ => crate::onapp::open_onapp_module(app, module_id.clone()).await,
    };
    // 浏览器启动失败时，保留已提交且通过健康检查的新版本。
    if let Err(error) = opened {
        eprintln!("[模块更新] {module_id} 已启用，打开浏览器失败：{error}");
    }
    Ok(())
}

/// 启动 Tauri 桌面应用。 / Launch the Tauri desktop application.
///
/// Substrate 节点在 setup 阶段后台线程自动启动；首页仍提供手动启停按钮。 / The Substrate node automatically starts the background thread in the setup stage; the home page still provides a manual start-stop button.
pub fn run_desktop() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_autostart::Builder::new().app_name("citizenchain").build())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState(Mutex::new(
            nodecontrol::state::RuntimeState::default(),
        )))
        .manage(nodeoffbank::commands::LedgerReader(|cid| {
            // 只读当前已启动实例，注销预核不得引导创建数据库。
            let url = DATABASE.lock().map_err(|_|"数据库实例不可用")?
                .as_ref().map(onpsql::Cluster::maintenance_url)
                .or_else(||std::env::var("DATABASE_URL").ok()).ok_or("本机数据库未启动")?;
            if !onpsql::database_url_targets_local_host_only(&url)? {return Err("仅允许本机清算库".into());}
            onpsql::Store::open(&url)?.offbank_reader(cid)
        }))
        .manage(sc_consensus_grandpa::key::Host {
            verify_password: nodecontrol::password::verify_device_login_password,
            is_running: |app| {
                nodecontrol::identity::current_status(app).map(|status| status.running)
            },
            start: |app| crate::lifecycle::start_node_blocking(app).map(|_| ()),
            stop: |app| crate::lifecycle::stop_node_blocking(app).map(|_| ()),
        })
        .invoke_handler(tauri::generate_handler![
            nodecontrol::identity::get_node_status,
            crate::lifecycle::start_node,
            crate::lifecycle::stop_node,
            nodecontrol::sync::get_sync_guard_status,
            nodecontrol::update::download_desktop_update,
            nodecontrol::update::desktop_update_status,
            nodecontrol::update::install_desktop_update,
            nodecontrol::update::check_desktop_update,
            check_application_updates,
            update_application,
            nodecontrol::mode::get_node_mode,
            nodecontrol::mode::set_node_mode,
            crate::onstate::get_onstate_host_key_status,
            crate::onstate::set_onstate_host_key,
            crate::onstate::open_onstate_module,
            crate::onapp::get_onapp_modules,
            get_module_autostart,
            set_module_autostart,
            crate::onapp::open_onapp_module,
            nodecontrol::reward::get_reward_account,
            nodecontrol::reward::set_reward_account,
            nodecontrol::reward::get_local_miner_cc58_address,
            nodecontrol::bootnodes::get_bootnode_key,
            sc_consensus_grandpa::key::local::get_grandpa_key,
            crate::bootnodes::set_bootnode_key,
            sc_consensus_grandpa::key::settings::set_grandpa_key,
            nodecontrol::bootnodes::get_genesis_bootnode_options,
            nodecontrol::rpc::get_chain_status,
            nodecontrol::identity::get_node_identity,
            nodecontrol::rpc::get_total_issuance,
            nodecontrol::rpc::get_total_stake,
            nodecontrol::rpc::get_total_frozen,
            nodemining::dashboard::get_mining_dashboard,
            nodemining::network::get_network_overview,
            nodecontrol::documents::get_other_tabs_content,
            nodecontrol::documents::get_whitepaper_document,
            nodecontrol::documents::get_runtime_constitution_document,
            nodeinstitution::council::get_governance_overview,
            nodeinstitution::council::get_institution_detail,
            nodeinstitution::watch::start_governance_balance_watch,
            nodeinstitution::watch::stop_governance_balance_watch,
            nodeproposal::commands::get_proposal_page,
            nodeproposal::commands::get_proposal_detail,
            nodeproposal::commands::get_next_proposal_id,
            nodeproposal::commands::get_institution_proposals,
            nodeproposal::commands::get_institution_proposal_page,
            // 双层 ID + 反向索引 / Double-layer ID + reverse index
            nodeproposal::commands::get_proposal_display,
            nodeproposal::commands::list_proposals_by_institution,
            nodeproposal::commands::list_proposals_by_cid,
            nodeproposal::commands::list_proposals_by_owner,
            nodeinstitution::activation::build_role_access_request,
            nodeinstitution::activation::verify_role_access,
            nodeinstitution::activation::get_role_access,
            nodeinstitution::activation::revoke_role_access,
            nodeinstitution::activation::has_role_access,
            nodeinstitution::commands::get_institution_roles,
            nodeinstitution::commands::get_account_balances,
            nodeproposal::commands::build_vote_request,
            nodeproposal::commands::build_joint_vote_request,
            nodemultisig::commands::build_multisig_transfer_request,
            nodemultisig::commands::submit_multisig_transfer,
            nodemultisig::commands::build_multisig_confirmation,
            nodemultisig::commands::submit_multisig_confirmation,
            nodemultisig::commands::build_multisig_safety_fund_request,
            nodemultisig::commands::submit_multisig_safety_fund,
            nodeupgrade::commands::get_pow_difficulty_params,
            nodeupgrade::commands::build_propose_upgrade_request,
            nodeupgrade::commands::submit_propose_upgrade,
            sc_consensus_grandpa::key::commands::build_grandpa_key_change_request,
            sc_consensus_grandpa::key::commands::build_grandpa_key_approval,
            sc_consensus_grandpa::key::commands::accept_grandpa_key_approval,
            sc_consensus_grandpa::key::commands::prepare_grandpa_key_submission,
            sc_consensus_grandpa::key::commands::submit_grandpa_key_change,
            sc_consensus_grandpa::key::commands::get_grandpa_key_change_status,
            nodeproposal::commands::submit_vote,
            nodeproposal::commands::check_vote_status,
            exchange::commands::exchange_state,
            exchange::commands::exchange_quote,
            exchange::commands::exchange_prepare,
            exchange::commands::exchange_submit_hot,
            exchange::commands::exchange_cold_request,
            exchange::commands::exchange_submit_cold,
            exchange::commands::exchange_status,
            exchange::commands::exchange_result,
            nodeonchain::commands::get_wallets,
            nodeonchain::commands::add_wallet,
            nodeonchain::commands::remove_wallet,
            nodeonchain::commands::set_active_wallet,
            nodeonchain::commands::get_wallet_balance,
            nodeonchain::commands::build_cold_transfer_request,
            nodeonchain::commands::submit_cold_transfer,
            nodeonchain::commands::submit_hot_transfer,
            nodeonchain::commands::get_transfer_result,
            nodeonchain::commands::get_transaction_history,
            nodeonchain::commands::get_transfer_policy,
            nodeonchain::commands::prepare_transfer,
            // ─── 清算行 offbank tab ───
            find_offbank_registration_candidates,
            nodeoffbank::commands::quote_offbank_registration,
            nodeoffbank::commands::verify_offbank_registration_signature,
            nodeinstitution::commands::search_eligible_offbanks,
            nodeoffbank::commands::offbank_https_status,
            nodeoffbank::commands::configure_offbank_https,
            nodeoffbank::commands::query_offbank_node_info,
            nodeoffbank::commands::query_local_peer_id,
            nodeoffbank::commands::test_offbank_endpoint_connectivity,
            nodeoffbank::commands::offbank_approval,
            nodeoffbank::commands::offbank_exit_snapshot,
            nodeoffbank::commands::offbank_result,
            nodeoffbank::commands::build_register_offbank_request,
            nodeoffbank::commands::submit_register_offbank,
            nodeoffbank::commands::build_update_offbank_endpoint_request,
            nodeoffbank::commands::submit_update_offbank_endpoint,
            nodeoffbank::commands::build_unregister_offbank_request,
            nodeoffbank::commands::submit_unregister_offbank,
            nodeinstitution::commands::fetch_offbank_institution_detail,
            nodeinstitution::commands::fetch_offbank_institution_proposals
        ])
        .setup(|app| {
            #[cfg(target_os = "linux")]
            {
                let app = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    use tokio::signal::unix::{signal, SignalKind};
                    if let Ok(mut terminate) = signal(SignalKind::terminate()) {
                        terminate.recv().await;
                        app.exit(0);
                    }
                });
            }
            cleanup_on_startup(app.handle());
            if let Err(error) = crate::onapp::listen_for_install(app.handle().clone()) {
                eprintln!("[链上应用] 无法接收模块独立安装: {error}");
            }
            if let Err(error) = crate::onstate::listen_for_install(app.handle().clone()) {
                eprintln!("[链上中国] 模块安装入口不可用: {error}");
            }
            // 先生成本机证书，再让同步守护或节点线程访问 RPC；失败显示在首页。 / Sir, the cost machine certificate, and then let the synchronous guard or node thread access the RPC; the failure is displayed on the home page.
            let tls_error = nodedesktop::tls::prepare_desktop_rpc_tls().err();
            // 同步守护只读本机 RPC，等待节点启动后再按本机状态自检。 / Synchronously guard the read-only local RPC, wait for the node to start and then self-check according to the local status.
            nodecontrol::sync::start_sync_guard(app.handle().clone());
            sc_consensus_grandpa::key::rotation::start_monitor(app.handle().clone());

            if let Some(error) = tls_error {
                let app_state = app.state::<AppState>();
                let mut state = app_state
                    .0
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                state.node_state = nodecontrol::state::NodeLifecycleState::Failed;
                state.last_error = Some(error);
                return Ok(());
            }

            // 只增加公开证书交付；失败不改变节点原启停及界面流程，外部脚本保持失败关闭。 / Only add public certificate delivery; failure does not change the original start-stop and interface flow of the node, and the external script remains closed for failure.
            #[cfg(target_os = "macos")]
            if let Err(error) = publish_desktop_rpc_certificate(app.handle()) {
                eprintln!("[RPC] 公开证书交付失败: {error}");
            }

            // 自动启动节点。在后台线程跑，避免阻塞 setup 让窗口慢出现。 / Automatically start the node. Run the thread in the background to avoid blocking setup and make the window appear slowly.
            // start_node_blocking 内部带 5s + 2s 等待，前端通过 get_node_status 轮询自然刷新。 / start_node_blocking waits internally with 5s + 2s, and the front-end refreshes naturally through get_node_status polling.
            let app_handle = app.handle().clone();
            if let Err(err) = std::thread::Builder::new()
                .name("auto-start-node".into())
                .spawn(move || {
                    if let Err(e) = crate::lifecycle::start_node_blocking(app_handle) {
                        eprintln!("[节点] 自动启动失败: {e}");
                    }
                })
            {
                eprintln!("[节点] 自动启动线程创建失败: {err}");
            }

            Ok(())
        })
        .build(tauri::generate_context!("tauri.conf.json"));
    let app = match app {
        Ok(app) => app,
        Err(err) => {
            eprintln!("启动公民链失败: {err}");
            return;
        }
    };
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            cleanup_on_exit(app);
            drop(DATABASE.lock().ok().and_then(|mut state| state.take()));
        }
    });
}

/// 向平台子进程交付本次节点的 WSS 地址和公开证书。
pub(crate) fn set_chain_connection(cmd: &mut Command) -> Result<(), String> {
    // 中文注释：沿用同一显式 HTTPS 链入口，仅转换为 WSS；不覆盖成未经 TLS 保护的本机地址。 / Chinese annotation: Follow the same explicit HTTPS chain entrance and only convert to WSS; do not overwrite the local address without TLS protection.
    let mut ws_url = reqwest::Url::parse(&nodedesktop::rpc::local_rpc_http_url()?)
        .map_err(|_| "链 RPC TLS 入口无效".to_string())?;
    ws_url
        .set_scheme("wss")
        .map_err(|_| "链 RPC WSS 转换失败".to_string())?;
    cmd.env("ONCHAIN_WS_URL", ws_url.as_str());
    // 子进程只收到本次桌面会话证书的公开DER；私钥始终留在节点进程内。 / The sub-process only receives the public DER of this desktop session certificate; the private key always remains in the node process.
    let certificate = nodedesktop::tls::desktop_rpc_certificate()
        .ok_or_else(|| "桌面 RPC 证书尚未准备".to_string())?;
    cmd.env("ONCHAIN_LOCAL_RPC_CERTIFICATE", hex::encode(certificate));
    if let Some(passkey) = INGRESS.lock().map_err(|_| "无法读取节点 Passkey 入口")?
        .as_ref().and_then(|ingress| ingress.passkey.as_ref()) {
        cmd.env("NODE_PASSKEY_PORT", passkey.port.to_string());
        cmd.env("NODE_PASSKEY_AUTHORITY", &passkey.authority);
    }
    Ok(())
}

/// 使用系统浏览器打开已经由所属平台核验的 HTTPS 入口。
pub(crate) fn open_browser(url: &reqwest::Url) -> Result<(), String> {
    tauri_plugin_opener::open_url(url.as_str(), None::<&str>)
        .map_err(|error| format!("打开系统浏览器失败: {error}"))
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "tests/unit.rs"]
mod startup_tests;

/// 当前平台在 `resources/postgres/<os>/` 下的子目录名。 / The subdirectory name of the current platform under `resources/postgres/<os>/`.
fn pg_os_subdir() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

pub(crate) fn bundled_pg_bin_dir(resources: &Path) -> Option<PathBuf> {
    let path = resources.join("postgres").join(pg_os_subdir()).join("bin");
    let initdb = if cfg!(windows) {
        "initdb.exe"
    } else {
        "initdb"
    };
    path.join(initdb).exists().then_some(path)
}


// 节点持有实例句柄。链上中国关闭后，链上应用的机构连接继续使用同一实例。
static DATABASE: Mutex<Option<onpsql::Cluster>> = Mutex::new(None);

pub(crate) fn database_connection(app: &tauri::AppHandle) -> Result<String, String> {
    let bin = app.path().resource_dir().ok().as_deref().and_then(bundled_pg_bin_dir);
    let Some(bin) = bin else {
        return std::env::var("DATABASE_URL").map_err(|_| "缺少随包 PostgreSQL 或开发数据库连接".into());
    };
    let mut state = DATABASE.lock().map_err(|_| "无法获取节点数据库实例")?;
    if state.is_none() {
        let base = nodedesktop::security::national_data_dir(app)?;
        let port = std::env::var("ONPSQL_PORT").unwrap_or_else(|_| "5433".into())
            .parse::<u16>().map_err(|_| "PostgreSQL 端口无效")?;
        let cluster = onpsql::Cluster::start(onpsql::db::embedded::Config {
            bin, data: base.join("pgdata"), archive: Some(base.join("pg-wal-archive")), port,
        })?;
        *state = Some(cluster);
    }
    state.as_ref().map(onpsql::Cluster::maintenance_url).ok_or_else(|| "节点数据库实例未就绪".into())
}

// 节点持有共用的 HTTPS、局域网 DNS 和运行期路由，证书及模块进程由各平台管理。
pub(crate) const HTTPS_PORT: u16 = 443;
const DNS_PORT: u16 = 53;
const MAX_DNS_QUERY: usize = 4096;
const MAX_HELLO: usize = 64 * 1024;
static EPOCH: AtomicU64 = AtomicU64::new(0);
static INGRESS: Mutex<Option<Ingress>> = Mutex::new(None);

type SharedRoutes = Arc<Mutex<HashMap<String, Arc<Route>>>>;
type Activate = Box<dyn Fn() + Send + Sync>;

struct Route {
    owner: String,
    address: watch::Sender<Option<SocketAddr>>,
    activate: Option<Activate>,
    requested: AtomicBool,
    streams: Semaphore,
}

struct Ingress {
    epoch: u64,
    routes: SharedRoutes,
    stop: oneshot::Sender<()>,
    done: std::sync::mpsc::Receiver<()>,
    passkey: Option<PasskeyEntrance>,
}

struct PasskeyEntrance {
    port: u16,
    authority: String,
    handle: axum_server::Handle<SocketAddr>,
}

/// 工作台使用同源代理，WebAuthn 与机构数据库读取均由此回环服务执行。
fn passkey_service(app: &tauri::AppHandle) -> Result<(
    PasskeyEntrance,
    impl std::future::Future<Output = io::Result<()>> + Send + 'static,
), String> {
    let resources = app.path().resource_dir().map_err(|error| error.to_string())?;
    nodeon::cid::china::configure_regions(resources.join("china.sqlite"))?;
    let state = nodeon::application_state(onpsql::Store::open(&database_connection(app)?)?)?;
    let mut url = reqwest::Url::parse(&nodedesktop::rpc::local_rpc_http_url()?)
        .map_err(|_| "本机链 RPC TLS 入口无效")?;
    url.set_scheme("wss").map_err(|_| "链 RPC WSS 转换失败")?;
    let certificate = nodedesktop::tls::desktop_rpc_certificate().ok_or("桌面 RPC 证书尚未准备")?;
    nodeon::chain_url::configure_node_rpc(url.to_string(), certificate.to_vec())?;
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let authority = uuid::Uuid::new_v4().to_string();
    let router = nodeon::authentication::passkey::node_router(state, authority.clone());
    let tls = axum_server::tls_rustls::RustlsConfig::from_config(nodedesktop::tls::desktop_tls_config()?);
    // 自动启动来自普通系统线程。监听器只能在启用 I/O 的异步运行环境内转换。
    let server = passkey_listener(listener, tls).map_err(|e| e.to_string())?;
    let handle = axum_server::Handle::new();
    let running = handle.clone();
    Ok((PasskeyEntrance { port, authority, handle }, async move {
        server.handle(running).serve(router.into_make_service()).await
    }))
}

fn passkey_listener(
    listener: std::net::TcpListener,
    tls: axum_server::tls_rustls::RustlsConfig,
) -> io::Result<axum_server::Server<SocketAddr, axum_server::tls_rustls::RustlsAcceptor>> {
    let runtime = tauri::async_runtime::handle();
    let _entered = runtime.inner().enter();
    axum_server::from_tcp_rustls(listener, tls)
}

pub(crate) fn node_epoch() -> u64 {
    EPOCH.load(Ordering::Acquire)
}

pub(crate) fn current(epoch: u64) -> bool {
    epoch % 2 == 1 && node_epoch() == epoch
}

pub(crate) fn node_started(app: &tauri::AppHandle) {
    let epoch = EPOCH.fetch_or(1, Ordering::AcqRel) | 1;
    if let Err(error) = start_ingress(app, epoch) {
        let _ = nodedesktop::security::append_audit_log(app, "node_https", &error);
        eprintln!("[节点 HTTPS] {error}");
        return;
    }
    let _ = nodedesktop::security::append_audit_log(app, "node_https", "ready");
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let settings = default_modules(&app).unwrap_or_else(|error| {
            eprintln!("[默认启动] {error}");
            BTreeSet::new()
        });
        let state = app.clone();
        let state_settings = settings.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = crate::onstate::start_defaults(&state, epoch, &state_settings) {
                eprintln!("[链上中国] {error}");
            }
        });
        if let Err(error) = crate::onapp::start_defaults(&app, epoch, &settings) {
            eprintln!("[链上应用] {error}");
        }
    });
}

pub(crate) fn node_stopping() {
    let _ = EPOCH.fetch_update(Ordering::AcqRel, Ordering::Acquire, |epoch| {
        (epoch % 2 == 1).then(|| epoch.wrapping_add(1))
    });
    if let Ok(mut ingress) = INGRESS.lock() {
        if let Some(server) = ingress.take() {
            if let Some(passkey) = server.passkey {
                passkey.handle.shutdown();
            }
            let _ = server.stop.send(());
            let _ = server.done.recv_timeout(Duration::from_secs(2));
        }
    }
    crate::onstate::stop_onstate();
    crate::onapp::stop();
}

fn start_ingress(app: &tauri::AppHandle, epoch: u64) -> Result<(), String> {
    let mut ingress = INGRESS.lock().map_err(|_| "无法锁定节点 HTTPS 入口")?;
    if !current(epoch) {
        return Err("节点正在停止".into());
    }
    if ingress.as_ref().is_some_and(|server| server.epoch == epoch) {
        return Ok(());
    }
    let listener = std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, HTTPS_PORT))
        .map_err(|error| format!("无法监听 HTTPS {HTTPS_PORT}: {error}"))?;
    listener.set_nonblocking(true).map_err(|error| error.to_string())?;
    let routes = SharedRoutes::default();
    let (stop, stopped) = oneshot::channel();
    let (finished, done) = std::sync::mpsc::sync_channel(1);
    let shared = routes.clone();
    let desktop = app.clone();
    // 认证服务异常不能毒化公共入口锁，也不能终止两个平台的 HTTPS 转发。
    let passkey = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| passkey_service(app))) {
        Ok(Ok((entrance, service))) => {
            let owner = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = service.await {
                    let _ = nodedesktop::security::append_audit_log(&owner, "node_passkey", &error.to_string());
                }
            });
            Some(entrance)
        }
        failure => {
            let error = match failure {
                Ok(Err(message)) => message,
                _ => "Passkey 初始化异常".to_string(),
            };
            let _ = nodedesktop::security::append_audit_log(app, "node_passkey", &error);
            None
        }
    };
    tauri::async_runtime::spawn(async move {
        let result = async {
            let listener = TcpListener::from_std(listener)?;
            let https = serve_https(listener, shared.clone(), stopped);
            tokio::pin!(https);
            tokio::select! {
                result = &mut https => result,
                _ = run_lan_dns(&desktop, shared) => https.await,
            }
        }.await;
        if let Err(error) = result {
            let _ = nodedesktop::security::append_audit_log(&desktop, "node_https", &error.to_string());
        }
        let _ = finished.send(());
    });
    *ingress = Some(Ingress { epoch, routes, stop, done, passkey });
    Ok(())
}

pub(crate) fn register_https(host: &str, owner: &str, epoch: u64, activate: Option<Activate>) -> Result<(), String> {
    let ingress = INGRESS.lock().map_err(|_| "无法锁定节点 HTTPS 入口")?;
    let server = ingress.as_ref().filter(|server| server.epoch == epoch && current(epoch))
        .ok_or("节点 HTTPS 入口不可用")?;
    let mut routes = server.routes.lock().map_err(|_| "无法读取 HTTPS 路由")?;
    if let Some(route) = routes.get(host) {
        return if route.owner == owner { Ok(()) } else { Err("HTTPS 域名重复".into()) };
    }
    routes.insert(host.into(), Arc::new(Route {
        owner: owner.into(),
        address: watch::channel(None).0,
        activate,
        requested: AtomicBool::new(false),
        streams: Semaphore::new(128),
    }));
    Ok(())
}

pub(crate) fn publish_https(host: &str, owner: &str, epoch: u64, address: Option<SocketAddr>) -> Result<(), String> {
    if address.is_some_and(|address| address.ip() != Ipv4Addr::LOCALHOST || address.port() < 1024) {
        return Err("HTTPS 路由必须使用本机回环端口".into());
    }
    let ingress = INGRESS.lock().map_err(|_| "无法锁定节点 HTTPS 入口")?;
    let server = ingress.as_ref().filter(|server| server.epoch == epoch && current(epoch))
        .ok_or("节点 HTTPS 入口不可用")?;
    let routes = server.routes.lock().map_err(|_| "无法读取 HTTPS 路由")?;
    let route = routes.get(host).filter(|route| route.owner == owner).ok_or("HTTPS 域名未登记")?;
    route.address.send_replace(address);
    route.requested.store(false, Ordering::Release);
    Ok(())
}

async fn hello(stream: &mut TcpStream) -> io::Result<(String, Vec<u8>)> {
    let mut acceptor = rustls::server::Acceptor::default();
    let mut bytes = Vec::new();
    let mut chunk = [0; 4096];
    while bytes.len() < MAX_HELLO {
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        let mut input = Cursor::new(&chunk[..read]);
        while input.position() < read as u64 {
            if acceptor.read_tls(&mut input)? == 0 {
                break;
            }
            match acceptor.accept() {
                Ok(Some(accepted)) => {
                    let name = accepted.client_hello().server_name().map(str::to_ascii_lowercase)
                        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
                    return Ok((name, bytes));
                }
                Ok(None) => {}
                Err(_) => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}

async fn backend(route: &Route) -> Result<SocketAddr, String> {
    let mut address = route.address.subscribe();
    if let Some(current) = *address.borrow_and_update() {
        return Ok(current);
    }
    if let Some(activate) = &route.activate {
        if !route.requested.swap(true, Ordering::AcqRel) {
            activate();
        }
    }
    let ready = tokio::time::timeout(Duration::from_secs(60), async {
        address.wait_for(Option::is_some).await.map(|value| *value)
    }).await;
    match ready {
        Ok(Ok(Some(address))) => Ok(address),
        _ => {
            route.requested.store(false, Ordering::Release);
            Err("HTTPS 模块未就绪".into())
        }
    }
}

async fn forward(
    mut stream: TcpStream,
    routes: SharedRoutes,
    handshakes: tokio::sync::OwnedSemaphorePermit,
) -> io::Result<()> {
    let (name, bytes) = tokio::time::timeout(Duration::from_secs(5), hello(&mut stream)).await??;
    let route = routes.lock().map_err(|_| io::Error::other("HTTPS routes unavailable"))?
        .get(&name).cloned().ok_or(io::ErrorKind::NotFound)?;
    let _permit = route.streams.try_acquire().map_err(|_| io::ErrorKind::WouldBlock)?;
    drop(handshakes);
    let address = backend(&route).await.map_err(io::Error::other)?;
    let mut upstream = match tokio::time::timeout(Duration::from_secs(2), TcpStream::connect(address)).await {
        Ok(Ok(upstream)) => upstream,
        _ => {
            route.address.send_if_modified(|current| {
                if *current == Some(address) {
                    *current = None;
                    true
                } else {
                    false
                }
            });
            let address = backend(&route).await.map_err(io::Error::other)?;
            tokio::time::timeout(Duration::from_secs(2), TcpStream::connect(address)).await??
        }
    };
    upstream.write_all(&bytes).await?;
    tokio::io::copy_bidirectional(&mut stream, &mut upstream).await?;
    Ok(())
}

async fn serve_https(listener: TcpListener, routes: SharedRoutes, mut stop: oneshot::Receiver<()>) -> io::Result<()> {
    let mut tasks = JoinSet::new();
    let handshakes = Arc::new(Semaphore::new(128));
    loop {
        tokio::select! {
            _ = &mut stop => break,
            Some(_) = tasks.join_next(), if !tasks.is_empty() => {}
            result = listener.accept() => {
                let (stream, peer) = result?;
                if !matches!(peer, SocketAddr::V4(addr) if local_ipv4(*addr.ip())) {
                    continue;
                }
                if let Ok(permit) = handshakes.clone().try_acquire_owned() {
                    let routes = routes.clone();
                    tasks.spawn(async move { let _ = forward(stream, routes, permit).await; });
                }
            }
        }
    }
    drop(listener);
    tasks.shutdown().await;
    Ok(())
}

fn local_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_loopback() || ip.is_link_local()
}

fn answer_dns(
    packet: &[u8],
    routes: &SharedRoutes,
    lan_address: impl FnOnce() -> Option<Ipv4Addr>,
) -> Option<Vec<u8>> {
    let message = Message::from_vec(packet).ok()?;
    if message.message_type() != MessageType::Query || message.op_code() != OpCode::Query {
        return None;
    }
    let [query] = message.queries() else { return None };
    let name = query.name().to_ascii().trim_end_matches('.').to_ascii_lowercase();
    let known = query.query_class() == DNSClass::IN && routes.lock().ok()?.contains_key(&name);
    let mut response = Message::new();
    response.set_id(message.id())
        .set_message_type(MessageType::Response)
        .set_recursion_desired(message.recursion_desired())
        .set_authoritative(known)
        .add_query(query.clone());
    if !known {
        response.set_response_code(ResponseCode::Refused);
    } else if query.query_type() == RecordType::A {
        if let Some(ip) = lan_address().filter(|ip| local_ipv4(*ip)) {
            response.add_answer(Record::from_rdata(query.name().clone(), 30, RData::A(A(ip))));
        } else {
            response.set_response_code(ResponseCode::ServFail);
        }
    }
    response.to_vec().ok()
}

// UDP 在通配地址接收。用内核到查询方的路由选择回答地址；connect 不发送数据。
fn dns_reply_ipv4(peer: SocketAddrV4) -> Option<Ipv4Addr> {
    let route = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    route.connect(peer).ok()?;
    match route.local_addr().ok()? {
        SocketAddr::V4(address) => Some(*address.ip()),
        SocketAddr::V6(_) => None,
    }
}

async fn bind_dns(port: u16) -> Result<(UdpSocket, TcpListener), String> {
    // macOS 普通进程可以绑定通配的低端口；指定单个网卡地址可能被系统拒绝。
    let address = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port);
    let udp = UdpSocket::bind(address).await
        .map_err(|error| format!("UDP {address} 绑定失败: {error}"))?;
    let bound = udp.local_addr().map_err(|error| format!("UDP {address} 读取绑定地址失败: {error}"))?;
    let tcp = TcpListener::bind(bound).await
        .map_err(|error| format!("TCP {bound} 绑定失败: {error}"))?;
    Ok((udp, tcp))
}

async fn run_lan_dns(app: &tauri::AppHandle, routes: SharedRoutes) {
    let result = async {
        let (udp, tcp) = bind_dns(DNS_PORT).await?;
        if let Err(error) = nodedesktop::security::append_audit_log(app, "node_dns", "UDP/TCP 53 已监听") {
            eprintln!("[节点 DNS] 无法记录监听状态: {error}");
        }
        serve_dns(udp, tcp, routes).await
    }.await;
    if let Err(error) = result {
        let status = format!("局域网 DNS 失败: {error}");
        if let Err(log_error) = nodedesktop::security::append_audit_log(app, "node_dns", &status) {
            eprintln!("[节点 DNS] 无法写入诊断日志: {log_error}");
        }
        eprintln!("[节点 DNS] {status}");
    }
}

async fn dns_tcp_reply(mut stream: TcpStream, routes: SharedRoutes) -> io::Result<()> {
    let address = match stream.local_addr()? {
        SocketAddr::V4(address) => *address.ip(),
        SocketAddr::V6(_) => return Ok(()),
    };
    let length = usize::from(stream.read_u16().await?);
    if length > MAX_DNS_QUERY {
        return Ok(());
    }
    let mut packet = vec![0; length];
    stream.read_exact(&mut packet).await?;
    if let Some(response) = answer_dns(&packet, &routes, || Some(address)) {
        stream.write_u16(response.len() as u16).await?;
        stream.write_all(&response).await?;
    }
    Ok(())
}

async fn serve_dns(udp: UdpSocket, tcp: TcpListener, routes: SharedRoutes) -> Result<(), String> {
    let mut packet = [0; MAX_DNS_QUERY];
    let mut clients = JoinSet::new();
    loop {
        tokio::select! {
            received = udp.recv_from(&mut packet) => {
                let (length, peer) = received.map_err(|error| format!("UDP 接收失败: {error}"))?;
                if let SocketAddr::V4(address) = peer {
                    if local_ipv4(*address.ip()) {
                        if let Some(response) = answer_dns(&packet[..length], &routes, || dns_reply_ipv4(address)) {
                            let _ = udp.send_to(&response, peer).await;
                        }
                    }
                }
            }
            accepted = tcp.accept() => {
                let (stream, peer) = accepted.map_err(|error| format!("TCP 接收失败: {error}"))?;
                if clients.len() < 32 && matches!(peer, SocketAddr::V4(peer) if local_ipv4(*peer.ip())) {
                    let routes = routes.clone();
                    clients.spawn(async move {
                        let _ = tokio::time::timeout(Duration::from_secs(3), dns_tcp_reply(stream, routes)).await;
                    });
                }
            }
            Some(_) = clients.join_next(), if !clients.is_empty() => {}
        }
    }
}

#[cfg(test)]
mod https_tests {
    use super::*;
    use rustls::{ClientConfig, ClientConnection, RootCertStore, pki_types::ServerName};

    #[test]
    fn desktop_passkey_listener_starts_on_plain_thread_and_releases_port() {
        std::thread::spawn(|| {
            assert!(tokio::runtime::Handle::try_current().is_err());
            nodedesktop::tls::prepare_desktop_rpc_tls().unwrap();
            let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            listener.set_nonblocking(true).unwrap();
            let address = listener.local_addr().unwrap();
            let tls = axum_server::tls_rustls::RustlsConfig::from_config(nodedesktop::tls::desktop_tls_config().unwrap());
            let server = passkey_listener(listener, tls).unwrap();
            assert!(std::net::TcpListener::bind(address).is_err());
            drop(server);
            assert!(std::net::TcpListener::bind(address).is_ok());
        }).join().unwrap();
    }

    fn client_hello(host: &'static str) -> Vec<u8> {
        let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions().expect("TLS versions")
            .with_root_certificates(RootCertStore::empty())
            .with_no_client_auth();
        let mut client = ClientConnection::new(Arc::new(config), ServerName::try_from(host).expect("host"))
            .expect("client hello");
        let mut message = Vec::new();
        client.write_tls(&mut message).expect("hello bytes");
        message
    }

    #[tokio::test]
    async fn shared_https_routes_each_domain_and_rejects_unknown_domains() {
        let routes = SharedRoutes::default();
        let mut upstreams = JoinSet::new();
        for (host, marker) in [("onstate.crcfrcn.com", b's'), ("food.tuyulove.com", b'f')] {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.expect("module listener");
            let address = listener.local_addr().expect("module address");
            routes.lock().expect("routes").insert(host.into(), Arc::new(Route {
                owner: host.into(),
                address: watch::channel(Some(address)).0,
                activate: None,
                requested: AtomicBool::new(false),
                streams: Semaphore::new(1),
            }));
            upstreams.spawn(async move {
                let (mut connection, _) = listener.accept().await.expect("module connection");
                let (actual, _) = hello(&mut connection).await.expect("forwarded ClientHello");
                assert_eq!(actual, host);
                connection.write_u8(marker).await.expect("module response");
            });
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.expect("test ingress");
        let address = listener.local_addr().expect("test ingress address");
        let (stop, stopped) = oneshot::channel();
        let ingress = tokio::spawn(serve_https(listener, routes, stopped));
        for (host, marker) in [("food.tuyulove.com", b'f'), ("onstate.crcfrcn.com", b's')] {
            let mut connection = TcpStream::connect(address).await.expect("ingress connection");
            connection.write_all(&client_hello(host)).await.expect("client hello");
            assert_eq!(connection.read_u8().await.expect("routed response"), marker);
        }
        let mut unknown = TcpStream::connect(address).await.expect("unknown connection");
        unknown.write_all(&client_hello("unknown.example")).await.expect("unknown hello");
        assert_eq!(unknown.read(&mut [0]).await.expect("unknown route closed"), 0);
        while let Some(result) = upstreams.join_next().await {
            result.expect("upstream assertions");
        }
        stop.send(()).expect("stop ingress");
        ingress.await.expect("ingress task").expect("ingress shutdown");
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod dns_tests {
    use super::*;
    use hickory_proto::{op::Query, rr::Name};
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct DnsGold {
        domains: Vec<String>,
        outside: Vec<String>,
        ttl: u32,
    }

    fn query(host: &str, kind: RecordType) -> Vec<u8> {
        let mut request = Message::new();
        request.set_id(79).set_recursion_desired(true)
            .add_query(Query::query(Name::from_ascii(host).unwrap(), kind));
        request.to_vec().unwrap()
    }

    #[tokio::test]
    async fn udp_and_tcp_serve_only_the_nine_registered_domains() {
        let gold: DnsGold = serde_json::from_str(include_str!("tests/dns.json")).unwrap();
        assert_eq!(gold.domains.len(), 9);
        assert!(gold.domains.iter().any(|host|host=="offbank.crcfrcn.com"));
        assert!(gold.outside.iter().any(|host|host=="offbanks.crcfrcn.com"));
        let port = if std::env::var_os("CITIZENCHAIN_TEST_BIND_DNS_53").is_some() { DNS_PORT } else { 0 };
        let (udp, tcp) = bind_dns(port).await.expect("node DNS listener");
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, udp.local_addr().unwrap().port());
        assert_eq!(tcp.local_addr().unwrap().port(), address.port());
        let routes = SharedRoutes::default();
        let task = tokio::spawn(serve_dns(udp, tcp, routes.clone()));

        tokio::time::timeout(Duration::from_secs(5), async {
            let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            client.connect(address).await.unwrap();
            let mut packet = [0; MAX_DNS_QUERY];
            let first = &gold.domains[0];
            client.send(&query(first, RecordType::A)).await.unwrap();
            let count = client.recv(&mut packet).await.unwrap();
            let reply = Message::from_vec(&packet[..count]).unwrap();
            assert_eq!(reply.response_code(), ResponseCode::Refused);

            for host in &gold.domains {
                routes.lock().unwrap().insert(host.clone(), Arc::new(Route {
                    owner: host.clone(),
                    address: watch::channel(None).0,
                    activate: None,
                    requested: AtomicBool::new(false),
                    streams: Semaphore::new(1),
                }));
            }
            for host in &gold.domains {
                client.send(&query(&host.to_uppercase(), RecordType::A)).await.unwrap();
                let count = client.recv(&mut packet).await.unwrap();
                let reply = Message::from_vec(&packet[..count]).unwrap();
                assert_eq!(reply.response_code(), ResponseCode::NoError);
                assert_eq!(reply.id(), 79);
                assert!(reply.authoritative());
                assert!(!reply.recursion_available());
                let [record] = reply.answers() else { panic!("expected one address for {host}") };
                assert_eq!(record.ttl(), gold.ttl);
                assert_eq!(record.data(), &RData::A(A(Ipv4Addr::LOCALHOST)));
            }
            for host in &gold.outside {
                client.send(&query(host, RecordType::A)).await.unwrap();
                let count = client.recv(&mut packet).await.unwrap();
                let reply = Message::from_vec(&packet[..count]).unwrap();
                assert_eq!(reply.response_code(), ResponseCode::Refused);
                assert!(reply.answers().is_empty());
            }

            let mut stream = TcpStream::connect(address).await.unwrap();
            let request = query("onstate.crcfrcn.com", RecordType::A);
            stream.write_u16(request.len().try_into().unwrap()).await.unwrap();
            stream.write_all(&request).await.unwrap();
            let count = usize::from(stream.read_u16().await.unwrap());
            stream.read_exact(&mut packet[..count]).await.unwrap();
            let reply = Message::from_vec(&packet[..count]).unwrap();
            assert_eq!(reply.answers()[0].data(), &RData::A(A(Ipv4Addr::LOCALHOST)));

            client.send(&query(first, RecordType::AAAA)).await.unwrap();
            let count = client.recv(&mut packet).await.unwrap();
            let reply = Message::from_vec(&packet[..count]).unwrap();
            assert_eq!(reply.response_code(), ResponseCode::NoError);
            assert!(reply.authoritative());
            assert!(reply.answers().is_empty());
        }).await.expect("DNS responses before timeout");
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
    }

    #[tokio::test]
    async fn bind_reports_the_failing_transport_and_releases_the_other_socket() {
        let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await.unwrap();
        let port = udp.local_addr().unwrap().port();
        assert!(bind_dns(port).await.unwrap_err().starts_with("UDP "));
        drop(udp);

        let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).await.unwrap();
        let port = tcp.local_addr().unwrap().port();
        assert!(bind_dns(port).await.unwrap_err().starts_with("TCP "));
        let _udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).await.unwrap();
    }
}


/// 钱包任职取自确定的最终块，资格复用清算行原有搜索入口。
#[tauri::command]
async fn find_offbank_registration_candidates(app: AppHandle, wallet: String) -> Result<Vec<serde_json::Value>, String> {
    let account = runtime::Transaction::parse_sr25519_public_key(&wallet)?.0;
    let (at, cids) = nodeon::chain_runtime::offbank_memberships(account).await?;
    let at = format!("0x{}",hex::encode(at));
    let mut results = Vec::new();
    for cid in cids {
        let candidates = nodeinstitution::commands::search_eligible_offbanks(app.clone(), cid.clone(), Some(20)).await?;
        let Some(found) = candidates.into_iter().find(|c| c.cid_number==cid) else { continue };
        let block = at.clone();
        let candidate = tauri::async_runtime::spawn_blocking(move||
            nodeoffbank::commands::registration_candidate(&block,&cid,&found.full_name,account))
            .await.map_err(|_|"清算行机构查询中断")??;
        if let Some(candidate) = candidate { results.push(candidate); }
    }
    Ok(results)
}
