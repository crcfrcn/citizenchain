//! 启动和停止随包私有PostgreSQL实例，管理本机数据及连接配置。 / Start and stop the private PostgreSQL instance with the package to manage the native data and connection configuration.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// 私有实例默认端口(避开系统 PG 的 5432)。 / The default port of the private instance (avoid the 5432 of the system PG).
const DEFAULT_PG_PORT: &str = "5433";
/// onchina 业务库名 / 超级用户名(本机 trust 鉴权,口令为空)。 / Onchina business library name / super user name (this machine trust authentication, password is empty).
const PG_DB_NAME: &str = "onchina";
const PG_SUPERUSER: &str = "postgres";
/// 就绪探活:最多等待轮次 × 间隔。 / Ready to explore: the maximum waiting round × interval.
const READY_MAX_ATTEMPTS: u32 = 60;
const READY_INTERVAL: Duration = Duration::from_millis(500);

/// 是否启用内嵌 PG(桌面安装默认开;大市外部托管 PG 时关)。 / Whether to enable embedded PG (desktop installation is turned on by default; large market external hosting PG time off).
pub(crate) fn is_enabled() -> bool {
    std::env::var("ONCHINA_EMBEDDED_PG")
        .ok()
        .map(|v| {
            let v = v.trim().to_ascii_lowercase();
            v == "1" || v == "true" || v == "yes"
        })
        .unwrap_or(false)
}

fn pg_port() -> String {
    std::env::var("ONCHINA_PG_PORT")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_PG_PORT.to_string())
}

/// PG 二进制目录:`ONCHINA_PG_BIN_DIR`(node 从 Tauri resource 解析后传入); / PG binary directory:`ONCHINA_PG_BIN_DIR`(node is transmitted from Tauri resource analysis);
/// 兜底用 onchina 可执行文件同目录(开发期 `cargo build` 后手动放置或软链)。 / Fall back to the onchina executable's directory, populated manually or through a symlink after cargo build during development.
fn pg_bin_dir() -> PathBuf {
    if let Some(dir) = std::env::var("ONCHINA_PG_BIN_DIR")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
    {
        return PathBuf::from(dir);
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// PG 数据目录:`ONCHINA_PG_DATA_DIR`(node 传 `base_path/pgdata`);默认本国家目录下 `pgdata`。 / PG data directory: ONCHINA_PG_DATA_DIR, supplied by the node as base_path/pgdata; default to pgdata under the national directory.
pub(crate) fn pg_data_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var("ONCHINA_PG_DATA_DIR")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
    {
        return Ok(PathBuf::from(dir));
    }
    Ok(private::national_data_dir(primitives::core_const::CHAIN_ID)?.join("pgdata"))
}

/// 解析某个 PG 可执行文件(带平台后缀)。 / Parse a PG executable file (with platform suffix).
fn pg_tool(name: &str) -> PathBuf {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    pg_bin_dir().join(exe)
}

/// 给 PG 子进程注入保底 locale。`C` 三平台必带(macOS/Linux 无需生成、Windows 无害), / Inject the bottom locale into the PG subprocess. `C` three platforms must be brought (macOS/Linux does not need to be generated, Windows is harmless),
/// 规避 macOS「postmaster became multithreaded during startup」(无有效 locale 时 / Avoid macOS "postmaster became multithreaded during startup" (when there is no valid locale
/// CoreFoundation 触发多线程,postmaster 直接 FATAL 退出)。与集群 `--no-locale` / CoreFoundation triggers multithreading, and postmaster exits directly from FATAL). With the cluster `--no-locale`
/// (C 排序)一致,不改语义;UTF8 是编码,中文数据存取不受影响。 / (C sorting) consistent, no semantics change; UTF8 is coded, and Chinese data access is not affected.
///
/// 必须显式设置:双击启动(macOS LaunchServices)与 launchd 都是无 `LANG` 的精简 / Must be explicitly set: Double-click start (macOS LaunchServices) and launchd are simplified without `LANG`
/// 环境,只有从 Terminal 启动才会带 shell 的 locale——不能依赖用户机器环境。 / Environment, only starting from Terminal will bring shell locale - cannot rely on the user's machine environment.
fn apply_pg_locale(cmd: &mut Command) {
    cmd.env("LC_ALL", "C");
    cmd.env("LANG", "C");
}

fn run(tool: &Path, args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new(tool);
    cmd.args(args);
    apply_pg_locale(&mut cmd);
    let output = cmd
        .output()
        .map_err(|e| format!("run {} failed: {e}", tool.display()))?;
    if !output.status.success() {
        return Err(format!(
            "{} exited with {}: {}",
            tool.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

/// 本机 trust 鉴权下的连接串(无口令);`db` 指定连接库。 / The connection string under the native trust authentication (no password); `db` specifies the connection library.
fn database_url_for(db: &str) -> String {
    format!("postgres://{PG_SUPERUSER}@127.0.0.1:{}/{db}", pg_port())
}

// 只检查本仓实际访问的配置和PID文件；数据库内部格式仍由PostgreSQL管理。 / Guard the config and PID files used here; PostgreSQL owns its storage format.
fn checked_pg_directory(path: &Path, create: bool) -> Result<private::Directory, String> {
    let directory = private::Directory::open(path, create)?;
    for name in ["PG_VERSION", "postgresql.conf", "postgresql.auto.conf", "pg_hba.conf", "postmaster.pid", "postmaster.opts"] {
        directory.open_file(name)?;
    }
    Ok(directory)
}

/// 确保内嵌 PG 已就绪并返回 onchina 业务库的 `DATABASE_URL`。 / Make sure that the embedded PG is ready and returns the `DATABASE_URL` of the onchina business library.
///
/// 幂等:已 initdb 不重做;postmaster 已在跑则复用;`onchina` 库存在则跳过建库。 / Idempotent: do not rerun initdb after initialization; reuse a running postmaster; skip database creation if the onchina database already exists.
pub(crate) fn ensure_started() -> Result<String, String> {
    let data_dir = pg_data_dir()?;
    let _directory = checked_pg_directory(&data_dir, true)?;
    let port = pg_port();

    // 1) 首启 initdb(以 `PG_VERSION` 文件判定是否已初始化)。 / 1) Start initdb for the first time (to determine whether it has been initialized by the `PG_VERSION` file).
    if !data_dir.join("PG_VERSION").is_file() {
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| format!("create pg data dir failed: {e}"))?;
        let data = data_dir.to_string_lossy().to_string();
        run(
            &pg_tool("initdb"),
            &[
                "-D",
                data.as_str(),
                "-U",
                PG_SUPERUSER,
                "--auth-local=trust",
                "--auth-host=trust",
                "--encoding=UTF8",
                "--no-locale",
            ],
        )?;
        tracing::info!(data_dir = %data_dir.display(), "embedded postgres initialized");
    }

    // 既有私有集群同样更新所属配置，修复旧生成值而不重建数据。 / Existing private clusters also update the configuration to repair the old generated value without reconstructing the data.
    let archive_dir = std::env::var("ONCHINA_PG_WAL_ARCHIVE_DIR").ok();
    configure_postgresql_conf(&data_dir, archive_dir.as_deref())?;

    // 2) 未运行则启动；已运行时重载本产品配置，不遗留旧归档命令。 / 2) Start if it is not running; reload this product configuration when it is running, and do not leave the old archive command.
    if is_running(&data_dir) {
        let data = data_dir.to_string_lossy().to_string();
        run(&pg_tool("pg_ctl"), &["reload", "-D", data.as_str()])?;
    } else {
        let data = data_dir.to_string_lossy().to_string();
        let log = data_dir.join("postgres.log");
        let log_arg = log.to_string_lossy().to_string();
        // -o 透传 postmaster 选项:私有端口 + 只监听 127.0.0.1。 / -O Transmission postmaster option: private port + only listening 127.0.0.1.
        let options = format!("-p {port} -h 127.0.0.1");
        run(
            &pg_tool("pg_ctl"),
            &[
                "start",
                "-D",
                data.as_str(),
                "-l",
                log_arg.as_str(),
                "-o",
                options.as_str(),
                "-w",
                "-t",
                "60",
            ],
        )?;
        tracing::info!(port = %port, "embedded postgres started");
    }

    // 3) 就绪探活(连 postgres 维护库)。 / 3) Ready to explore (even postgres maintenance library).
    wait_ready()?;

    // 4) 幂等建 onchina 业务库。 / 4) Create the onchina application database idempotently.
    ensure_database()?;

    Ok(database_url_for(PG_DB_NAME))
}

/// 退出期优雅停 PG(best-effort,不阻塞退出)。 / During the exit period, stop PG gracefully (best-effort, do not block exit).
pub(crate) fn stop() {
    let data_dir = match pg_data_dir() {
        Ok(path) => path,
        Err(error) => {
            tracing::warn!(%error, "embedded postgres data directory unavailable");
            return;
        }
    };
    if !data_dir.exists() { return; }
    let _directory = match checked_pg_directory(&data_dir, false) {
        Ok(directory) => directory,
        Err(error) => { tracing::warn!(%error, "refusing unsafe postgres stop directory"); return; }
    };
    if !is_running(&data_dir) {
        return;
    }
    let data = data_dir.to_string_lossy().to_string();
    match run(
        &pg_tool("pg_ctl"),
        &["stop", "-D", data.as_str(), "-m", "fast", "-w"],
    ) {
        Ok(()) => tracing::info!("embedded postgres stopped"),
        Err(err) => tracing::warn!(error = %err, "stop embedded postgres failed"),
    }
}

fn is_running(data_dir: &Path) -> bool {
    let data = data_dir.to_string_lossy().to_string();
    let mut cmd = Command::new(pg_tool("pg_ctl"));
    cmd.args(["status", "-D", data.as_str()]);
    apply_pg_locale(&mut cmd);
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

/// 生成归档命令；路径作为单个Shell参数，保留空格、引号和美元符号的原意。 / Generate archive commands; the path is used as a single Shell parameter, retaining the original meaning of spaces, quotation marks and dollar symbols.
pub(crate) fn archive_command(directory: &str) -> String {
    if cfg!(windows) {
        format!("copy \"%p\" \"{directory}\\%f\"")
    } else {
        let target = format!("'{}/%f'", directory.replace('\'', "'\\''"));
        format!("test ! -f {target} && cp '%p' {target}")
    }
}

/// 只维护私有集群所属的四个设置，重复启动不追加重复配置、不改其它参数。 / Only maintain the four settings to which the private cluster belongs, and do not add duplicate configurations or change other parameters for repeated startup.
pub(crate) fn configure_postgresql_conf(
    data_dir: &Path,
    archive_dir: Option<&str>,
) -> Result<(), String> {
    let conf = data_dir.join("postgresql.conf");
    let original =
        std::fs::read_to_string(&conf).map_err(|e| format!("read postgresql.conf failed: {e}"))?;
    let marker = "# ── onchina 内嵌实例(Card 05)──";
    let retained = original
        .lines()
        .filter(|line| {
            line.trim() != marker
                && !line.split_once('=').is_some_and(|(key, _)| {
                    [
                        "listen_addresses",
                        "wal_level",
                        "archive_mode",
                        "archive_command",
                    ]
                    .contains(&key.trim())
                })
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut extra = format!("\n{marker}\nlisten_addresses = '127.0.0.1'\n");
    if let Some(directory) = archive_dir.map(str::trim).filter(|value| !value.is_empty()) {
        std::fs::create_dir_all(directory)
            .map_err(|e| format!("create wal archive dir failed: {e}"))?;
        // PostgreSQL配置字符串先还原Shell命令，再由Shell解析路径，两个层级分别转义。 / PostgreSQL configuration string first restores the Shell command, and then Shell parses the path, and the two levels are escaped separately.
        let command = archive_command(directory)
            .replace('\\', "\\\\")
            .replace('\'', "''");
        extra.push_str("wal_level = replica\narchive_mode = on\n");
        extra.push_str(&format!("archive_command = '{command}'\n"));
    } else {
        extra.push_str("archive_mode = off\n");
    }
    let updated = format!("{}{extra}", retained.trim_end());
    if updated != original {
        std::fs::write(&conf, updated).map_err(|e| format!("write postgresql.conf failed: {e}"))?;
    }
    Ok(())
}

fn wait_ready() -> Result<(), String> {
    let admin_url = database_url_for("postgres");
    for _ in 0..READY_MAX_ATTEMPTS {
        if postgres::Client::connect(admin_url.as_str(), postgres::NoTls).is_ok() {
            return Ok(());
        }
        std::thread::sleep(READY_INTERVAL);
    }
    Err("embedded postgres did not become ready in time".to_string())
}

fn ensure_database() -> Result<(), String> {
    let admin_url = database_url_for("postgres");
    let mut client = postgres::Client::connect(admin_url.as_str(), postgres::NoTls)
        .map_err(|e| format!("connect embedded postgres failed: {e}"))?;
    let exists: bool = client
        .query_one(
            "SELECT EXISTS(SELECT 1 FROM pg_database WHERE datname = $1)",
            &[&PG_DB_NAME],
        )
        .map_err(|e| format!("query onchina database failed: {e}"))?
        .get(0);
    if !exists {
        // 库名为固定常量,无注入风险;CREATE DATABASE 不可在事务内。 / The library name is a fixed constant and there is no risk of injection; CREATE DATABASE cannot be in the transaction.
        client
            .batch_execute(&format!("CREATE DATABASE \"{PG_DB_NAME}\""))
            .map_err(|e| format!("create onchina database failed: {e}"))?;
        tracing::info!(db = PG_DB_NAME, "embedded postgres database created");
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn pg_directory_and_pid_links_cannot_select_another_country_database() {
    let root=std::env::current_dir().unwrap().join("target").join(format!("pg-leaf-link-{}",std::process::id()));
    let other=root.join("other-pg");std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("postmaster.pid"),b"foreign PID fixture").unwrap();
    let alias=root.join("national-pg");
    #[cfg(unix)] std::os::unix::fs::symlink(&other,&alias).unwrap();
    #[cfg(windows)] assert!(std::process::Command::new("cmd").args(["/C","mklink","/J"]).arg(&alias).arg(&other).status().unwrap().success());
    assert!(checked_pg_directory(&alias,false).is_err());
    let normal=root.join("normal-pg");std::fs::create_dir_all(&normal).unwrap();
    #[cfg(unix)] std::os::unix::fs::symlink(other.join("postmaster.pid"),normal.join("postmaster.pid")).unwrap();
    #[cfg(windows)] std::os::windows::fs::symlink_file(other.join("postmaster.pid"),normal.join("postmaster.pid")).unwrap();
    assert!(checked_pg_directory(&normal,false).is_err());
    assert_eq!(std::fs::read(other.join("postmaster.pid")).unwrap(),b"foreign PID fixture");
    std::fs::remove_dir_all(root).unwrap();
}
