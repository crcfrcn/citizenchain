//! 使用独立子进程验证链上应用的启动时序、进程归属和自启配置。
#![allow(clippy::expect_used, clippy::unwrap_used)]

use super::*;
use crate::on::{NODE_AUTOSTART, autostart_options, set_autostart, settings};
use nodedesktop::security::write_text_atomic;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};

const FOOD: &str = "tuyufood";
const MODULES: &str = r#"[
    {"id":"tuyufood","name":"途遇餐饮","icon":"tuyufood.png","url":"https://onapp.example.test/"},
    {"id":"tuyuhotel","name":"途遇酒店","icon":"tuyuhotel.png","url":"https://hotel.example.test/"}
]"#;
const TIMEOUT: Duration = Duration::from_secs(5);
static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let serial = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "citizenchain-onapp-{}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir(&path).expect("创建独占测试目录");
        Self(path)
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn module_fixture() -> Module {
    let module: Vec<Module> = serde_json::from_str(MODULES).expect("模块夹具有效");
    module.into_iter().next().expect("夹具包含餐饮")
}

// 子进程回执随后等待父管道的 EOF；真实主机和商家数据库均由其他步骤验收。
#[test]
#[ignore = "仅由链上应用进程测试按名称拉起"]
fn child() {
    let Ok(mode) = std::env::var("ONAPP_TEST_CHILD") else {
        return;
    };
    match mode.as_str() {
        "ready" => println!(r#"{{"onapp_ready":"tuyufood","address":"127.0.0.1:24004"}}"#),
        "no-address" => println!(r#"{{"onapp_ready":"tuyufood"}}"#),
        "wrong" => println!(r#"{{"onapp_ready":"tuyuhotel"}}"#),
        "exit" => std::process::exit(7),
        "silent" => {}
        "specific" => println!(
            "{}",
            serde_json::json!({"onapp_ready":std::env::var("ONAPP_TEST_READY").unwrap(),"address":"127.0.0.1:24004"})
        ),
        _ => std::process::exit(9),
    }
    std::io::stdout().flush().expect("送出就绪回执");
    std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink()).expect("等待父管道关闭");
    std::process::exit(0);
}

fn fixture(mode: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().expect("取得当前测试可执行件"));
    command
        .args(["--ignored", "--exact", "onapp::tests::child", "--nocapture"])
        .env("ONAPP_TEST_CHILD", mode);
    command
}

#[test]
fn catalog_accepts_only_installed_modules_with_unique_ids_and_https_urls() {
    let temp = TestDirectory::new();
    let root = temp.0.join("onapp-bin");
    assert!(catalog(&root).unwrap().is_empty());
    std::fs::create_dir(&root).unwrap();
    assert!(matches!(catalog(&root), Err(error) if error.contains("清单缺失")));

    let manifest = root.join("modules.json");
    std::fs::write(&manifest, MODULES).unwrap();
    assert_eq!(catalog(&root).unwrap().len(), 2);
    assert_eq!(
        module(&root, "tuyufood").unwrap().url,
        "https://onapp.example.test/"
    );
    assert!(module(&root, "../tuyufood").is_err());

    for malformed in [
        MODULES.replace("tuyuhotel", "tuyufood"),
        MODULES.replace("https://hotel.example.test/", "https://onapp.example.test/"),
        MODULES.replace("https://", "http://"),
        MODULES.replace("https://", "https://username@"),
        MODULES.replace("tuyufood.png", "../tuyufood.png"),
    ] {
        std::fs::write(&manifest, malformed).unwrap();
        assert!(catalog(&root).is_err());
    }
}

#[test]
fn platform_survives_stopping_one_business_module() {
    let mut platform = Apps::default();
    let mut business = Apps::default();
    let platform_command = || {
        let mut command = fixture("specific");
        command.env("ONAPP_TEST_READY", PLATFORM);
        Ok(command)
    };
    platform.ensure(PLATFORM, platform_command, TIMEOUT, || true).unwrap();
    let pid = platform.children[PLATFORM].child.id();
    assert!(business.children.is_empty());
    business.ensure("tuyufood", || Ok(fixture("ready")), TIMEOUT, || true).unwrap();
    business.retire("tuyufood", TIMEOUT).unwrap();
    platform.ensure(PLATFORM, platform_command, TIMEOUT, || true).unwrap();
    assert_eq!(platform.children[PLATFORM].child.id(), pid);
    assert!(business.children.is_empty());
    platform.stop(TIMEOUT).unwrap();
}

#[test]
fn autostart_defaults_off_and_persists_per_module() {
    let temp = TestDirectory::new();
    let path = temp.0.join("onapp.json");
    let modules = serde_json::from_str::<Vec<Module>>(MODULES).expect("有效模块夹具");
    let snapshot = settings(&path).unwrap();
    assert!(snapshot.autostart.is_empty());
    assert!(!path.exists());

    set_autostart(&path, "tuyufood".into(), true).unwrap();
    set_autostart(&path, "registry".into(), true).unwrap();
    let restored = settings(&path).unwrap();
    assert!(restored.autostart.contains("registry"));
    assert!(!restored.autostart.contains("judicial"));
    assert!(!restored.autostart.contains("citizenpay"));
    let enabled = modules.iter()
        .filter(|module| restored.autostart.contains(&module.id))
        .map(|module| module.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(enabled, ["tuyufood"]);
    for login_enabled in [false, true] {
        let options = autostart_options(modules.clone(), &restored, login_enabled);
        assert_eq!(
            options.iter().map(|option| option.id.as_str()).collect::<Vec<_>>(),
            [FOOD, "tuyuhotel", NODE_AUTOSTART, "citizenpay", "registry", "courtyard", "nrc", "prc", "prb", "legislation", "judicial"]
        );
        assert_eq!(options[2].name, "公民链");
        assert_eq!(options[2].enabled, login_enabled);
        assert!(!options[2].fixed);
        assert!(options[3].enabled && options[3].fixed);
        assert!(options[0].enabled && options[4].enabled);
        for option in &options[6..9] {
            assert!(!option.enabled && !option.fixed, "{}", option.id);
        }
    }
    assert_eq!(
        serde_json::to_value(ModuleView {
            module: module_fixture(),
            icon_data: "data:image/png;base64,fixture".into(),
        })
        .unwrap(),
        serde_json::json!({
            "id":"tuyufood","name":"途遇餐饮","icon":"tuyufood.png",
            "url":"https://onapp.example.test/","iconData":"data:image/png;base64,fixture"
        })
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        r#"{"autostart":["registry","tuyufood"]}"#
    );
    for id in ["nrc", "prc", "prb"] {
        set_autostart(&path, id.into(), true).unwrap();
        let saved = autostart_options(modules.clone(), &settings(&path).unwrap(), false);
        assert!(saved.iter().any(|item| item.id == id && item.enabled && !item.fixed));
    }
    set_autostart(&path, "tuyufood".into(), false).unwrap();
    let restored = settings(&path).unwrap();
    assert!(modules.iter().all(|module| !restored.autostart.contains(&module.id)));
    assert!(restored.autostart.contains("registry"));
    std::fs::write(&path, "{").unwrap();
    assert!(set_autostart(&path, "tuyufood".into(), true).is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "{");
}

#[test]
fn parallel_opens_reuse_one_ready_child_and_stop_reaps_it() {
    let apps = Arc::new(Mutex::new(Apps::default()));
    let launches = Arc::new(AtomicUsize::new(0));
    let starting = Arc::new(Barrier::new(2));
    std::thread::scope(|scope| {
        for _ in 0..2 {
            let (apps, launches, starting) = (apps.clone(), launches.clone(), starting.clone());
            scope.spawn(move || {
                starting.wait();
                apps.lock()
                    .unwrap()
                    .open(
                        &module_fixture(),
                        || {
                            launches.fetch_add(1, Ordering::Relaxed);
                            Ok(fixture("ready"))
                        },
                        TIMEOUT,
                        || true,
                        |url| {
                            assert_eq!(url.as_str(), "https://onapp.example.test/");
                            Ok(())
                        },
                    )
                    .expect("就绪后打开模块");
            });
        }
    });
    assert_eq!(launches.load(Ordering::Relaxed), 1);
    let mut apps = apps.lock().unwrap();
    assert!(apps.children["tuyufood"].ready);
    apps.stop(TIMEOUT).expect("回收测试子进程");
    assert!(apps.children.is_empty());
}

#[test]
fn wrong_receipt_exit_and_timeout_never_open_browser() {
    assert!(matches!(readiness(&mut &b""[..], FOOD), Ok(Readiness::Closed)));
    for (mode, timeout, expected) in [
        ("wrong", TIMEOUT, "模块不匹配"),
        ("no-address", TIMEOUT, "未交付回环地址"),
        ("exit", TIMEOUT, "退出"),
        ("silent", Duration::from_millis(180), "就绪超时"),
    ] {
        let mut apps = Apps::default();
        let result = apps.open(
            &module_fixture(),
            || Ok(fixture(mode)),
            timeout,
            || true,
            |_| panic!("未收到匹配的就绪回执就打开了浏览器"),
        );
        // 子进程先退出时，EOF 与退出状态的到达顺序由操作系统决定。
        let error = result.unwrap_err();
        assert!(
            error.contains(expected)
                || (mode == "exit" && error == "链上应用就绪回执缺失，输出已关闭"),
            "{mode}: {error}"
        );
        assert!(!apps.children["tuyufood"].ready);
        apps.stop(TIMEOUT).expect("回收失败的子进程");
    }
}

#[test]
fn stopped_generation_never_launches_or_opens() {
    let mut apps = Apps::default();
    let error = apps
        .open(
            &module_fixture(),
            || panic!("停止状态不能拉起模块"),
            TIMEOUT,
            || false,
            |_| panic!("停止状态不能打开浏览器"),
        )
        .unwrap_err();
    assert!(error.contains("尚未就绪"));
    assert!(apps.children.is_empty());
}

// 节点停止发生在子进程创建之后，旧代次也不能打开浏览器。
#[test]
fn stopping_during_readiness_closes_the_owned_child() {
    let mut apps = Apps::default();
    let polls = AtomicUsize::new(0);
    let result = apps.open(
        &module_fixture(),
        || Ok(fixture("silent")),
        TIMEOUT,
        || polls.fetch_add(1, Ordering::Relaxed) == 0,
        |_| panic!("启动已取消"),
    );
    assert!(result.unwrap_err().contains("取消链上应用启动"));
    assert!(apps.children["tuyufood"].child.stdin.is_none());
    apps.stop(TIMEOUT).expect("确认旧代次已退出");
    assert!(apps.children.is_empty());
}

#[test]
fn package_contract_rejects_other_modules_and_unsafe_versions() {
    let temp = TestDirectory::new();
    let file = temp.0.join("tuyufood.json");
    let gold = serde_json::json!({
        "id":"tuyufood", "host":2, "routing":"subject", "platform":"macos",
        "database":"d5c85502a4165358465f51e7484fce30f4b2dc6aa8cefd802a347ea9cf9152fa"
    });
    std::fs::write(&file, gold.to_string()).unwrap();
    assert_eq!(Package::read(&temp.0, "tuyufood").unwrap().database, gold["database"]);
    let mut legacy = gold.clone();
    legacy.as_object_mut().unwrap().remove("routing");
    std::fs::write(&file, legacy.to_string()).unwrap();
    assert!(Package::read(&temp.0, "tuyufood").is_err());
    for (key, wrong) in [
        ("id", serde_json::json!("tuyuhotel")),
        ("host", serde_json::json!(1)),
        ("routing", serde_json::json!("shared")),
        ("platform", serde_json::json!("macos-arm64")),
        ("platform", serde_json::json!("linux-arm64")),
        ("database", serde_json::json!("unknown")),
    ] {
        let mut changed = gold.clone();
        changed[key] = wrong;
        std::fs::write(&file, changed.to_string()).unwrap();
        assert!(Package::read(&temp.0, "tuyufood").is_err());
    }

    assert!(version_dir("1.0.0-c0f3e91fd1e44d8b9e61b3ac111b1465").is_ok());
    for bad in ["../current", "1.0.0/current", "1.0.0-", "1.-0-xyz"] {
        assert!(version_dir(bad).is_err());
    }
}

#[test]
fn application_host_and_all_business_packages_use_formal_versions() {
    use crate::modules::validate_package_version;
    for version in ["1.9.9", "1.10.0", "1.10.1"] {
        assert!(validate_package_version(version).is_ok());
    }
    assert!(validate_package_version("1.10.0-00000000000000000000000000000000").is_err());
    assert!(validate_package_version("01.10.0").is_err());
    assert!(validate_package_version("18446744073709551616.0.0").is_err());
}

#[test]
fn replacing_food_restarts_only_food_and_rolls_back_before_committing() {
    let mut apps = Apps::default();
    let peers = [
        "tuyuhotel",
        "tuyuticket",
        "tuyutour",
        "tuyufactory",
        "node",
        "postgres",
    ];
    let pids: Vec<_> = peers
        .iter()
        .map(|id| {
            apps.ensure(id, || Ok(ready_for(id)), TIMEOUT, || true)
                .unwrap();
            apps.children[*id].child.id()
        })
        .collect();
    apps.ensure(FOOD, || Ok(fixture("ready")), TIMEOUT, || true)
        .unwrap();
    let initial = apps.children[FOOD].child.id();
    let temp = TestDirectory::new();
    let current = temp.0.join("current");
    write_text_atomic(&current, "previous").unwrap();
    apps.replace(
        FOOD,
        fixture("ready"),
        fixture("ready"),
        TIMEOUT,
        TIMEOUT,
        || true,
        || write_text_atomic(&current, "accepted"),
    )
    .unwrap();
    let accepted = apps.children[FOOD].child.id();
    assert_ne!(accepted, initial);
    assert_eq!(read_text(&current).unwrap().as_deref(), Some("accepted"));
    let broken = apps.replace(
        FOOD,
        fixture("wrong"),
        fixture("ready"),
        TIMEOUT,
        TIMEOUT,
        || true,
        || panic!("未就绪的包不能提交"),
    );
    assert!(broken.unwrap_err().contains("已恢复原版本"));
    assert_ne!(apps.children[FOOD].child.id(), accepted);
    assert!(apps.children[FOOD].ready);
    assert_eq!(read_text(&current).unwrap().as_deref(), Some("accepted"));
    let committed = apps.replace(
        FOOD,
        fixture("ready"),
        fixture("ready"),
        TIMEOUT,
        TIMEOUT,
        || true,
        || Err("无法持久化版本".into()),
    );
    assert!(committed.unwrap_err().contains("已恢复原版本"));
    for (id, expected) in peers.into_iter().zip(pids) {
        let process = apps.children.get_mut(id).unwrap();
        assert_eq!(process.child.id(), expected);
        assert!(process.child.try_wait().unwrap().is_none());
    }
    apps.stop(TIMEOUT).unwrap();
}

#[test]
fn a_failed_update_keeps_a_previously_stopped_module_stopped() {
    let mut apps = Apps::default();
    let result = apps.replace(
        FOOD, fixture("wrong"), fixture("ready"), TIMEOUT, TIMEOUT, || true,
        || panic!("未就绪的候选禁止提交"),
    );
    assert!(result.is_err());
    assert!(!apps.children.contains_key(FOOD));
}

fn ready_for(id: &str) -> Command {
    let mut command = fixture("specific");
    command.env("ONAPP_TEST_READY", id);
    command
}

#[test]
fn offbank_autostart_only_controls_the_local_workbench() {
    let temp=TestDirectory::new();
    let path=temp.0.join("onapp.json");
    let mut module=module_fixture();
    module.id="offbank".into();
    module.name="清算银行".into();
    module.icon="bank.svg".into();
    module.url="https://offbanks.crcfrcn.com".into();
    assert!(module_url(&module).is_err());
    module.url="https://offbank.crcfrcn.com".into();
    assert!(module_url(&module).is_ok());
    // 即使清单顺序与展示顺序相反，清算银行也排在个人应用前。
    let manifest = r#"[{"id":"personal","name":"个人应用","icon":"personal.png","url":"https://personal.crcfrcn.com"},
        {"id":"offbank","name":"清算银行","icon":"bank.svg","url":"https://offbank.crcfrcn.com"}]"#;
    std::fs::write(temp.0.join("modules.json"),manifest).unwrap();
    let ordered=catalog(&temp.0).unwrap();
    assert_eq!(ordered.iter().map(|row|row.id.as_str()).collect::<Vec<_>>(),["offbank","personal"]);
    for enabled in [false,true,false] {
        set_autostart(&path,"offbank".into(),enabled).unwrap();
        let options=autostart_options(vec![module.clone()],&settings(&path).unwrap(),false);
        let option=options.iter().find(|row|row.id=="offbank").unwrap();
        assert_eq!(option.enabled,enabled);
        assert!(!option.fixed);
        assert!(options.iter().any(|row|row.id=="citizenpay" && row.enabled && row.fixed));
    }
}

#[test]
fn startup_error_uses_only_known_categories() {
    let mut input = &br#"{"onapp_error":"database"}"#[..];
    assert!(matches!(readiness(&mut input,"personal"), Err(e) if e == "模块无法连接本机主体数据库"));
    let mut unknown = &br#"{"onapp_error":"private detail"}"#[..];
    assert!(matches!(readiness(&mut unknown,"private"), Err(e) if !e.contains("private detail")));
}
