//! 验证安全目录权限及密钥轮换只清理准确旧钥。 / Verify the security directory permission and key rotation only clean up the exact old key.

use crate::keystore::ensure_directory_secure;
use crate::keystore::has_key_in_keystore;
use crate::keystore::read_key_from_keystore;
use crate::keystore::remove_key_from_keystore;
use crate::keystore::write_key_to_keystore;
use crate::keystore::write_key_to_keystore_preserving_others;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

fn unique_temp_dir(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|v| v.as_nanos())
        .unwrap_or(0);
    std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("node-keystore-{label}-{stamp}"))
}

#[test]
fn ensure_directory_secure_creates_path() {
    let path = unique_temp_dir("create")
        .join("chains")
        .join(primitives::core_const::CHAIN_ID)
        .join("keystore");
    ensure_directory_secure(&path).unwrap();
    assert!(path.is_dir());
    let _ = fs::remove_dir_all(path.ancestors().nth(3).unwrap());
}

#[cfg(unix)]
#[test]
fn ensure_directory_secure_sets_permissions_to_0700() {
    let path = unique_temp_dir("mode")
        .join("chains")
        .join(primitives::core_const::CHAIN_ID)
        .join("keystore");
    ensure_directory_secure(&path).unwrap();
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    let _ = fs::remove_dir_all(path.ancestors().nth(3).unwrap());
}

#[test]
fn grandpa_rotation_preserves_both_keys_then_removes_only_old_key() {
    let root = unique_temp_dir("grandpa-rotation");
    let keystore = root
        .join("chains")
        .join(primitives::core_const::CHAIN_ID)
        .join("keystore");
    ensure_directory_secure(&keystore).unwrap();
    let dirs = vec![keystore];
    let old_public_key = "11".repeat(32);
    let new_public_key = "22".repeat(32);

    write_key_to_keystore(&dirs, "6772616e", &old_public_key, "\"0xold\"\n").unwrap();
    write_key_to_keystore_preserving_others(&dirs, "6772616e", &new_public_key, "\"0xnew\"\n")
        .unwrap();
    assert!(has_key_in_keystore(&dirs, "6772616e", &old_public_key));
    assert!(has_key_in_keystore(&dirs, "6772616e", &new_public_key));
    assert_eq!(
        read_key_from_keystore(&dirs, "6772616e", &new_public_key).unwrap(),
        Some("\"0xnew\"\n".to_string())
    );

    remove_key_from_keystore(&dirs, "6772616e", &old_public_key).unwrap();
    assert!(!has_key_in_keystore(&dirs, "6772616e", &old_public_key));
    assert!(has_key_in_keystore(&dirs, "6772616e", &new_public_key));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn shared_namespace_rejects_parent_links_before_key_write() {
    let root = unique_temp_dir("country-link");
    let other = root.join("citizenchain-us");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("key"), b"other key").unwrap();
    let alias = root.join("citizenchain-cn");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&other, &alias).unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&alias)
        .arg(&other)
        .status()
        .unwrap()
        .success());
    assert!(private::Directory::open(&alias.join("keystore"), true).is_err());
    assert_eq!(fs::read(other.join("key")).unwrap(), b"other key");
    assert!(!other.join("keystore").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn private_file_reader_refuses_linked_keys_and_never_creates_missing_keys() {
    use std::io::Read;
    let root=unique_temp_dir("private-file-boundary");
    let directory=private::Directory::open(&root,true).unwrap();
    assert!(directory.open_file("missing").unwrap().is_none());
    assert!(!root.join("missing").exists());
    fs::write(root.join("other-key"),b"other private fixture").unwrap();
    #[cfg(unix)] std::os::unix::fs::symlink(root.join("other-key"),root.join("linked-key")).unwrap();
    #[cfg(windows)] std::os::windows::fs::symlink_file(root.join("other-key"),root.join("linked-key")).unwrap();
    assert!(directory.open_file("linked-key").is_err());
    assert_eq!(fs::read(root.join("other-key")).unwrap(),b"other private fixture");
    let mut file=directory.create_file("new-key",true).unwrap();
    use std::io::Write;file.write_all(b"new private fixture").unwrap();drop(file);
    let mut contents=String::new();directory.open_file("new-key").unwrap().unwrap().read_to_string(&mut contents).unwrap();
    assert_eq!(contents,"new private fixture");
    #[cfg(windows)] {
        let output=std::process::Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",
          "$acl=Get-Acl -LiteralPath $env:CITIZENCHAIN_TEST_ACL_FILE; if(-not $acl.AreAccessRulesProtected){exit 2}; $sid=[System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value; foreach($rule in $acl.Access){if($rule.IdentityReference.Translate([System.Security.Principal.SecurityIdentifier]).Value -ne $sid){exit 3}}"])
          .env("CITIZENCHAIN_TEST_ACL_FILE",root.join("new-key")).status().unwrap();
        assert!(output.success());
    }
    drop(directory);fs::remove_dir_all(root).unwrap();
}
