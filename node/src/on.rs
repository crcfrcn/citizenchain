//! 装配并运行节点桌面应用及原生命令。 / Assemble and run node desktop applications and native commands.

use crate::lifecycle::cleanup_on_exit;
use crate::lifecycle::cleanup_on_startup;
use nodecontrol::state::AppState;
#[cfg(target_os = "macos")]
use nodedesktop::publication::publish_desktop_rpc_certificate;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use tauri::Manager;

/// 启动 Tauri 桌面应用。 / Launch the Tauri desktop application.
///
/// Substrate 节点在 setup 阶段后台线程自动启动；首页仍提供手动启停按钮。 / The Substrate node automatically starts the background thread in the setup stage; the home page still provides a manual start-stop button.
pub fn run_desktop() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState(Mutex::new(
            nodecontrol::state::RuntimeState::default(),
        )))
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
            nodecontrol::mode::get_node_mode,
            nodecontrol::mode::set_node_mode,
            crate::onstate::get_onstate_host_key_status,
            crate::onstate::set_onstate_host_key,
            crate::onstate::open_onstate_module,
            crate::onapp::get_onapp_modules,
            crate::onapp::get_module_autostart,
            crate::onapp::set_module_autostart,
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
            // ─── 清算行 offchain tab ─── / ──— Clearing line offchain tab ───
            nodeinstitution::commands::search_eligible_clearing_banks,
            nodeoffchain::commands::query_clearing_bank_node_info,
            nodeoffchain::commands::query_local_peer_id,
            nodeoffchain::commands::test_clearing_bank_endpoint_connectivity,
            nodeoffchain::commands::build_register_clearing_bank_request,
            nodeoffchain::commands::submit_register_clearing_bank,
            nodeoffchain::commands::build_update_clearing_bank_endpoint_request,
            nodeoffchain::commands::submit_update_clearing_bank_endpoint,
            nodeoffchain::commands::build_unregister_clearing_bank_request,
            nodeoffchain::commands::submit_unregister_clearing_bank,
            nodeoffchain::commands::build_clearing_decrypt_request,
            nodeoffchain::commands::verify_clearing_decrypt,
            nodeoffchain::commands::list_clearing_decrypt,
            nodeoffchain::commands::lock_clearing_decrypt,
            nodeinstitution::commands::fetch_clearing_bank_institution_detail,
            nodeinstitution::commands::fetch_clearing_bank_institution_proposals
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
            #[cfg(target_os = "macos")]
            if let Err(error) = crate::onapp::listen_for_install(app.handle().clone()) {
                eprintln!("[链上应用] 无法接收餐饮独立安装: {error}");
            }
            #[cfg(target_os = "macos")]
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
        let port = std::env::var("ONSTATE_PG_PORT").unwrap_or_else(|_| "5433".into())
            .parse::<u16>().map_err(|_| "PostgreSQL 端口无效")?;
        let cluster = onpsql::Cluster::start(onpsql::db::embedded::Config {
            bin, data: base.join("pgdata"), archive: Some(base.join("pg-wal-archive")), port,
        })?;
        // 节点首次交付数据库连接时准备共用库，独立模块无需运行全局迁移。
        onpsql::Store::open(&cluster.control_url(), true)?;
        *state = Some(cluster);
    }
    state.as_ref().map(onpsql::Cluster::control_url).ok_or_else(|| "节点数据库实例未就绪".into())
}
