//! 管理节点工作线程、关键任务失败和首次退出原因。 / Manage the node working thread, critical task failure and the reason for the first exit.

use nodeclient::handle::NodeHandle;
use nodeclient::network::LocalNetworkReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::sync::Mutex;

use std::time::Duration;
use tokio::sync::oneshot;

const NODE_SERVICE_START_TIMEOUT: Duration = Duration::from_secs(15 * 60);

// 字段按声明顺序销毁：Runtime等待阻塞任务结束后，国家锁才释放。 / Fields drop in order: Runtime drains blocking work before the country lease is released.
struct LeasedRuntime {
    runtime: tokio::runtime::Runtime,
    _lease: private::LedgerLease,
}
impl LeasedRuntime {
    fn new(country: &Path) -> Result<Self, String> {
        let lease = crate::cli::private_ledger_lease(country)?;
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| e.to_string())?;
        Ok(Self { runtime, _lease: lease })
    }
}

struct NodeThreadAliveGuard(Arc<AtomicBool>, LocalNetworkReader);

fn startup_disconnect_error(exit_error: &Arc<Mutex<Option<String>>>) -> String {
    exit_error
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
        .unwrap_or_else(|| "节点服务构建线程提前断开，且未返回结果".to_string())
}

fn essential_failure_message(failure: &Arc<Mutex<Option<String>>>, fallback: &str) -> String {
    failure
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
        .unwrap_or_else(|| fallback.to_string())
}

// 首个业务错误是诊断真源，清理故障只能追加，不能覆盖它。 / The first business error is to diagnose the true source. The cleaning fault can only be added, not covered.
fn remember_first_failure(failure: &Arc<Mutex<Option<String>>>, reason: String) {
    let mut saved = failure
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if saved.is_none() {
        *saved = Some(reason);
    }
}

fn remember_panic(
    failure: &Arc<Mutex<Option<String>>>,
    rpc_failure: &Arc<Mutex<Option<String>>>,
    payload: Box<dyn std::any::Any + Send>,
) {
    let detail = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|value| (*value).to_string())
        })
        .unwrap_or_else(|| "未知 panic payload".to_string());
    if let Some(reason) = rpc_failure
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
    {
        remember_first_failure(failure, format!("节点必要后台任务退出: {reason}"));
    }
    let mut saved = failure
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match saved.as_mut() {
        Some(reason) => reason.push_str(&format!("；节点线程或清理 panic: {detail}")),
        None => *saved = Some(format!("节点后台线程 panic: {detail}")),
    }
}

// TaskManager 持有独立 RPC Runtime；只借用它做异步等待，在 block_on 外销毁。 / TaskManager holds an independent RPC Runtime; only borrow it for asynchronous waiting and destroy it outside block_on.
// 与官方 CLI 一样，先通知并回收服务任务，再关闭仍存活的宿主 Runtime。 / Like the official CLI, notify and recover the service task first, and then close the surviving host Runtime.
fn run_node_tasks(
    runtime: tokio::runtime::Runtime,
    mut task_manager: sc_service::TaskManager,
    shutdown_rx: oneshot::Receiver<()>,
    rpc_failure: &Arc<Mutex<Option<String>>>,
    exit_error: &Arc<Mutex<Option<String>>>,
) {
    let waited = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        runtime.block_on(async {
            tokio::select! {
                result = task_manager.future() => format!("节点必要后台任务退出: {}",
                    essential_failure_message(rpc_failure, &format!("{result:?}"))),
                result = shutdown_rx => format!("节点后台线程收到停机信号: {result:?}"),
            }
        })
    }));
    match waited {
        Ok(reason) => remember_first_failure(exit_error, reason),
        Err(payload) => remember_panic(exit_error, rpc_failure, payload),
    }
    let registry = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        task_manager.into_task_registry()
    })) {
        Ok(registry) => Some(registry),
        Err(payload) => {
            remember_panic(exit_error, rpc_failure, payload);
            None
        }
    };
    drop(runtime);
    if let Some(registry) = registry {
        let remaining = registry.running_tasks();
        if !remaining.is_empty() {
            let mut saved = exit_error
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let reason = saved.get_or_insert_with(|| "节点停机失败".into());
            reason.push_str(&format!(
                "；关闭执行器后仍有 {} 类任务未退出",
                remaining.len()
            ));
        }
    }
}

impl Drop for NodeThreadAliveGuard {
    fn drop(&mut self) {
        self.1.close();
        self.0.store(false, Ordering::Release);
    }
}

/// 桌面启动和参数回归共用原CLI输入，不另设网络或身份实现。 / Desktop startup and parameter regression testing share the original CLI input, and there is no separate network or identity implementation.
fn node_args(
    base_path: &Path,
    chain_spec: Option<&str>,
    rpc_port: u16,
    node_name: Option<&str>,
    validator: bool,
    mode: nodecontrol::mode::NodeMode,
) -> Vec<String> {
    let node_key_file = base_path
        .join(genesis::core_const::CHAIN_ID)
        .join("network/secret_ed25519");
    let has_node_key = node_key_file.is_file();
    // 普通Mac桌面节点交由官方TCP传输分配监听端口，避免出站复用固定30333。 / The ordinary Mac desktop node is assigned to the listening port by the official TCP transmission to avoid outbound reuse fixed 30333.
    // 显式引导身份和其它平台保留固定端口；原网络身份文件与WSS协议不变。 / The explicit boot identity and other platforms retain fixed ports; the original network identity file and WSS protocol remain unchanged.
    // 普通节点现在也持久化同一路径的P2P密钥，须以引导元数据区分固定端口。 / Ordinary peers now persist keys here too; boot metadata selects the fixed port.
    let bootnode = base_path
        .join(genesis::core_const::CHAIN_ID)
        .join("bootnode-meta.json")
        .is_file();
    let listen_port = if cfg!(target_os = "macos") && !bootnode {
        0
    } else {
        30333
    };
    let mut args: Vec<String> = vec![
        "node".into(),
        "--base-path".into(),
        base_path.display().to_string(),
        "--chain".into(),
        chain_spec
            .unwrap_or(genesis::core_const::CHAIN_ID)
            .into(),
        "--listen-addr".into(),
        format!("/ip4/0.0.0.0/tcp/{listen_port}/wss"),
        "--listen-addr".into(),
        format!("/ip6/::/tcp/{listen_port}/wss"),
        // 历史状态与区块正文共用节点模式参数；首次同步时两种模式均从创世逐块验证。 / Use the same mode argument for state and block bodies; both modes verify blocks from genesis when starting fresh.
        "--state-pruning".into(),
        mode.pruning_arg().into(),
        "--blocks-pruning".into(),
        mode.pruning_arg().into(),
        "--sync".into(),
        "full".into(),
        "--rpc-port".into(),
        rpc_port.to_string(),
        "--rpc-methods".into(),
        "Unsafe".into(),
        "--rpc-cors".into(),
        "all".into(),
        "--no-prometheus".into(),
    ];

    if has_node_key {
        args.push("--node-key-file".into());
        args.push(node_key_file.display().to_string());
    }

    if let Some(name) = node_name {
        args.push("--name".into());
        args.push(name.into());
    }

    if validator {
        args.push("--validator".into());
    }
    args
}

/// 在进程内启动 Substrate 节点。 / Start the Substrate node in the process.
pub(crate) fn start_node_in_process(
    app: &tauri::AppHandle,
    base_path: PathBuf,
    chain_spec: Option<String>,
    rpc_port: u16,
    node_name: Option<String>,
    validator: bool,
    mining_threads: usize,
    gpu_device: Option<usize>,
    mode: nodecontrol::mode::NodeMode,
) -> Result<NodeHandle, String> {
    let rpc_tls = nodedesktop::tls::desktop_rpc_tls()?;
    let args = node_args(
        &base_path,
        chain_spec.as_deref(),
        rpc_port,
        node_name.as_deref(),
        validator,
        mode,
    );

    // 此处只传递取库函数，登记前的身份探测不启动数据库。
    let owner = app.clone();
    let database: nodeoffbank::Database = Box::new(move || nodeon::on::database_connection(&owner));
    let offbank = if std::env::args_os().any(|value| value == "--offbank-cid-number"
        || value.to_string_lossy().starts_with("--offbank-cid-number=")) {
        let cli = crate::cli::Cli::parse_archive_from(std::env::args_os())
            .map_err(|_| "清算行启动参数无效".to_string())?;
        let secret = cli.offbank_access()?;
        (cli.offbank_cid, cli.offbank_role, secret, cli.reserve_interval_secs, Some(database))
    } else { (None,None,None,None,Some(database)) };

    let (startup_tx, startup_rx) = std::sync::mpsc::channel::<Result<
        (Option<sc_service::PruningMode>, sc_service::BlocksPruning), String>>();
    let exit_error = Arc::new(Mutex::new(None));
    let thread_exit_error = Arc::clone(&exit_error);
    let thread_rpc_task_failure = Arc::new(Mutex::new(None));
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let alive = Arc::new(AtomicBool::new(true));
    let thread_alive = Arc::clone(&alive);
    let network = nodeclient::network::LocalNetworkReader::new();
    let thread_network = network.clone();

    let thread = std::thread::Builder::new()
        .name("substrate-node".into())
        .spawn(move || {
            // 存活标记必须在线程最终退出时才清除，确保 panic 原因先写入通道。 / The survival mark must be cleared when the thread finally exits to ensure that the panic cause is written to the channel first.
            let _alive_guard = NodeThreadAliveGuard(thread_alive, thread_network.clone());
            let thread_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                use sc_cli::CliConfiguration;

                // 设置 CC58 地址前缀。 / Set the CC58 address prefix.
                sp_core::crypto::set_default_cc58_version(
                    sp_core::crypto::Cc58AddressFormat::custom(genesis::core_const::CC58_FORMAT),
                );

                let mut cli = match crate::cli::Cli::parse_archive_from(&args) {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = startup_tx.send(Err(format!("解析节点参数失败: {e}")));
                        return;
                    }
                };

                // 桌面路径不经过 core::command::run，必须在这里采用同一交易池基线。 / The desktop path does not pass through core::command::run, and the same trading pool baseline must be adopted here.
                // fork-aware 后台任务会在本链普通启动时提前结束并关闭整个服务。 / The fork-aware background task will end in advance and close the entire service when the chain is started normally.
                cli.run.pool_config.pool_type = sc_cli::TransactionPoolType::SingleState;

                let country = match cli.prepare_run_paths() {
                    Ok(country) => country,
                    Err(error) => { let _ = startup_tx.send(Err(error)); return; }
                };
                let lifetime = match LeasedRuntime::new(&country) {
                    Ok(lifetime) => lifetime,
                    Err(error) => { let _ = startup_tx.send(Err(error)); return; }
                };

                // 直接构造 Configuration，跳过日志初始化。 / Directly construct Configuration and skip the log initialization.
                let mut config = match cli
                    .run
                    .create_configuration(&cli, lifetime.runtime.handle().clone())
                {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = startup_tx.send(Err(format!("创建配置失败: {e}")));
                        return;
                    }
                };

                if let Err(error) = crate::cli::apply_chain_paths(&mut config) {
                    let _ = startup_tx.send(Err(error));
                    return;
                }

                // 同步构造只进入 Runtime 句柄上下文，避免失败清理发生在异步作用域。 / Synchronous construction only enters the Runtime handle context to avoid failure cleaning in the asynchronous scope.
                let pruning = (config.state_pruning.clone(), config.blocks_pruning);
                let service = {
                    let _entered = lifetime.runtime.enter();
                    crate::service::new_full_with_network_reader(
                        config,
                        mining_threads,
                        gpu_device,
                        Some(rpc_tls),
                        Some(Arc::clone(&thread_rpc_task_failure)),
                        offbank.0, offbank.1, offbank.2, offbank.3, offbank.4,
                        Some(thread_network),
                    )
                };
                match service {
                    Ok(task_manager) => {
                        let _ = startup_tx.send(Ok(pruning));
                        run_node_tasks(
                            lifetime.runtime,
                            task_manager,
                            shutdown_rx,
                            &thread_rpc_task_failure,
                            &thread_exit_error,
                        );
                    }
                    Err(error) => {
                        let reason = format!("节点启动失败: {error}");
                        remember_first_failure(&thread_exit_error, reason.clone());
                        let _ = startup_tx.send(Err(reason));
                        drop(lifetime.runtime);
                    }
                }
            }));
            if let Err(payload) = thread_result {
                remember_panic(&thread_exit_error, &thread_rpc_task_failure, payload);
            }
        })
        .map_err(|e| format!("启动节点线程失败: {e}"))?;

    // 等待节点服务明确完成构建。旧实现固定等待 5 秒，会丢失耗时更长的真实错误。 / Wait for the node service to clearly complete the construction. If the old implementation is fixed and waiting for 5 seconds, the real error that takes longer will be lost.
    match startup_rx.recv_timeout(NODE_SERVICE_START_TIMEOUT) {
        Ok(Err(err)) => {
            let _ = thread.join();
            Err(err)
        }
        Ok(Ok((state_pruning, blocks_pruning))) => Ok(NodeHandle {
            shutdown_tx: Some(shutdown_tx),
            thread: Some(thread),
            alive,
            exit_error,
            network,
            state_pruning,
            blocks_pruning,
        }),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            let _ = shutdown_tx.send(());
            let _ = thread.join();
            Err(format!(
                "节点服务在 {} 秒内未完成构建",
                NODE_SERVICE_START_TIMEOUT.as_secs()
            ))
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            let _ = thread.join();
            // 线程已保存panic详情；先join再取原因，避免首页只能看到断开通道的包装错误。 / The thread has saved the panic details; join first and then take the reason, so as to avoid the packaging error that can only see the disconnected channel on the home page.
            Err(startup_disconnect_error(&exit_error))
        }
    }
}
#[cfg(test)]
#[path = "tests/runner.rs"]
mod tests;
