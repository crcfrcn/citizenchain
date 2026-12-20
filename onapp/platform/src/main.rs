//! 节点管理的链上应用宿主。

#[cfg(test)]
#[path = "../tests/host.rs"]
mod host_tests;
mod modules;
#[cfg(feature = "personal")]
#[path = "../../personal/src/workspace.rs"]
mod personal;
#[path = "self.rs"]
mod self_registration;
mod session;
mod staff;
mod web;

use std::io::Read;
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    if let Err(error) = serve().await {
        eprintln!("[链上应用] {error}");
        std::process::exit(1);
    }
}

async fn serve() -> Result<(), String> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let data = PathBuf::from(std::env::var_os("ONAPP_DATA_DIR").ok_or("缺少链上应用数据目录")?);
    if !data.is_absolute() {
        return Err("链上应用数据目录必须为绝对路径".into());
    }
    let module = match args.as_slice() {
        [verb, zone] if verb == "authorize-tls" && cfg!(feature = "platform") => {
            let zone = zone.to_owned();
            return tokio::task::spawn_blocking(move || onstate::ApplicationCertificate::authorize(&data, &zone))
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
    let database = std::env::var("DATABASE_URL").map_err(|_| "节点未交付数据库连接")?;
    if !onpsql::database_url_targets_local_host_only(&database)? {
        return Err("链上应用数据库必须属于本机节点".into());
    }

    // 节点随包的公共宿主负责公共控制库迁移；独立业务宿主只打开已初始化的库。
    let initialize = config.is_none();
    let store = tokio::task::spawn_blocking(move || onpsql::Store::open(&database, initialize))
        .await
        .map_err(|error| error.to_string())??;
    let Some(config) = config else {
        return platform(&resources, store).await;
    };

    web::serve(config, store, parent_shutdown()).await
}

async fn platform(resources: &std::path::Path, store: onpsql::Store) -> Result<(), String> {
    let view = onstate::chain_runtime::FinalizedChainView::connect().await?;
    let genesis = format!("0x{}", hex::encode(view.genesis()));
    let catalog = modules::manifest(resources)?;
    for module in &catalog {
        store.application(&module.id, genesis.clone()).initialize()?;
    }
    let parent = parent_shutdown();
    println!(r#"{{"onapp_ready":".platform"}}"#);
    let _ = parent.await;
    Ok(())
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
