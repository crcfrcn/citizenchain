//! 启动和监督链上中国宿主进程，接收实际HTTPS监听地址。 / Start and supervise the Chinese host process on the chain to receive the actual HTTPS listening address.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// 测试断言失败必须立即终止；保留带上下文的 unwrap/expect，生产构建不受此豁免影响。 / Test assertions failure must be terminated immediately; keep unwrap/expect with context, and the production construction is not affected by this exemption.
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]
#![warn(missing_docs)]
#[cfg(test)]
use nodedesktop::cid::parse_deployment;
use nodedesktop::cid::{
    begin_local_platform, deployment, end_local_platform, local_platform_address,
    onchina_binary_path, platform_url, record_local_platform_address,
};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::Write;
use std::net::SocketAddr;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;
use tauri::AppHandle;
use tauri::Manager;
use zeroize::Zeroizing;

// 节点桌面端拉起 / 停止 onchina 控制台子进程。 / The node desktop pulls up/stops the onchina console sub-process.
//
// 形态:onchina 控制台是独立二进制(`onchina` crate)。节点桌面端不随启动自动拉起, / Form: onchina console is an independent binary (`onchina` crate). The node desktop terminal does not pull up automatically with the startup,
// 只在链上中国页二次确认后启动;App 退出时通过父管道通知并等待本进程拉起的服务退出。 / It is only started after the second confirmation of the China page on the chain; when the App exits, it is notified through the parent pipeline and waits for the service to exit pulled by this process.
//
// Card 05:onchina 二进制 + PostgreSQL 官方二进制 + 前端产物 + china.sqlite 均随安装包 / Card 05: onchina binary + PostgreSQL official binary + front-end artifacts + china.sqlite all with the installation package
// (Tauri resources)。本模块**不碰 PG**——只把资源/数据路径用环境变量告诉 onchina, / (Tauri resources). This module ** does not touch PG** - only tell onchina the resource/data path with environment variables,
// onchina 自管内嵌 PG 与内网 TLS(见 `onchina/platform/db.rs 与 onchina/platform/security.rs`)。 / Onchina self-embedded PG and intranet TLS (see `onchina/platform/db.rs and onchina/platform/security.rs`).

/// 进程内唯一的 onchina 子进程句柄。 / The only onchina sub-process handle in the process.
static ONCHINA_CHILD: Mutex<Option<Child>> = Mutex::new(None);

static ONCHINA_ERROR: Mutex<Option<String>> = Mutex::new(None);
static ONCHINA_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn startup_error() -> Option<String> {
    ONCHINA_ERROR.lock().ok().and_then(|value| value.clone())
}

fn parse_listen_address(value: &str, port: u16) -> Option<SocketAddr> {
    let address: SocketAddr = value.parse().ok()?;
    (address.port() == port && matches!(address.ip(), std::net::IpAddr::V4(ip) if ip.is_private()))
        .then_some(address)
}

/// 只读取宿主公开的监听地址和去敏错误。 / Read only the listening addresses and sanitized errors exposed by the host.
fn capture_startup_events(stdout: std::process::ChildStdout, pid: u32, port: u16) {
    std::thread::spawn(move || {
        use std::io::Read;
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
                                .get("onchina_listening")
                                .and_then(|value| value.as_str())
                                .and_then(|value| parse_listen_address(value, port))
                            {
                                record_local_platform_address(pid, address);
                            }
                            if let Some(error) = value
                                .get("onchina_error")
                                .and_then(|value| value.as_str())
                                .filter(|value| {
                                    value.len() <= 2048 && !value.chars().any(char::is_control)
                                })
                            {
                                if ONCHINA_PID.load(std::sync::atomic::Ordering::Acquire) == pid {
                                    if let Ok(mut slot) = ONCHINA_ERROR.lock() {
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
        end_local_platform(pid);
    });
}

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

fn bundled_pg_bin_dir(resources: &Path) -> Option<PathBuf> {
    let path = resources.join("postgres").join(pg_os_subdir()).join("bin");
    let initdb = if cfg!(windows) {
        "initdb.exe"
    } else {
        "initdb"
    };
    path.join(initdb).exists().then_some(path)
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
            Some(resources.join("onchina-bin").join("modules")),
        ),
        None => (
            module_dir
                .map(PathBuf::from)
                .unwrap_or_else(|| base.join("modules")),
            bundle_dir.map(PathBuf::from),
        ),
    };
    if !modules.is_absolute() {
        return Err("ONCHINA_MODULE_DIR 必须是非空绝对路径".into());
    }
    if bundle.as_ref().is_some_and(|path| !path.is_absolute()) {
        return Err("ONCHINA_BUNDLE_DIR 必须是非空绝对路径".into());
    }
    Ok((modules, bundle))
}

/// 把只读资源、包外活动目录、既有数据库与安全链连接交付给宿主。 / Deliver read-only resources, out-of-package active directories, existing databases and security chain connections to the host.
///
/// 仅当随包 PostgreSQL 二进制确实存在(打包构建)才开内嵌 PG + HTTPS; / Only when the package PostgreSQL binary does exist (packaged and built) can the embedded PG + HTTPS be opened;
/// 开发期(cargo build,无随包 PG)继承启动脚本中的数据库与 HTTPS 配置,不强行覆盖。 / During the development period (cargo build, no package PG), inherit the database and HTTPS configuration in the startup script, and do not force overwrite.
fn apply_onchina_env(app: &AppHandle, cmd: &mut Command) -> Result<(), String> {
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

    let resources = app.path().resource_dir().ok();
    let pg_bin_dir = resources.as_deref().and_then(bundled_pg_bin_dir);
    let base = nodedesktop::security::national_data_dir(app)?;
    let (modules, bundle) = module_paths(
        &base,
        resources.as_deref().filter(|_| pg_bin_dir.is_some()),
        std::env::var_os("ONCHINA_MODULE_DIR"),
        std::env::var_os("ONCHINA_BUNDLE_DIR"),
    )?;
    // 活动根始终位于包外，不因缺少随包PG而跳过；模块内容只归OnChina管理。 / The activity root is always located outside the package and does not skip due to the lack of package PG; the module content is only managed by OnChina.
    cmd.env("ONCHINA_MODULE_DIR", modules);
    match bundle {
        Some(bundle) => {
            cmd.env("ONCHINA_BUNDLE_DIR", bundle);
        }
        None => {
            cmd.env_remove("ONCHINA_BUNDLE_DIR");
        }
    }

    // 沿用打包PG检测；开发期数据库、TLS及前端资源继续由显式环境配置。 / Follow the packaging PG detection; the database, TLS and front-end resources during the development period continue to be configured by the explicit environment.
    let (Some(res), Some(pg_bin_dir)) = (resources, pg_bin_dir) else {
        return Ok(());
    };
    cmd.env("ONCHINA_CHINA_DB", res.join("china.sqlite"));
    cmd.env(
        "ONCHINA_FRONTEND_DIST",
        res.join("onchina-frontend").join("dist"),
    );
    cmd.env("ONCHINA_EMBEDDED_PG", "1");
    cmd.env("ONCHINA_PG_BIN_DIR", &pg_bin_dir);
    apply_data_dir_env(&base, cmd);
    Ok(())
}

/// 数据目录派生的环境变量:PG 数据目录 / TLS 证书目录 / WAL 归档目录(与节点数据同根)。 / Environment variables derived from the data directory: PG data directory / TLS certificate directory / WAL archive directory (the same root as the node data).
fn apply_data_dir_env(base: &Path, cmd: &mut Command) {
    cmd.env("ONCHINA_PG_DATA_DIR", base.join("pgdata"));
    cmd.env("ONCHINA_ADDRESS_DIR", base.join("address"));
    apply_tls_dir_env(base, cmd);
    // 默认归档到节点数据目录；机房部署可由运维将归档目录指向 NAS。 / By default, the archive is to the node data directory; the computer room deployment can point the archive directory to NAS by operation and maintenance.
    cmd.env("ONCHINA_PG_WAL_ARCHIVE_DIR", base.join("pg-wal-archive"));
}

fn apply_tls_dir_env(base: &Path, cmd: &mut Command) {
    cmd.env("ONCHINA_TLS_DIR", base.join("onchina-tls"));
}

fn run_onchina_key_command(
    app: &AppHandle,
    action: &str,
    key: Option<&str>,
) -> Result<String, String> {
    let binary = onchina_binary_path(app).ok_or("未找到链上中国平台二进制")?;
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
        .and_then(bundled_pg_bin_dir)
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

#[tauri::command]
pub(crate) async fn get_onchina_host_key_status(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        match run_onchina_key_command(&app, "tls-key-status", None)?.trim() {
            "configured" => Ok(true),
            "missing" => Ok(false),
            _ => Err("链上中国主机密钥状态无效".into()),
        }
    })
    .await
    .map_err(|_| "查询链上中国主机密钥任务失败".to_string())?
}

#[tauri::command]
pub(crate) async fn set_onchina_host_key(
    app: AppHandle,
    key: String,
    unlock_password: String,
) -> Result<(), String> {
    let key = Zeroizing::new(key);
    let password = Zeroizing::new(unlock_password);
    tauri::async_runtime::spawn_blocking(move || {
        let _ = nodedesktop::security::append_audit_log(&app, "set_onchina_host_key", "attempt");
        let unlock = nodedesktop::security::ensure_unlock_password(&password)?;
        nodecontrol::password::verify_device_login_password(&app, unlock)?;
        // 与启动共用进程锁，避免首次签发和手动导入同时写入同一私钥。 / Share the process lock with the startup to avoid writing the same private key at the same time as the first issuance and manual import.
        let mut child = ONCHINA_CHILD.lock().map_err(|_| "无法锁定链上中国平台")?;
        reap_finished_child(&mut child);
        if child.is_some() {
            return Err("请关闭链上中国后再上传主机 HTTPS 私钥".into());
        }
        run_onchina_key_command(&app, "import-tls-key", Some(&key))?;
        let _ = nodedesktop::security::append_audit_log(&app, "set_onchina_host_key", "success");
        Ok(())
    })
    .await
    .map_err(|_| "写入链上中国主机密钥任务失败".to_string())?
}

/// 清理已经退出的 onchina 子进程句柄,避免状态误判为运行中。 / Clean up the onchina subprocess handle that has been exited to avoid misjudication of the status as running.
fn reap_finished_child(child: &mut Option<Child>) {
    let Some(running) = child.as_mut() else {
        return;
    };
    match running.try_wait() {
        Ok(None) => {}
        Ok(Some(status)) => {
            eprintln!("[onchina] onchina 控制台子进程已退出,status={status}");
            end_local_platform(running.id());
            *child = None;
        }
        Err(err) => {
            eprintln!("[onchina] 检查 onchina 控制台子进程状态失败:{err}");
            // 查询失败不能丢弃仍可能存活的进程所有权。 / If the query fails, the ownership of the process that may still survive cannot be discarded.
        }
    }
}

/// 返回由本节点桌面端拉起的 onchina 子进程是否仍在运行。 / Return whether the onchina sub-process pulled up by the desktop terminal of this node is still running.
pub(crate) fn is_onchina_running() -> bool {
    let mut guard = match ONCHINA_CHILD.lock() {
        Ok(guard) => guard,
        Err(err) => {
            eprintln!("[onchina] 获取子进程锁失败:{err}");
            return false;
        }
    };
    reap_finished_child(&mut guard);
    guard.is_some()
}

/// 启动 onchina 子进程;已在运行则直接返回当前状态。 / Start the onchina subprocess; if it is running, it will return directly to the current state.
///
/// 找不到二进制时返回明确错误,由设置页展示给用户 / When the binary cannot be found, it returns a clear error and is displayed to the user by the setting page.
/// (开发期先 `cargo build -p onchina` 生成二进制)。 / (Durate the development period first `cargo build -p onchina` to generate binary).
pub(crate) fn start_onchina(app: &AppHandle) -> Result<(), String> {
    let mut guard = match ONCHINA_CHILD.lock() {
        Ok(guard) => guard,
        Err(err) => return Err(format!("获取链上中国平台子进程锁失败:{err}")),
    };
    reap_finished_child(&mut guard);
    if guard.is_some() {
        return Ok(());
    }
    let deployment = deployment(app)?;
    // 只拥有本次子进程；端口占用由宿主启动失败反馈，不按名称终止其他实例。 / Only this sub-process is owned; the port occupation is feedback by the host's startup failure, and other instances are not terminated by name.
    if let Ok(mut error) = ONCHINA_ERROR.lock() {
        *error = None;
    }
    // OnChina 启动入口依赖链 RPC 读取 genesis hash 和链上投影。节点线程存在但 / OnChina starts the entrance dependent chain RPC to read genesis hash and on-chain projection. Node thread exists but
    // 创世 state 尚未物化完成时,这里必须 fail-fast,避免子进程启动后 panic。 / When the creation state has not been materialized, it must fail-fast here to avoid panic after the sub-process starts.
    nodedesktop::rpc::wait_for_local_rpc_ready(Duration::from_secs(3), || Ok(()))
        .map_err(|err| format!("链上中国平台启动前检查失败: 本机区块链 RPC 尚未就绪。{err}"))?;
    let Some(binary) = onchina_binary_path(app) else {
        return Err("未找到链上中国平台二进制;开发期请先执行 cargo build -p onchina".to_string());
    };
    let mut cmd = Command::new(&binary);
    cmd.env("ONCHINA_PARENT_PIPE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    apply_onchina_env(app, &mut cmd)?;
    match cmd.spawn() {
        Ok(mut child) => {
            let pid = child.id();
            begin_local_platform(pid);
            ONCHINA_PID.store(pid, std::sync::atomic::Ordering::Release);
            if let Some(stdout) = child.stdout.take() {
                capture_startup_events(stdout, pid, deployment.port);
            }
            eprintln!("[onchina] 已启动 onchina 控制台子进程 pid={}", child.id());
            *guard = Some(child);
            Ok(())
        }
        Err(err) => Err(format!("启动链上中国平台子进程失败:{err}")),
    }
}

/// 仅在退出码和进程回收已确认后成功；超时仍由调用方保留原句柄。 / Only successful after the exit code and process recovery have been confirmed; the timeout is still kept by the caller.
fn wait_onchina_exit(child: &mut Child, timeout: Duration) -> Result<(), String> {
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
pub(crate) fn stop_onchina_checked() -> Result<(), String> {
    let mut guard = ONCHINA_CHILD
        .lock()
        .map_err(|error| format!("获取链上中国平台子进程锁失败:{error}"))?;
    if let Some(child) = guard.as_mut() {
        drop(child.stdin.take());
        // 覆盖HTTPS排空10秒、模块排空12秒及启动中说明读取的退出收尾。 / Cover the exit of HTTPS emptying for 10 seconds, module emptying for 12 seconds, and the exit and closing of the instructions read in the start-up.
        wait_onchina_exit(child, Duration::from_secs(40))?;
        end_local_platform(child.id());
        *guard = None;
        eprintln!("[onchina] 已确认宿主及模块退出");
    }
    ONCHINA_PID.store(0, std::sync::atomic::Ordering::Release);
    if let Ok(mut error) = ONCHINA_ERROR.lock() {
        *error = None;
    }
    Ok(())
}

/// 停止 onchina 子进程(App 退出时调用)。 / Stop the onchina subprocess (called when the App exits).
pub(crate) fn stop_onchina() {
    if let Err(err) = stop_onchina_checked() {
        eprintln!("[onchina] 停止 onchina 控制台子进程失败:{err}");
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnChinaPlatformState {
    running: bool,
    status: &'static str,
    status_label: &'static str,
    url: String,
    detail: Option<String>,
    modules: Vec<String>,
}

/// 健康信息只识别宿主及原四个公开快捷入口，不消费模块SDK版本或私有安装清单。 / Health information only identifies the host and the original four public shortcuts, and does not consume the module SDK version or private installation list.
fn parse_health_modules(bytes: &[u8]) -> Result<Vec<String>, String> {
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
        || payload.data.service != "onchina"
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
        .filter(|id| is_onchina_shortcut(id))
        .collect())
}

// 保留公信 HTTPS 与域名 SNI，连接到当前宿主回传的监听地址。 / Keep the public trust HTTPS and the domain name SNI, and connect to the listening address sent back by the current host.
fn onchina_health_modules(app: &AppHandle, address: SocketAddr) -> Result<Vec<String>, String> {
    let deployment = deployment(app)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(900))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .resolve(&deployment.host, address)
        .build()
        .map_err(|e| format!("创建链上中国健康检查客户端失败:{e}"))?;
    let response = client
        .get(format!("{}api/health", deployment.url))
        .send()
        .map_err(|_| "链上中国可信 HTTPS 健康检查失败".to_string())?;
    if !response.status().is_success() {
        return Err("链上中国健康检查状态无效".to_string());
    }
    let bytes = response
        .bytes()
        .map_err(|_| "链上中国健康检查响应无效".to_string())?;
    parse_health_modules(&bytes)
}

fn current_state(app: &AppHandle) -> OnChinaPlatformState {
    if let Err(error) = deployment(app) {
        return failed_state(false, error);
    }
    let process_running = crate::platform::is_onchina_running();
    if !process_running && ONCHINA_PID.load(std::sync::atomic::Ordering::Acquire) != 0 {
        return failed_state(
            false,
            startup_error().unwrap_or_else(|| "链上中国子进程已退出".into()),
        );
    }
    platform_state(process_running, local_platform_address(), |address| {
        onchina_health_modules(app, address)
    })
}

// 宿主回传 HTTPS 就绪地址前不发请求；回传后的检查错误必须原样展示。 / The host does not send a request before returning the HTTPS ready address; the check error after the return must be displayed as it is.
fn platform_state(
    process_running: bool,
    address: Option<SocketAddr>,
    check: impl FnOnce(SocketAddr) -> Result<Vec<String>, String>,
) -> OnChinaPlatformState {
    let health = if process_running {
        address.map(check)
    } else {
        None
    };
    let (status, status_label, detail, modules) = match health {
        None if process_running => ("starting", "启动中", None, Vec::new()),
        None => ("stopped", "未开启", None, Vec::new()),
        Some(Ok(modules)) => ("enabled", "已开启", None, modules),
        // 地址已就绪但检查失败时保留真实诊断，模块入口继续禁用。 / The address is ready, but the real diagnosis is retained when the check fails, and the module entrance continues to be disabled.
        Some(Err(error)) => ("starting", "启动中", Some(error), Vec::new()),
    };
    OnChinaPlatformState {
        running: process_running,
        status,
        status_label,
        url: platform_url(),
        detail,
        modules,
    }
}

fn failed_state(running: bool, detail: String) -> OnChinaPlatformState {
    OnChinaPlatformState {
        running,
        status: "error",
        status_label: "启动失败",
        url: platform_url(),
        detail: Some(detail),
        modules: Vec::new(),
    }
}

#[tauri::command]
pub(crate) async fn get_onchina_platform(app: AppHandle) -> Result<OnChinaPlatformState, String> {
    tauri::async_runtime::spawn_blocking(move || current_state(&app))
        .await
        .map_err(|_| "查询链上中国状态失败".into())
}

fn is_onchina_shortcut(module_id: &str) -> bool {
    matches!(
        module_id,
        "registry" | "legislation" | "judicial" | "private"
    )
}

fn onchina_module_entry(
    mut base: reqwest::Url,
    module_id: &str,
    modules: &[String],
) -> Result<reqwest::Url, String> {
    if !is_onchina_shortcut(module_id) || !modules.iter().any(|id| id == module_id) {
        return Err("所选链上中国模块未就绪".into());
    }
    base.query_pairs_mut().append_pair("module", module_id);
    Ok(base)
}

#[tauri::command]
pub(crate) async fn open_onchina_module(app: AppHandle, module_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = current_state(&app);
        if state.status != "enabled" {
            return Err("链上中国平台尚未就绪".into());
        }
        // 只使用已经校验的宿主部署地址；WebView 仅提交模块 ID。 / Only use the verified host deployment address; WebView only submits the module ID.
        let base = reqwest::Url::parse(&deployment(&app)?.url)
            .map_err(|_| "链上中国入口无效".to_string())?;
        let url = onchina_module_entry(base, &module_id, &state.modules)?;
        tauri_plugin_opener::open_url(url.as_str(), None::<&str>)
            .map_err(|error| format!("打开系统浏览器失败: {error}"))
    })
    .await
    .map_err(|_| "打开链上中国任务失败".to_string())?
}

#[tauri::command]
pub(crate) async fn start_onchina_platform(app: AppHandle) -> Result<OnChinaPlatformState, String> {
    tauri::async_runtime::spawn_blocking(move || start_platform(&app))
        .await
        .map_err(|_| "启动链上中国任务失败".into())
}
fn start_platform(app: &AppHandle) -> OnChinaPlatformState {
    if let Err(err) =
        nodedesktop::security::append_audit_log(&app, "start_onchina_platform", "attempt")
    {
        eprintln!("[审计] start_onchina_platform attempt 日志写入失败:{err}");
    }
    if let Err(err) = crate::platform::start_onchina(&app) {
        if let Err(log_err) =
            nodedesktop::security::append_audit_log(&app, "start_onchina_platform", "failed")
        {
            eprintln!("[审计] start_onchina_platform failed 日志写入失败:{log_err}");
        }
        return failed_state(false, err);
    }
    if let Err(err) =
        nodedesktop::security::append_audit_log(&app, "start_onchina_platform", "success")
    {
        eprintln!("[审计] start_onchina_platform success 日志写入失败:{err}");
    }
    current_state(app)
}

#[tauri::command]
pub(crate) async fn stop_onchina_platform(app: AppHandle) -> Result<OnChinaPlatformState, String> {
    tauri::async_runtime::spawn_blocking(move || stop_platform(&app))
        .await
        .map_err(|_| "关闭链上中国任务失败".to_string())?
}
fn stop_platform(app: &AppHandle) -> Result<OnChinaPlatformState, String> {
    if let Err(err) =
        nodedesktop::security::append_audit_log(&app, "stop_onchina_platform", "attempt")
    {
        eprintln!("[审计] stop_onchina_platform attempt 日志写入失败:{err}");
    }
    crate::platform::stop_onchina_checked()?;
    if let Err(err) =
        nodedesktop::security::append_audit_log(&app, "stop_onchina_platform", "success")
    {
        eprintln!("[审计] stop_onchina_platform success 日志写入失败:{err}");
    }
    Ok(current_state(&app))
}
#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "tests/unit.rs"]
mod startup_tests;

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "tests/platform.rs"]
mod lifecycle_tests;
