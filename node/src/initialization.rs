//! 初始化本机链数据库，验证并导入创世状态包。 / Initialize the native chain database, verify and import the Genesis status package.

use std::fs;
use std::path::PathBuf;

use tauri::AppHandle;
use tauri::Manager;

const GENESIS_STATE_ENV: &str = "CITIZENCHAIN_GENESIS_STATE_DIR";

const GENESIS_STATE_RESOURCE_DIR: &str = "genesis-state";

use primitives::core_const::CHAIN_ID;

fn local_chain_db_dir(base_path: &std::path::Path, mode: nodecontrol::mode::NodeMode) -> PathBuf {
    base_path.join(CHAIN_ID).join(mode.directory())
}

fn dir_has_entries(path: &std::path::Path) -> Result<bool, String> {
    let mut entries =
        fs::read_dir(path).map_err(|e| format!("读取目录失败({}): {e}", path.display()))?;
    Ok(entries
        .next()
        .transpose()
        .map_err(|e| format!("读取目录项失败({}): {e}", path.display()))?
        .is_some())
}

fn genesis_state_source(app: &AppHandle) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(GENESIS_STATE_ENV).map(PathBuf::from) {
        if path.is_dir() {
            return Some(path);
        }
    }
    app.path()
        .resource_dir()
        .ok()
        .map(|dir| dir.join(GENESIS_STATE_RESOURCE_DIR))
        .filter(|path| is_genesis_state_package(path) || has_genesis_state_marker(path))
}

fn is_genesis_state_package(path: &std::path::Path) -> bool {
    path.join("manifest.json").is_file() && ["canon", "pruned"].iter().any(|mode| path.join(CHAIN_ID).join(mode).is_dir())
}

fn has_genesis_state_marker(path: &std::path::Path) -> bool {
    path.join("manifest.json").exists() || path.join(CHAIN_ID).exists()
}

fn validate_genesis_state_manifest(source_root: &std::path::Path) -> Result<(), String> {
    let manifest = source_root.join("manifest.json");
    if !manifest.is_file() {
        return Err(format!(
            "创世链状态包缺少 manifest.json: {}",
            manifest.display()
        ));
    }
    let text = fs::read_to_string(&manifest)
        .map_err(|e| format!("读取创世状态包 manifest 失败({}): {e}", manifest.display()))?;
    let json: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("解析创世状态包 manifest 失败({}): {e}", manifest.display()))?;
    if json.get("package_format").and_then(|v| v.as_str()) != Some("citizenchain-genesis-state") {
        return Err("创世状态包 manifest.package_format 无效".to_string());
    }
    if json.get("chain_id").and_then(|v| v.as_str()) != Some(CHAIN_ID) {
        return Err("创世状态包 manifest.chain_id 无效".to_string());
    }
    Ok(())
}

fn copy_dir_recursive(source: &std::path::Path, target: &std::path::Path) -> Result<(), String> {
    fs::create_dir_all(target).map_err(|e| format!("创建目录失败({}): {e}", target.display()))?;
    for entry in
        fs::read_dir(source).map_err(|e| format!("读取目录失败({}): {e}", source.display()))?
    {
        let entry = entry.map_err(|e| format!("读取目录项失败({}): {e}", source.display()))?;
        let source_path = entry.path();
        let target_path = target.join(entry.file_name());
        let metadata = fs::symlink_metadata(&source_path)
            .map_err(|e| format!("读取文件元数据失败({}): {e}", source_path.display()))?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err("linked genesis package entry forbidden".into());
            }
        }
        if metadata.file_type().is_symlink() {
            return Err("linked genesis package entry forbidden".into());
        }
        if metadata.is_dir() {
            copy_dir_recursive(&source_path, &target_path)?;
        } else if metadata.is_file() {
            fs::copy(&source_path, &target_path).map_err(|e| {
                format!(
                    "复制创世状态文件失败({} -> {}): {e}",
                    source_path.display(),
                    target_path.display()
                )
            })?;
        }
    }
    Ok(())
}

pub(crate) fn install_genesis_state_if_available(
    app: &AppHandle,
    base_path: &std::path::Path,
    mode: nodecontrol::mode::NodeMode,
) -> Result<(), String> {
    let country = base_path.join(CHAIN_ID);
    let _lease = crate::cli::private_ledger_lease(&country)?;
    let target_db = local_chain_db_dir(base_path, mode);
    if target_db.exists() {
        private::Directory::open(&target_db, false)?;
        if dir_has_entries(&target_db)? {
            return Ok(());
        }
        fs::remove_dir_all(&target_db)
            .map_err(|e| format!("清理空创世数据库目录失败({}): {e}", target_db.display()))?;
    }
    let Some(source_root) = genesis_state_source(app) else {
        return Ok(());
    };
    let source_db = source_root.join(CHAIN_ID).join(mode.directory());
    if !source_db.is_dir() {
        return Err(format!(
            "创世链状态包缺少数据库目录: {}",
            source_db.display()
        ));
    }
    private::Directory::open(&source_db, false)?;
    validate_genesis_state_manifest(&source_root)?;
    let target_chain_dir = base_path.join(CHAIN_ID);
    fs::create_dir_all(&target_chain_dir)
        .map_err(|e| format!("创建本地链目录失败({}): {e}", target_chain_dir.display()))?;

    // 只复制链数据库,不复制 keystore / network key。节点身份仍由本机生成和管理。 / Only copy the chain database, not keystore / network key. The node identity is still generated and managed by the local machine.
    let tmp_db = target_chain_dir.join(format!("{}.genesis-copying", mode.directory()));
    if tmp_db.exists() {
        fs::remove_dir_all(&tmp_db)
            .map_err(|e| format!("清理临时创世数据库目录失败({}): {e}", tmp_db.display()))?;
    }
    copy_dir_recursive(&source_db, &tmp_db)?;
    fs::rename(&tmp_db, &target_db).map_err(|e| {
        let _ = fs::remove_dir_all(&tmp_db);
        format!(
            "安装创世状态数据库失败({} -> {}): {e}",
            tmp_db.display(),
            target_db.display()
        )
    })?;

    let source_manifest = source_root.join("manifest.json");
    if source_manifest.is_file() {
        let target_manifest = target_chain_dir.join("genesis-state-manifest.json");
        fs::copy(&source_manifest, &target_manifest).map_err(|e| {
            format!(
                "复制创世状态包 manifest 失败({} -> {}): {e}",
                source_manifest.display(),
                target_manifest.display()
            )
        })?;
    }
    eprintln!(
        "[节点] 已从创世链状态包初始化本地链数据库: {}",
        source_root.display()
    );
    Ok(())
}

pub(crate) fn needs_local_chain_initialization(
    base_path: &std::path::Path,
    mode: nodecontrol::mode::NodeMode,
) -> Result<bool, String> {
    let target_db = local_chain_db_dir(base_path, mode);
    if !target_db.exists() {
        return Ok(true);
    }
    dir_has_entries(&target_db).map(|has_entries| !has_entries)
}

#[cfg(test)]
mod path_tests {
    use super::*;
    #[test]
    fn genesis_copy_never_follows_another_country_directory() {
        let root = PathBuf::from(std::env::var_os("CITIZENCHAIN_WORK_DIR").unwrap())
            .join(format!("genesis-link-test-{}", std::process::id()));
        let source = root.join("source");
        let other = root.join("other");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("key"), b"other-country secret fixture").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&other, source.join("linked")).unwrap();
        #[cfg(windows)]
        assert!(std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(source.join("linked"))
            .arg(&other)
            .status()
            .unwrap()
            .success());
        let target = root.join("target");
        assert!(copy_dir_recursive(&source, &target).is_err());
        assert!(!target.join("linked/key").exists());
        assert_eq!(
            fs::read(other.join("key")).unwrap(),
            b"other-country secret fixture"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
