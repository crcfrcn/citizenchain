//! 验证模块路径交接、宿主身份、公开快捷入口及子进程归属。 / Verify the module path handover, host identity, public shortcut entrance and sub-process attribution.

use super::*;

use std::process::Child;

const PIPE_CHILD: &str = "onstate::lifecycle_tests::pipe_child";

// 使用当前测试程序作为子进程，覆盖Windows/Unix父管道；不启动业务、数据库或链。 / Use the current test program as a sub-process to cover the Windows/Unix parent pipeline; do not start the business, database or chain.
#[test]
#[ignore = "仅供父进程测试通过精确名称拉起"]
fn pipe_child() {
    if std::env::var_os("ONSTATE_PIPE_CHILD_TEST").is_none() {
        return;
    }
    use std::io::Read;
    // 独立子进程持有真实端口，验证停止本次宿主不会终止其他实例或释放其端口。 / The independent subprocess holds the real port, and it is verified that stopping the host will not terminate other instances or release its port.
    let listener = std::env::var_os("ONSTATE_PIPE_CHILD_LISTEN").map(|_| {
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .expect("bind other child port");
        println!("{}", listener.local_addr().expect("other child address"));
        std::io::stdout().flush().expect("publish child address");
        listener
    });
    let mut bytes = Vec::new();
    std::io::stdin()
        .read_to_end(&mut bytes)
        .expect("read parent pipe");
    drop(listener);
    if let Ok(module) = std::env::var("ONSTATE_PIPE_CHILD_EXPECT_MODULE") {
        let request: serde_json::Value = serde_json::from_slice(&bytes).expect("module request");
        assert_eq!(request["module"], module);
        assert_eq!(request["request"].as_str().expect("request ID").len(), 32);
    }
    if std::env::var_os("ONSTATE_PIPE_CHILD_FAIL").is_some() {
        std::process::exit(7);
    }
}

fn spawn_pipe_child(fail: bool) -> Child {
    let mut command = Command::new(std::env::current_exe().expect("test executable"));
    command
        .args([
            "--ignored",
            "--exact",
            PIPE_CHILD,
        ])
        .env("ONSTATE_PIPE_CHILD_TEST", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if fail {
        command.env("ONSTATE_PIPE_CHILD_FAIL", "1");
    }
    command.spawn().expect("spawn child")
}

#[test]
fn parent_pipe_closes_before_success_and_timeout_keeps_handle() {
    let mut child = spawn_pipe_child(false);
    assert!(wait_onstate_exit(&mut child, Duration::from_millis(20)).is_err());
    assert!(child.try_wait().expect("child status").is_none());
    drop(child.stdin.take());
    wait_onstate_exit(&mut child, Duration::from_secs(5)).expect("reap after EOF");
    wait_onstate_exit(&mut child, Duration::ZERO).expect("repeat reap");
}

#[test]
fn abnormal_exit_is_not_reported_as_success() {
    let mut child = spawn_pipe_child(true);
    drop(child.stdin.take());
    assert!(wait_onstate_exit(&mut child, Duration::from_secs(5)).is_err());
    assert!(!child.wait().expect("reap failed child").success());
}

#[test]
fn stopping_owned_child_preserves_other_process_and_occupied_port() {
    use std::io::BufRead;
    let mut other = Command::new(std::env::current_exe().expect("test executable"))
        .args([
            "--ignored",
            "--exact",
            PIPE_CHILD,
            "--nocapture",
        ])
        .env("ONSTATE_PIPE_CHILD_TEST", "1")
        .env("ONSTATE_PIPE_CHILD_LISTEN", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn other child");
    let mut output = std::io::BufReader::new(other.stdout.take().expect("other child stdout"));
    let address = loop {
        let mut line = String::new();
        assert_ne!(output.read_line(&mut line).expect("read child address"), 0);
        if let Ok(address) = line.trim().parse::<SocketAddr>() {
            break address;
        }
    };
    assert!(std::net::TcpListener::bind(address).is_err());
    let mut owned = spawn_pipe_child(false);
    drop(owned.stdin.take());
    wait_onstate_exit(&mut owned, Duration::from_secs(5)).expect("stop owned child");
    assert!(other.try_wait().expect("other process status").is_none());
    assert!(std::net::TcpListener::bind(address).is_err());
    drop(other.stdin.take());
    wait_onstate_exit(&mut other, Duration::from_secs(5)).expect("reap other child");
    assert!(std::net::TcpListener::bind(address).is_ok());
}

#[test]
fn module_paths_separate_bundle_from_activity_without_creating_directories() {
    let base = std::env::temp_dir().join(format!("onstate-paths-{}", std::process::id()));
    let resources = base.join("application resources");
    assert!(!base.exists());
    let (modules, bundle) = module_paths(
        &base,
        Some(&resources),
        Some("ignored".into()),
        Some("ignored".into()),
    )
    .unwrap();
    assert_eq!(modules, base.join("modules"));
    assert_eq!(bundle, Some(resources.join("onstate-bin/modules")));
    assert!(!base.exists());

    // 无随包PG/资源时仍交付活动根；正式与开发命名空间不共用模块目录。 / When there is no accompanying PG/resource, the active root is still delivered; the module directory is not officially shared with the development namespace.
    let development = base.join("dev/citizenchain-cn");
    assert_eq!(
        module_paths(&development, None, None, None).unwrap(),
        (development.join("modules"), None)
    );
    assert_eq!(
        module_paths(&base.join("citizenchain-cn"), None, None, None).unwrap(),
        (base.join("citizenchain-cn/modules"), None)
    );
    let explicit = base.join("custom modules");
    let source = base.join("initial packages");
    assert_eq!(
        module_paths(
            &development,
            None,
            Some(explicit.clone().into_os_string()),
            Some(source.clone().into_os_string())
        )
        .unwrap(),
        (explicit, Some(source))
    );
    assert!(!base.exists());
}

#[test]
fn module_paths_reject_invalid_inputs_without_defaulting() {
    let base = std::env::temp_dir();
    for invalid in ["", "relative/modules"] {
        assert_eq!(
            module_paths(&base, None, Some(invalid.into()), None).unwrap_err(),
            "ONSTATE_MODULE_DIR 必须是非空绝对路径"
        );
        assert_eq!(
            module_paths(&base, None, None, Some(invalid.into())).unwrap_err(),
            "ONSTATE_BUNDLE_DIR 必须是非空绝对路径"
        );
    }
    assert!(module_paths(Path::new("relative"), None, None, None).is_err());
    assert!(module_paths(&base, Some(Path::new("relative")), None, None).is_err());
}

#[test]
fn existing_data_paths_are_preserved() {
    let base = std::env::temp_dir().join("onstate data");
    let mut command = Command::new("onstate");
    apply_data_dir_env(&base, &mut command);
    let values = command
        .get_envs()
        .map(|(key, value)| (key.to_os_string(), value.unwrap().to_os_string()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let expected = [
        ("ONSTATE_ADDRESS_DIR", "address"),
        ("ONSTATE_TLS_DIR", "onstate-tls"),
    ];
    assert_eq!(values.len(), expected.len());
    for (key, directory) in expected {
        assert_eq!(
            values.get(std::ffi::OsStr::new(key)),
            Some(&base.join(directory).into_os_string())
        );
    }
}

#[test]
fn health_only_accepts_host_and_exposes_existing_public_shortcuts() {
    let host = serde_json::json!({"code":0,"data":{
        "service":"onstate","status":"UP","module_id":null,
        "modules":[{"id":"registry"},{"id":"private_package"},{"id":"legislation"},{"id":"judicial"},{"id":"private"}],
        "interface_version":999,"module_version":"99.0.0","future_capability":true
    }});
    assert_eq!(
        parse_health_modules(&serde_json::to_vec(&host).unwrap()).unwrap(),
        ["registry", "legislation", "judicial"]
    );
    let mut empty = host.clone();
    empty["data"]["modules"] = serde_json::json!([]);
    assert!(parse_health_modules(&serde_json::to_vec(&empty).unwrap())
        .unwrap()
        .is_empty());
    let address = "192.168.1.4:1988".parse().unwrap();
    assert_eq!(
        ready_module("registry", Some(address), |_| parse_health_modules(
            &serde_json::to_vec(&empty).unwrap()
        )),
        Ok(None)
    );

    for (pointer, value) in [
        ("/code", serde_json::json!(1)),
        ("/data/service", serde_json::json!("another")),
        ("/data/status", serde_json::json!("DEGRADED")),
        ("/data/module_id", serde_json::json!("registry")),
    ] {
        let mut invalid = host.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        assert_eq!(
            parse_health_modules(&serde_json::to_vec(&invalid).unwrap()).unwrap_err(),
            "链上中国平台健康检查未通过"
        );
    }
    for bytes in [
        b"not json".as_slice(),
        b"{}",
        br#"{"code":0,"data":{"status":"UP","modules":[]}}"#,
    ] {
        assert_eq!(
            parse_health_modules(bytes).unwrap_err(),
            "链上中国健康检查响应无效"
        );
    }
}

#[test]
fn deployment_is_read_from_product_description_and_rejects_ambiguous_endpoints() {
    let receipt = serde_json::json!({"id":"platform","deployment":{
        "host":"onstate.crcfrcn.com","port":443,"url":"https://onstate.crcfrcn.com/"
    }});
    let value = parse_deployment(&serde_json::to_vec(&receipt).unwrap()).unwrap();
    assert_eq!(value.url, "https://onstate.crcfrcn.com/");
    assert_eq!(value.port, 443);
    for url in [
        "http://onstate.crcfrcn.com/",
        "https://wrong.invalid/",
        "https://onstate.crcfrcn.com:1989/",
        "https://onstate.crcfrcn.com/path",
        "https://user:secret@onstate.crcfrcn.com/",
        "https://onstate.crcfrcn.com/?query=1",
    ] {
        let mut invalid = receipt.clone();
        invalid["deployment"]["url"] = serde_json::Value::String(url.into());
        assert!(parse_deployment(&serde_json::to_vec(&invalid).unwrap()).is_err());
    }
    for port in [0, 1989] {
        let mut invalid = receipt.clone();
        invalid["deployment"]["port"] = serde_json::Value::from(port);
        assert!(parse_deployment(&serde_json::to_vec(&invalid).unwrap()).is_err());
    }
    assert!(parse_deployment(br#"{"id":"platform"}"#).is_err());
}

#[test]
fn listen_address_is_validated_and_scoped_to_the_current_host() {
    for invalid in [
        "127.0.0.1:0",
        "0.0.0.0:1988",
        "8.8.8.8:1988",
        "192.168.1.4:1989",
    ] {
        assert!(parse_listen_address(invalid).is_none());
    }
    let first = parse_listen_address("127.0.0.1:24001").unwrap();
    let second = parse_listen_address("127.0.0.1:24002").unwrap();

    begin_local_platform(1);
    record_local_platform_address(1, first);
    assert_eq!(local_platform_address(), Some(first));
    end_local_platform(1);
    assert_eq!(local_platform_address(), None);

    begin_local_platform(2);
    record_local_platform_address(1, first);
    assert_eq!(local_platform_address(), None);
    record_local_platform_address(2, second);
    end_local_platform(1);
    assert_eq!(local_platform_address(), Some(second));
    end_local_platform(2);
    assert_eq!(local_platform_address(), None);
}

#[test]
fn updating_onstate_only_snapshots_modules_reported_running_by_the_host() {
    let snapshot = serde_json::to_vec(&serde_json::json!({"code":0,"data":{
        "service":"onstate","status":"UP","module_id":null,
        "modules":[{"id":"citizenpay"},{"id":"judicial"},{"id":"other"}]
    }})).unwrap();
    assert_eq!(parse_running_modules(&snapshot).unwrap(), ["citizenpay", "judicial"]);
}

#[test]
fn only_the_requested_healthy_module_can_open() {
    let address = parse_listen_address("127.0.0.1:24001").unwrap();
    let waiting = ready_module("registry", None, |_| panic!("HTTPS 未就绪时不应发起请求"));
    assert_eq!(waiting, Ok(None));

    let loaded = vec!["registry".into()];
    let ready = ready_module("registry", Some(address), |target| {
        assert_eq!(target, address);
        Ok(loaded.clone())
    });
    assert_eq!(ready, Ok(Some(loaded.clone())));
    assert_eq!(ready_module("judicial", Some(address), |_| Ok(loaded)), Ok(None));
    let error = "链上中国可信 HTTPS 健康检查失败".to_owned();
    assert_eq!(ready_module("registry", Some(address), |_| Err(error.clone())), Err(error));
}

#[test]
fn module_link_only_uses_the_deployment_origin_and_loaded_modules() {
    let base = reqwest::Url::parse("https://product.example/").unwrap();
    let loaded = vec!["registry".to_string(), "https://other.example/".to_string()];
    let result = onstate_module_entry(base.clone(), "registry", &loaded).unwrap();
    assert_eq!(
        result.as_str(),
        "https://product.example/?module=registry"
    );
    assert!(onstate_module_entry(base.clone(), "judicial", &loaded).is_err());
    assert!(onstate_module_entry(base, "https://other.example/", &loaded).is_err());
}

// 用隔离子进程接收桌面启动命令，浏览器目标来自正式的就绪和网址构造逻辑。
#[test]
fn onstate_start_requests_open_their_own_ready_entry() {
    let base = reqwest::Url::parse("https://onstate.crcfrcn.com/").unwrap();
    let address = parse_listen_address("127.0.0.1:24001").unwrap();
    for (module, other) in [
        ("legislation", "judicial"), ("judicial", "legislation"), ("courtyard", "registry"),
        ("nrc", "prc"), ("prc", "prb"), ("prb", "nrc"),
    ] {
        let mut child = Some(Command::new(std::env::current_exe().expect("test executable"))
            .args(["--ignored", "--exact", PIPE_CHILD])
            .env("ONSTATE_PIPE_CHILD_TEST", "1")
            .env("ONSTATE_PIPE_CHILD_EXPECT_MODULE", module)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("isolated host"));
        send_module(&mut child, module, &start_request_id()).expect("startup request");
        let mut host = child.take().expect("owned fixture");
        drop(host.stdin.take());
        wait_onstate_exit(&mut host, Duration::from_secs(5)).expect("fixture received startup request");

        let waiting = ready_module(module, Some(address), |_| Ok(vec![other.into()])).unwrap();
        assert!(waiting.is_none(), "another module cannot open the requested entry");
        let loaded = ready_module(module, Some(address), |_| Ok(vec![module.into()]))
            .expect("trusted health fixture").expect("requested module is ready");
        let browser = onstate_module_entry(base.clone(), module, &loaded).expect("browser target");
        assert_eq!(browser.as_str(), format!("https://onstate.crcfrcn.com/?module={module}"));
    }
}

#[test]
fn onstate_start_receipts_are_scoped_and_safe_to_log() {
    let request = "00000000000000010000000000000002";
    for id in ["registry", "legislation", "judicial"] {
        let mut receipt: StartReceipt = serde_json::from_value(serde_json::json!({
            "onstate_module":id, "request":request, "failure":null,
        })).unwrap();
        assert_eq!(module_start_result(&receipt), Some(Ok(())));
        receipt.failure = Some(StartFailure { stage: "exit".into(), reason: "exit status: 1".into() });
        assert_eq!(module_start_result(&receipt), Some(Err("exit: exit status: 1".into())));
        receipt.failure.as_mut().unwrap().reason.push('\n');
        assert_eq!(module_start_result(&receipt), None);
    }
    let unexpected = StartReceipt { onstate_module: "tuyufood".into(), request: request.into(), failure: None };
    assert_eq!(module_start_result(&unexpected), None);
}

#[test]
fn standalone_host_update_requires_current_module_interface() {
    let current = crate::modules::model::MODULE_INTERFACE_VERSION;
    let declaration = |id, interface_version| {
        serde_json::to_vec(&serde_json::json!({ "id": id, "interface_version": interface_version })).unwrap()
    };
    assert!(verify_platform_description(&declaration("platform", current)).is_ok());
    assert!(verify_platform_description(&declaration("platform", current - 1)).is_err());
    assert!(verify_platform_description(&declaration("platform", current + 1)).is_err());
    assert!(verify_platform_description(&declaration("citizenpay", current)).is_err());
    assert!(verify_platform_description(br#"{"id":"platform"}"#).is_err());
}
