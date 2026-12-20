//! 链上应用的节点侧启动、默认自启和浏览器入口。

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nodedesktop::security::{national_data_dir, read_text, write_text_atomic};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read};
#[cfg(unix)]
use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

const PLATFORM_TIMEOUT: Duration = Duration::from_secs(60);
const START_TIMEOUT: Duration = Duration::from_secs(660);
const STOP_TIMEOUT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(25);
const PLATFORM: &str = ".platform";
const NODE_AUTOSTART: &str = "citizenchain";

static APPS: Mutex<BTreeMap<String, Arc<Mutex<Apps>>>> = Mutex::new(BTreeMap::new());
static PLATFORM_PROCESS: Mutex<Apps> = Mutex::new(Apps { children: BTreeMap::new() });
static SETTINGS: Mutex<()> = Mutex::new(());

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Module {
    id: String,
    name: String,
    icon: String,
    url: String,
}

#[derive(Serialize)]
pub(crate) struct ModuleView {
    #[serde(flatten)]
    module: Module,
    #[serde(rename = "iconData")]
    icon_data: String,
}

#[derive(Serialize)]
pub(crate) struct ModuleAutostart {
    id: String,
    name: String,
    enabled: bool,
    fixed: bool,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    autostart: BTreeSet<String>,
}

impl Settings {
    fn enabled<'a>(&'a self, modules: &'a [Module]) -> impl Iterator<Item = &'a Module> {
        modules
            .iter()
            .filter(|module| self.autostart.contains(&module.id))
    }
}

struct Process {
    child: Child,
    ready: bool,
    address: Option<SocketAddr>,
}

#[derive(Default)]
struct Apps {
    children: BTreeMap<String, Process>,
}

fn catalog(root: &Path) -> Result<Vec<Module>, String> {
    if !root.try_exists().map_err(|error| error.to_string())? {
        return Ok(Vec::new());
    }
    let contents = read_text(&root.join("modules.json"))?.ok_or("链上应用模块清单缺失")?;
    let mut modules: Vec<Module> = serde_json::from_str(&contents)
        .map_err(|error| format!("链上应用模块清单无效: {error}"))?;
    let mut ids = BTreeSet::new();
    let mut urls = BTreeSet::new();
    for module in &modules {
        let mut bytes = module.id.bytes();
        if module.id.len() > 64
            || !bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
            || !bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            || !ids.insert(&module.id)
            || module.name.trim().is_empty()
            || module.name.chars().any(char::is_control)
            || !module.icon.strip_suffix(".png").is_some_and(|name| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            })
        {
            return Err("链上应用模块标识、名称或图标无效".into());
        }
        if !urls.insert(module_url(module)?) {
            return Err("链上应用模块网址重复".into());
        }
    }
    let order = ["personal", "private", "tuyufood", "tuyuhotel", "tuyuticket", "tuyutour", "tuyufactory"];
    modules.sort_by_key(|module| order.iter().position(|id| *id == module.id.as_str()).unwrap_or(order.len()));
    Ok(modules)
}

fn module_url(module: &Module) -> Result<reqwest::Url, String> {
    let error = || format!("模块 {} 的 HTTPS 入口无效", module.id);
    let url = reqwest::Url::parse(&module.url).map_err(|_| error())?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port_or_known_default() != Some(crate::on::HTTPS_PORT)
        || module.url.chars().any(char::is_whitespace)
    {
        return Err(error());
    }
    Ok(url)
}

fn settings(path: &Path) -> Result<Settings, String> {
    read_text(path)?.map_or_else(
        || Ok(Settings::default()),
        |contents| {
            serde_json::from_str(&contents)
                .map_err(|error| format!("链上应用自启设置无效: {error}"))
        },
    )
}

fn bundled(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .resource_dir()
        .map(|root| root.join("onapp-bin"))
        .map_err(|error| format!("找不到链上应用资源: {error}"))
}

fn module(root: &Path, id: &str) -> Result<Module, String> {
    catalog(root)?
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| "链上应用模块未安装".into())
}

fn command(app: &AppHandle, root: &Path, data: &Path, module: &Module) -> Result<Command, String> {
    let installed = active_package(&packages(data, &module.id), root, module)?;
    application_command(app, root, data, module, installed.as_deref())
}

fn application_command(
    app: &AppHandle,
    root: &Path,
    data: &Path,
    module: &Module,
    installed: Option<&Path>,
) -> Result<Command, String> {
    let binary = installed.map_or_else(
        || root.join(format!("onapp{}", std::env::consts::EXE_SUFFIX)),
        |package| nodecontrol::module::program(package, "onapp"),
    );
    if !binary
        .symlink_metadata()
        .map_err(|error| format!("找不到链上应用宿主: {error}"))?
        .file_type()
        .is_file()
    {
        return Err("链上应用宿主路径无效".into());
    }
    let mut command = serve_command(app, root, data, &binary)?;
    command.arg(&module.id).env("ONAPP_INGRESS", "1").env("ONAPP_RESOURCES",
        installed.map_or_else(|| root.to_owned(), nodecontrol::module::resources));
    Ok(command)
}

fn serve_command(app: &AppHandle, root: &Path, data: &Path, binary: &Path) -> Result<Command, String> {
    let mut command = Command::new(binary);
    command
        .arg("serve")
        .env("ONAPP_DATA_DIR", data.join("onapp"))
        .env("DATABASE_URL", crate::on::database_connection(app)?);
    if let Some(bin) = root.parent().and_then(crate::on::bundled_pg_bin_dir) {
        command.env("ONAPP_PG_BIN", bin);
    }
    crate::on::set_chain_connection(&mut command)?;
    Ok(command)
}

fn ensure_platform(app: &AppHandle, root: &Path, data: &Path, epoch: u64) -> Result<(), String> {
    for module in catalog(root)? {
        let url = module_url(&module)?;
        let host = url.host_str().ok_or("链上应用域名缺失")?;
        let owner = module.id.clone();
        let desktop = app.clone();
        let resources = root.to_path_buf();
        let data = data.to_path_buf();
        crate::on::register_https(host, &owner, epoch, Some(Box::new(move || {
            let (app, root, data, module) = (desktop.clone(), resources.clone(), data.clone(), module.clone());
            tauri::async_runtime::spawn_blocking(move || {
                let result = ensure_worker(&app, &root, &data, epoch)
                    .and_then(|()| start_module(&app, &root, &data, &module, epoch));
                if let Err(error) = result {
                    let _ = publish_route(&module, epoch, None);
                    eprintln!("[链上应用] 按需启动 {} 失败: {error}", module.id);
                }
            });
        })))?;
    }
    ensure_worker(app, root, data, epoch)
}

fn worker_command(app: &AppHandle, root: &Path, data: &Path, package: Option<&Path>) -> Result<Command, String> {
    let binary = package.map_or_else(
        || root.join(format!("onapp{}", std::env::consts::EXE_SUFFIX)),
        |package| nodecontrol::module::program(package, "onapp"),
    );
    let mut command = serve_command(app, root, data, &binary)?;
    // 公共进程读取节点登记的模块，软件更新保留原业务进程和入口。
    command.env("ONAPP_RESOURCES", root);
    Ok(command)
}

fn active_worker(data: &Path) -> Result<Option<PathBuf>, String> {
    let root = packages(data, "onapp");
    nodecontrol::module::active(&root, "onapp")?.map(|(version, _)| {
        nodecontrol::module::candidate(&root, "onapp", &version)
    }).transpose()
}

fn ensure_worker(app: &AppHandle, root: &Path, data: &Path, epoch: u64) -> Result<(), String> {
    PLATFORM_PROCESS.lock().map_err(|_| "无法获取链上应用公共宿主")?.ensure(
        PLATFORM, || {
            let package = active_worker(data)?;
            worker_command(app, root, data, package.as_deref())
        }, PLATFORM_TIMEOUT, || crate::on::current(epoch),
    )
}

fn install_worker(app: &AppHandle, data: &Path, version: &str, epoch: u64) -> Result<(), String> {
    let root = bundled(app)?;
    let directory = packages(data, "onapp");
    let candidate = nodecontrol::module::candidate(&directory, "onapp", version)?;
    let mut worker = PLATFORM_PROCESS.lock().map_err(|_| "无法获取链上应用公共宿主")?;
    let previous = active_worker(data)?;
    worker.replace(
        PLATFORM, worker_command(app, &root, data, Some(&candidate))?,
        worker_command(app, &root, data, previous.as_deref())?, PLATFORM_TIMEOUT, STOP_TIMEOUT,
        || crate::on::current(epoch),
        || write_text_atomic(&directory.join("current"), version),
    )
}

fn publish_route(module: &Module, epoch: u64, address: Option<SocketAddr>) -> Result<(), String> {
    let url = module_url(module)?;
    let host = url.host_str().ok_or("链上应用域名缺失")?;
    crate::on::publish_https(host, &module.id, epoch, address)
}

fn event(reader: &mut impl BufRead) -> Result<Option<serde_json::Value>, String> {
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = (&mut *reader).take(2049).read_until(b'\n', &mut line)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return Ok(None);
        }
        if read > 2048 {
            return Err(std::io::Error::from(std::io::ErrorKind::InvalidData).to_string());
        }
        if let Ok(value) = serde_json::from_slice(&line) {
            return Ok(Some(value));
        }
    }
}

enum Readiness {
    Received(Option<SocketAddr>),
    Closed,
}

fn readiness(reader: &mut impl BufRead, id: &str) -> Result<Readiness, String> {
    while let Some(value) = event(reader)? {
        let Some(ready) = value.get("onapp_ready") else { continue };
        if ready.as_str() != Some(id) {
            return Err("链上应用就绪回执的模块不匹配".into());
        }
        let Some(value) = value.get("address").filter(|value| !value.is_null()) else {
            return if id == PLATFORM {
                Ok(Readiness::Received(None))
            } else {
                Err("模块未交付回环地址".into())
            };
        };
        let address: SocketAddr = serde_json::from_value(value.clone())
            .map_err(|_| "模块监听地址格式无效")?;
        if address.ip() != Ipv4Addr::LOCALHOST || address.port() < 1024 {
            return Err("模块监听地址必须是本机回环端口".into());
        }
        return Ok(Readiness::Received(Some(address)));
    }
    Ok(Readiness::Closed)
}

fn wait_ready(
    child: &mut Child,
    id: &str,
    timeout: Duration,
    active: impl Fn() -> bool,
) -> Result<Option<SocketAddr>, String> {
    let stdout = child.stdout.take().ok_or("链上应用未提供就绪通道")?;
    let (send, receive) = mpsc::sync_channel(1);
    let id = id.to_owned();
    std::thread::Builder::new()
        .name("onapp-ready".into())
        .spawn(move || {
            let mut reader = BufReader::new(stdout);
            let _ = send.send(readiness(&mut reader, &id));
        })
        .map_err(|error| format!("无法读取链上应用启动回执: {error}"))?;
    let deadline = Instant::now() + timeout;
    loop {
        if !active() {
            return Err("节点已停止，取消链上应用启动".into());
        }
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            return Err(format!("链上应用在就绪前退出: {status}"));
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("等待链上应用就绪超时".into());
        }
        match receive.recv_timeout(POLL.min(remaining)) {
            Ok(result) => {
                let readiness = result?;
                if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                    return Err(format!("链上应用在启动期间退出: {status}"));
                }
                return match readiness {
                    Readiness::Received(address) => Ok(address),
                    Readiness::Closed => Err("链上应用就绪回执缺失，输出已关闭".into()),
                };
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("链上应用就绪通道已关闭".into());
            }
        }
    }
}

impl Apps {
    // 同一模块的并发请求共用节点持有的子进程句柄，退出异常时仍保留进程归属。
    fn ensure(
        &mut self,
        id: &str,
        launch: impl FnOnce() -> Result<Command, String>,
        timeout: Duration,
        active: impl Fn() -> bool,
    ) -> Result<(), String> {
        if !active() {
            return Err("公民链节点尚未就绪".into());
        }
        if let Some(process) = self.children.get_mut(id) {
            if process
                .child
                .try_wait()
                .map_err(|error| error.to_string())?
                .is_none()
            {
                return if process.ready {
                    Ok(())
                } else {
                    Err("链上应用尚未退出".into())
                };
            }
            self.children.remove(id);
        }
        let mut process = Process {
            child: launch()?
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .map_err(|error| format!("无法启动链上应用: {error}"))?,
            ready: false,
            address: None,
        };
        let result = wait_ready(&mut process.child, id, timeout, active);
        process.ready = result.is_ok();
        process.address = result.as_ref().ok().copied().flatten();
        if !process.ready {
            drop(process.child.stdin.take());
        }
        self.children.insert(id.to_owned(), process);
        result.map(|_| ())
    }

    #[cfg(test)]
    fn open(
        &mut self,
        module: &Module,
        launch: impl FnOnce() -> Result<Command, String>,
        timeout: Duration,
        active: impl Fn() -> bool,
        browser: impl FnOnce(&reqwest::Url) -> Result<(), String>,
    ) -> Result<(), String> {
        let url = module_url(module)?;
        self.ensure(&module.id, launch, timeout, &active)?;
        if !active() {
            return Err("节点已停止，取消打开链上应用".into());
        }
        browser(&url)
    }

    /// 等待指定宿主及其业务进程退出，然后才允许接管相同 HTTPS 端口。
        fn retire(&mut self, id: &str, timeout: Duration) -> Result<(), String> {
        let Some(process) = self.children.get_mut(id) else {
            return Ok(());
        };
        process.ready = false;
        drop(process.child.stdin.take());
        let deadline = Instant::now() + timeout;
        loop {
            if process
                .child
                .try_wait()
                .map_err(|error| error.to_string())?
                .is_some()
            {
                self.children.remove(id);
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(format!("模块 {id} 尚未确认退出"));
            }
            std::thread::sleep(POLL);
        }
    }

    fn replace(
        &mut self,
        id: &str,
        candidate: Command,
        previous: Command,
        start_timeout: Duration,
        stop_timeout: Duration,
        active: impl Fn() -> bool,
        commit: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        if !active() {
            return Err("公民链节点尚未就绪".into());
        }
        let was_running = if let Some(process) = self.children.get_mut(id) {
            process.ready && process.child.try_wait().map_err(|error| error.to_string())?.is_none()
        } else { false };
        self.retire(id, stop_timeout)?;
        let result = self
            .ensure(id, || Ok(candidate), start_timeout, &active)
            .and_then(|()| {
                if !active() {
                    return Err("节点正在停止，取消模块切换".into());
                }
                commit()
            });
        match result {
            Ok(()) => Ok(()),
            Err(error) => {
                self.retire(id, stop_timeout)
                    .map_err(|stop| format!("模块更新失败：{error}；{stop}"))?;
                if active() && was_running {
                    self.ensure(id, || Ok(previous), start_timeout, active)
                        .map_err(|restart| {
                            format!("模块更新失败：{error}；原版本启动失败：{restart}")
                        })?;
                    Err(format!("模块更新失败，已恢复原版本：{error}"))
                } else {
                    Err(error)
                }
            }
        }
    }

    fn stop(&mut self, timeout: Duration) -> Result<(), String> {
        for process in self.children.values_mut() {
            process.ready = false;
            drop(process.child.stdin.take());
        }
        let deadline = Instant::now() + timeout;
        while !self.children.is_empty() {
            self.children
                .retain(|_, process| !matches!(process.child.try_wait(), Ok(Some(_))));
            if self.children.is_empty() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("链上应用尚未确认退出".into());
            }
            std::thread::sleep(POLL);
        }
        Ok(())
    }
}

fn module_process(id: &str) -> Result<Arc<Mutex<Apps>>, String> {
    let mut processes = APPS.lock().map_err(|_| "无法获取链上应用进程状态")?;
    Ok(processes.entry(id.to_owned()).or_default().clone())
}

fn register(apps: &Apps, module: &Module, epoch: u64) -> Result<(), String> {
    let address = apps.children.get(&module.id).filter(|process| process.ready)
        .and_then(|process| process.address).ok_or("模块未交付回环地址")?;
    publish_route(module, epoch, Some(address))
}

fn start_module(app: &AppHandle, root: &Path, data: &Path, module: &Module, epoch: u64) -> Result<(), String> {
    let process = module_process(&module.id)?;
    let mut apps = process.lock().map_err(|_| "无法锁定模块进程")?;
    apps.ensure(&module.id, || command(app, root, data, module), START_TIMEOUT, || crate::on::current(epoch))?;
    if !crate::on::current(epoch) {
        return Err("节点已停止，取消发布模块路由".into());
    }
    register(&apps, module, epoch)
}

#[tauri::command]
pub(crate) fn get_onapp_modules(app: AppHandle) -> Result<Vec<ModuleView>, String> {
    let root = bundled(&app)?;
    let modules = catalog(&root)?;
    modules
        .into_iter()
        .map(|module| {
            let icon = std::fs::read(root.join("icons").join(&module.icon))
                .map_err(|_| format!("找不到模块 {} 的图标", module.id))?;
            if icon.len() > 256 * 1024 || !icon.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err(format!("模块 {} 的图标无效", module.id));
            }
            Ok(ModuleView {
                icon_data: format!("data:image/png;base64,{}", STANDARD.encode(icon)),
                module,
            })
        })
        .collect()
}

#[tauri::command]
pub(crate) fn get_module_autostart(app: AppHandle) -> Result<Vec<ModuleAutostart>, String> {
    let preferences = settings(&national_data_dir(&app)?.join("onapp.json"))?;
    let node_enabled = app.autolaunch().is_enabled().unwrap_or_else(|error| {
        eprintln!("[默认启动] 无法读取公民链登录项: {error}");
        false
    });
    Ok(autostart_options(catalog(&bundled(&app)?)?, &preferences, node_enabled))
}

fn autostart_options(
    modules: Vec<Module>,
    preferences: &Settings,
    node_enabled: bool,
) -> Vec<ModuleAutostart> {
    let enabled = |id: &str| preferences.autostart.contains(id);
    let mut options = modules
        .into_iter()
        .map(|module| ModuleAutostart {
            enabled: enabled(&module.id),
            id: module.id,
            name: module.name,
            fixed: false,
        })
        .collect::<Vec<_>>();
    options.push(ModuleAutostart {
        id: NODE_AUTOSTART.into(),
        name: "公民链".into(),
        enabled: node_enabled,
        fixed: false,
    });
    options.extend(crate::onstate::MODULES.map(|(id, name, fixed)| ModuleAutostart {
        id: id.into(),
        name: name.into(),
        enabled: fixed || enabled(id),
        fixed,
    }));
    options
}

#[tauri::command]
pub(crate) fn set_module_autostart(
    app: AppHandle,
    module_id: String,
    enabled: bool,
) -> Result<(), String> {
    // 公民链的登录启动由操作系统管理。业务模块仍在节点就绪后按机构设置启动。
    if module_id == NODE_AUTOSTART {
        let _guard = SETTINGS.lock().map_err(|_| "无法获取默认启动设置锁")?;
        let startup = app.autolaunch();
        if startup.is_enabled().ok() != Some(enabled) {
            if enabled {
                startup.enable()
            } else {
                startup.disable()
            }
            .map_err(|error| error.to_string())?;
        }
        if startup.is_enabled().map_err(|error| error.to_string())? != enabled {
            return Err("系统未应用公民链登录启动设置".into());
        }
        return Ok(());
    }
    match crate::onstate::MODULES.iter().find(|(id, _, _)| *id == module_id.as_str()) {
        Some((_, _, true)) => return Err("公民付随节点启停".into()),
        Some(_) => {}
        None => {
            module(&bundled(&app)?, &module_id)?;
        }
    }
    let path = national_data_dir(&app)?.join("onapp.json");
    // 自启设置的读改写独立串行，启动等待不占用设置锁。
    let _guard = SETTINGS.lock().map_err(|_| "无法获取链上应用设置锁")?;
    set_autostart(&path, module_id, enabled)
}

fn set_autostart(path: &Path, id: String, enabled: bool) -> Result<(), String> {
    let mut preferences = settings(path)?;
    if enabled {
        preferences.autostart.insert(id);
    } else {
        preferences.autostart.remove(&id);
    }
    let json = serde_json::to_string(&preferences).map_err(|error| error.to_string())?;
    write_text_atomic(path, &json)
}

#[tauri::command]
pub(crate) async fn open_onapp_module(app: AppHandle, module_id: String) -> Result<(), String> {
    // 在排队前记录当前节点代次，旧请求不能跨停机或重启打开浏览器。
    let epoch = crate::on::node_epoch();
    tauri::async_runtime::spawn_blocking(move || {
        let root = bundled(&app)?;
        let module = module(&root, &module_id)?;
        let data = national_data_dir(&app)?;
        ensure_platform(&app, &root, &data, epoch)?;
        start_module(&app, &root, &data, &module, epoch)?;
        if !crate::on::current(epoch) {
            return Err("节点已停止，取消打开链上应用".into());
        }
        crate::on::open_browser(&module_url(&module)?)
    })
    .await
    .map_err(|error| format!("打开链上应用任务失败: {error}"))?
}

pub(crate) fn default_modules(app: &AppHandle) -> Result<BTreeSet<String>, String> {
    Ok(settings(&national_data_dir(app)?.join("onapp.json"))?.autostart)
}

pub(crate) fn start_defaults(app: &AppHandle, epoch: u64, enabled: &BTreeSet<String>) -> Result<(), String> {
    let data = national_data_dir(app)?;
    let root = bundled(app)?;
    ensure_platform(app, &root, &data, epoch)?;
    for module in catalog(&root)?.into_iter().filter(|module| enabled.contains(&module.id)) {
        let (app, root, data) = (app.clone(), root.clone(), data.clone());
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = start_module(&app, &root, &data, &module, epoch) {
                eprintln!("[链上应用] 自启 {} 失败: {error}", module.id);
            }
        });
    }
    Ok(())
}

pub(crate) fn stop() {
    if let Ok(processes) = APPS.lock() {
        for process in processes.values() {
            if let Err(error) = process.lock().map_err(|_| "无法锁定模块进程".to_owned())
                .and_then(|mut apps| apps.stop(STOP_TIMEOUT))
            {
                eprintln!("[链上应用] 停止模块失败: {error}");
            }
        }
    }
    let result = PLATFORM_PROCESS.lock().map_err(|_| "无法获取链上应用公共宿主".to_owned())
        .and_then(|mut platform| platform.stop(STOP_TIMEOUT));
    if let Err(error) = result {
        eprintln!("[链上应用] 公共宿主停止失败: {error}");
    }
}

// 独立包与节点通过各模块的本机私有套接字交接。

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Package {
    id: String,
    host: u32,
    database: String,
    platform: String,
}

impl Package {
    fn read(root: &Path, id: &str) -> Result<Self, String> {
        let raw = read_text(&root.join(format!("{id}.json")))?.ok_or("缺少模块安装清单")?;
        let mut package: Self = serde_json::from_str(&raw).map_err(|error| error.to_string())?;
        if package.platform == "macos-arm64" { package.platform = "macos".into(); }
        if package.id != id
            || package.host != 2
            || !matches!(package.platform.as_str(), "macos" | "windows" | "linux-arm" | "linux-amd")
            || package.database.len() != 64
            || !package.database.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("餐饮包与当前宿主平台或合同不兼容".into());
        }
        Ok(package)
    }
}

pub(crate) fn version_dir(version: &str) -> Result<&str, String> {
    nodecontrol::module::valid_selection(version).then_some(version).ok_or_else(|| "模块版本目录无效".into())
}

fn packages(data: &Path, id: &str) -> PathBuf {
    data.join("onapp/packages").join(id)
}

fn verify_package(path: &Path, root: &Path, entry: &Module) -> Result<(), String> {
    let resources = nodecontrol::module::resources(path);
    if Package::read(&resources, &entry.id)? != Package::read(root, &entry.id)? || catalog(&resources)? != [entry.clone()] {
        return Err("候选包的机构库结构或模块配置与当前节点不兼容".into());
    }
    Ok(())
}

fn active_package(packages: &Path, root: &Path, entry: &Module) -> Result<Option<PathBuf>, String> {
    let Some((version, existing)) = nodecontrol::module::active(packages, &entry.id)? else { return Ok(None); };
    let selection = if cfg!(target_os = "macos") && !nodecontrol::module::resources(&existing).join("module.json").exists() {
        // 原独立包已经写入活动标记，只复用通过既有签名与机构库合同核验的版本。
        nodecontrol::module::verify_signature(&existing, &entry.id).map(|()| existing)
    } else {
        nodecontrol::module::candidate(packages, &entry.id, &version)
    };
    let candidate = selection
        .and_then(|path| { verify_package(&path, root, entry)?; Ok(path) });
    match candidate {
        Ok(path) => Ok(Some(path)),
        Err(error) => {
            eprintln!("[链上应用] {} 独立包不兼容，使用随节点交付的运行件: {error}", entry.id);
            Ok(None)
        }
    }
}

pub(crate) fn install_package(app: &AppHandle, id: &str, request: &str) -> Result<(), String> {
    let epoch = crate::on::node_epoch();
    if !crate::on::current(epoch) {
        return Err("公民链节点尚未就绪".into());
    }
    let data = national_data_dir(app)?;
    if id == "onapp" {
        return install_worker(app, &data, request, epoch);
    }
    let root = bundled(app)?;
    let entry = module(&root, id)?;
    ensure_platform(app, &root, &data, epoch)?;
    let packages = packages(&data, id);
    let version = version_dir(request)?;
    let path = nodecontrol::module::candidate(&packages, id, version)?;
    verify_package(&path, &root, &entry)?;
    let process = module_process(id)?;
    let mut apps = process.lock().map_err(|_| "无法锁定模块进程")?;
    let previous = active_package(&packages, &root, &entry)?;
    if previous.as_deref() == Some(path.as_path()) {
        apps.ensure(
            id,
            || application_command(app, &root, &data, &entry, Some(&path)),
            START_TIMEOUT,
            || crate::on::current(epoch),
        )?;
        return register(&apps, &entry, epoch);
    }
    let candidate = application_command(app, &root, &data, &entry, Some(&path))?;
    let previous = application_command(app, &root, &data, &entry, previous.as_deref())?;
    publish_route(&entry, epoch, None)?;
    let result = apps.replace(
        id,
        candidate,
        previous,
        START_TIMEOUT,
        STOP_TIMEOUT,
        || crate::on::current(epoch),
        || write_text_atomic(&packages.join("current"), version),
    );
    if apps.children.get(id).is_some_and(|process| process.ready) && crate::on::current(epoch) {
        register(&apps, &entry, epoch)?;
    }
    result
}

pub(crate) fn listen_for_install(app: AppHandle) -> Result<(), String> {
    let data = national_data_dir(&app)?;
    listen_for_module_install(app.clone(), "onapp".into(), packages(&data, "onapp"), install_package)?;
    for entry in catalog(&bundled(&app)?)? {
        let path = packages(&data, &entry.id);
        listen_for_module_install(app.clone(), entry.id, path, install_package)?;
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) use nodecontrol::module::watch_local as listen_for_module_install;

#[cfg(unix)]
pub(crate) fn listen_for_module_install(
    app: AppHandle,
    id: String,
    path: PathBuf,
    install: fn(&AppHandle, &str, &str) -> Result<(), String>,
) -> Result<(), String> {
    use std::os::unix::fs::FileTypeExt;
    use std::os::unix::net::{UnixListener, UnixStream};

    private::Directory::open(&path, true)?;
    let socket = path.join("install");
    match std::fs::symlink_metadata(&socket) {
        Ok(meta) if meta.file_type().is_socket() => match UnixStream::connect(&socket) {
            Ok(_) => return Err("已有节点监听模块安装".into()),
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
                std::fs::remove_file(&socket).map_err(|e| e.to_string())?;
            }
            Err(error) => return Err(error.to_string()),
        },
        Ok(_) => return Err("模块安装套接字路径无效".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let listener = UnixListener::bind(&socket).map_err(|error| error.to_string())?;
    std::thread::Builder::new()
        .name("onapp-install".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                if stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .is_err()
                    || stream
                        .set_write_timeout(Some(Duration::from_secs(3)))
                        .is_err()
                {
                    continue;
                }
                let mut request = String::new();
                let read = BufReader::new(&stream).take(82).read_line(&mut request);
                let ack = match (read, request.strip_suffix('\n')) {
                    (Ok(_), Some("status")) => {
                        serde_json::json!({"ready": crate::on::current(crate::on::node_epoch())})
                    }
                    (Ok(_), Some(version)) => match nodecontrol::module::begin(&id).and_then(|_busy| install(&app, &id, version)) {
                        Ok(()) => serde_json::json!({"installed": version}),
                        Err(error) => serde_json::json!({"error": error}),
                    },
                    _ => serde_json::json!({"error": "模块安装请求无效"}),
                };
                let _ = writeln!(&mut stream, "{ack}");
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/onapp.rs"]
mod tests;
