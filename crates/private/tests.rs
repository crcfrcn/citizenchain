//! 在独占临时现场验收路径、文件与账本保留，不操作真实数据。 / Exercise paths, files and ledger retention in isolated temporary data.

use super::{
    country_dir, profile_root, write_bytes_atomic, write_secret_bytes_atomic, Directory,
    LedgerLease,
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test");
        fs::create_dir_all(&parent).unwrap();
        let path = parent.canonicalize().unwrap().join(format!(
            "private-{}-{:016x}",
            std::process::id(),
            rand::random::<u64>()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn national_profiles_are_direct_children_and_stay_isolated() {
    let root = std::path::Path::new("data");
    for profile in ["prod", "production", "release", " prod "] {
        let parent = profile_root(root.into(), Some(profile), true).unwrap();
        assert_eq!(
            country_dir(&parent, "citizenchain-cn").unwrap(),
            root.join("citizenchain-cn")
        );
    }
    for profile in ["dev", "development", "debug"] {
        let parent = profile_root(root.into(), Some(profile), false).unwrap();
        assert_eq!(
            country_dir(&parent, "citizenchain-cn").unwrap(),
            root.join("dev/citizenchain-cn")
        );
    }
    for profile in [None, Some(""), Some(" ")] {
        assert_eq!(profile_root(root.into(), profile, false).unwrap(), root);
        assert_eq!(
            profile_root(root.into(), profile, true).unwrap(),
            root.join("dev")
        );
    }
    assert!(profile_root(root.into(), Some("other"), false).is_err());
    assert_ne!(
        country_dir(root, "citizenchain-cn").unwrap(),
        country_dir(root, "citizenchain-us").unwrap()
    );
}

#[test]
fn country_paths_reject_parent_absolute_and_nested_components() {
    let root = Path::new("data");
    for id in [
        "",
        ".",
        "..",
        "../citizenchain-cn",
        "citizenchain-cn/full",
        "/citizenchain-cn",
    ] {
        assert!(country_dir(root, id).is_err(), "accepted {id}");
    }
    assert_eq!(
        country_dir(root, "citizenchain-cn").unwrap(),
        root.join("citizenchain-cn")
    );
}

#[test]
fn atomic_replacement_keeps_only_the_complete_latest_file() {
    let sandbox = Sandbox::new();
    let path = sandbox.path().join("state");
    write_bytes_atomic(&path, b"first complete value").unwrap();
    write_bytes_atomic(&path, b"second complete value").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"second complete value");
    assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 1);
}

#[test]
fn private_write_preserves_bytes_and_restricts_unix_permissions() {
    let sandbox = Sandbox::new();
    let path = sandbox.path().join("entry");
    // 仅使用普通测试标记，不包含真实密钥。 / Use a plain fixture marker, never real key material.
    write_secret_bytes_atomic(&path, b"fixture marker").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"fixture marker");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[test]
fn failed_atomic_replace_preserves_existing_directory_and_cleans_temporary_file() {
    let sandbox = Sandbox::new();
    let path = sandbox.path().join("existing");
    fs::create_dir(&path).unwrap();
    assert!(write_bytes_atomic(&path, b"replacement").is_err());
    assert!(path.is_dir());
    assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 1);
}

#[test]
fn exclusive_file_creation_and_missing_reads_use_the_owned_directory() {
    let sandbox = Sandbox::new();
    let directory = Directory::open(sandbox.path(), false).unwrap();
    assert!(directory.open_file("missing").unwrap().is_none());
    let mut file = directory.create_file("entry", true).unwrap();
    file.write_all(b"fixture").unwrap();
    drop(file);
    assert!(directory.create_file("entry", true).is_err());
    let file = directory.open_file("entry").unwrap().unwrap();
    assert_eq!(file.metadata().unwrap().len(), 7);
    assert!(directory.open_file("../entry").is_err());
}

#[test]
fn ledger_lease_excludes_other_owners_and_releases_without_replacing_lock_file() {
    let sandbox = Sandbox::new();
    let lease = LedgerLease::acquire(sandbox.path()).unwrap();
    assert!(LedgerLease::acquire(sandbox.path()).is_err());
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(sandbox.path().join(".node.lock"))
            .unwrap()
            .ino()
    };
    drop(lease);
    let next = LedgerLease::acquire(sandbox.path()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(
            fs::metadata(sandbox.path().join(".node.lock"))
                .unwrap()
                .ino(),
            inode
        );
    }
    drop(next);
}

#[test]
fn explicit_clear_removes_all_ledger_modes_and_preserves_wallet_keys_network_and_lock() {
    let sandbox = Sandbox::new();
    let lease = LedgerLease::acquire(sandbox.path()).unwrap();
    for name in ["full", "canon", "pruned", "keystore", "network"] {
        fs::create_dir(sandbox.path().join(name)).unwrap();
        fs::write(sandbox.path().join(name).join("marker"), b"fixture").unwrap();
    }
    fs::write(sandbox.path().join("wallet.json"), b"wallet fixture").unwrap();
    lease.directory.clear_ledger().unwrap();
    lease.directory.clear_ledger().unwrap();
    for name in ["full", "canon", "pruned"] {
        assert!(!sandbox.path().join(name).exists());
    }
    for name in ["keystore", "network"] {
        assert_eq!(
            fs::read(sandbox.path().join(name).join("marker")).unwrap(),
            b"fixture"
        );
    }
    assert_eq!(
        fs::read(sandbox.path().join("wallet.json")).unwrap(),
        b"wallet fixture"
    );
    assert!(sandbox.path().join(".node.lock").is_file());
    assert!(sandbox.path().is_dir());
}

#[cfg(unix)]
#[test]
fn directory_and_file_links_are_rejected_before_keystore_access() {
    use std::os::unix::fs::symlink;
    let sandbox = Sandbox::new();
    let real = sandbox.path().join("real");
    fs::create_dir(&real).unwrap();
    let alias = sandbox.path().join("alias");
    symlink(&real, &alias).unwrap();
    assert!(Directory::open(&alias, false).is_err());
    fs::write(real.join("entry"), b"fixture").unwrap();
    symlink(real.join("entry"), real.join("linked")).unwrap();
    let directory = Directory::open(&real, false).unwrap();
    assert!(directory.open_file("linked").is_err());
    assert!(directory.validate_files().is_err());
}

#[cfg(unix)]
#[test]
fn clear_rejects_linked_ledger_and_preserves_the_link_target() {
    use std::os::unix::fs::symlink;
    let sandbox = Sandbox::new();
    let country = sandbox.path().join("country");
    let target = sandbox.path().join("preserved");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("marker"), b"kept").unwrap();
    let directory = Directory::open(&country, true).unwrap();
    symlink(&target, country.join("full")).unwrap();
    assert!(directory.clear_ledger().is_err());
    assert_eq!(fs::read(target.join("marker")).unwrap(), b"kept");
    assert!(fs::symlink_metadata(country.join("full"))
        .unwrap()
        .file_type()
        .is_symlink());
}
