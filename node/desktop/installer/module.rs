//! 查验模块的正式版本并准备独立更新包。节点通过现有模块宿主应用候选包。

use crate::update::{
    automation_proof, finish_download, github_json, github_tag_path, installer_url,
    release_download_url, update_target, version_parts,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::Duration,
};
use tauri::{AppHandle, Manager, ipc::Channel};

const WORKFLOW: &str = ".github/workflows/modules.yml";
const REPOSITORY: &str = "crcfrcn/citizenchain";
const MAX_PACKAGE: u64 = 8 * 1024 * 1024 * 1024;
const LEDGER_PREFIX: &str = "CitizenChain module versions v1\n";

fn group(id: &str) -> Option<&'static str> {
    match id {
        // 链上中国独立模块由宿主校验各自的包、程序和前端资源。
        "onstate" | "citizenpay" | "registry" | "legislation" | "judicial" | "courtyard"
        | "nrc" | "prc" | "prb" => Some("onstate"),
        "onapp" | "personal" | "private" | "offbank" | "tuyufood" | "tuyuhotel" | "tuyuticket" | "tuyutour"
        | "tuyufactory" => Some("onapp"),
        _ => None,
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Module {
    pub id: String,
    pub group: String,
    pub title: String,
    pub version: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Catalog {
    bundle_id: String,
    modules: Vec<Module>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub id: String,
    pub version: String,
    pub target: String,
    pub interface: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: &'static str,
    pub downloaded: u64,
    pub total: u64,
}

#[derive(Clone, Debug)]
struct Release {
    version: String,
    url: reqwest::Url,
    digest: [u8; 32],
    size: u64,
    run: u64,
    attempt: u64,
    commit: String,
    tag: String,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn valid_selection(value: &str) -> bool {
    value.split_once('-').is_some_and(|(version, ticket)| {
        version_parts(version).is_ok()
            && ticket.len() == 32
            && ticket.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

pub fn package_name(id: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("{id}.app")
    } else {
        id.to_owned()
    }
}

pub fn program(path: &Path, name: &str) -> PathBuf {
    let bin = if cfg!(target_os = "macos") {
        "MacOS"
    } else {
        "bin"
    };
    path.join("Contents")
        .join(bin)
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

pub fn resources(path: &Path) -> PathBuf {
    path.join("Contents/Resources")
}

impl Package {
    pub fn read(path: &Path, id: &str) -> Result<Self, String> {
        let resources = resources(path);
        let text = nodedesktop::security::read_text(&resources.join("module.json"))?
            .ok_or("缺少模块安装清单")?;
        let value: Self = serde_json::from_str(&text).map_err(|_| "模块安装清单无效")?;
        if value.id != id || value.target != update_target()?.0 || value.interface != 2 {
            return Err("模块安装包与当前节点不兼容".into());
        }
        version_parts(&value.version)?;
        let name = match group(id) {
            Some("onapp") => "onapp".into(),
            Some("onstate") if id == "onstate" => id.to_owned(),
            Some("onstate") => format!("onstate-{id}"),
            _ => return Err("未知模块安装清单".into()),
        };
        if !program(path, &name)
            .symlink_metadata()
            .is_ok_and(|meta| meta.is_file())
        {
            return Err("模块可执行文件缺失".into());
        }
        Ok(value)
    }
}

fn read_catalog(app: &AppHandle) -> Result<Catalog, String> {
    let path = app
        .path()
        .resource_dir()
        .map_err(|error| error.to_string())?
        .join("modules.json");
    let text = nodedesktop::security::read_text(&path)?.ok_or("缺少模块版本目录")?;
    let catalog: Catalog = serde_json::from_str(&text).map_err(|_| "模块版本目录无效")?;
    if catalog.bundle_id.len() != 32 || !catalog.bundle_id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("整包标识无效".into());
    }
    let mut ids = BTreeSet::new();
    if catalog.modules.iter().any(|entry| {
        !valid_id(&entry.id)
            || !ids.insert(&entry.id)
            || group(&entry.id) != Some(entry.group.as_str())
            || version_parts(&entry.version).is_err()
    }) {
        return Err("模块版本目录与交付声明不符".into());
    }
    Ok(catalog)
}

pub fn catalog(app: &AppHandle) -> Result<Vec<Module>, String> {
    Ok(read_catalog(app)?.modules)
}

pub fn bundle_id(app: &AppHandle) -> Result<String, String> {
    Ok(read_catalog(app)?.bundle_id)
}

pub fn activate(app: &AppHandle, root: &Path, selection: &str) -> Result<(), String> {
    let bundle_id = bundle_id(app)?;
    nodedesktop::security::write_text_atomic(&root.join("current"), &format!("{bundle_id} {selection}"))
}

pub fn directory(app: &AppHandle, item: &Module) -> Result<PathBuf, String> {
    Ok(nodedesktop::security::national_data_dir(app)?
        .join(&item.group)
        .join("packages")
        .join(&item.id))
}

/// 独立候选只在明确启用它的整包下有效。
pub fn active(root: &Path, bundle_id: &str) -> Result<Option<String>, String> {
    if !root.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let Some(value) = nodedesktop::security::read_text(&root.join("current"))? else {
        return Ok(None);
    };
    let Some((owner, selection)) = value.trim().split_once(' ') else { return Ok(None); };
    if owner != bundle_id { return Ok(None); }
    if !valid_selection(selection) {
        return Err("模块当前版本记录无效".into());
    }
    Ok(Some(selection.to_owned()))
}

/// 核验当前整包已启用的独立包。
pub fn active_package(root: &Path, id: &str, bundle_id: &str) -> Result<Option<(String, PathBuf)>, String> {
    let Some(selection) = active(root, bundle_id)? else { return Ok(None); };
    let (version, _) = selection.split_once('-').ok_or("模块当前版本记录无效")?;
    let path = candidate(root, id, &selection)?;
    Ok(Some((version.to_owned(), path)))
}

pub fn candidate(root: &Path, id: &str, selection: &str) -> Result<PathBuf, String> {
    if !valid_id(id) || !valid_selection(selection) {
        return Err("模块候选标识无效".into());
    }
    let path = root.join("versions").join(selection).join(package_name(id));
    let package = Package::read(&path, id)?;
    if selection.split_once('-').map(|parts| parts.0) != Some(package.version.as_str()) {
        return Err("模块候选版本与目录不一致".into());
    }
    verify_signature(&path, id)?;
    Ok(path)
}

/// 按当前平台校验原生包的签名要求。GitHub 附件已另行绑定发布摘要。
pub fn verify_signature(path: &Path, id: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let requirement = format!(
            r#"-R=identifier "macOS.citizenchain.{id}" and anchor apple generic and certificate leaf[subject.OU] = "MHYMVRN6FC""#
        );
        let status = std::process::Command::new("/usr/bin/codesign")
            .args([
                "--verify",
                "--deep",
                "--strict",
                "--all-architectures",
                &requirement,
            ])
            .arg(path)
            .status()
            .map_err(|error| error.to_string())?;
        if !status.success() {
            return Err("模块签名无效".into());
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (path, id);
    Ok(())
}

fn release_candidate(release: &Value, item: &Module, target: &str) -> Option<Release> {
    if release["draft"] != false || release["prerelease"] != false {
        return None;
    }
    let proof = automation_proof(release)?;
    let version = proof["version"].as_str()?;
    version_parts(version).ok()?;
    if version == item.version {
        return None;
    }
    let tag = release["tag_name"].as_str()?;
    if tag != format!("{}·全平台·v{version}", item.title)
        || proof["schema"] != 2
        || proof["tag"] != tag
        || proof["module_id"] != item.id
        || proof["repository"] != REPOSITORY
        || proof["workflow"] != WORKFLOW
        || proof["interface"] != 2
    {
        return None;
    }
    let mut assets = proof["assets"]
        .as_array()?
        .iter()
        .filter(|asset| asset["target"] == target);
    let proof_asset = assets.next()?;
    if assets.next().is_some() {
        return None;
    }
    let name = format!("{}-{target}-v{version}.tar.gz", item.id);
    let url = installer_url(tag, &name).ok()?;
    let mut uploaded = release["assets"]
        .as_array()?
        .iter()
        .filter(|asset| asset["name"] == name);
    let asset = uploaded.next()?;
    let hash = proof_asset["sha256"].as_str()?;
    let digest: BTreeSet<&str> = ["macos", "windows", "linux-arm", "linux-amd"]
        .into_iter()
        .collect();
    if proof["assets"].as_array()?.len() != digest.len()
        || proof["assets"]
            .as_array()?
            .iter()
            .map(|v| v["target"].as_str())
            .collect::<Option<BTreeSet<_>>>()?
            != digest
        || uploaded.next().is_some()
        || proof_asset["name"] != name
        || asset["state"] != "uploaded"
        || asset["browser_download_url"] != url.as_str()
        || asset["size"] != proof_asset["size"]
        || asset["digest"] != format!("sha256:{hash}")
    {
        return None;
    }
    let size = asset["size"]
        .as_u64()
        .filter(|size| (1..=MAX_PACKAGE).contains(size))?;
    let commit = proof["source_sha"].as_str()?.to_owned();
    if !valid_commit(&commit) {
        return None;
    }
    Some(Release {
        version: version.into(),
        url,
        digest: hex::decode(hash).ok()?.try_into().ok()?,
        size,
        run: proof["run_id"].as_u64()?,
        attempt: proof["run_attempt"].as_u64()?,
        commit,
        tag: tag.into(),
    })
}

fn github_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .https_only(true)
        .user_agent("CitizenChain")
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())
}

fn valid_commit(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[derive(Deserialize)]
struct ConfirmedRelease {
    owner: String,
    version: String,
    source: Option<String>,
}

impl ConfirmedRelease {
    fn matches(&self, release: &Release) -> bool {
        self.owner == format!("cloud-{}-{}", release.run, release.attempt)
            && self.version == release.version
            && self.source.as_deref() == Some(release.commit.as_str())
    }
}

fn confirmed_releases(commit: &Value, id: &str) -> Option<Vec<ConfirmedRelease>> {
    #[derive(Deserialize)]
    struct Ledger {
        id: String,
        confirmed: Vec<ConfirmedRelease>,
    }
    let message = commit["message"].as_str()?.strip_prefix(LEDGER_PREFIX)?;
    let ledger: Ledger = serde_json::from_str(message).ok()?;
    (ledger.id == id).then_some(ledger.confirmed)
}

async fn release_history(client: &reqwest::Client, id: &str) -> Result<Vec<ConfirmedRelease>, String> {
    let reference = github_json(client, &format!("git/ref/heads/module-versions/{id}")).await?;
    let sha = reference["object"]["sha"].as_str().filter(|sha| valid_commit(sha))
        .ok_or("模块版本记录引用无效")?;
    let commit = github_json(client, &format!("git/commits/{sha}")).await?;
    confirmed_releases(&commit, id).ok_or_else(|| "模块版本记录无效".into())
}

async fn confirm_release(client: &reqwest::Client, release: &Release, record: &ConfirmedRelease) -> Result<bool, String> {
    // 账本可证明正式发布已交付，即使原任务的最终回执中断。
    if !record.matches(release) {
        return Ok(false);
    }
    let run = github_json(
        client,
        &format!("actions/runs/{}/attempts/{}", release.run, release.attempt),
    )
    .await?;
    if run["status"] != "completed"
        || run["path"] != WORKFLOW
        || run["head_branch"] != "main"
        || run["event"] != "workflow_dispatch"
        || run["repository"]["full_name"] != REPOSITORY
        || run["head_sha"] != release.commit
        || run["id"] != release.run
        || run["run_attempt"] != release.attempt
    {
        return Ok(false);
    }
    let reference = github_json(client, &github_tag_path(&release.tag)?).await?;
    Ok(reference["object"]["type"] == "commit" && reference["object"]["sha"] == release.commit)
}

fn is_descendant(comparison: &Value, base: &str) -> bool {
    comparison["status"] == "ahead" && comparison["merge_base_commit"]["sha"] == base
}

async fn source_is_newer(client: &reqwest::Client, base: &str, source: &str) -> Result<bool, String> {
    if base == source {
        return Ok(false);
    }
    let comparison = github_json(client, &format!("compare/{base}...{source}?per_page=1")).await?;
    Ok(is_descendant(&comparison, base))
}

pub async fn available(app: &AppHandle) -> Result<BTreeMap<String, String>, String> {
    Ok(releases(app)
        .await?
        .into_iter()
        .map(|(id, release)| (id, release.version))
        .collect())
}

async fn releases(app: &AppHandle) -> Result<BTreeMap<String, Release>, String> {
    let Catalog {bundle_id, modules: mut items} = read_catalog(app)?;
    let bundle_source = option_env!("GITHUB_SHA").filter(|sha| {
        option_env!("GITHUB_ACTIONS") == Some("true")
            && option_env!("CITIZENCHAIN_LOCAL_BUILD") != Some("1")
            && valid_commit(sha)
    });
    let mut overridden = BTreeSet::new();
    for item in &mut items {
        match active_package(&directory(app, item)?, &item.id, &bundle_id) {
            Ok(Some((version, _))) => {
                if version != item.version {
                    overridden.insert(item.id.clone());
                    item.version = version;
                }
            }
            Ok(None) => {}
            Err(error) => eprintln!("[模块更新] {} 当前选择不可读：{error}", item.id),
        }
    }
    let client = github_client()?;
    let (target, _) = update_target()?;
    let mut candidates: BTreeMap<String, Vec<Release>> = BTreeMap::new();
    for page in 1.. {
        let response = github_json(&client, &format!("releases?per_page=100&page={page}")).await?;
        let rows = response.as_array().ok_or("模块版本列表无效")?;
        for row in rows {
            for item in &items {
                if let Some(candidate) = release_candidate(row, item, target) {
                    candidates
                        .entry(item.id.clone())
                        .or_default()
                        .push(candidate);
                }
            }
        }
        if rows.len() < 100 {
            break;
        }
    }
    let mut selected = BTreeMap::new();
    for item in items {
        let id = item.id;
        let Some(releases) = candidates.remove(&id) else { continue; };
        let history = match release_history(&client, &id).await {
            Ok(history) => history,
            Err(error) => {
                eprintln!("[模块更新] {id} 发布记录读取失败：{error}");
                continue;
            }
        };
        let current = match (overridden.contains(&id), bundle_source) {
            (false, Some(source)) => Some(source),
            _ => history.iter().rev().filter(|record| record.version == item.version)
                .filter_map(|record| record.source.as_deref()).find(|sha| valid_commit(sha)),
        };
        let Some(current) = current else { continue; };
        // 正式发布按账本确认顺序读取，更新还须通过已安装源码的祖先核验。
        for record in history.iter().rev() {
            let Some(release) = releases.iter().find(|release| release.version == record.version) else { continue; };
            let eligible = async {
                if !confirm_release(&client, release, record).await?
                    || !source_is_newer(&client, current, &release.commit).await?
                {
                    return Ok::<bool, String>(false);
                }
                if let Some(base) = bundle_source.filter(|base| *base != current) {
                    return source_is_newer(&client, base, &release.commit).await;
                }
                Ok(true)
            }.await;
            match eligible {
                Ok(true) => {
                    selected.insert(id, release.clone());
                    break;
                }
                Ok(false) => {}
                Err(error) => eprintln!("[模块更新] {id} 发布验证失败：{error}"),
            }
        }
    }
    Ok(selected)
}

pub struct Busy(String);

pub fn begin(id: &str) -> Result<Busy, String> {
    let mut busy = busy_set().lock().map_err(|_| "模块更新状态不可用")?;
    if !busy.insert(id.to_owned()) {
        return Err("模块正在更新".into());
    }
    Ok(Busy(id.to_owned()))
}

fn busy_set() -> &'static Mutex<BTreeSet<String>> {
    static BUSY: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();
    BUSY.get_or_init(|| Mutex::new(BTreeSet::new()))
}

impl Drop for Busy {
    fn drop(&mut self) {
        if let Ok(mut busy) = busy_set().lock() {
            busy.remove(&self.0);
        }
    }
}

pub async fn download(
    app: &AppHandle,
    id: &str,
    progress: &Channel<Progress>,
) -> Result<String, String> {
    let item = catalog(app)?
        .into_iter()
        .find(|item| item.id == id)
        .ok_or("未知模块")?;
    let release = releases(app)
        .await?
        .remove(id)
        .ok_or("没有可安装的模块更新")?;
    let root = directory(app, &item)?;
    let versions = root.join("versions");
    private::Directory::open(&versions, true)?;
    let selection = format!("{}-{}", release.version, uuid::Uuid::new_v4().simple());
    let staged = versions.join(format!("stage-{selection}"));
    private::Directory::open(&staged, true)?;
    let partial = staged.join("module.partial");
    let archive = staged.join("module.tar.gz");
    let result = async {
        let client = reqwest::Client::builder()
            .https_only(true)
            .user_agent("CitizenChain")
            .connect_timeout(Duration::from_secs(30))
            .read_timeout(Duration::from_secs(60))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() < 5 && release_download_url(attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.error("模块附件重定向地址无效")
                }
            }))
            .build()
            .map_err(|error| error.to_string())?;
        let mut response = client
            .get(release.url)
            .send()
            .await
            .map_err(|error| error.to_string())?
            .error_for_status()
            .map_err(|error| error.to_string())?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partial)
            .map_err(|e| e.to_string())?;
        let mut digest = Sha256::new();
        let mut downloaded = 0;
        let mut last = 0;
        while let Some(bytes) = response.chunk().await.map_err(|e| e.to_string())? {
            downloaded += bytes.len() as u64;
            if downloaded > release.size {
                return Err("模块附件大小超出正式发布清单".into());
            }
            digest.update(&bytes);
            file.write_all(&bytes).map_err(|e| e.to_string())?;
            let percent = downloaded * 100 / release.size;
            if percent != last {
                last = percent;
                let _ = progress.send(Progress {
                    phase: "downloading",
                    downloaded,
                    total: release.size,
                });
            }
        }
        if <[u8; 32]>::from(digest.finalize()) != release.digest {
            return Err("模块附件与正式发布摘要不符".into());
        }
        finish_download(file, &partial, &archive, downloaded, release.size)?;
        let _ = progress.send(Progress {
            phase: "installing",
            downloaded,
            total: release.size,
        });
        let id = item.id.clone();
        let target = staged.clone();
        let version = release.version;
        tauri::async_runtime::spawn_blocking(move || {
            unpack(&archive, &target, &package_name(&id)).map_err(|e| e.to_string())?;
            if Package::read(&target.join(package_name(&id)), &id)?.version != version {
                return Err("模块包内版本与正式发布不符".into());
            }
            fs::remove_file(archive).map_err(|e| e.to_string())?;
            Ok::<(), String>(())
        })
        .await
        .map_err(|e| e.to_string())??;
        fs::rename(&staged, versions.join(&selection)).map_err(|e| e.to_string())?;
        candidate(&root, &item.id, &selection)?;
        Ok(selection.clone())
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_dir_all(staged);
        let _ = fs::remove_dir_all(versions.join(&selection));
    }
    result
}

/// 把本机原生编译的单模块候选包交给正在运行的节点。只等待该请求自己的回执。
pub fn install_local(id: &str, source: &Path, chain_id: &str) -> Result<(), String> {
    let group = group(id).ok_or("未知模块")?;
    let source = source.canonicalize().map_err(|error| error.to_string())?;
    let package = Package::read(&source, id)?;
    let directory = private::national_data_dir(chain_id)?
        .join(group)
        .join("packages")
        .join(id);
    let versions = directory.join("versions");
    private::Directory::open(&versions, true)?;
    let version = format!("{}-{}", package.version, uuid::Uuid::new_v4().simple());
    let stage = versions.join(format!("stage-{version}"));
    let installed = versions.join(&version);
    let result = (|| {
        private::Directory::open(&stage, true)?;
        copy_local(&source, &source, &stage.join(package_name(id)))?;
        fs::rename(&stage, &installed).map_err(|error| error.to_string())?;
        request_local(&directory, &version)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(stage);
    }
    result
}

fn copy_local(root: &Path, source: &Path, destination: &Path) -> Result<(), String> {
    let kind = source
        .symlink_metadata()
        .map_err(|error| error.to_string())?
        .file_type();
    if kind.is_dir() {
        private::Directory::open(source, false)?;
        fs::create_dir(destination).map_err(|error| error.to_string())?;
        for entry in fs::read_dir(source).map_err(|error| error.to_string())? {
            let entry = entry.map_err(|error| error.to_string())?;
            copy_local(root, &entry.path(), &destination.join(entry.file_name()))?;
        }
    } else if kind.is_file() {
        fs::copy(source, destination).map_err(|error| error.to_string())?;
    } else if kind.is_symlink() && cfg!(unix) {
        let link = fs::read_link(source).map_err(|error| error.to_string())?;
        let canonical = source.canonicalize().map_err(|error| error.to_string())?;
        if link.is_absolute() || !canonical.starts_with(root) {
            return Err("本机候选链接超出模块目录".into());
        }
        write_module_link(&link, destination).map_err(|error| error.to_string())?;
    } else {
        return Err("本机候选包含不支持的文件类型".into());
    }
    Ok(())
}

fn read_install_receipt(raw: &str, version: &str) -> Result<(), String> {
    let reply: Value = serde_json::from_str(raw).map_err(|_| "模块安装回执无效")?;
    if reply["installed"] == version {
        return Ok(());
    }
    Err(reply["error"]
        .as_str()
        .unwrap_or("模块安装回执无效")
        .to_owned())
}

#[cfg(unix)]
fn request_local(directory: &Path, version: &str) -> Result<(), String> {
    use std::{io::BufRead, os::unix::net::UnixStream};
    let mut socket =
        UnixStream::connect(directory.join("install")).map_err(|error| error.to_string())?;
    socket
        .set_read_timeout(Some(Duration::from_secs(1380)))
        .map_err(|error| error.to_string())?;
    writeln!(socket, "{version}").map_err(|error| error.to_string())?;
    let mut reply = String::new();
    io::BufReader::new(socket)
        .take(4096)
        .read_line(&mut reply)
        .map_err(|error| error.to_string())?;
    read_install_receipt(&reply, version)
}

#[cfg(windows)]
fn request_local(directory: &Path, version: &str) -> Result<(), String> {
    use std::time::Instant;
    let inbox = directory.join("requests");
    private::Directory::open(&inbox, true)?;
    let pending = inbox.join(version);
    let receipt = inbox.join(format!("{version}.json"));
    nodedesktop::security::write_text_atomic(&pending, version)?;
    let deadline = Instant::now() + Duration::from_secs(1380);
    loop {
        if let Some(result) = nodedesktop::security::read_text(&receipt)? {
            let _ = fs::remove_file(receipt);
            return read_install_receipt(&result, version);
        }
        if Instant::now() >= deadline {
            let _ = fs::remove_file(pending);
            return Err("模块安装回执超时".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Windows 沿用节点的用户私有安装目录。独占取走请求，旧请求不会在下次启动重放。
#[cfg(windows)]
pub fn watch_local(
    app: AppHandle,
    id: String,
    directory: PathBuf,
    install: fn(&AppHandle, &str, &str) -> Result<(), String>,
) -> Result<(), String> {
    let inbox = directory.join("requests");
    private::Directory::open(&inbox, true)?;
    std::thread::Builder::new()
        .name(format!("{id}-install"))
        .spawn(move || {
            loop {
                if let Ok(files) = fs::read_dir(&inbox) {
                    for file in files.flatten() {
                        let name = file.file_name().to_string_lossy().into_owned();
                        if !valid_selection(&name) {
                            continue;
                        }
                        let request = file.path();
                        let claimed = inbox.join(format!("{name}.claimed"));
                        if fs::rename(&request, &claimed).is_err() {
                            continue;
                        }
                        let recent = fs::symlink_metadata(&claimed)
                            .and_then(|meta| meta.modified())
                            .ok()
                            .and_then(|modified| modified.elapsed().ok())
                            .is_some_and(|elapsed| elapsed <= Duration::from_secs(10));
                        let result = if recent
                            && nodedesktop::security::read_text(&claimed)
                                .ok()
                                .flatten()
                                .as_deref()
                                == Some(&name)
                        {
                            begin(&id).and_then(|_busy| install(&app, &id, &name))
                        } else {
                            Err("模块安装请求已过期或无效".into())
                        };
                        let reply = match result {
                            Ok(()) => serde_json::json!({"installed": name}),
                            Err(error) => serde_json::json!({"error": error}),
                        };
                        let _ = nodedesktop::security::write_text_atomic(
                            &inbox.join(format!("{name}.json")),
                            &reply.to_string(),
                        );
                        let _ = fs::remove_file(claimed);
                    }
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn write_module_link(link: &Path, destination: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(link, destination)
    }
    #[cfg(windows)]
    {
        let _ = (link, destination);
        Err(io::Error::other("Windows 模块包必须使用实体文件"))
    }
}

fn unpack(archive: &Path, target: &Path, top: &str) -> io::Result<()> {
    use flate2::read::GzDecoder;
    let mut tar = tar::Archive::new(GzDecoder::new(File::open(archive)?));
    let mut total = 0u64;
    let mut names = BTreeSet::new();
    let mut links = Vec::new();
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let mut parts = path.components();
        let valid_top = parts.next() == Some(Component::Normal(std::ffi::OsStr::new(top)));
        if !valid_top
            || parts.any(|part| !matches!(part, Component::Normal(_)))
            || !names.insert(path.clone())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "模块归档路径无效",
            ));
        }
        let kind = entry.header().entry_type();
        if kind.is_symlink() {
            let link = entry
                .link_name()?
                .ok_or_else(|| io::Error::other("模块符号链接目标缺失"))?;
            let mut depth = path.components().count().saturating_sub(1);
            for part in link.components() {
                match part {
                    Component::Normal(_) => depth += 1,
                    Component::CurDir => {}
                    Component::ParentDir if depth > 1 => depth -= 1,
                    _ => return Err(io::Error::other("模块符号链接超出归档目录")),
                }
            }
            links.push((target.join(&path), link.into_owned()));
            continue;
        } else if !kind.is_file() && !kind.is_dir() {
            return Err(io::Error::other("模块归档包含不支持的文件类型"));
        }
        total = total.saturating_add(entry.size());
        if total > MAX_PACKAGE || !entry.unpack_in(target)? {
            return Err(io::Error::other("模块归档超出目录或大小限制"));
        }
    }
    // 实体文件全部写完才创建链接，归档不能借助链接改写其它附件。
    let root = target.join(top).canonicalize()?;
    for (path, link) in &links {
        write_module_link(link, path)?;
    }
    for (path, _) in links {
        if !path.canonicalize()?.starts_with(&root) {
            return Err(io::Error::other("模块符号链接解析到归档之外"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_current_bundle_can_activate_a_verified_module() {
        let id = "registry";
        let root = std::env::temp_dir().canonicalize().expect("fixture root")
            .join(format!("citizenchain-module-selection-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).expect("fixture directory");
        let marker = root.join("current");
        let bundle = "a".repeat(32);
        let first = "1.9.99-11111111111111111111111111111111";
        let second = "1.10.1-00000000000000000000000000000000";
        for stale in [first.to_owned(), format!("{} {first}", "b".repeat(32))] {
            fs::write(&marker, &stale).expect("fixture current");
            assert!(active_package(&root, id, &bundle).unwrap().is_none());
            assert_eq!(fs::read_to_string(&marker).unwrap(), stale);
        }
        for candidate in [first, second] {
            fs::write(&marker, format!("{bundle} {candidate}")).expect("fixture current");
            assert_eq!(active(&root, &bundle).unwrap().as_deref(), Some(candidate));
            assert!(active_package(&root, id, &bundle).is_err(), "candidate still needs a valid package");
        }
        assert!(!valid_selection("01.11.0-00000000000000000000000000000000"));
        fs::remove_dir_all(root).expect("remove fixture");
    }

    #[test]
    fn offbank_belongs_to_application_host_only() {
        assert_eq!(group("offbank"),Some("onapp"));
        assert!(valid_id("offbank"));
        assert_eq!(group("offbanks"),None);
    }

    #[test]
    fn state_packages_require_their_own_manifest_and_program() {
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        // 与安装清单读取器一样使用真实路径，避开 macOS 临时目录的系统链接。
        let temp = std::env::temp_dir().canonicalize().expect("fixture root");
        let fixture = Fixture(temp.join(format!("citizenchain-state-modules-{}", uuid::Uuid::new_v4())));
        assert_eq!(group("courtyards"), None);
        for id in ["courtyard", "nrc", "prc", "prb"] {
            let app = fixture.0.join(package_name(id));
            let resource_dir = resources(&app);
            let executable = program(&app, &format!("onstate-{id}"));
            fs::create_dir_all(&resource_dir).expect("fixture resources");
            fs::create_dir_all(executable.parent().expect("program directory")).expect("fixture programs");
            let manifest = resource_dir.join("module.json");
            let mut value = json!({"id":id,"version":"1.0.0","target":update_target().expect("target").0,"interface":2});
            fs::write(&manifest, value.to_string()).expect("fixture manifest");

            assert_eq!(group(id), Some("onstate"));
            assert!(Package::read(&app, id).is_err(), "{id}: 缺少本模块程序");
            fs::write(program(&app, "onstate-registry"), b"fixture").expect("foreign program");
            assert!(Package::read(&app, id).is_err(), "{id}: 拒绝其他模块程序");
            fs::write(&executable, b"fixture").expect("module program");
            assert_eq!(Package::read(&app, id).expect("module package").id, id);
            assert!(Package::read(&app, "registry").is_err(), "{id}: 拒绝安装到其他模块");
            value["interface"] = json!(1);
            fs::write(&manifest, value.to_string()).expect("incompatible manifest");
            assert!(Package::read(&app, id).is_err(), "{id}: 拒绝旧接口");
        }
    }

    fn release() -> (Module, Value) {
        let module = Module {
            id: "tuyufood".into(),
            group: "onapp".into(),
            title: "途遇餐饮".into(),
            version: "2.0.0".into(),
        };
        let tag = "途遇餐饮·全平台·v1.0.1";
        let hash = "a".repeat(64);
        let targets = ["macos", "windows", "linux-arm", "linux-amd"];
        let proof_assets = targets.map(|target| json!({
            "target":target,"name":format!("tuyufood-{target}-v1.0.1.tar.gz"),"size":32,"sha256":hash,
        }));
        let proof = json!({
            "schema":2,"interface":2,"module_id":module.id,"tag":tag,"repository":REPOSITORY,
            "workflow":WORKFLOW,"version":"1.0.1","source_sha":"a".repeat(40),"run_id":21,"run_attempt":1,
            "assets":proof_assets,
        });
        let asset = |target| {
            let name = format!("tuyufood-{target}-v1.0.1.tar.gz");
            let url = installer_url(tag, &name).expect("asset address");
            json!({"name":name,"browser_download_url":url.as_str(),"size":32,"state":"uploaded","digest":format!("sha256:{hash}")})
        };
        let assets = targets.map(asset);
        (
            module,
            json!({"tag_name":tag,"draft":false,"prerelease":false,
                "body": format!("<!-- automation:{proof} -->"),
                "assets":assets,
            }),
        )
    }

    #[test]
    fn all_platforms_use_one_official_version_and_their_own_asset() {
        let (mut module, entry) = release();
        for target in ["macos", "windows", "linux-arm", "linux-amd"] {
            let release = release_candidate(&entry, &module, target).expect("正式模块附件");
            assert_eq!(release.version, "1.0.1");
            assert!(
                release
                    .url
                    .path()
                    .ends_with(&format!("tuyufood-{target}-v1.0.1.tar.gz"))
            );
        }
        module.version = "1.0.1".into();
        assert!(release_candidate(&entry, &module, "macos").is_none());
    }

    #[test]
    fn recovered_receipt_is_bound_to_module_run_attempt_version_and_source() {
        let (module, entry) = release();
        let release = release_candidate(&entry, &module, "macos").expect("confirmed attachments");
        let witness = json!({
            "owner": "cloud-21-1", "version": release.version, "source": release.commit,
        });
        let ledger = |id: &str, witness: &Value| {
            json!({"message": format!("{LEDGER_PREFIX}{}", json!({
                "id": id, "confirmed": [witness], "pending": null,
            }))})
        };
        assert!(confirmed_releases(&ledger(&module.id, &witness), &module.id).unwrap()[0].matches(&release));
        assert!(confirmed_releases(&ledger("registry", &witness), &module.id).is_none());
        for (field, bad) in [
            ("owner", json!("cloud-21-2")), ("version", json!("1.0.2")), ("source", json!("b".repeat(40))),
        ] {
            let mut unrelated = witness.clone();
            unrelated[field] = bad;
            assert!(!confirmed_releases(&ledger(&module.id, &unrelated), &module.id).unwrap()[0].matches(&release));
        }
    }

    #[test]
    fn official_update_requires_a_strict_source_descendant() {
        let base = "a".repeat(40);
        let comparison = |status, sha: &str| json!({"status":status,"merge_base_commit":{"sha":sha}});
        assert!(is_descendant(&comparison("ahead", &base), &base));
        for status in ["identical", "behind", "diverged"] {
            assert!(!is_descendant(&comparison(status, &base), &base));
        }
        assert!(!is_descendant(&comparison("ahead", &"b".repeat(40)), &base));
    }

    #[test]
    fn incomplete_draft_or_mismatched_release_is_never_installable() {
        let (module, entry) = release();
        let mut draft = entry.clone();
        draft["draft"] = json!(true);
        assert!(release_candidate(&draft, &module, "windows").is_none());
        let mut changed = entry.clone();
        changed["assets"][1]["digest"] = json!("sha256:unmatched");
        assert!(release_candidate(&changed, &module, "windows").is_none());
        let mut missing = entry.clone();
        let mut proof = automation_proof(&entry).expect("fixture proof");
        proof["assets"]
            .as_array_mut()
            .expect("fixture assets")
            .pop();
        missing["body"] = json!(format!("<!-- automation:{proof} -->"));
        assert!(release_candidate(&missing, &module, "macos").is_none());
        assert!(!valid_selection("../current"));
        assert!(!valid_selection("01.0.0-0123456789abcdef0123456789abcdef"));
    }

    #[test]
    fn reservations_are_per_module() {
        let food = begin("tuyufood-fixture").expect("food");
        assert!(begin("tuyufood-fixture").is_err());
        let hotel = begin("tuyuhotel-fixture").expect("hotel");
        drop(food);
        assert!(begin("tuyufood-fixture").is_ok());
        drop(hotel);
    }

    #[test]
    fn archive_rejects_unrelated_top_directory() {
        let root =
            std::env::temp_dir().join(format!("citizenchain-module-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).expect("fixture");
        let file = root.join("candidate.tar.gz");
        let gzip = flate2::write::GzEncoder::new(
            File::create(&file).expect("artifact"),
            flate2::Compression::default(),
        );
        let mut archive = tar::Builder::new(gzip);
        let mut header = tar::Header::new_gnu();
        header.set_size(1);
        header.set_mode(0o644);
        header.set_cksum();
        archive
            .append_data(&mut header, "other/Contents/file", &[1u8][..])
            .expect("archive contents");
        archive
            .into_inner()
            .expect("tar trailer")
            .finish()
            .expect("gzip trailer");
        assert!(unpack(&file, &root, "tuyufood").is_err());
        assert!(!root.join("other").exists());
        fs::remove_dir_all(root).expect("remove fixture");
    }
}
