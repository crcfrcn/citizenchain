//! 节点与链上平台共用的本机存储、目录边界和占用互斥。 / Shared local storage, directory boundaries, and occupancy leases for nodes and on-chain platforms.

use std::path::Path;

mod storage;
pub use storage::{copy_attachment_tree, write_bytes_atomic, write_secret_bytes_atomic, Directory, LedgerLease};
#[cfg(unix)]
pub use storage::read_dir_names;

/// 共用正式/开发数据根目录，不依赖应用Bundle ID。 / Shared production/development data root, independent of bundle ID.
pub fn data_root() -> Result<std::path::PathBuf, String> {
    let profile = std::env::var("CITIZENCHAIN_DATA_PROFILE").ok();
    profile_root(
        dirs::data_dir().ok_or("OS data directory unavailable")?,
        profile.as_deref(),
        cfg!(debug_assertions),
    )
}

// 正式国家目录直接归系统数据目录；开发目录只增加独立的dev父级。 / Production countries belong directly to OS data; development uses an isolated dev parent.
fn profile_root(root: std::path::PathBuf, profile: Option<&str>, debug: bool) -> Result<std::path::PathBuf, String> {
    let development = match profile.map(str::trim) {
        Some("prod" | "production" | "release") => false,
        Some("dev" | "development" | "debug") => true,
        Some(value) if !value.is_empty() => return Err("invalid CITIZENCHAIN_DATA_PROFILE".into()),
        _ => debug,
    };
    Ok(if development { root.join("dev") } else { root })
}

/// 国别真源由调用方传入，不能包含路径分隔或父目录。 / Callers supply the country ID; separators and parent components are forbidden.
pub fn country_dir(root: &Path, id: &str) -> Result<std::path::PathBuf, String> {
    let mut parts = Path::new(id).components();
    if !matches!(parts.next(), Some(std::path::Component::Normal(_))) || parts.next().is_some() {
        return Err("invalid national chain ID".into());
    }
    Ok(root.join(id))
}

/// 本国默认目录，复用调用方已有的CHAIN_ID。 / Default national directory using the caller's existing CHAIN_ID.
pub fn national_data_dir(id: &str) -> Result<std::path::PathBuf, String> {
    let path = country_dir(&data_root()?, id)?;
    Directory::open(&path, true)?;
    Ok(path)
}

#[cfg(test)]
#[path = "../tests.rs"]
mod tests;
