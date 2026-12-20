//! 验证构建目录边界、资源复用和macOS签名归档完整性。 / Verify the integrity of building directory boundaries, resource reuse and macOS signature archiving.

use super::{comparison_path, local_build_work, module_build_work, path_within, same_path};
use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
#[test]
fn ticket_php_resources_can_be_overwritten_in_the_same_build_directory() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("repository root");
    let node = std::env::var_os("NODE").expect("须使用声明的Node");
    let result = std::process::Command::new(node)
        .args(["--input-type=module", "-e", r#"
import {strict as assert} from 'node:assert';
import {chmodSync, closeSync, copyFileSync, cpSync, mkdirSync, mkdtempSync, openSync, readFileSync, realpathSync, rmSync, statSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join} from 'node:path';
import {prepareTicketPhp} from './scripts/build.mjs';

const work = realpathSync(mkdtempSync(join(tmpdir(), 'ticket-php-')));
try {
  const input = join(work, 'input');
  const resources = join(work, 'resources');
  const target = join(work, 'cargo-target');
  const release = join(target, 'release');
  const bundle = join(release, 'bundle/macos/公民链.app/Contents/Resources');
  const bin = directory => join(directory, 'onapp-bin/modules/tuyuticket/runtime/php/bin');
  const names = ['php', 'php-cgi'];
  const mode = file => statSync(file).mode & 0o777;

  for (const path of [input, bin(resources), bin(release), bin(bundle)]) mkdirSync(path, {recursive: true});
  for (const directory of [release, bundle]) {
    for (const name of names) writeFileSync(join(bin(directory), name), 'old', {mode: 0o555});
  }
  const unrelated = join(bin(release), 'other');
  writeFileSync(unrelated, 'unchanged', {mode: 0o444});

  for (const round of [1, 2]) {
    for (const name of names) {
      const source = join(input, name);
      if (round === 2) chmodSync(source, 0o755);
      writeFileSync(source, `${name}:${round}`);
      chmodSync(source, 0o555);
      cpSync(source, join(bin(resources), name));
      assert.equal(mode(join(bin(resources), name)), 0o555);
    }
    prepareTicketPhp(resources, target, '公民链');
    for (const name of names) {
      const source = join(bin(resources), name);
      assert.equal(mode(source), 0o755);
      for (const directory of [release, bundle]) {
        const file = join(bin(directory), name);
        closeSync(openSync(file, 'r+'));
        copyFileSync(source, file);
        assert.equal(mode(file), 0o755);
        assert.equal(readFileSync(file, 'utf8'), `${name}:${round}`);
      }
      assert.equal(mode(join(input, name)), 0o555);
    }
    assert.equal(mode(unrelated), 0o444);
    assert.equal(readFileSync(unrelated, 'utf8'), 'unchanged');
  }
} finally {
  rmSync(work, {recursive: true, force: true});
}
"#])
        .current_dir(root)
        .output()
        .expect("运行票务 PHP 重复打包回归");
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
}

#[test]
fn native_workflows_keep_the_checkout_and_package_contract() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repository root");
    for (workflow, platform) in [
        ("macos", "macos"),
        ("windows", "windows"),
        ("linuxamd", "linux-amd"),
        ("linuxarm", "linux-arm"),
        ("wasm", "wasm"),
    ] {
        let contents =
            std::fs::read_to_string(root.join(format!(".github/workflows/{workflow}.yml")))
                .unwrap();
        assert!(!contents.contains("release.mjs"));
        assert!(contents.contains("refs/heads/main") && contents.contains("github.sha"));
        assert!(contents.contains("upload-artifact@") && contents.contains("download-artifact@"));
        assert!(
            contents.contains("createHash('sha256')")
                && contents.contains("ref.object.sha!==context.sha")
        );
        if platform == "wasm" {
            assert!(contents.contains("node scripts/runtime.mjs build"));
            assert!(!contents.contains("inputs.source_sha"));
        } else {
            assert!(contents.contains(&format!("node scripts/build.mjs {platform}")));
        }
    }
    let mac = std::fs::read_to_string(root.join(".github/workflows/macos.yml")).unwrap();
    assert!(mac.contains("codesign --verify --deep --strict") && mac.contains("ditto -x -k"));
    let node = std::fs::read_to_string(root.join("scripts/build.mjs")).unwrap();
    assert!(node.contains("libraries/postgresql-19.0"));
    assert!(node.contains("install_name_tool"));
    assert!(node.contains("local-darwin"));
    assert!(!node.contains("TATA_COMPILE"));
    let node = std::env::var_os("NODE").unwrap_or_else(|| "node".into());
    for file in ["build", "runtime", "onstate"] {
        assert!(std::process::Command::new(&node)
            .arg("--check")
            .arg(root.join(format!("scripts/{file}.mjs")))
            .status()
            .unwrap()
            .success());
    }
    // 验收实际标识规则，不用源文件行数代替行为验证。 / Verify actual identifiers rather than source line counts.
    let output = std::process::Command::new(&node).args(["--input-type=module", "-e",
        "const {applicationIdentifier}=await import(process.argv[1]);console.log(JSON.stringify(['macos','windows','linux-arm','linux-amd'].map(applicationIdentifier)));"])
        .arg(root.join("scripts/config.mjs")).output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        serde_json::from_slice::<Vec<String>>(&output.stdout).unwrap(),
        [
            "macOS.citizenchain",
            "Windows.citizenchain",
            "LinuxARM.citizenchain",
            "LinuxAMD.citizenchain"
        ]
    );
}

#[test]
fn software_display_names_are_independent_of_the_national_network() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("node/tauri.conf.json")).unwrap()).unwrap();
    assert_eq!(config["productName"], "公民链");
    assert_eq!(config["app"]["windows"][0]["title"], "公民链");
    let node = std::env::var("NODE").expect("须使用声明的Node");
    let output=std::process::Command::new(node).args(["--input-type=module","-e","const {product,bundleName}=await import(process.argv[1]);console.log(JSON.stringify({title:product.title,bundles:['macos','windows','linux-arm','linux-amd'].map(bundleName),outputs:Object.entries(product.platforms).filter(([k])=>k!=='wasm').map(([,v])=>v.output)}));"]).arg(root.join("scripts/config.mjs")).output().unwrap();
    assert!(output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["title"], "公民链");
    assert_eq!(
        value["outputs"],
        serde_json::json!(["公民链.app", "公民链.exe", "公民链.deb", "公民链.deb"])
    );
    assert_eq!(
        value["bundles"],
        serde_json::json!(["公民链", "公民链", "citizenchain", "citizenchain"])
    );
    assert!(std::fs::read_to_string(root.join("scripts/build.mjs"))
        .unwrap()
        .contains("productName:bundleName(platform)"));
    let desktop =
        std::fs::read_to_string(root.join("node/desktop/installer/linux.desktop")).unwrap();
    assert!(desktop.lines().any(|line| line == "Name=公民链"));
    let windows = std::fs::read_to_string(root.join("node/desktop/installer/windows.nsi")).unwrap();
    assert!(windows.contains("\"DisplayName\" \"${PRODUCTNAME}\""));
    assert!(windows.contains("!define MULTIUSER_INSTALLMODE_INSTDIR \"${INTERNALNAME}\""));
}

#[test]
fn comparison_keeps_directory_boundaries_and_different_targets() {
    let root = PathBuf::from(if cfg!(windows) {
        r"C:\repo\target\build\windows"
    } else {
        "/repo/target/build/windows"
    });
    assert!(path_within(&root.join("work/out"), &root));
    assert!(!path_within(
        &root.with_file_name("windows-other").join("out"),
        &root
    ));
    assert!(!same_path(&root.join("work/../out"), &root.join("out")));
    assert!(!same_path(&root.join("link/out"), &root.join("real/out")));
}

#[test]
fn local_macos_work_is_limited_to_the_compiler_generated_directory() {
    let root = PathBuf::from(if cfg!(windows) { r"C:\repo" } else { "/repo" });
    let build = root.join("target/build");
    assert!(local_build_work(
        &root,
        &build.join("local-Abc123"),
        "macos"
    ));
    assert!(!local_build_work(
        &root,
        &build.join("local-Abc123"),
        "windows"
    ));
    assert!(!local_build_work(
        &root,
        &build.join("local-Abc123/nested"),
        "macos"
    ));
    assert!(!local_build_work(
        &root,
        &root.join("target/build-other/local-Abc123"),
        "macos"
    ));
    for name in [
        "local-",
        "local-short",
        "local-toolong",
        "local-中文汉字",
        "other-Abc123",
    ] {
        assert!(!local_build_work(&root, &build.join(name), "macos"));
    }
}

#[cfg(windows)]
#[test]
fn windows_disk_and_unc_prefixes_compare_without_relaxing_ownership() {
    assert!(same_path(
        Path::new(r"C:\repo\target\out"),
        Path::new(r"\\?\C:\repo\target\out")
    ));
    assert!(same_path(
        Path::new(r"c:\repo\target\out"),
        Path::new(r"\\?\C:\repo\target\out")
    ));
    assert!(same_path(
        Path::new(r"\\server\share\repo\out"),
        Path::new(r"\\?\UNC\server\share\repo\out")
    ));
    assert!(path_within(
        Path::new(r"\\?\C:\repo\target\out"),
        Path::new(r"C:\repo\target")
    ));
    assert!(!same_path(
        Path::new(r"D:\repo\out"),
        Path::new(r"\\?\C:\repo\out")
    ));
    assert!(!same_path(
        Path::new(r"C:\repo\out"),
        Path::new(r"\\.\C:\repo\out")
    ));
    assert!(!path_within(
        Path::new(r"\\?\C:\repo\target-other\out"),
        Path::new(r"C:\repo\target")
    ));
    assert!(!same_path(
        Path::new(r"C:\repo\link\out"),
        Path::new(r"\\?\C:\repo\real\out")
    ));
    assert!(!Path::new(r"C:repo\out").is_absolute());
}

#[cfg(windows)]
#[test]
fn windows_comparison_preserves_native_path_code_units() {
    use std::os::windows::ffi::OsStringExt;
    let raw = [67, 58, 92, 0xd800];
    let mut extended = vec![92, 92, 63, 92];
    extended.extend_from_slice(&raw);
    let plain = PathBuf::from(std::ffi::OsString::from_wide(&raw));
    let extended = PathBuf::from(std::ffi::OsString::from_wide(&extended));
    let other = PathBuf::from(std::ffi::OsString::from_wide(&[67, 58, 92, 0xd801]));
    assert!(same_path(&plain, &extended));
    assert!(!same_path(&plain, &other));
}

#[cfg(not(windows))]
#[test]
fn non_windows_paths_keep_the_original_representation() {
    let path = Path::new(r"\\?\C:\repo\out");
    assert_eq!(comparison_path(path), path);
    assert!(!same_path(path, Path::new(r"C:\repo\out")));
}


#[test]
fn only_registered_modules_can_use_platform_build_directories() {
    let project = Path::new("/project/citizenchain");
    for platform in ["macos", "windows", "linux-arm", "linux-amd"] {
        let work = project.join("target/build").join(platform);
        assert!(module_build_work(project, &work.join("onstate"), platform));
        assert!(module_build_work(project, &work.join("tuyufood"), platform));
        assert!(!module_build_work(project, &work.join("user-code"), platform));
        assert!(!module_build_work(project, &work.join("tuyufood/other"), platform));
        assert!(!module_build_work(project, &work.join("tuyufood"), "wasm"));
    }
}

#[test]
fn module_release_workflow_requires_all_four_platforms() {
    let workflow = include_str!("../../../.github/workflows/modules.yml");
    assert!(workflow.contains("needs: [version, macos, windows, linuxarm, linuxamd]"));
    assert!(workflow.contains("refs/heads/main"));
    assert!(workflow.contains("ref/tags") && workflow.contains("sha256sum"));
    for target in ["macos", "windows", "linux-arm", "linux-amd"] {
        assert!(workflow.contains(target));
    }
}
