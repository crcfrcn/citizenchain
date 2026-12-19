//! 链上应用的节点侧启动、默认自启和浏览器入口。

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nodedesktop::security::{national_data_dir, read_text, write_text_atomic};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const PLATFORM_TIMEOUT: Duration = Duration::from_secs(60);
const START_TIMEOUT: Duration = Duration::from_secs(660);
const STOP_TIMEOUT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(25);
const PLATFORM: &str = ".platform";

// 奇数代表一次已就绪的节点运行。停机先使代次失效，再等待正在启动的应用退出。
static EPOCH: AtomicU64 = AtomicU64::new(0);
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
        || url.fragment().is_some()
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
    #[cfg(target_os = "macos")]
    let installed = active_package(&packages(data, &module.id), root, module)?;
    #[cfg(not(target_os = "macos"))]
    let installed: Option<PathBuf> = None;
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
        |package| package.join("Contents/MacOS/onapp"),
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
    command.arg(&module.id).env("ONAPP_INGRESS", "1");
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
    let binary = root.join(format!("onapp{}", std::env::consts::EXE_SUFFIX));
    let desktop = app.clone();
    let incoming = move |id: String| {
        let app = desktop.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let result = (|| {
                let root = bundled(&app)?;
                let entry = module(&root, &id)?;
                let data = national_data_dir(&app)?;
                start_module(&app, &root, &data, &entry, epoch)
            })();
            if let Err(error) = result {
                let _ = publish_route(&id, None);
                eprintln!("[链上应用] 按需启动 {id} 失败: {error}");
            }
        });
    };
    PLATFORM_PROCESS.lock().map_err(|_| "无法获取链上应用公共宿主")?.ensure_with_events(
        PLATFORM, || serve_command(app, root, data, &binary), PLATFORM_TIMEOUT,
        || current(epoch), Some(Box::new(incoming)),
    )
}

type Activation = Box<dyn Fn(String) + Send>;

fn publish_route(id: &str, address: Option<SocketAddr>) -> Result<(), String> {
    let mut platform = PLATFORM_PROCESS.lock().map_err(|_| "无法获取链上应用公共宿主")?;
    let stdin = platform.children.get_mut(PLATFORM).and_then(|process| process.child.stdin.as_mut())
        .ok_or("链上应用路由通道不可用")?;
    writeln!(stdin, "{}", serde_json::json!({"module": id, "address": address}))
        .map_err(|error| error.to_string())
}

fn event(reader: &mut impl BufRead) -> Result<serde_json::Value, String> {
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = (&mut *reader).take(2049).read_until(b'\n', &mut line)
            .map_err(|error| error.to_string())?;
        if read == 0 || read > 2048 {
            let kind = if read == 0 { std::io::ErrorKind::UnexpectedEof } else { std::io::ErrorKind::InvalidData };
            return Err(std::io::Error::from(kind).to_string());
        }
        if let Ok(value) = serde_json::from_slice(&line) {
            return Ok(value);
        }
    }
}

fn readiness(reader: &mut impl BufRead, id: &str) -> Result<Option<SocketAddr>, String> {
    loop {
        let value = event(reader)?;
        let Some(ready) = value.get("onapp_ready") else { continue };
        if ready.as_str() != Some(id) {
            return Err("链上应用就绪回执的模块不匹配".into());
        }
        return value.get("address").filter(|value| !value.is_null()).map(|value| {
            let address: SocketAddr = serde_json::from_value(value.clone())
                .map_err(|_| "模块监听地址格式无效")?;
            if address.ip() != Ipv4Addr::LOCALHOST || address.port() < 1024 {
                return Err("模块监听地址必须是本机回环端口");
            }
            Ok(address)
        }).transpose().map_err(str::to_owned);
    }
}

fn wait_ready(
    child: &mut Child,
    id: &str,
    timeout: Duration,
    active: impl Fn() -> bool,
    activation: Option<Activation>,
) -> Result<Option<SocketAddr>, String> {
    let stdout = child.stdout.take().ok_or("链上应用未提供就绪通道")?;
    let (send, receive) = mpsc::sync_channel(1);
    let id = id.to_owned();
    std::thread::Builder::new()
        .name("onapp-ready".into())
        .spawn(move || {
            let mut reader = BufReader::new(stdout);
            let ready = readiness(&mut reader, &id);
            let accepted = ready.is_ok();
            if send.send(ready).is_ok() && accepted {
                if let Some(activate) = activation {
                    while let Ok(value) = event(&mut reader) {
                        if let Some(id) = value.get("onapp_start").and_then(|value| value.as_str()) {
                            activate(id.to_owned());
                        }
                    }
                }
            }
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
                let address = result?;
                if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                    return Err(format!("链上应用在启动期间退出: {status}"));
                }
                return Ok(address);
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
        self.ensure_with_events(id, launch, timeout, active, None)
    }

    fn ensure_with_events(
        &mut self,
        id: &str,
        launch: impl FnOnce() -> Result<Command, String>,
        timeout: Duration,
        active: impl Fn() -> bool,
        activation: Option<Activation>,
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
        let result = wait_ready(&mut process.child, id, timeout, active, activation);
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
    #[cfg(any(target_os = "macos", test))]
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

    #[cfg(any(target_os = "macos", test))]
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
                if active() {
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

fn register(apps: &Apps, id: &str) -> Result<(), String> {
    let address = apps.children.get(id).filter(|process| process.ready)
        .and_then(|process| process.address).ok_or("模块未交付回环地址")?;
    publish_route(id, Some(address))
}

fn start_module(app: &AppHandle, root: &Path, data: &Path, module: &Module, epoch: u64) -> Result<(), String> {
    let process = module_process(&module.id)?;
    let mut apps = process.lock().map_err(|_| "无法锁定模块进程")?;
    apps.ensure(&module.id, || command(app, root, data, module), START_TIMEOUT, || current(epoch))?;
    if !current(epoch) {
        return Err("节点已停止，取消发布模块路由".into());
    }
    register(&apps, &module.id)
}

pub(crate) fn node_epoch() -> u64 {
    EPOCH.load(Ordering::Acquire)
}

pub(crate) fn current(epoch: u64) -> bool {
    epoch % 2 == 1 && EPOCH.load(Ordering::Acquire) == epoch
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
    let enabled = |id: &str| preferences.autostart.contains(id);
    let mut options = catalog(&bundled(&app)?)?
        .into_iter()
        .map(|module| ModuleAutostart {
            enabled: enabled(&module.id),
            id: module.id,
            name: module.name,
            fixed: false,
        })
        .collect::<Vec<_>>();
    options.extend(crate::onstate::MODULES.map(|(id, name, fixed)| ModuleAutostart {
        id: id.into(),
        name: name.into(),
        enabled: fixed || enabled(id),
        fixed,
    }));
    Ok(options)
}

#[tauri::command]
pub(crate) fn set_module_autostart(
    app: AppHandle,
    module_id: String,
    enabled: bool,
) -> Result<(), String> {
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
    let epoch = EPOCH.load(Ordering::Acquire);
    tauri::async_runtime::spawn_blocking(move || {
        let root = bundled(&app)?;
        let module = module(&root, &module_id)?;
        let data = national_data_dir(&app)?;
        ensure_platform(&app, &root, &data, epoch)?;
        start_module(&app, &root, &data, &module, epoch)?;
        if !current(epoch) {
            return Err("节点已停止，取消打开链上应用".into());
        }
        crate::on::open_browser(&module_url(&module)?)
    })
    .await
    .map_err(|error| format!("打开链上应用任务失败: {error}"))?
}

fn autostart(app: &AppHandle, epoch: u64) -> Result<(), String> {
    let data = national_data_dir(app)?;
    let root = bundled(app)?;
    ensure_platform(app, &root, &data, epoch)?;
    let preferences = settings(&data.join("onapp.json"))?;
    let installed = catalog(&root)?;
    for module in preferences.enabled(&installed).cloned() {
        if !current(epoch) {
            break;
        }
        let (app, root, data) = (app.clone(), root.clone(), data.clone());
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = start_module(&app, &root, &data, &module, epoch) {
                eprintln!("[链上应用] 自启 {} 失败: {error}", module.id);
            }
        });
    }
    Ok(())
}

fn autostart_onstate(app: &AppHandle, epoch: u64) -> Result<(), String> {
    crate::onstate::start_platform(app, epoch)?;
    let preferences = settings(&national_data_dir(app)?.join("onapp.json"))?;
    for (id, _, fixed) in crate::onstate::MODULES {
        if !fixed && preferences.autostart.contains(id) && current(epoch) {
            if let Err(error) = crate::onstate::request_module(app, id, epoch) {
                eprintln!("[链上中国] 自启 {id} 失败: {error}");
            }
        }
    }
    Ok(())
}

pub(crate) fn node_started(app: &AppHandle) {
    let epoch = EPOCH.fetch_or(1, Ordering::AcqRel) | 1;
    for (name, start) in [
        ("链上应用", autostart as fn(&AppHandle, u64) -> Result<(), String>),
        ("链上中国", autostart_onstate),
    ] {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = start(&app, epoch) {
                eprintln!("[{name}] 公共宿主启动失败: {error}");
            }
        });
    }
}

pub(crate) fn node_stopping() {
    let _ = EPOCH.fetch_update(Ordering::AcqRel, Ordering::Acquire, |epoch| {
        (epoch % 2 == 1).then(|| epoch.wrapping_add(1))
    });
    crate::onstate::stop_onstate();
    if let Ok(processes) = APPS.lock() {
        for (id, process) in processes.iter() {
            if let Err(error) = publish_route(id, None) {
                eprintln!("[链上应用] 取消路由 {id} 失败: {error}");
            }
            if let Err(error) = process.lock().map_err(|_| "无法锁定模块进程".to_owned())
                .and_then(|mut apps| apps.stop(STOP_TIMEOUT))
            {
                eprintln!("[链上应用] 停止 {id} 失败: {error}");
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

#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Package {
    id: String,
    host: u32,
    database: String,
    platform: String,
}

#[cfg(any(target_os = "macos", test))]
impl Package {
    fn read(root: &Path, id: &str) -> Result<Self, String> {
        let raw = read_text(&root.join(format!("{id}.json")))?.ok_or("缺少模块安装清单")?;
        let package: Self = serde_json::from_str(&raw).map_err(|error| error.to_string())?;
        if package.id != id
            || package.host != 2
            || package.platform != "macos-arm64"
            || package.database.len() != 64
            || !package.database.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("餐饮包与当前宿主平台或合同不兼容".into());
        }
        Ok(package)
    }
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn version_dir(version: &str) -> Result<&str, String> {
    let (number, serial) = version.split_once('-').ok_or("模块版本目录无效")?;
    let fields: Vec<_> = number.split('.').collect();
    if version.len() > 80
        || fields.len() != 3
        || !fields
            .iter()
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        || serial.len() != 32
        || !serial.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("模块版本目录无效".into());
    }
    Ok(version)
}

#[cfg(target_os = "macos")]
fn packages(data: &Path, id: &str) -> PathBuf {
    data.join("onapp/packages").join(id)
}

#[cfg(target_os = "macos")]
fn verify_package(path: &Path, root: &Path, entry: &Module) -> Result<(), String> {
    let resources = path.join("Contents/Resources");
    private::Directory::open(&resources, false)?;
    let signature = Command::new("/usr/bin/codesign").args([
        "--verify", "--deep", "--strict", "--all-architectures",
        &format!(r#"-R=identifier "macOS.citizenchain.{}" and anchor apple generic and certificate leaf[subject.OU] = "MHYMVRN6FC""#, entry.id),
    ]).arg(path).status().map_err(|error| error.to_string())?;
    if !signature.success() {
        return Err("餐饮模块签名无效".into());
    }
    if Package::read(&resources, &entry.id)? != Package::read(root, &entry.id)? || catalog(&resources)? != [entry.clone()]
    {
        return Err("餐饮包的机构库结构或模块配置与当前节点不兼容".into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn active_package(packages: &Path, root: &Path, entry: &Module) -> Result<Option<PathBuf>, String> {
    if !packages.try_exists().map_err(|error| error.to_string())? {
        return Ok(None);
    }
    let Some(version) = read_text(&packages.join("current"))? else {
        return Ok(None);
    };
    let path = packages
        .join("versions")
        .join(version_dir(version.trim())?)
        .join(format!("{}.app", entry.id));
    if let Err(error) = verify_package(&path, root, entry) {
        eprintln!("[链上应用] 餐饮独立包与当前节点不兼容，使用随节点交付的运行件: {error}");
        return Ok(None);
    }
    Ok(Some(path))
}

#[cfg(target_os = "macos")]
fn install_package(app: &AppHandle, id: &str, request: &str) -> Result<(), String> {
    let epoch = EPOCH.load(Ordering::Acquire);
    if !current(epoch) {
        return Err("公民链节点尚未就绪".into());
    }
    let root = bundled(app)?;
    let entry = module(&root, id)?;
    let data = national_data_dir(app)?;
    ensure_platform(app, &root, &data, epoch)?;
    let packages = packages(&data, id);
    let version = version_dir(request)?;
    let path = packages.join("versions").join(version).join(format!("{id}.app"));
    verify_package(&path, &root, &entry)?;
    let process = module_process(id)?;
    let mut apps = process.lock().map_err(|_| "无法锁定餐饮进程")?;
    let previous = active_package(&packages, &root, &entry)?;
    if previous.as_deref() == Some(path.as_path()) {
        apps.ensure(
            id,
            || application_command(app, &root, &data, &entry, Some(&path)),
            START_TIMEOUT,
            || current(epoch),
        )?;
        return register(&apps, id);
    }
    let candidate = application_command(app, &root, &data, &entry, Some(&path))?;
    let previous = application_command(app, &root, &data, &entry, previous.as_deref())?;
    publish_route(id, None)?;
    let result = apps.replace(
        id,
        candidate,
        previous,
        START_TIMEOUT,
        STOP_TIMEOUT,
        || current(epoch),
        || write_text_atomic(&packages.join("current"), version),
    );
    if apps.children.get(id).is_some_and(|process| process.ready) && current(epoch) {
        register(&apps, id)?;
    }
    result
}

#[cfg(target_os = "macos")]
pub(crate) fn listen_for_install(app: AppHandle) -> Result<(), String> {
    for entry in catalog(&bundled(&app)?)? {
        let path = packages(&national_data_dir(&app)?, &entry.id);
        listen_for_module_install(app.clone(), entry.id, path, install_package)?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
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
                        serde_json::json!({"ready": current(EPOCH.load(Ordering::Acquire))})
                    }
                    (Ok(_), Some(version)) => match install(&app, &id, version) {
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
