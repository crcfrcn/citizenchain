//! 节点库入口和桌面程序总装。

#[cfg(test)]
include!("tests/unit.rs");

#[cfg(feature = "runtime-benchmarks")]
pub mod benchmarks;
pub mod bootnodes;
pub mod chain;
pub mod cli;
pub mod command;
pub mod ethereum;
pub mod initialization;
pub mod lifecycle;
pub mod desktop {
    //! 节点桌面应用总装及操作系统登录项。

    use crate::lifecycle::{cleanup_on_exit, cleanup_on_startup};
    use nodecontrol::state::AppState;
    #[cfg(target_os = "macos")]
    use nodedesktop::publication::publish_desktop_rpc_certificate;
    use std::sync::Mutex;
    use tauri::{AppHandle, Manager};
    use tauri_plugin_autostart::ManagerExt;

    #[tauri::command]
    pub(crate) fn get_module_autostart(
        app: AppHandle,
    ) -> Result<Vec<nodeon::on::ModuleAutostart>, String> {
        nodeon::on::module_autostart(&app, || {
            app.autolaunch().is_enabled().unwrap_or_else(|error| {
                eprintln!("[默认启动] 无法读取公民链登录项: {error}");
                false
            })
        })
    }

    #[tauri::command]
    pub(crate) fn set_module_autostart(
        app: AppHandle,
        module_id: String,
        enabled: bool,
    ) -> Result<(), String> {
        // 公民链的登录启动由操作系统管理。业务模块仍在节点就绪后按机构设置启动。
        if module_id == nodeon::on::NODE_AUTOSTART {
            return nodeon::on::with_autostart_lock(|| {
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
                Ok(())
            });
        }
        nodeon::on::set_module_autostart(&app, module_id, enabled)
    }

    /// 启动 Tauri 桌面应用。 / Launch the Tauri desktop application.
    ///
    /// Substrate 节点在 setup 阶段后台线程自动启动；首页仍提供手动启停按钮。 / The Substrate node automatically starts the background thread in the setup stage; the home page still provides a manual start-stop button.
    pub fn run_desktop() {
        let app = tauri::Builder::default()
            .plugin(
                tauri_plugin_autostart::Builder::new()
                    .app_name("citizenchain")
                    .build(),
            )
            .plugin(tauri_plugin_dialog::init())
            .manage(AppState(Mutex::new(
                nodecontrol::state::RuntimeState::default(),
            )))
            .manage(nodeon::onapp::OffbankHost(|data| {
                let profile = nodeoffbank::tls::Profile::load(data)?.ok_or("请先设置本机清算行")?;
                if profile.domain != onapp_offbank::operations::settlement::FUNDING_HOST || profile.port != 443 {
                    return Err("请先完成清算行资金域名迁移".into());
                }
                Ok(profile.cid)
            }))
            .manage(nodeoffbank::commands::LedgerReader(|cid| {
                // 只读当前已启动实例，注销预核不得引导创建数据库。
                let url = nodeon::on::existing_database_url()?;
                if !onpsql::database_url_targets_local_host_only(&url)? {
                    return Err("仅允许本机清算库".into());
                }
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
                nodeon::on::check_application_updates,
                nodeon::on::update_application,
                nodecontrol::mode::get_node_mode,
                nodecontrol::mode::set_node_mode,
                nodeon::onstate::get_onstate_host_key_status,
                nodeon::onstate::set_onstate_host_key,
                nodeon::onstate::open_onstate_module,
                nodeon::onapp::get_onapp_modules,
                get_module_autostart,
                set_module_autostart,
                nodeon::onapp::open_onapp_module,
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
                nodeoffbank::commands::find_offbank_registration_candidates,
                nodeoffbank::commands::quote_offbank_registration,
                nodeoffbank::commands::verify_offbank_registration_signature,
                nodeoffbank::commands::offbank_settings_cid,
                nodeoffbank::commands::offbank_key_status,
                nodeoffbank::commands::activate_offbank_key,
                nodeoffbank::commands::prepare_offbank_key_change,
                nodeoffbank::commands::cancel_offbank_key_change,
                nodeoffbank::commands::confirm_offbank_key_change,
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
                        use tokio::signal::unix::{SignalKind, signal};
                        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
                            terminate.recv().await;
                            app.exit(0);
                        }
                    });
                }
                cleanup_on_startup(app.handle());
                nodeon::on::listen_for_platform_installs(app.handle());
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
                nodeon::on::stop_database();
            }
        });
    }

    #[cfg(test)]
    #[allow(clippy::expect_used)]
    mod startup_tests {
        node_tests!(desktop);
    }
}
pub mod rpc;
pub mod runner;
pub mod service;

#[cfg(test)]
#[path = "tests/e2e.rs"]
mod e2e_tests;
