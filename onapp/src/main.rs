//! 节点管理的链上应用宿主。

#[cfg(test)]
#[macro_use]
#[path = "tests/host.rs"]
mod host_tests;
mod modules;
#[cfg(feature = "personal")]
#[path = "../personal/src/workspace.rs"]
mod personal;
#[path = "self.rs"]
mod self_registration;
mod session;
mod web;

use std::io::Read;
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    if let Err(error) = serve().await {
        // 父进程只接收枚举错误，禁止把连接串、文件路径或凭据抄入界面。
        let code = if error.contains("数据库") || error.contains("postgres") { "database" }
            else if error.contains("HTTPS") || error.contains("证书") { "tls" }
            else if error.contains("RPC") || error.contains("链上状态") { "chain" }
            else if error.contains("资源") || error.contains("安装清单") { "resources" }
            else { "startup" };
        println!("{}", serde_json::json!({"onapp_error":code}));
        std::process::exit(1);
    }
}

async fn serve() -> Result<(), String> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if let [verb, module] = args.as_slice()
        && verb == "supports-module"
    {
        return if modules::supports(module) {
            Ok(())
        } else {
            Err("该应用没有安装可启动的宿主".into())
        };
    }
    let data = PathBuf::from(std::env::var_os("ONAPP_DATA_DIR").ok_or("缺少链上应用数据目录")?);
    if !data.is_absolute() {
        return Err("链上应用数据目录必须为绝对路径".into());
    }
    let module = match args.as_slice() {
        [verb, zone] if verb == "authorize-tls" && cfg!(feature = "platform") => {
            let zone = zone.to_owned();
            return tokio::task::spawn_blocking(move || crate::web::authorize_certificate(&data, &zone))
                .await.map_err(|error| error.to_string())?;
        }
        [verb] if verb == "serve" && cfg!(feature = "platform") => None,
        [verb, module] if verb == "serve" && modules::supports(module) => Some(module.as_str()),
        _ => return Err("用法：onapp serve [module-id] 或 onapp authorize-tls <zone>".into()),
    };

    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let resources = if let Some(path) = std::env::var_os("ONAPP_RESOURCES") {
        Some(PathBuf::from(path)).filter(|path| path.is_absolute())
    } else if cfg!(feature = "all") {
        executable.parent().map(PathBuf::from)
    } else {
        executable.parent().and_then(std::path::Path::parent).map(|contents| contents.join("Resources"))
    }.ok_or("找不到链上应用资源")?;
    let config = module.map(|id| modules::Config::load(&resources, &data, id)).transpose()?;
    if let Some(config) = &config {
        config.verify_files()?;
    }
    // 宿主只核对清单。首个已核验主体进入业务时才开对应模块库。
    let Some(config) = config else {
        modules::manifest(&resources)?;
        let parent = parent_shutdown();
        println!(r#"{{"onapp_ready":".platform"}}"#);
        let _ = parent.await;
        return Ok(());
    };
    let database = std::env::var("DATABASE_URL").map_err(|_| "节点未交付数据库连接")?;
    let store = onpsql::Store::open(&database)?;
    web::serve(config, store, parent_shutdown()).await
}

fn parent_shutdown() -> tokio::sync::oneshot::Receiver<()> {
    // 关闭父管道时退出公共宿主，或排空业务模块的 HTTPS 和站点进程。
    let (notify, parent) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = std::io::copy(
            &mut std::io::stdin().lock().take(u64::MAX),
            &mut std::io::sink(),
        );
        let _ = notify.send(());
    });
    parent
}
