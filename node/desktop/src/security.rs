//! 管理矿工转移一次性令牌及安全路径和审计辅助。 / Manage miners to transfer one-time tokens and security paths and audit assistance.

#![warn(missing_docs)]
use std::fs;

use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::path::PathBuf;

use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use tauri::AppHandle;

static MINER_TRANSFER_TOKENS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

/// 签发一次性矿工热钱包转账令牌。 / Issue a one-time miner hot wallet transfer token.
///
/// 令牌只在当前进程内保存，供 Tauri 命令在完成设备密码校验后调用本机 RPC。 / The token is only saved in the current process for the Tauri command to call the local RPC after completing the device password verification.
pub fn issue_miner_transfer_token() -> Result<String, String> {
    let token = hex::encode(rand::random::<[u8; 32]>());
    let tokens = MINER_TRANSFER_TOKENS.get_or_init(|| Mutex::new(HashSet::new()));
    let mut guard = tokens
        .lock()
        .map_err(|_| "矿工热钱包令牌状态异常".to_string())?;
    guard.insert(token.clone());
    Ok(token)
}

/// 回收尚未被 RPC 消费的一次性矿工热钱包转账令牌。 / Recover the one-time miner hot wallet transfer tokens that have not been consumed by RPC.
pub fn revoke_miner_transfer_token(token: &str) {
    let Some(tokens) = MINER_TRANSFER_TOKENS.get() else {
        return;
    };
    if let Ok(mut guard) = tokens.lock() {
        guard.remove(token);
    }
}

/// 消费一次性矿工转账令牌，返回令牌是否有效。
pub fn consume_miner_transfer_token(token: &str) -> bool {
    let Some(tokens) = MINER_TRANSFER_TOKENS.get() else {
        return false;
    };
    tokens
        .lock()
        .map(|mut guard| guard.remove(token))
        .unwrap_or(false)
}

const AUDIT_LOG_FILE_NAME: &str = "security-audit.log";
const RPC_DIAGNOSTIC_LOG_FILE_NAME: &str = "rpc-diagnostics.log";

const LOCAL_LOG_MAX_BYTES: u64 = 5 * 1024 * 1024;

const LOCAL_LOG_MAX_BACKUPS: usize = 5;

static AUDIT_LOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static RPC_DIAGNOSTIC_LOG_LOCK: Mutex<()> = Mutex::new(());

/// 对路径做脱敏处理：仅保留文件名，去除父目录信息。 / Desensitization of the path: only keep the file name and remove the parent directory information.
/// 用于返回给前端的错误消息，避免泄露服务器/本地文件系统布局。 / It is used to return error messages to the front-end to avoid leaking the server/local file system layout.
pub fn sanitize_path(path: &Path) -> String {
    path.file_name()
        .and_then(|v| v.to_str())
        .unwrap_or("<unknown>")
        .to_string()
}

/// 桌面与CLI共用国家目录的父目录。 / Desktop and CLI share the parent of national directories.
pub fn default_data_root() -> Result<PathBuf, String> {
    private::data_root()
}
/// 根据链标识解析国家数据目录。
pub fn chain_data_dir(root: &Path, id: &str) -> Result<PathBuf, String> {
    private::country_dir(root, id)
}
/// 本国目录使用国码所选登记的链ID，加载器保持同国校验。 / National directories use the chain ID selected by the country code; loading enforces that identity.
pub fn national_data_dir(_app: &AppHandle) -> Result<PathBuf, String> {
    let path = chain_data_dir(&default_data_root()?, genesis::core_const::CHAIN_ID)?;
    private::Directory::open(&path, true)?;
    Ok(path)
}

/// 读取本地文本，文件不存在时返回空值。
pub fn read_text(path: &Path) -> Result<Option<String>, String> {
    use std::io::Read;
    let directory = private::Directory::open(path.parent().ok_or("metadata parent missing")?, false)?;
    let Some(mut file) = directory.open_file(path.file_name().and_then(|v|v.to_str()).ok_or("invalid metadata filename")?)? else { return Ok(None) };
    let mut value=String::new();file.read_to_string(&mut value).map_err(|e| e.to_string())?;
    Ok(Some(value))
}
/// 原子写入本地文本。
pub fn write_text_atomic(path: &Path, content: &str) -> Result<(), String> {
    let directory = private::Directory::open(path.parent().ok_or("metadata parent missing")?, true)?;
    directory.open_file(path.file_name().and_then(|v|v.to_str()).ok_or("invalid metadata filename")?)?;
    private::write_bytes_atomic(path, content.as_bytes())
}

/// 按私有文件权限原子写入敏感文本。
pub fn write_secret_text_atomic(path: &Path, content: &str) -> Result<(), String> {
    write_secret_bytes_atomic(path, content.as_bytes())
}

/// 按私有文件权限原子写入敏感字节。
pub fn write_secret_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let directory = private::Directory::open(path.parent().ok_or("private-file parent missing")?, true)?;
    directory.open_file(path.file_name().and_then(|v|v.to_str()).ok_or("invalid private filename")?)?;
    private::write_secret_bytes_atomic(path, bytes)
}

/// 对非密钥但仍需限制读取权限的文件（如缓存、速率限制状态）使用受限写入。 / Use restricted writing for files that are not key but still need to have limited read permissions (such as cache and rate limit status).
pub fn write_text_atomic_restricted(path: &Path, content: &str) -> Result<(), String> {
    write_secret_bytes_atomic(path, content.as_bytes())
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|v| v.as_secs())
        .unwrap_or(0)
}

fn log_backup_path(path: &Path, index: usize) -> PathBuf {
    let mut backup = path.as_os_str().to_os_string();
    backup.push(format!(".{index}"));
    PathBuf::from(backup)
}

fn rotate_log_if_needed(path: &Path, kind: &str) -> Result<(), String> {
    let size = match fs::metadata(path) {
        Ok(meta) => meta.len(),
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => {
            return Err(format!(
                "read {kind} log metadata failed ({}): {err}",
                path.display()
            ));
        }
    };
    if size < LOCAL_LOG_MAX_BYTES {
        return Ok(());
    }

    let oldest = log_backup_path(path, LOCAL_LOG_MAX_BACKUPS);
    match fs::remove_file(&oldest) {
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => {
            return Err(format!(
                "remove oldest {kind} log backup failed ({}): {err}",
                oldest.display()
            ));
        }
    }

    for idx in (1..LOCAL_LOG_MAX_BACKUPS).rev() {
        let src = log_backup_path(path, idx);
        let dst = log_backup_path(path, idx + 1);
        match fs::rename(&src, &dst) {
            Ok(_) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => {
                return Err(format!(
                    "rotate {kind} log backup failed ({} -> {}): {err}",
                    src.display(),
                    dst.display()
                ));
            }
        }
    }

    let first = log_backup_path(path, 1);
    fs::rename(path, &first).map_err(|err| {
        format!(
            "rotate current {kind} log failed ({} -> {}): {err}",
            path.display(),
            first.display()
        )
    })?;
    Ok(())
}

/// 在本国数据目录追加安全审计记录。
pub fn append_audit_log(app: &AppHandle, action: &str, status: &str) -> Result<(), String> {
    append_audit_log_at(&national_data_dir(app)?, action, status)
}

/// 节点后台任务使用其已核对的数据根目录，复用同一审计文件、锁和轮转实现。 / The background task of the node uses its checked data root directory to reuse the same audit file, lock and rotation.
/// 此接口不创建目录、不改变权限，不接受外部 RPC 提供的路径。 / This interface does not create a directory, does not change permissions, and does not accept the path provided by the external RPC.
pub fn append_audit_log_at(base: &Path, action: &str, status: &str) -> Result<(), String> {
    let path = base.join(AUDIT_LOG_FILE_NAME);
    let lock = AUDIT_LOG_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = lock
        .lock()
        .map_err(|_| "audit log state poisoned".to_string())?;
    rotate_log_if_needed(&path, "audit")?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("open audit log failed ({}): {e}", path.display()))?;
    let ts = now_unix_secs();
    let line = format!("{ts}\taction={action}\tstatus={status}\n");
    file.write_all(line.as_bytes())
        .map_err(|e| format!("write audit log failed ({}): {e}", path.display()))
}

pub(crate) fn append_rpc_diagnostic(details: &serde_json::Value) -> Result<(), String> {
    let base = chain_data_dir(&default_data_root()?, genesis::core_const::CHAIN_ID)?;
    append_rpc_diagnostic_at(&base, details)
}

pub(crate) fn append_rpc_diagnostic_at(
    base: &Path,
    details: &serde_json::Value,
) -> Result<(), String> {
    let _guard = RPC_DIAGNOSTIC_LOG_LOCK
        .lock()
        .map_err(|_| "RPC diagnostic log lock poisoned".to_string())?;
    let directory = private::Directory::open(base, false)?;
    let name = RPC_DIAGNOSTIC_LOG_FILE_NAME;
    let _ = directory.open_file(name)?;
    rotate_log_if_needed(&base.join(name), "RPC diagnostic")?;
    let mut file = directory.create_file(name, false)?;
    file.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    let entry = serde_json::json!({ "unix_seconds": now_unix_secs(), "rpc": details });
    writeln!(file, "{entry}").map_err(|e| format!("write RPC diagnostic log failed: {e}"))
}

/// 去除首尾空白并拒绝空的设备解锁密码。
pub fn ensure_unlock_password(password: &str) -> Result<&str, String> {
    let trimmed = password.trim();
    if trimmed.is_empty() {
        return Err("设备开机密码不能为空".to_string());
    }
    Ok(trimmed)
}
