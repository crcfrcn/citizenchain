"""初始化机构站点并监督原版 Frappe 网页和队列。"""

import contextlib
import datetime
import functools
import hashlib
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import threading
import time
import traceback


def measure(name, action, *args, **kwargs):
    started = time.monotonic()
    print(f"站点计时 开始 {name}", file=sys.stderr, flush=True)
    try:
        return action(*args, **kwargs)
    finally:
        print(f"站点计时 结束 {name} {time.monotonic() - started:.3f}s", file=sys.stderr, flush=True)


def trace_probe():
    import frappe.installer
    from frappe.desk.page.setup_wizard import setup_wizard
    from frappe.model.document import Document
    from frappe.utils import tuyu_postgres_backend as backend
    from psycopg2.extensions import cursor

    totals = {}
    reported = time.monotonic()

    def record(name, started):
        nonlocal reported
        now = time.monotonic()
        count, elapsed = totals.get(name, (0, 0.0))
        totals[name] = count + 1, elapsed + now - started
        if now - reported >= 20:
            report()
            reported = now

    def report():
        for name, (count, elapsed) in sorted(totals.items()):
            print(f"缓存计时 {name} {count} {elapsed:.3f}s", file=sys.stderr, flush=True)

    class CacheCursor(cursor):
        def execute(self, query, values=None):
            # 只记录缓存代码行，不记录 SQL 参数或缓存键。
            line = sys._getframe(1).f_lineno
            started = time.monotonic()
            try:
                return super().execute(query, values)
            finally:
                record(f"sql.{line}", started)

    connect = backend._connect
    database = backend.TuyuPostgresCache._database

    def connect_cache():
        started = time.monotonic()
        try:
            connection = connect()
            connection.cursor_factory = CacheCursor
            return connection
        finally:
            record("connect", started)

    def cache_database(cache):
        started = time.monotonic()
        connection = database(cache)
        record("database" if connection else "install_memory", started)
        return connection

    def traced(name, action):
        @functools.wraps(action)
        def call(*args, **kwargs):
            return measure(name, action, *args, **kwargs)

        return call

    install = frappe.installer.install_app

    def install_app(name, *args, **kwargs):
        return measure(f"install_app.{name}", install, name, *args, **kwargs)

    get_stages = setup_wizard.get_setup_stages

    def get_setup_stages(args):
        stages = get_stages(args)
        for stage in stages:
            for task in stage["tasks"]:
                action = task["fn"]
                task["fn"] = traced(action.__name__, action)
        return stages

    insert = Document.insert

    def insert_doc(doc, *args, **kwargs):
        if doc.doctype in ("Company", "Branch", "POS Profile", "URY Production Unit"):
            name = f"insert.{doc.doctype.replace(' ', '_')}"
            try:
                return measure(name, insert, doc, *args, **kwargs)
            except Exception as error:
                for frame in traceback.extract_tb(error.__traceback__):
                    print(f"站点校验 {name} {type(error).__name__} {Path(frame.filename).name}:{frame.lineno} {frame.name}",
                          file=sys.stderr, flush=True)
                raise
        return insert(doc, *args, **kwargs)

    backend._connect = connect_cache
    backend.TuyuPostgresCache._database = cache_database
    frappe.installer.install_app = install_app
    setup_wizard.get_setup_stages = get_setup_stages
    Document.insert = insert_doc
    return report


def write_settings(path, settings):
    temporary = path.with_suffix(".tmp")
    with open(temporary, "w", opener=lambda name, flags: os.open(name, flags, 0o600)) as file:
        json.dump(settings, file)
    temporary.replace(path)


def runtime_paths(config):
    runtime = Path(__file__).resolve().parent
    apps = (runtime / "bench" / "sites" / "apps.txt").read_text(encoding="utf-8").splitlines()
    business = {"tuyufood": "ury", "tuyuhotel": "kamra", "tuyufactory": "erpnext"}.get(config["module"])
    if not apps or apps[0] != "frappe" or business not in apps or any(
        not name.isidentifier() for name in apps
    ):
        raise RuntimeError("模块应用清单无效")
    config["apps"] = apps
    return runtime, Path(config["data"]) / "bench" / "sites"


def prepare_paths(config):
    runtime, sites = runtime_paths(config)
    sites.mkdir(parents=True, exist_ok=True, mode=0o700)
    (sites.parent / "logs").mkdir(exist_ok=True)
    for link, target in (
        (sites.parent / "apps", runtime / "bench" / "apps"),
        (sites / "assets", runtime / "bench" / "sites" / "assets"),
    ):
        if not link.exists() and not link.is_symlink():
            link.symlink_to(target, target_is_directory=True)
        if link.resolve() != target:
            raise RuntimeError("站点资源与当前运行件不符")
    (sites / "apps.txt").write_text("\n".join(config["apps"]) + "\n", encoding="utf-8")
    settings = {
        "db_type": "postgres",
        "db_schema": config["schema"],
        "db_port": config["db_port"],
        "tuyu_single_database": True,
        "tuyu_postgres_backend": True,
        "serve_default_site": True,
        "default_site": config["site"],
        "allowed_referrers": [config["origin"]],
    }
    settings["db_socket" if config["db_host"].startswith("/") else "db_host"] = config["db_host"]
    write_settings(sites / "common_site_config.json", settings)


def enter_site(config):
    runtime, sites = runtime_paths(config)
    paths = [
        runtime, runtime / "site-packages", runtime / "pypika", runtime / "gunicorn",
        *(runtime / "bench" / "apps" / app for app in config["apps"]),
    ]
    sys.path[:0] = list(map(str, paths))
    os.environ.update(
        PYTHONPATH=os.pathsep.join(map(str, paths)),
        PYTHONDONTWRITEBYTECODE="1",
        PYTHONNOUSERSITE="1",
        TUYU_POSTGRES_ONLY="1",
        TUYU_SITE=config["site"],
    )
    os.chdir(sites)


def restaurant_ready(branch):
    import frappe
    from ury.ury.controllers.setup_redirect import is_ury_setup_complete

    profile = frappe.db.get_value("POS Profile", {"name": branch, "branch": branch},
                                  ["name", "company", "warehouse", "cost_center"], as_dict=True)
    if not profile or not is_ury_setup_complete():
        return False
    department = frappe.db.get_value("URY Production Unit", {"branch": branch, "pos_profile": profile.name}, "department")
    return bool(department and frappe.db.exists("URY Production Department", {
        "name": department, "branch": branch, "company": profile.company,
        "department_warehouse": profile.warehouse, "cost_center": profile.cost_center,
    }))


def setup_restaurant(config, configure=None):
    import frappe
    from ury.ury.api.minimal import business_setup, setup_organization

    if not frappe.is_setup_complete():
        defaults = measure("get_country_defaults", setup_organization.get_country_defaults, config["country"])
        charts = defaults["charts_of_accounts"]
        if not (charts and defaults["currency"] and defaults["timezone"]):
            raise RuntimeError("缺少原生经营初始化默认值")
        measure("complete_wizard_setup", setup_organization.complete_wizard_setup, {
            "language": "zh",
            "country": config["country"],
            "timezone": defaults["timezone"],
            "currency": defaults["currency"],
            "chart_of_accounts": charts[0]["value"],
            "fy_start_date": datetime.date.today().replace(month=1, day=1).isoformat(),
            "company_name": config["company"],
            "company_abbr": config["company_abbr"],
            "installation_type": "minimal",
            "setup_ury_demo": False,
        })
        if not frappe.is_setup_complete() or not frappe.db.exists("Company", config["company"]):
            raise RuntimeError("原生公司初始化未完成")
        # 公司向导与门店配置原本是两次请求，各有独立的提交边界。
        frappe.db.commit()
    branch = config["company"]
    if not restaurant_ready(branch):
        if not frappe.is_setup_complete():
            raise RuntimeError("原生公司初始化未完成")

        if frappe.db.exists("Branch", {}) and not frappe.db.exists("Branch", branch):
            raise RuntimeError("已有餐饮门店与当前机构初始化不符")

        commit = frappe.db.commit
        setup_complete = business_setup.is_ury_setup_complete
        # 原生接口内部会先提交再返回错误。初始化进程统一提交，并允许补完本机构的半成品门店。
        try:
            frappe.db.commit = lambda **kwargs: None
            business_setup.is_ury_setup_complete = lambda: restaurant_ready(branch)
            try:
                configured = measure("submit_configure_data", configure or business_setup.submit_configure_data, {
                    "branch": {"branchName": branch},
                    "paymentMethods": [{"name": "Cash"}],
                })
            finally:
                frappe.db.commit = commit
                business_setup.is_ury_setup_complete = setup_complete
            if (configured.get("status") != "success" or configured["results"].get("pos_profile_error")
                    or not restaurant_ready(branch)):
                raise RuntimeError("原生餐饮配置未完成")
            frappe.db.set_single_value("POS Settings", "invoice_type", "POS Invoice")
            commit()
        except Exception:
            frappe.db.rollback()
            raise


def setup_hotel(config):
    import frappe
    from frappe.desk.page.setup_wizard.setup_wizard import setup_complete
    from frappe.geo.country_info import get_country_info
    from kamra.api import setup_property

    country = config["country"]
    defaults = get_country_info(country)
    currency = defaults.get("currency")
    timezones = defaults.get("timezones") or []
    if not currency or not timezones:
        raise RuntimeError("缺少酒店国家默认值")
    timezone = "Asia/Shanghai" if "Asia/Shanghai" in timezones else timezones[0]
    if not frappe.is_setup_complete():
        language = frappe.db.get_value("Language", "zh", "language_name")
        measure("setup_complete", setup_complete, {
            "country": country, "currency": currency, "timezone": timezone,
            "language": language, "lang": language,
        })
        if not frappe.is_setup_complete():
            raise RuntimeError("酒店站点初始化未完成")

    if not frappe.db.exists("Property", {"disabled": 0}):
        if frappe.db.exists("Property", {}):
            raise RuntimeError("酒店没有已启用的营业主体")
        # 只创建当前机构的营业主体，房型、客房和价格由原生工作台维护。
        measure("setup_property", setup_property, {"property": {
            "property_name": config["company"], "property_kind": "Hotel",
            "country": country, "currency": currency, "timezone": timezone,
        }})
        if not frappe.db.exists("Property", {"disabled": 0}):
            raise RuntimeError("酒店营业主体初始化未完成")
    frappe.db.commit()


def verify_restaurant_retry(config):
    import frappe
    from ury.ury.api.minimal import business_setup

    branch = config["company"]
    if restaurant_ready(branch):
        return

    def fail_configuration(data):
        result = business_setup.submit_configure_data(data)
        if result["results"].get("pos_profile_error") or not restaurant_ready(branch):
            raise RuntimeError("隔离用例未到达故障注入点")
        result["results"]["pos_profile_error"] = "隔离验收故障"
        return result

    try:
        setup_restaurant(config, fail_configuration)
    except RuntimeError as error:
        if str(error) != "原生餐饮配置未完成":
            raise
    else:
        raise RuntimeError("隔离失败用例未拒绝提交")

    if (frappe.db.exists("Branch", branch) or frappe.db.exists("POS Profile", {"branch": branch})
            or frappe.db.exists("URY Restaurant", {"branch": branch})
            or frappe.db.exists("URY Production Unit", {"branch": branch})
            or frappe.db.exists("URY Production Department", {"branch": branch})):
        raise RuntimeError("隔离餐饮失败用例留下了门店配置")
    measure("restaurant_retry", setup_restaurant, config)
    if not restaurant_ready(branch):
        raise RuntimeError("隔离餐饮同库重试未完成")


@contextlib.contextmanager
def normalize_link_filters():
    from frappe.core.doctype.doctype import doctype

    validate = doctype.validate_fields

    def validate_fields(meta):
        # PostgreSQL 已解码 JSON 字段，原校验器的输入仍为 JSON 字符串。
        normalized = []
        try:
            for field in meta.get("fields"):
                value = field.get("link_filters")
                if isinstance(value, (list, dict)):
                    normalized.append((field, value))
                    field.link_filters = json.dumps(value, ensure_ascii=False)
            return validate(meta)
        finally:
            for field, value in normalized:
                field.link_filters = value

    doctype.validate_fields = validate_fields
    try:
        yield
    finally:
        doctype.validate_fields = validate


@normalize_link_filters()
def initialize(config, probe=False):
    import frappe
    from frappe.installer import _new_site, install_app
    import psycopg2

    site = config["site"]
    site_config = Path(site) / "site_config.json"
    if site_config.exists():
        saved = json.loads(site_config.read_text(encoding="utf-8"))
        if saved.get("db_name") != config["database"] or saved.get("db_user") != config["db_user"]:
            raise RuntimeError("已有站点配置与机构库不符")
    with contextlib.closing(psycopg2.connect(
        host=config["db_host"], port=config["db_port"], dbname=config["database"],
        user=config["db_user"], password=config["db_password"],
    )) as connection, connection.cursor() as cursor:
        cursor.execute(
            "SELECT to_regclass(%s) IS NOT NULL, "
            "EXISTS(SELECT 1 FROM pg_tables WHERE schemaname=%s AND left(tablename,3)='tab')",
            (f'{config["schema"]}."tabSingles"', config["schema"]),
        )
        ready, has_tables = cursor.fetchone()
    if not ready:
        if has_tables:
            raise RuntimeError("站点数据库初始化未完成，需核验既有状态")
        socket_db = config["db_host"].startswith("/")
        # 原生 new-site 命令先进入新站点上下文，再由安装器落盘。
        frappe.init(site, sites_path=".", new_site=True)
        measure(
            "new_site", _new_site, config["database"], site, admin_password=config["admin_password"],
            db_password=config["db_password"], db_type="postgres", db_user=config["db_user"],
            db_socket=config["db_host"] if socket_db else None,
            db_host=None if socket_db else config["db_host"],
            db_port=config["db_port"], setup_db=False, force=Path(site).exists(),
            install_apps=config["apps"][1:],
        )
        frappe.destroy()
    site_config.chmod(0o600)
    frappe.init(site=site, sites_path=".")
    try:
        frappe.connect()
        frappe.set_user("Administrator")
        installed = set(frappe.get_installed_apps())
        for app in config["apps"]:
            if app not in installed:
                install_app(app)
                frappe.db.commit()
        if config["module"] == "tuyufood":
            if probe and config["site"] == "merchant.test" and config["database"] == "fixture_tuyufood":
                measure("restaurant_rollback", verify_restaurant_retry, config)
            else:
                setup_restaurant(config)
        elif config["module"] == "tuyuhotel":
            setup_hotel(config)
    finally:
        frappe.destroy()


def web_app():
    from frappe.app import application
    from werkzeug.middleware.shared_data import SharedDataMiddleware

    return SharedDataMiddleware(application, {"/assets": str(Path("assets").resolve())})


def probe(config):
    import frappe
    from werkzeug.test import Client

    frappe.init(site=config["site"], sites_path=".")
    try:
        frappe.connect()
        restaurant = config["module"] == "tuyufood"
        if restaurant and not restaurant_ready(config["company"]):
            raise RuntimeError("餐饮原生经营配置不完整")
        if not restaurant and not frappe.db.exists("Property", {"disabled": 0}):
            raise RuntimeError("酒店营业主体初始化未完成")
        cache = frappe.cache
        key = "tuyu_site_probe"
        try:
            cache.set(key, 1, ex=-1)
            if cache.get(key) is not None or cache.ttl(key) != -2 or cache.get_keys(key):
                raise RuntimeError("缓存仍返回已过期的键")
            if not cache.setnx(key, 2) or cache.setnx(key, 3) or cache.get(key) != 2:
                raise RuntimeError("缓存写入和重复键约束失败")
        finally:
            cache.delete(key)
    finally:
        frappe.destroy()

    client = Client(web_app())
    origin = config["origin"]
    session = measure("probe_issue_session", issue_session, config, "fixture-manager")
    client.set_cookie("sid", session["sid"], domain=config["site"])
    pages = [("/ury/dashboard", b"/assets/ury/"), ("/pos", b"/assets/ury/pos/")] if restaurant else [
        ("/kamra", b"/assets/kamra/frontend/"),
    ]
    try:
        for path, assets in pages:
            page = client.get(path, base_url=origin)
            if page.status_code != 200 or assets not in page.data:
                raise RuntimeError("模块原生经营页未就绪")
    finally:
        measure("probe_revoke_session", revoke_session, config, session["sid"])
    return {"ready": True}


def worker():
    import time
    import frappe
    from frappe.utils.tuyu_postgres_backend import run_tuyu_job_once

    frappe.init(site=os.environ["TUYU_SITE"], sites_path=".")
    frappe.connect()
    while True:
        for queue in ("short", "default", "long"):
            try:
                run_tuyu_job_once(queue)
                frappe.db.commit()
            except Exception:
                frappe.db.rollback()
        time.sleep(0.25)


def issue_session(config, person, staff_roles=None):
    import frappe
    from frappe.app import init_request
    from werkzeug.wrappers import Request

    if not isinstance(person, str) or not person or len(person) > 80 or not all(
        char.isascii() and (char.isalnum() or char == "-") for char in person
    ):
        raise RuntimeError("业务会话人员标识无效")
    restaurant = config["module"] == "tuyufood"
    staff = staff_roles is not None
    if staff and (not isinstance(staff_roles, list) or not staff_roles
                  or any(not isinstance(role, str) or not role for role in staff_roles)):
        raise RuntimeError("员工业务岗位无效")
    manager_roles = {
        "tuyufood": {"URY Manager", "URY Cashier"},
        "tuyuhotel": {"Hotel Admin"},
        "tuyufactory": {"System Manager"},
    }
    roles = set(staff_roles) if staff else manager_roles[config["module"]]
    prefix = "onapp_staff_" if staff else "onapp_"
    username = prefix + hashlib.sha256(person.encode("ascii")).hexdigest()[:40]
    account = username + "@onapp.invalid"
    request = Request.from_values(base_url=config["origin"], environ_base={"REMOTE_ADDR": "127.0.0.1"})
    try:
        init_request(request)
        frappe.set_user("Administrator")
        if not staff and config["module"] == "tuyuhotel" and not frappe.db.exists("Role", "Hotel Admin"):
            # Kamra 原生 DocType 权限已引用此角色，补齐对应角色记录。
            frappe.get_doc({"doctype": "Role", "role_name": "Hotel Admin", "desk_access": 1}).insert(
                ignore_permissions=True
            )
        if staff and any(not frappe.db.exists("Role", role) for role in roles):
            raise RuntimeError("员工岗位未在上游站点注册")
        if not frappe.db.exists("User", account):
            frappe.get_doc({
                "doctype": "User", "email": account, "username": username, "first_name": person if staff else "机构管理员",
                "user_type": "System User", "send_welcome_email": 0,
                "roles": [{"role": role} for role in sorted(roles)],
            }).insert(ignore_permissions=True)
        user = frappe.get_doc("User", account)
        assigned = {row.role for row in user.roles}
        if staff and user.username == username and user.enabled and roles != assigned - {"Desk User"}:
            user.set("roles", [{"role": role} for role in sorted(roles)])
            user.save(ignore_permissions=True)
            assigned = {row.role for row in user.roles}
        if user.username != username or not user.enabled or not roles <= assigned or assigned - roles - {"Desk User"}:
            raise RuntimeError("业务账号角色与模块合同不符")
        if restaurant and (not staff or bool(roles & {"URY Captain", "URY Cashier", "URY Manager", "URY Admin"})):
            branch = frappe.get_doc("Branch", config["company"])
            if not any(row.user == account for row in branch.user):
                branch.append("user", {"user": account})
                branch.save(ignore_permissions=True)
            profile = frappe.get_doc("POS Profile", branch.name)
            if not any(row.user == account for row in profile.applicable_for_users):
                profile.append("applicable_for_users", {"user": account, "default": 1})
                profile.save(ignore_permissions=True)
        session_end = (datetime.datetime.now(datetime.UTC) + datetime.timedelta(seconds=900)).isoformat()
        frappe.local.login_manager.login_as(account, session_end=session_end, audit_user=account)
        return {"user": account, "sid": frappe.session.sid}
    finally:
        frappe.destroy()


def revoke_session(config, sid):
    import frappe
    from frappe.sessions import delete_session

    if not isinstance(sid, str) or not 16 <= len(sid) <= 128 or not sid.isascii() or not sid.isalnum():
        raise RuntimeError("业务会话编号无效")
    frappe.init(site=config["site"], sites_path=".")
    try:
        frappe.connect()
        # 原生会话表没有 Frappe 文档表的 creation 列。
        user = frappe.db.get_value("Sessions", {"sid": sid}, "user", order_by=None)
        if user:
            if not user.endswith("@onapp.invalid"):
                raise RuntimeError("业务会话归属无效")
            delete_session(sid, user=user, reason="User Manually Logged Out")
        # 原生注销可能已提交数据库删除、但尚未清除缓存。再次请求时仍须完成缓存清理。
        frappe.cache.hdel("session", sid)
        if (frappe.db.get_value("Sessions", {"sid": sid}, "sid", order_by=None)
                or frappe.cache.hget("session", sid) is not None):
            raise RuntimeError("业务会话尚未清除")
        return {"closed": True}
    finally:
        frappe.destroy()


def control_sessions(config, stop):
    output = sys.stdout
    try:
        for line in sys.stdin.buffer:
            try:
                with contextlib.redirect_stdout(sys.stderr):
                    request = json.loads(line)
                    reply = issue_session(config, request["person"], request.get("roles"))
            except Exception as error:
                frame = traceback.extract_tb(error.__traceback__)[-1]
                print(f"业务会话失败：{type(error).__name__} {Path(frame.filename).name}:{frame.lineno}",
                      file=sys.stderr, flush=True)
                reply = {"error": "业务会话未建立"}
            print(json.dumps(reply), file=output, flush=True)
    finally:
        stop.set()


def serve(config):
    stop = threading.Event()
    signal.signal(signal.SIGTERM, lambda *_: stop.set())
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        descriptor = listener.fileno()
        command = [
            sys.executable, "-B", "-m", "gunicorn", "--bind", f"fd://{descriptor}",
            "--certfile", config["certificate"], "--keyfile", config["key"],
            "--timeout", "90", "runtime:web_app()",
        ]
        web = subprocess.Popen(command, pass_fds=(descriptor,), stdout=sys.stderr)
        children = [web]
        try:
            children.append(subprocess.Popen(
                [sys.executable, "-B", str(Path(__file__).resolve()), "worker"],
                stdout=sys.stderr,
            ))
            print(json.dumps({"port": listener.getsockname()[1]}), flush=True)
            threading.Thread(target=control_sessions, args=(config, stop), daemon=True).start()
            while not stop.wait(0.25):
                if any(child.poll() is not None for child in children):
                    raise RuntimeError("站点子进程退出")
        finally:
            for child in children:
                if child.poll() is None:
                    child.terminate()
            for child in children:
                try:
                    child.wait(timeout=6)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait()


if __name__ == "__main__":
    try:
        os.umask(0o077)
        mode = sys.argv[1]
        if mode == "worker":
            worker()
        else:
            config = json.loads(sys.stdin.buffer.readline(65537))
            with contextlib.redirect_stdout(sys.stderr):
                if mode != "revoke":
                    prepare_paths(config)
                enter_site(config)
                if mode == "revoke":
                    closed = revoke_session(config, config["sid"])
                else:
                    report = trace_probe() if mode == "probe" else None
                    try:
                        measure("initialize", initialize, config, mode == "probe")
                    finally:
                        if report:
                            report()
            if mode == "serve":
                serve(config)
            elif mode == "probe":
                with contextlib.redirect_stdout(sys.stderr):
                    ready = measure("web_probe", probe, config)
                print(json.dumps(ready), flush=True)
            elif mode == "revoke":
                print(json.dumps(closed), flush=True)
    except Exception as error:
        frames = traceback.extract_tb(error.__traceback__)
        if mode == "probe":
            for item in frames:
                if item.name.isidentifier():
                    print(f"站点校验 probe {type(error).__name__} {Path(item.filename).name}:{item.lineno} {item.name}",
                          file=sys.stderr)
        frame = frames[-1]
        print(f"站点运行失败：{type(error).__name__} {Path(frame.filename).name}:{frame.lineno}", file=sys.stderr)
        sys.exit(1)
