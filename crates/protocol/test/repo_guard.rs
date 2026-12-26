//! 验证源码扫描边界和协议文件归属。 / Verify scan boundaries and protocol file ownership.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repository_root() -> Result<PathBuf, Box<dyn Error>> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or("qr-protocol必须位于citizenchain/crates/protocol")?
        .to_path_buf())
}

// 纳入跟踪文件和未忽略的新文件，排除已删除路径。 / Include tracked and unignored new files, excluding deleted paths.
fn collect_files(
    repository: &Path,
    root: &Path,
    output: &mut Vec<PathBuf>,
) -> Result<(), Box<dyn Error>> {
    let repository = repository.canonicalize()?;
    let root = root.canonicalize()?;
    let scope = root.strip_prefix(&repository)?;
    let scope = if scope.as_os_str().is_empty() {
        Path::new(".")
    } else {
        scope
    };
    let listed = Command::new("git")
        .arg("-C")
        .arg(&repository)
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "--full-name",
            "-z",
            "--",
        ])
        .arg(scope)
        .output()?;
    if !listed.status.success() {
        return Err("读取Git跟踪源码清单失败".into());
    }
    let deleted = Command::new("git")
        .arg("-C")
        .arg(&repository)
        .args(["ls-files", "--deleted", "--full-name", "-z", "--"])
        .arg(scope)
        .output()?;
    if !deleted.status.success() {
        return Err("读取Git已删除源码清单失败".into());
    }
    let paths = String::from_utf8(listed.stdout)?;
    let deleted = String::from_utf8(deleted.stdout)?;
    let deleted = deleted
        .split('\0')
        .filter(|path| !path.is_empty())
        .collect::<BTreeSet<_>>();
    let paths = paths
        .split('\0')
        .filter(|path| !path.is_empty())
        .collect::<BTreeSet<_>>();
    for relative in paths {
        let path = repository.join(relative);
        if deleted.contains(relative) && !path.exists() {
            continue;
        }
        let actual = path.canonicalize()?;
        if !actual.starts_with(&root) || !actual.is_file() {
            return Err(format!("工作树源码缺失或路径越界：{}", path.display()).into());
        }
        output.push(path);
    }
    Ok(())
}

fn source_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|value| value.to_str()),
        Some(
            "c" | "cc"
                | "cpp"
                | "dart"
                | "h"
                | "hpp"
                | "java"
                | "js"
                | "json"
                | "kts"
                | "md"
                | "mjs"
                | "proto"
                | "py"
                | "rs"
                | "sh"
                | "sql"
                | "swift"
                | "toml"
                | "ts"
                | "tsx"
                | "yaml"
                | "yml"
        )
    )
}

// Git 扫描前拒绝仓库外路径。 / Reject out-of-repository paths before scanning Git.
#[test]
fn tracked_source_scope_rejects_repository_parent() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let mut files = Vec::new();
    assert!(collect_files(&root, root.parent().ok_or("仓库父目录缺失")?, &mut files).is_err());
    assert!(files.is_empty());
    Ok(())
}

// 用独立临时 Git 夹具测试扫描。 / Test scanning with an isolated temporary Git repository.
struct RepositoryFixture(PathBuf);
impl RepositoryFixture {
    fn new() -> Result<Self, Box<dyn Error>> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let work = PathBuf::from(
            std::env::var_os("CITIZENCHAIN_WORK_DIR").ok_or("仓库守卫回归缺少本轮工作目录")?,
        )
        .canonicalize()?;
        let root = work.join(format!(
            "repoguard-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root)?;
        Ok(Self(root))
    }

    fn git(&self, args: &[&str]) -> Result<(), Box<dyn Error>> {
        let result = Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .args(args)
            .output()?;
        if !result.status.success() {
            return Err("隔离Git夹具命令失败".into());
        }
        Ok(())
    }
}
impl Drop for RepositoryFixture {
    fn drop(&mut self) {
        let result = fs::remove_dir_all(&self.0);
        if let Err(error) = result {
            if !std::thread::panicking() {
                panic!("隔离Git夹具清理失败：{error}");
            }
        }
    }
}

#[test]
fn working_tree_scan_covers_unstaged_moves_and_new_sources() -> Result<(), Box<dyn Error>> {
    let fixture = RepositoryFixture::new()?;
    fixture.git(&["init", "--quiet"])?;
    fs::write(fixture.0.join(".gitignore"), "target/\nnode_modules/\n")?;
    fs::write(fixture.0.join("old.rs"), "fn source() {}")?;
    fixture.git(&["add", ".gitignore", "old.rs"])?;
    fs::rename(fixture.0.join("old.rs"), fixture.0.join("new.rs"))?;
    fs::write(fixture.0.join("added.ts"), "export const source = true;")?;
    for directory in ["target", "node_modules"] {
        fs::create_dir(fixture.0.join(directory))?;
        fs::write(fixture.0.join(directory).join("ignored.rs"), "ignored")?;
    }
    let mut files = Vec::new();
    collect_files(&fixture.0, &fixture.0, &mut files)?;
    let relative = files
        .iter()
        .map(|path| path.strip_prefix(&fixture.0).map(Path::to_path_buf))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        relative,
        [
            PathBuf::from(".gitignore"),
            PathBuf::from("added.ts"),
            PathBuf::from("new.rs")
        ]
    );
    Ok(())
}

#[test]
fn working_tree_scan_propagates_git_failure() -> Result<(), Box<dyn Error>> {
    let fixture = RepositoryFixture::new()?;
    fs::write(fixture.0.join(".git"), "gitdir: missing-directory\n")?;
    let mut files = Vec::new();
    assert!(collect_files(&fixture.0, &fixture.0, &mut files).is_err());
    assert!(files.is_empty());
    Ok(())
}

#[cfg(unix)]
#[test]
fn working_tree_scan_rejects_escaping_and_broken_links() -> Result<(), Box<dyn Error>> {
    use std::os::unix::fs::symlink;
    let fixture = RepositoryFixture::new()?;
    fixture.git(&["init", "--quiet"])?;
    let scope = fixture.0.join("source");
    fs::create_dir(&scope)?;
    fs::write(fixture.0.join("outside.rs"), "outside scan scope")?;
    let link = scope.join("link.rs");
    symlink(fixture.0.join("outside.rs"), &link)?;
    let mut files = Vec::new();
    assert!(collect_files(&fixture.0, &scope, &mut files).is_err());
    assert!(files.is_empty());
    fs::remove_file(&link)?;
    symlink(fixture.0.join("missing.rs"), &link)?;
    assert!(collect_files(&fixture.0, &scope, &mut files).is_err());
    assert!(files.is_empty());
    Ok(())
}

// 四端使用各自编译任务并传播错误。 / Each platform uses its own build job and propagates errors.
fn validate_workflow_stages(
    document: &serde_yaml::Value,
    platform: &str,
) -> Result<(), Box<dyn Error>> {
    let jobs = document["jobs"]
        .as_mapping()
        .ok_or("Workflow缺少jobs映射")?;
    let names = ["prepare", "build", "release", "cleanup"];
    let triggers = document["on"].as_mapping().ok_or("缺少触发声明")?;
    let call_inputs = &document["on"]["workflow_call"]["inputs"];
    let module_inputs = call_inputs.as_mapping().ok_or("模块复用入口缺少输入")?;
    let node_only = Some("${{ !inputs.module }}");
    let module_only = Some("${{ inputs.module }}");
    let cleanup = &document["jobs"]["cleanup"];
    let dependencies = cleanup["needs"].as_sequence().ok_or("清理缺少依赖")?;
    // 发布依赖版本准备和编译产物。 / Releases depend on version preparation and build artifacts.
    let release = &document["jobs"]["release"]["needs"];
    let release_connected = release
        .as_sequence()
        .ok_or("发布缺少依赖")?
        .iter()
        .map(serde_yaml::Value::as_str)
        .collect::<Vec<_>>()
        == vec![Some("prepare"), Some("build")];
    if triggers.len() != 2
        || !document["on"]["workflow_dispatch"].is_mapping()
        || module_inputs.len() != 3
        || ["module", "version", "version_owner"].iter().any(|key| {
            let input = &call_inputs[*key];
            input["type"].as_str() != Some("string") || input["required"].as_bool() != Some(true)
        })
    {
        return Err("节点四端必须支持整包手动触发及明确模块、版本和候选归属的复用入口".into());
    }
    if jobs.len() != names.len() || names.iter().any(|name| !document["jobs"][*name].is_mapping())
        || jobs.keys().last().and_then(serde_yaml::Value::as_str) != Some("cleanup")
        || document["jobs"]["build"]["needs"].as_str() != Some("prepare")
        || document["jobs"]["build"]["env"]["PLATFORM"].as_str() != Some(platform)
        || !release_connected
        || document["jobs"]["release"]["if"].as_str() != node_only
        || dependencies.iter().map(serde_yaml::Value::as_str).collect::<Vec<_>>()
            != vec![Some("prepare"), Some("build"), Some("release")]
        || cleanup["if"].as_str() != Some("${{ always() && !inputs.module && github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main' }}")
        || !(cleanup["continue-on-error"].is_null() || cleanup["continue-on-error"].as_bool() == Some(false))
        || cleanup["permissions"]["actions"].as_str() != Some("write")
        || cleanup["permissions"]["contents"].as_str() != Some("write")
    {
        return Err("节点四端必须在同一原Run中执行准备、编译、发布及末尾清理".into());
    }
    let command = format!("node scripts/build.mjs {platform}");
    let validate_module = concat!(
        r#"node --input-type=module -e 'import {validateModuleArtifact} from "./scripts/build.mjs"; "#,
        r#"validateModuleArtifact(process.argv[1],process.env.MODULE_ID,process.env.PLATFORM,process.env.MODULE_VERSION);' "$artifact/$directory""#,
    );
    let mut node_builds = 0;
    let mut module_builds = 0;
    let mut cleanup_script = false;
    for name in names {
        let steps = document["jobs"][name]["steps"]
            .as_sequence()
            .ok_or("Job缺少步骤")?;
        for step in steps {
            let run = step["run"].as_str().unwrap_or("");
            let script = step["with"]["script"].as_str().unwrap_or("");
            if script.contains("scripts/build.mjs") {
                return Err("编译入口必须在build Job的独立命令中声明".into());
            }
            let condition = step["if"].as_str();
            for line in run.lines().map(str::trim).filter(|line| line.contains("scripts/build.mjs")) {
                if name != "build" {
                    return Err("只有build Job可调用本平台编译入口".into());
                }
                match line {
                    line if line == command && condition == node_only => node_builds += 1,
                    r#"node scripts/build.mjs "$PLATFORM" "$MODULE_ID""# if condition == module_only => {
                        module_builds += 1;
                    }
                    line if line == validate_module && condition == module_only => {}
                    r#"node scripts/build.mjs sign-module "$bundle""#
                        if platform == "macos" && condition == module_only => {}
                    r#"node scripts/build.mjs postgres macos >> "$GITHUB_ENV""# if platform == "macos" => {},
                    _ => return Err("编译入口与整包或模块运行条件不匹配".into()),
                }
            }
            if name == "cleanup" {
                if !(step["continue-on-error"].is_null()
                    || step["continue-on-error"].as_bool() == Some(false))
                    || [
                        "createDispatchEvent",
                        "createWorkflowDispatch",
                        "dispatches",
                        "/rerun",
                        "reRunWorkflow",
                        "reRunJob",
                        "reRunFailedJobs",
                        "/cancel",
                        "cancelWorkflowRun",
                        "forceCancelWorkflowRun",
                    ]
                    .iter()
                    .any(|value| run.contains(value) || script.contains(value))
                {
                    return Err("清理不能派发、重跑、取消或忽略失败".into());
                }
                cleanup_script |= script.contains("run.status==='completed'")
                    && script.contains("deleteWorkflowRun")
                    && !script.contains("nativeCleanupPlan");
            }
        }
    }
    if node_builds != 1 || module_builds != 1 || !cleanup_script {
        return Err("编译或真实清理入口缺失".into());
    }
    Ok(())
}

// 逐平台检查产品自身的编译入口。 / Check each platform’s own build entry point.
fn validate_workflow(document: &serde_yaml::Value, platform: &str) -> Result<(), Box<dyn Error>> {
    validate_workflow_stages(document, platform)?;
    let names = ["prepare", "build", "release", "cleanup"];
    for name in names {
        for step in document["jobs"][name]["steps"]
            .as_sequence()
            .ok_or("Job缺少步骤")?
        {
            let script = step["with"]["script"].as_str().unwrap_or("");
            if [
                "cfg.assertRelease",
                "cfg.nativeCleanupPlan",
                "cfg.cleanupNativeRuns",
            ]
            .iter()
            .any(|value| script.contains(value))
            {
                return Err("GitHub任务不能转调配置或编译文件中的流程函数".into());
            }
        }
    }
    Ok(())
}

#[test]
fn github_platform_workflows_keep_product_owned_stages() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let workflow_root = root.join(".github/workflows");
    let entries = fs::read_dir(&workflow_root)
        .map_err(|error| format!("读取CitizenChain Workflow目录失败：{error}"))?
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect::<Vec<_>>();
    // 检查节点四端工作流。 / Check the four node platform workflows.
    let entries = entries
        .into_iter()
        .filter(|name| {
            ["macos.yml", "windows.yml", "linuxarm.yml", "linuxamd.yml"].contains(&name.as_str())
        })
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 4);
    let forbidden = [
        ["TATA", "_CONSOLE"].concat(),
        ["Tata", "Console"].concat(),
        ["tata", "console"].concat(),
        [".tata", "-flow"].concat(),
        [".publish", "'"].concat(),
    ];
    let mut native_cleanup: Option<String> = None;
    for entry in entries {
        assert!(entry.ends_with(".yml") && entry != "repository.yml");
        let workflow = fs::read_to_string(workflow_root.join(&entry))
            .map_err(|error| format!("读取CitizenChain Workflow失败：{error}"))?;
        for value in &forbidden {
            assert!(
                !workflow.contains(value.as_str()),
                "Workflow包含禁止边界：{value}"
            );
        }
        let platform = match entry.as_str() {
            "macos.yml" => "macos",
            "windows.yml" => "windows",
            "linuxarm.yml" => "linux-arm",
            "linuxamd.yml" => "linux-amd",
            _ => return Err("出现未声明平台Workflow".into()),
        };
        let document: serde_yaml::Value = serde_yaml::from_str(&workflow)?;
        validate_workflow(&document, platform)?;
        {
            let steps = document["jobs"]["cleanup"]["steps"]
                .as_sequence()
                .ok_or("清理缺少步骤")?;
            let script = steps
                .last()
                .and_then(|step| step["with"]["script"].as_str())
                .ok_or("清理缺少正文")?;
            if let Some(expected) = &native_cleanup {
                assert_eq!(script, expected, "四端清理正文必须相同");
            } else {
                native_cleanup = Some(script.to_string());
            }
            let mut detached = document.clone();
            detached["on"]
                .as_mapping_mut()
                .ok_or("缺少触发映射")?
                .insert(
                    serde_yaml::Value::String("repository_dispatch".into()),
                    serde_yaml::Value::Mapping(Default::default()),
                );
            assert!(validate_workflow(&detached, platform).is_err());
            let mut optional_module = document.clone();
            optional_module["on"]["workflow_call"]["inputs"]["module"]["required"] =
                serde_yaml::Value::Bool(false);
            assert!(validate_workflow(&optional_module, platform).is_err());

            let mut cleanup_for_modules = document.clone();
            cleanup_for_modules["jobs"]["cleanup"]["if"] = serde_yaml::Value::String(
                "${{ always() && github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main' }}".into(),
            );
            assert!(validate_workflow(&cleanup_for_modules, platform).is_err());
            // 清理阶段使用 always 条件。 / Cleanup uses the always condition.
            let mut cancelled = document.clone();
            cancelled["jobs"]["cleanup"]["if"] = serde_yaml::Value::String(
                "${{ !cancelled() && !inputs.module && github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main' }}".into(),
            );
            assert!(validate_workflow(&cancelled, platform).is_err());
            let mut ignored = document.clone();
            ignored["jobs"]["cleanup"]["continue-on-error"] = serde_yaml::Value::Bool(true);
            assert!(validate_workflow(&ignored, platform).is_err());
            let mut missing_need = document.clone();
            missing_need["jobs"]["cleanup"]["needs"] =
                serde_yaml::Value::Sequence(vec![serde_yaml::Value::String("build".into())]);
            assert!(validate_workflow(&missing_need, platform).is_err());
            // 发布须同时依赖准备和编译。 / Release must depend on both preparation and build.
            for missing in ["prepare", "build"] {
                let mut missing_release_need = document.clone();
                missing_release_need["jobs"]["release"]["needs"]
                    .as_sequence_mut()
                    .ok_or("发布缺少依赖序列")?
                    .retain(|value| value.as_str() != Some(missing));
                assert!(
                    validate_workflow(&missing_release_need, platform).is_err(),
                    "{platform}发布缺少{missing}依赖必须拒绝"
                );
            }
        }
        // 拒绝缺阶段、绕过编译和收尾误编译。 / Reject missing stages, skipped builds, and builds during cleanup.
        let mut missing = document.clone();
        missing["jobs"]
            .as_mapping_mut()
            .ok_or("缺少jobs映射")?
            .remove(serde_yaml::Value::String("build".into()));
        assert!(validate_workflow(&missing, platform).is_err());
        let mut bypass = document.clone();
        bypass["jobs"]["release"]["needs"] = serde_yaml::Value::String("prepare".into());
        assert!(validate_workflow(&bypass, platform).is_err());
        let mut unguarded_module = document.clone();
        let module_step = unguarded_module["jobs"]["build"]["steps"]
            .as_sequence_mut()
            .ok_or("缺少build步骤")?
            .iter_mut()
            .find(|step| step["run"].as_str().unwrap_or_default().lines().any(|line| {
                line.trim() == r#"node scripts/build.mjs "$PLATFORM" "$MODULE_ID""#
            }))
            .ok_or("缺少模块编译步骤")?;
        module_step["if"] = serde_yaml::Value::Null;
        assert!(validate_workflow(&unguarded_module, platform).is_err());
        let mut recompile = document.clone();
        let cleanup_name = "cleanup";
        recompile["jobs"][cleanup_name]["steps"][0]["run"] =
            serde_yaml::Value::String(format!("node scripts/build.mjs {platform}"));
        assert!(validate_workflow(&recompile, platform).is_err());
        if platform == "macos" {
            let mut resource_only = document.clone();
            resource_only["jobs"]["build"]["steps"]
                .as_sequence_mut()
                .ok_or("缺少build步骤")?
                .retain(|step| {
                    !step["run"]
                        .as_str()
                        .unwrap_or("")
                        .lines()
                        .any(|line| line.trim() == "node scripts/build.mjs macos")
                });
            assert!(
                validate_workflow(&resource_only, platform).is_err(),
                "资源准备不能代替产品编译"
            );
            let mut misplaced = document.clone();
            misplaced["jobs"]["release"]["steps"][0]["run"] = serde_yaml::Value::String(
                "node scripts/build.mjs postgres macos >> \"$GITHUB_ENV\"".into(),
            );
            assert!(
                validate_workflow(&misplaced, platform).is_err(),
                "发布阶段不能借资源准备调用编译入口"
            );
        }
    }
    Ok(())
}

#[test]
fn product_sources_do_not_depend_on_the_control_program() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let protected_runtime = root.join("runtime");
    let forbidden = [
        ["TATA", "_CONSOLE"].concat(),
        ["Tata", "Console"].concat(),
        ["tata", "console"].concat(),
        [".tata", "-flow"].concat(),
    ];
    let mut files = Vec::new();
    collect_files(&root, &root, &mut files)?;
    let mut violations = Vec::new();
    for path in files {
        // 依赖扫描只检查源码。 / Scan dependencies in source files only.
        if path.starts_with(&protected_runtime)
            || path == root.join("crates/protocol/test/repo_guard.rs")
            || path.extension().and_then(|value| value.to_str()) == Some("md")
            || !source_file(&path)
        {
            continue;
        }
        let source = fs::read_to_string(&path)
            .map_err(|error| format!("读取跟踪源码失败 {}：{error}", path.display()))?;
        for value in &forbidden {
            if source.contains(value) {
                violations.push(format!("{}: {value}", path.display()));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "产品源码仍依赖控制程序：\n{}",
        violations.join("\n")
    );
    Ok(())
}

#[test]
fn product_flow_directories_have_one_final_name() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    assert!(root.join("scripts").is_dir(), "CitizenChain缺少scripts目录");
    for forbidden in ["pipeline", "pipeline-support", "packaging"] {
        assert!(
            !root.join(forbidden).exists(),
            "仓库根保留禁止流程目录：{forbidden}"
        );
    }
    Ok(())
}

#[test]
fn runtime_upgrade_implementation_is_not_in_product() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let mut files = Vec::new();
    collect_files(&root, &root, &mut files)?;
    for name in [
        "build_request.mjs",
        "fetch_wasm.mjs",
        "submit_request.mjs",
        "tx_common.mjs",
    ] {
        assert!(
            files
                .iter()
                .all(|path| path.file_name().and_then(|value| value.to_str()) != Some(name)),
            "CitizenChain产品目录禁止保存Runtime开发升级实现：{name}"
        );
    }
    Ok(())
}

#[test]
fn only_qr_v1_is_versioned() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let mut files = Vec::new();
    collect_files(&root, &root, &mut files)?;
    let prefix = ["QR", "_V"].concat();
    let mut violations = Vec::new();
    for path in files {
        if !source_file(&path) {
            continue;
        }
        let source = fs::read_to_string(&path)
            .map_err(|error| format!("读取跟踪源码失败 {}：{error}", path.display()))?;
        for token in
            source.split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        {
            if token.starts_with(&prefix) && token != "QR_V1" {
                violations.push(format!("{}: {token}", path.display()));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "发现禁止协议版本：\n{}",
        violations.join("\n")
    );
    Ok(())
}
