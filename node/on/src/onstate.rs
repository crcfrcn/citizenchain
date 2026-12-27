//! 启动和监督链上中国宿主进程，接收实际HTTPS监听地址。 / Start and supervise the Chinese host process on the chain to receive the actual HTTPS listening address.

// 测试断言失败必须立即终止；保留带上下文的 unwrap/expect，生产构建不受此豁免影响。 / Test assertions failure must be terminated immediately; keep unwrap/expect with context, and the production construction is not affected by this exemption.
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]
#![warn(missing_docs)]
#[cfg(test)]
use nodedesktop::cid::parse_deployment;
use nodedesktop::cid::{
    begin_local_platform, deployment, end_local_platform, local_platform_address,
    onstate_binary_path, record_local_platform_address,
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::mpsc};
use std::sync::atomic::{AtomicU64, Ordering};
use std::ffi::OsString;
use std::io::Write;
use std::net::SocketAddr;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::sync::{Mutex, RwLock};
use std::time::Duration;
use std::time::Instant;
use tauri::AppHandle;
use tauri::Manager;
use zeroize::Zeroizing;

// 宿主共用 HTTPS 和数据库连接。每个模块只响应节点父管道上的独立启动请求。
static ONSTATE_CHILD: Mutex<Option<Child>> = Mutex::new(None);
type StartWaiter = (String, mpsc::SyncSender<Result<(), String>>);
static MODULE_STARTS: Mutex<BTreeMap<String, StartWaiter>> = Mutex::new(BTreeMap::new());
static START_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub(crate) const MODULES: [(&str, &str, bool); 8] = [
    ("citizenpay", "公民付", true),
    ("registry", "注册局", false),
    ("courtyard", "总统府", false),
    ("nrc", "国家储委会", false),
    ("prc", "省储委会", false),
    ("prb", "省储行", false),
    ("legislation", "立法院", false),
    ("judicial", "司法院", false),
];

static INSTALL_SCOPE: RwLock<()> = RwLock::new(());
static MODULE_UPDATES: Mutex<BTreeMap<String, mpsc::SyncSender<Result<(), String>>>> = Mutex::new(BTreeMap::new());
static UPDATE_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

static ONSTATE_ERROR: Mutex<Option<String>> = Mutex::new(None);
static ONSTATE_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn startup_error() -> Option<String> {
    ONSTATE_ERROR.lock().ok().and_then(|value| value.clone())
}

fn parse_listen_address(value: &str) -> Option<SocketAddr> {
    let address: SocketAddr = value.parse().ok()?;
    (address.port() >= 1024 && address.ip() == std::net::Ipv4Addr::LOCALHOST)
        .then_some(address)
}

/// 只读取宿主公开的监听地址和去敏错误。 / Read only the listening addresses and sanitized errors exposed by the host.
fn capture_startup_events(app: AppHandle, stdout: std::process::ChildStdout, pid: u32, host: &'static str, epoch: u64, bridge: crate::governance::desktop::Bridge) {
    std::thread::spawn(move || {
        use std::io::Read;
        let _bridge = bridge;
        let mut reader = stdout;
        let mut chunk = [0u8; 1024];
        let mut line = Vec::new();
        let mut oversized = false;
        while let Ok(count) = reader.read(&mut chunk) {
            if count == 0 {
                break;
            }
            for byte in &chunk[..count] {
                if *byte == b'\n' {
                    if !oversized {
                        if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&line) {
                            if let Some(address) = value
                                .get("onstate_listening")
                                .and_then(|value| value.as_str())
                                .and_then(parse_listen_address)
                            {
                                if ONSTATE_PID.load(Ordering::Acquire) == pid {
                                    match crate::on::publish_https(host, "onstate", epoch, Some(address)) {
                                        Ok(()) => record_local_platform_address(pid, address),
                                        Err(error) => {
                                            if let Ok(mut slot) = ONSTATE_ERROR.lock() {
                                                *slot = Some(error);
                                            }
                                        }
                                    }
                                }
                            }
                            if ONSTATE_PID.load(Ordering::Acquire) == pid {
                                receive_module_start(&app, &value);
                            }
                                                        if let Some(request) = value.get("onstate_update").and_then(|v| v.as_str()) {
                                if ONSTATE_PID.load(std::sync::atomic::Ordering::Acquire) == pid {
                                    if let Ok(mut updates) = MODULE_UPDATES.lock() {
                                        if let Some(send) = updates.remove(request) {
                                            let result = value.get("error").and_then(|v| v.as_str())
                                                .map_or(Ok(()), |error| Err(error.to_owned()));
                                            let _ = send.try_send(result);
                                        }
                                    }
                                }
                            }
                            if let Some(error) = value
                                .get("onstate_error")
                                .and_then(|value| value.as_str())
                                .filter(|value| {
                                    value.len() <= 2048 && !value.chars().any(char::is_control)
                                })
                            {
                                if ONSTATE_PID.load(std::sync::atomic::Ordering::Acquire) == pid {
                                    if let Ok(mut slot) = ONSTATE_ERROR.lock() {
                                        *slot = Some(error.to_string());
                                    }
                                }
                            }
                        }
                    }
                    line.clear();
                    oversized = false;
                } else if line.len() < 4096 && !oversized {
                    line.push(*byte);
                } else {
                    line.clear();
                    oversized = true;
                }
            }
        }
        if ONSTATE_PID.load(Ordering::Acquire) == pid {
            let _ = crate::on::publish_https(host, "onstate", epoch, None);
            if let Ok(mut starts) = MODULE_STARTS.lock() {
                starts.clear();
            }
                        if let Ok(mut updates) = MODULE_UPDATES.lock() {
                updates.clear();
            }
        }
        end_local_platform(pid);
    });
}

#[derive(Deserialize)]
struct StartReceipt {
    onstate_module: String,
    request: String,
    failure: Option<StartFailure>,
}

#[derive(Deserialize)]
struct StartFailure {
    stage: String,
    reason: String,
}

fn module_start_result(receipt: &StartReceipt) -> Option<Result<(), String>> {
    if !MODULES.iter().any(|(id, _, _)| *id == receipt.onstate_module)
        || receipt.request.len() != 32
        || !receipt.request.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    Some(match &receipt.failure {
        None => Ok(()),
        Some(failure) if matches!(failure.stage.as_str(), "load" | "bind" | "spawn" | "exit" | "health" | "publish")
            && failure.reason.len() <= 256 && !failure.reason.chars().any(char::is_control) =>
        {
            Err(format!("{}: {}", failure.stage, failure.reason))
        }
        Some(_) => return None,
    })
}

fn receive_module_start(app: &AppHandle, value: &serde_json::Value) {
    if value.get("onstate_module").is_none() {
        return;
    }
    let Ok(receipt) = serde_json::from_value::<StartReceipt>(value.clone()) else {
        return;
    };
    let Some(result) = module_start_result(&receipt) else {
        return;
    };
    if let Err(reason) = &result {
        let action = format!("onstate_start_{}", receipt.onstate_module);
        if let Err(error) = nodedesktop::security::append_audit_log(app, &action, reason) {
            eprintln!("[onstate] 无法写入模块启动记录: {error}");
        }
    }
    if let Ok(mut starts) = MODULE_STARTS.lock() {
        if starts.get(&receipt.request).is_some_and(|(id, _)| id == &receipt.onstate_module) {
            if let Some((_, sender)) = starts.remove(&receipt.request) {
                let _ = sender.try_send(result);
            }
        }
    }
}

/// 只解析模块路径，不创建目录、扫描软件或安装模块。 / Only parse the module path, do not create a directory, scan the software or install the module.
/// 随包来源只读；开发输入必须是绝对路径，未配置来源时不猜测工程位置。 / The source of the package is read-only; the development input must be an absolute path, and the project location is not guessed when the source is not configured.
fn module_paths(
    base: &Path,
    resources: Option<&Path>,
    module_dir: Option<OsString>,
    bundle_dir: Option<OsString>,
) -> Result<(PathBuf, Option<PathBuf>), String> {
    if !base.is_absolute() || resources.is_some_and(|path| !path.is_absolute()) {
        return Err("链上中国资源与数据根必须是绝对路径".into());
    }
    let (modules, bundle) = match resources {
        Some(resources) => (
            base.join("modules"),
            Some(resources.join("onstate-bin").join("modules")),
        ),
        None => (
            module_dir
                .map(PathBuf::from)
                .unwrap_or_else(|| base.join("modules")),
            bundle_dir.map(PathBuf::from),
        ),
    };
    if !modules.is_absolute() {
        return Err("ONSTATE_MODULE_DIR 必须是非空绝对路径".into());
    }
    if bundle.as_ref().is_some_and(|path| !path.is_absolute()) {
        return Err("ONSTATE_BUNDLE_DIR 必须是非空绝对路径".into());
    }
    Ok((modules, bundle))
}

/// 把只读资源、包外活动目录、既有数据库与安全链连接交付给宿主。 / Deliver read-only resources, out-of-package active directories, existing databases and security chain connections to the host.
///
/// 仅当随包 PostgreSQL 二进制确实存在(打包构建)才开内嵌 PG + HTTPS; / Only when the package PostgreSQL binary does exist (packaged and built) can the embedded PG + HTTPS be opened;
/// 开发期(cargo build,无随包 PG)继承启动脚本中的数据库与 HTTPS 配置,不强行覆盖。 / During the development period (cargo build, no package PG), inherit the database and HTTPS configuration in the startup script, and do not force overwrite.
fn apply_onstate_env(app: &AppHandle, cmd: &mut Command) -> Result<(), String> {
    crate::on::set_chain_connection(cmd)?;

    let resources = app.path().resource_dir().ok();
    let pg_bin_dir = resources.as_deref().and_then(crate::on::bundled_pg_bin_dir);
    let base = nodedesktop::security::national_data_dir(app)?;
    let (modules, bundle) = module_paths(
        &base,
        resources.as_deref().filter(|_| pg_bin_dir.is_some()),
        std::env::var_os("ONSTATE_MODULE_DIR"),
        std::env::var_os("ONSTATE_BUNDLE_DIR"),
    )?;
    // 活动根始终位于包外，不因缺少随包PG而跳过；模块内容只归OnState管理。 / The activity root is always located outside the package and does not skip due to the lack of package PG; the module content is only managed by OnState.
    cmd.env("ONSTATE_MODULE_DIR", modules);
    cmd.env("ONSTATE_PACKAGE_DIR", base.join("onstate/packages"));
    match bundle {
        Some(bundle) => {
            cmd.env("ONSTATE_BUNDLE_DIR", bundle);
        }
        None => {
            cmd.env_remove("ONSTATE_BUNDLE_DIR");
        }
    }

    // 沿用打包PG检测；开发期数据库、TLS及前端资源继续由显式环境配置。 / Follow the packaging PG detection; the database, TLS and front-end resources during the development period continue to be configured by the explicit environment.
    let (Some(res), Some(_)) = (resources, pg_bin_dir) else {
        return Ok(());
    };
    cmd.env("ONSTATE_BUNDLE_VERSIONS", res.join("modules.json"));
    cmd.env("CITIZENCHAIN_CHINA_DB", res.join("china.sqlite"));
    cmd.env(
        "ONSTATE_FRONTEND_DIST",
        res.join("onstate-frontend").join("dist"),
    );
    crate::on::set_database_connection(app, cmd)?;
    apply_data_dir_env(&base, cmd);
    Ok(())
}

/// 本机链上中国的地址资料与 TLS 目录仍随国别数据目录隔离。
fn apply_data_dir_env(base: &Path, cmd: &mut Command) {
    cmd.env("ONSTATE_ADDRESS_DIR", base.join("address"));
    apply_tls_dir_env(base, cmd);
}

fn apply_tls_dir_env(base: &Path, cmd: &mut Command) {
    cmd.env("ONSTATE_TLS_DIR", base.join("onstate-tls"));
}

fn run_onstate_key_command(
    app: &AppHandle,
    action: &str,
    key: Option<&str>,
) -> Result<String, String> {
    let binary = active_platform(app)?.as_deref().map(|path| nodecontrol::module::program(path, "onstate"))
        .or_else(|| onstate_binary_path(app)).ok_or("未找到链上中国平台二进制")?;
    let mut cmd = Command::new(binary);
    cmd.arg(action)
        .stdin(if key.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if app
        .path()
        .resource_dir()
        .ok()
        .as_deref()
        .and_then(crate::on::bundled_pg_bin_dir)
        .is_some()
    {
        apply_tls_dir_env(&nodedesktop::security::national_data_dir(app)?, &mut cmd);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|_| "启动链上中国密钥工具失败")?;
    let sent = key.map(|key| {
        child
            .stdin
            .take()
            .ok_or("无法打开 HTTPS 私钥输入通道")?
            .write_all(key.as_bytes())
            .map_err(|_| "发送 HTTPS 私钥失败")
    });
    let output = child
        .wait_with_output()
        .map_err(|_| "读取链上中国密钥工具结果失败")?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(if detail.trim().is_empty() {
            "链上中国密钥操作失败".into()
        } else {
            detail.trim().into()
        });
    }
    sent.transpose()?;
    String::from_utf8(output.stdout).map_err(|_| "链上中国密钥工具返回格式无效".into())
}

/// 读取链上中国宿主的密钥配置状态。
#[tauri::command]
pub async fn get_onstate_host_key_status(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        match run_onstate_key_command(&app, "tls-key-status", None)?.trim() {
            "configured" => Ok(true),
            "missing" => Ok(false),
            _ => Err("链上中国主机密钥状态无效".into()),
        }
    })
    .await
    .map_err(|_| "查询链上中国主机密钥任务失败".to_string())?
}

/// 经设备密码验证后向链上中国宿主导入密钥。
#[tauri::command]
pub async fn set_onstate_host_key(
    app: AppHandle,
    key: String,
    unlock_password: String,
) -> Result<(), String> {
    let key = Zeroizing::new(key);
    let password = Zeroizing::new(unlock_password);
    tauri::async_runtime::spawn_blocking(move || {
        let _ = nodedesktop::security::append_audit_log(&app, "set_onstate_host_key", "attempt");
        let unlock = nodedesktop::security::ensure_unlock_password(&password)?;
        nodecontrol::password::verify_device_login_password(&app, unlock)?;
        // 与启动共用进程锁，避免首次签发和手动导入同时写入同一私钥。 / Share the process lock with the startup to avoid writing the same private key at the same time as the first issuance and manual import.
        let mut child = ONSTATE_CHILD.lock().map_err(|_| "无法锁定链上中国平台")?;
        reap_finished_child(&mut child);
        if child.is_some() {
            return Err("请停止公民链节点后再上传主机 HTTPS 私钥".into());
        }
        run_onstate_key_command(&app, "import-tls-key", Some(&key))?;
        let _ = nodedesktop::security::append_audit_log(&app, "set_onstate_host_key", "success");
        Ok(())
    })
    .await
    .map_err(|_| "写入链上中国主机密钥任务失败".to_string())?
}

/// 清理已经退出的 onstate 子进程句柄,避免状态误判为运行中。 / Clean up the onstate subprocess handle that has been exited to avoid misjudication of the status as running.
fn reap_finished_child(child: &mut Option<Child>) {
    let Some(running) = child.as_mut() else {
        return;
    };
    match running.try_wait() {
        Ok(None) => {}
        Ok(Some(status)) => {
            eprintln!("[onstate] onstate 控制台子进程已退出,status={status}");
            end_local_platform(running.id());
            *child = None;
        }
        Err(err) => {
            eprintln!("[onstate] 检查 onstate 控制台子进程状态失败:{err}");
            // 查询失败不能丢弃仍可能存活的进程所有权。 / If the query fails, the ownership of the process that may still survive cannot be discarded.
        }
    }
}

/// 返回由本节点桌面端拉起的 onstate 子进程是否仍在运行。 / Return whether the onstate sub-process pulled up by the desktop terminal of this node is still running.
pub(crate) fn is_onstate_running() -> bool {
    let mut guard = match ONSTATE_CHILD.lock() {
        Ok(guard) => guard,
        Err(err) => {
            eprintln!("[onstate] 获取子进程锁失败:{err}");
            return false;
        }
    };
    reap_finished_child(&mut guard);
    guard.is_some()
}

/// 启动共享宿主。调用者在子进程锁内请求具体模块。
fn start_onstate(app: &AppHandle, child_slot: &mut Option<Child>) -> Result<(), String> {
    reap_finished_child(child_slot);
    if child_slot.is_some() {
        return Ok(());
    }
    let installed = active_platform(app)?;
    spawn_onstate(app, child_slot, installed.as_deref())
}

fn package_root(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    Ok(nodedesktop::security::national_data_dir(app)?.join("onstate/packages").join(id))
}

fn active_platform(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    let root = package_root(app, "onstate")?;
    let Some(package) = crate::on::active_module_package(app, &root, "onstate")? else {
        return Ok(None);
    };
    let modules = nodedesktop::security::national_data_dir(app)?.join("modules");
    if check_platform_interface(&nodecontrol::module::program(&package, "onstate"), &modules).is_err() {
        return Ok(None);
    }
    Ok(Some(package))
}

fn spawn_onstate(app: &AppHandle, child_slot: &mut Option<Child>, installed: Option<&Path>) -> Result<(), String> {
    let deployment = deployment(app)?;
    let epoch = crate::on::node_epoch();
    if deployment.port != crate::on::HTTPS_PORT {
        return Err("链上中国入口端口与节点不一致".into());
    }
    crate::on::register_https(&deployment.host, "onstate", epoch, None)?;
    // 只拥有本次子进程；端口占用由宿主启动失败反馈，不按名称终止其他实例。 / Only this sub-process is owned; the port occupation is feedback by the host's startup failure, and other instances are not terminated by name.
    if let Ok(mut error) = ONSTATE_ERROR.lock() {
        *error = None;
    }
    // OnState 启动入口依赖链 RPC 读取 genesis hash 和链上投影。节点线程存在但 / OnState starts the entrance dependent chain RPC to read genesis hash and on-chain projection. Node thread exists but
    // 创世 state 尚未物化完成时,这里必须 fail-fast,避免子进程启动后 panic。 / When the creation state has not been materialized, it must fail-fast here to avoid panic after the sub-process starts.
    nodedesktop::rpc::wait_for_local_rpc_ready(Duration::from_secs(3), || Ok(()))
        .map_err(|err| format!("链上中国平台启动前检查失败: 本机区块链 RPC 尚未就绪。{err}"))?;
    let binary = installed.map(|path| nodecontrol::module::program(path, "onstate"))
        .or_else(|| onstate_binary_path(app));
    let Some(binary) = binary else {
        return Err("未找到链上中国平台二进制;开发期请先执行 cargo build -p onstate".to_string());
    };
    let mut cmd = Command::new(&binary);
    cmd.env("ONSTATE_PARENT_PIPE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    apply_onstate_env(app, &mut cmd)?;
    let bridge = crate::governance::desktop::start(app, epoch, &mut cmd)?;
    if let Some(package) = installed {
        cmd.env("ONSTATE_FRONTEND_DIST", nodecontrol::module::resources(package).join("frontend"));
    }
    match cmd.spawn() {
        Ok(mut child) => {
            let pid = child.id();
            begin_local_platform(pid);
            ONSTATE_PID.store(pid, std::sync::atomic::Ordering::Release);
            if let Some(stdout) = child.stdout.take() {
                capture_startup_events(app.clone(), stdout, pid, &deployment.host, epoch, bridge);
            }
            eprintln!("[onstate] 已启动 onstate 控制台子进程 pid={}", child.id());
            *child_slot = Some(child);
            // 公民付随公共宿主启停，不依赖设置文件或用户点击。
            send_module(child_slot, "citizenpay", &start_request_id())
        }
        Err(err) => Err(format!("启动链上中国平台子进程失败:{err}")),
    }
}

/// 仅在退出码和进程回收已确认后成功；超时仍由调用方保留原句柄。 / Only successful after the exit code and process recovery have been confirmed; the timeout is still kept by the caller.
fn wait_onstate_exit(child: &mut Child, timeout: Duration) -> Result<(), String> {
    let start = Instant::now();
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|error| format!("等待链上中国退出失败:{error}"))?
        {
            return if status.success() {
                Ok(())
            } else {
                Err(format!("链上中国退出异常:{status}"))
            };
        }
        if start.elapsed() >= timeout {
            return Err("链上中国及模块尚未确认退出，禁止替换运行文件".into());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// 关闭父管道，等待宿主排空、模块停止及宿主退出；不直接强杀宿主而遗留模块。 / Shut down the parent pipeline and wait for the host to empty, the module to stop and the host to exit; do not directly kill the host and leave the module.
pub(crate) fn stop_onstate_checked() -> Result<(), String> {
    let mut guard = ONSTATE_CHILD
        .lock()
        .map_err(|error| format!("获取链上中国平台子进程锁失败:{error}"))?;
    stop_platform_child(&mut guard)
}

fn stop_platform_child(slot: &mut Option<Child>) -> Result<(), String> {
    if let Some(child) = slot.as_mut() {
        drop(child.stdin.take());
        // 覆盖HTTPS排空10秒、模块排空12秒及启动中说明读取的退出收尾。 / Cover the exit of HTTPS emptying for 10 seconds, module emptying for 12 seconds, and the exit and closing of the instructions read in the start-up.
        wait_onstate_exit(child, Duration::from_secs(40))?;
        end_local_platform(child.id());
        *slot = None;
        eprintln!("[onstate] 已确认宿主及模块退出");
    }
    ONSTATE_PID.store(0, std::sync::atomic::Ordering::Release);
    if let Ok(mut error) = ONSTATE_ERROR.lock() {
        *error = None;
    }
    Ok(())
}

/// 停止 onstate 子进程(App 退出时调用)。 / Stop the onstate subprocess (called when the App exits).
pub(crate) fn stop_onstate() {
    if let Err(err) = stop_onstate_checked() {
        eprintln!("[onstate] 停止 onstate 控制台子进程失败:{err}");
    }
}

/// 公开快捷入口按已登记的可选模块过滤宿主健康信息。
#[cfg(test)]
fn parse_health_modules(bytes: &[u8]) -> Result<Vec<String>, String> {
    Ok(parse_running_modules(bytes)?.into_iter().filter(|id| is_onstate_shortcut(id)).collect())
}

fn parse_running_modules(bytes: &[u8]) -> Result<Vec<String>, String> {
    #[derive(Deserialize)]
    struct HealthModule {
        id: String,
    }

    #[derive(Deserialize)]
    struct HealthData {
        service: String,
        status: String,
        module_id: Option<String>,
        modules: Vec<HealthModule>,
    }

    #[derive(Deserialize)]
    struct HealthResponse {
        code: u32,
        data: HealthData,
    }

    let payload: HealthResponse =
        serde_json::from_slice(bytes).map_err(|_| "链上中国健康检查响应无效".to_string())?;
    if payload.code != 0
        || payload.data.service != "onstate"
        || payload.data.status != "UP"
        || payload.data.module_id.is_some()
    {
        return Err("链上中国平台健康检查未通过".into());
    }
    Ok(payload
        .data
        .modules
        .into_iter()
        .map(|module| module.id)
        .filter(|id| MODULES.iter().any(|(known, _, _)| id == known))
        .collect())
}

// 保留公信 HTTPS 与域名 SNI，连接到当前宿主回传的监听地址。 / Keep the public trust HTTPS and the domain name SNI, and connect to the listening address sent back by the current host.
fn onstate_health_modules(app: &AppHandle, address: SocketAddr) -> Result<Vec<String>, String> {
    let deployment = deployment(app)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(900))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .resolve(&deployment.host, address)
        .build()
        .map_err(|e| format!("创建链上中国健康检查客户端失败:{e}"))?;
    let mut endpoint = reqwest::Url::parse(&deployment.url)
        .map_err(|_| "链上中国入口无效")?;
    endpoint.set_port(Some(address.port())).map_err(|_| "链上中国回环端口无效")?;
    endpoint.set_path("/api/onstate/host/health");
    let response = client
        .get(endpoint)
        .send()
        .map_err(|_| "链上中国可信 HTTPS 健康检查失败".to_string())?;
    if !response.status().is_success() {
        return Err("链上中国健康检查状态无效".to_string());
    }
    let bytes = response
        .bytes()
        .map_err(|_| "链上中国健康检查响应无效".to_string())?;
    parse_running_modules(&bytes)
}

fn is_onstate_shortcut(module_id: &str) -> bool {
    MODULES.iter().any(|(id, _, fixed)| *id == module_id && !fixed)
}

fn onstate_module_entry(
    mut base: reqwest::Url,
    module_id: &str,
    modules: &[String],
) -> Result<reqwest::Url, String> {
    if !is_onstate_shortcut(module_id) || !modules.iter().any(|id| id == module_id) {
        return Err("所选链上中国模块未就绪".into());
    }
    base.query_pairs_mut().append_pair("module", module_id);
    Ok(base)
}

fn start_request_id() -> String {
    let sequence = START_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("{:016x}{sequence:016x}", std::process::id())
}

fn send_module(child: &mut Option<Child>, id: &str, request: &str) -> Result<(), String> {
    let input = child.as_mut().and_then(|child| child.stdin.as_mut()).ok_or("模块启动通道不可用")?;
    writeln!(input, "{}", serde_json::json!({"module": id, "request": request}))
        .map_err(|error| error.to_string())
}

pub(crate) fn start_platform(app: &AppHandle, epoch: u64) -> Result<(), String> {
    let mut child = ONSTATE_CHILD.lock().map_err(|_| "无法锁定链上中国进程")?;
    if !crate::on::current(epoch) {
        return Err("公民链节点尚未就绪".into());
    }
    start_onstate(app, &mut child)
}

fn request_module(app: &AppHandle, id: &str, request: &str, epoch: u64) -> Result<(), String> {
    if !MODULES.iter().any(|(module, _, _)| *module == id) {
        return Err("未知的链上中国模块".into());
    }
    let mut child = ONSTATE_CHILD.lock().map_err(|_| "无法锁定链上中国进程")?;
    if !crate::on::current(epoch) {
        return Err("公民链节点尚未就绪".into());
    }
    start_onstate(app, &mut child)?;
    send_module(&mut child, id, request)
}

pub(crate) fn start_defaults(app: &AppHandle, epoch: u64, enabled: &std::collections::BTreeSet<String>) -> Result<(), String> {
    start_platform(app, epoch)?;
    for (id, _, fixed) in MODULES {
        if !fixed && enabled.contains(id) {
            request_module(app, id, &start_request_id(), epoch)?;
        }
    }
    Ok(())
}

pub(crate) fn listen_for_install(app: AppHandle) -> Result<(), String> {
    let root = nodedesktop::security::national_data_dir(&app)?.join("onstate/packages");
    for id in std::iter::once("onstate").chain(MODULES.map(|(id, _, _)| id)) {
        crate::on::listen_for_module_install(app.clone(), id.into(), root.join(id), install_module)?;
    }
    Ok(())
}

pub(crate) fn install_module(app: &AppHandle, id: &str, version: &str) -> Result<(), String> {
    let version = crate::on::version_dir(version)?;
    let epoch = crate::on::node_epoch();
    if !crate::on::current(epoch) {
        return Err("公民链节点尚未就绪".into());
    }
    let root = package_root(app, id)?;
    crate::on::require_newer_module(app, id, version)?;
    let candidate = nodecontrol::module::candidate(&root, id, version)?;
    if id == "onstate" {
        let _exclusive = INSTALL_SCOPE.write().map_err(|_| "无法锁定基础宿主更新")?;
        return install_platform(app, &root, version, &candidate, epoch);
    }
    let _shared = INSTALL_SCOPE.read().map_err(|_| "无法锁定模块更新")?;
    let sequence = UPDATE_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let request = format!("{:016x}{sequence:016x}", std::process::id());
    let (send, receive) = mpsc::sync_channel(1);
    MODULE_UPDATES.lock().map_err(|_| "无法登记模块更新")?.insert(request.clone(), send);
    let result = (|| {
        {
            let mut child = ONSTATE_CHILD.lock().map_err(|_| "无法锁定链上中国进程")?;
            if !crate::on::current(epoch) {
                return Err("节点正在停止".into());
            }
            start_onstate(app, &mut child)?;
            let input = child.as_mut().and_then(|child| child.stdin.as_mut()).ok_or("模块更新通道不可用")?;
            writeln!(input, "{}", serde_json::json!({"module":id,"version":version,"request":request}))
                .map_err(|error| error.to_string())?;
        }
        receive.recv_timeout(Duration::from_secs(270)).map_err(|_| "未收到模块更新回执".to_owned())?
    })();
    if let Ok(mut updates) = MODULE_UPDATES.lock() {
        updates.remove(&request);
    }
    result
}

fn wait_running_modules(
    app: &AppHandle, child: &mut Option<Child>, epoch: u64, required: &[String],
) -> Result<Vec<String>, String> {
    let deadline = Instant::now() + Duration::from_secs(180);
    while crate::on::current(epoch) && Instant::now() < deadline {
        reap_finished_child(child);
        if child.is_none() {
            break;
        }
        if let Some(address) = local_platform_address() {
            if let Ok(running) = onstate_health_modules(app, address) {
                if required.iter().all(|id| running.contains(id)) {
                    return Ok(running);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Err(startup_error().unwrap_or_else(|| "链上中国宿主或模块未就绪".into()))
}


fn verify_platform_description(bytes: &[u8]) -> Result<(), String> {
    #[derive(Deserialize)]
    struct Description {
        id: String,
        interface_version: u32,
    }
    let description: Description = serde_json::from_slice(bytes)
        .map_err(|_| "链上中国宿主未提供有效的模块接口声明")?;
    if description.id != "platform"
        || description.interface_version != crate::modules::model::MODULE_INTERFACE_VERSION
    {
        return Err("链上中国宿主的模块接口与当前节点不一致，请使用配套整包更新".into());
    }
    Ok(())
}

fn check_platform_interface(binary: &Path, module_directory: &Path) -> Result<(), String> {
    use std::io::Read;
    let mut command = Command::new(binary);
    command.arg("--describe")
        .env("ONSTATE_MODULE_DIR", module_directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut process = command.spawn().map_err(|_| "无法读取链上中国宿主的模块接口声明")?;
    if wait_onstate_exit(&mut process, Duration::from_secs(5)).is_err() {
        let _ = process.kill();
        let _ = process.wait();
        return Err("读取链上中国宿主的模块接口声明失败".into());
    }
    let mut output = Vec::new();
    process.stdout.take().ok_or("链上中国宿主未返回模块接口声明")?
        .take(8193).read_to_end(&mut output)
        .map_err(|_| "无法读取链上中国宿主的模块接口声明")?;
    if output.len() > 8192 {
        return Err("链上中国宿主的模块接口声明过长".into());
    }
    verify_platform_description(&output)
}

fn install_platform(app: &AppHandle, root: &Path, version: &str, candidate: &Path, epoch: u64) -> Result<(), String> {
    let previous = active_platform(app)?;
    let installed = previous.as_deref().map(|path| nodecontrol::module::program(path, "onstate"))
        .or_else(|| onstate_binary_path(app)).ok_or("未找到现有链上中国宿主，请使用配套整包更新")?;
    let modules = nodedesktop::security::national_data_dir(app)?.join("modules");
    check_platform_interface(&nodecontrol::module::program(candidate, "onstate"), &modules)?;
    check_platform_interface(&installed, &modules)?;
    let mut child = ONSTATE_CHILD.lock().map_err(|_| "无法锁定链上中国进程")?;
    if !crate::on::current(epoch) { return Err("公民链节点尚未就绪".into()); }
    reap_finished_child(&mut child);
    let mut running = if child.is_some() {
        wait_running_modules(app, &mut child, epoch, &[])?
    } else { Vec::new() };
    running.retain(|id| id != "citizenpay");
    let restore = |child: &mut Option<Child>, package: Option<&Path>| {
        if !crate::on::current(epoch) { return Err("节点正在停止".into()); }
        spawn_onstate(app, child, package)?;
        for id in &running {
            send_module(child, id, &start_request_id())?;
        }
        let mut required = running.clone();
        required.push("citizenpay".into());
        wait_running_modules(app, child, epoch, &required).map(|_| ())
    };
    let host = deployment(app)?.host.as_str();
    crate::on::register_https(host, "onstate", epoch, None)?;
    crate::on::publish_https(host, "onstate", epoch, None)?;
    stop_platform_child(&mut child)?;
    let result = restore(&mut child, Some(candidate)).and_then(|()| {
        if !crate::on::current(epoch) { return Err("节点正在停止".into()); }
        nodedesktop::security::write_text_atomic(&root.join("current"), version)
    });
    if let Err(error) = result {
        reap_finished_child(&mut child);
        stop_platform_child(&mut child).map_err(|stop| format!("{error}；候选宿主退出失败：{stop}"))?;
        if crate::on::current(epoch) {
            restore(&mut child, previous.as_deref()).map_err(|restart| format!("{error}；原宿主恢复失败：{restart}"))?;
            return Err(format!("已恢复原宿主和原运行模块：{error}"));
        }
        return Err(error);
    }
    Ok(())
}

fn ready_module(
    id: &str,
    address: Option<SocketAddr>,
    check: impl FnOnce(SocketAddr) -> Result<Vec<String>, String>,
) -> Result<Option<Vec<String>>, String> {
    let Some(address) = address else { return Ok(None); };
    let loaded = check(address)?;
    Ok(loaded.iter().any(|module| module == id).then_some(loaded))
}

/// 按需启动链上中国入口并在系统浏览器打开。
#[tauri::command]
pub async fn open_onstate_module(app: AppHandle, module_id: String) -> Result<(), String> {
    let epoch = crate::on::node_epoch();
    tauri::async_runtime::spawn_blocking(move || {
        if !is_onstate_shortcut(&module_id) {
            return Err("未知的链上中国入口".into());
        }
        let deadline = Instant::now() + Duration::from_secs(180);
        let request = start_request_id();
        let (send, receive) = mpsc::sync_channel(1);
        // 持有自己的回执，其他模块和默认启动不会覆盖本次点击。
        MODULE_STARTS.lock().map_err(|_| "无法登记启动请求")?
            .insert(request.clone(), (module_id.clone(), send));
        let result = request_module(&app, &module_id, &request, epoch).and_then(|()| {
            while crate::on::current(epoch) && is_onstate_running() && Instant::now() < deadline {
                match receive.recv_timeout(Duration::from_millis(150)) {
                    Ok(result) => return result,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            Err(startup_error().unwrap_or_else(|| format!("模块 {module_id} 未返回启动结果")))
        });
        if let Ok(mut starts) = MODULE_STARTS.lock() {
            starts.remove(&request);
        }
        result?;
        let base = reqwest::Url::parse(&deployment(&app)?.url)
            .map_err(|_| "链上中国入口无效".to_string())?;
        let mut last_check = None;
        while crate::on::current(epoch) && is_onstate_running() && Instant::now() < deadline {
            match ready_module(&module_id, local_platform_address(), |address| onstate_health_modules(&app, address)) {
                Ok(Some(loaded)) if crate::on::current(epoch) => {
                    return crate::on::open_browser(&onstate_module_entry(base, &module_id, &loaded)?);
                }
                Ok(_) => {}
                Err(error) => last_check = Some(error),
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        let error = startup_error().or(last_check)
            .unwrap_or_else(|| format!("模块 {module_id} 已启动，宿主未发布入口"));
        let _ = nodedesktop::security::append_audit_log(&app, &format!("onstate_start_{module_id}"), &error);
        Err(error)
    })
    .await
    .map_err(|_| "打开链上中国任务失败".to_string())?
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "../tests/platform.rs"]
mod lifecycle_tests;
