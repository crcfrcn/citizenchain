"""在 onpsql 已分配的机构库内启动锁定的 Frappe 应用。"""

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

import psycopg2

from common import run_bench, supervise, watch_host, write_private

def rename_site_database(site_config: Path, database: str, role: str) -> None:
    settings = json.loads(site_config.read_text(encoding="utf-8"))
    current = settings.get("db_name")
    if settings.get("db_user") != role:
        raise RuntimeError("应用站点配置与当前机构数据库不符")
    if current == database:
        return
    # onpsql 已原位更名。只更新同一 CID 的站点库名，保留加密密钥及其余设置。
    prefix = "onpsql_"
    if not database.startswith(prefix) or current != "ondb_" + database[len(prefix):]:
        raise RuntimeError("应用站点配置与当前机构数据库不符")
    settings["db_name"] = database
    write_private(site_config, settings)


def runtime_environment(config: dict, runtime: Path, script: Path) -> dict:
    env = os.environ.copy()
    python = runtime / "python"
    packages = python / ("Lib" if os.name == "nt" else "lib/python3.14") / "site-packages"
    adapter = runtime / "adapter"
    module_paths = [str(adapter)] if (adapter / "sitecustomize.py").is_file() else []
    env.update({
        "PYTHONHOME": str(python),
        "PYTHONPATH": os.pathsep.join([*module_paths, str(script), str(packages), *[
            str(runtime / "bench/apps" / app) for app in config["apps"]
        ]]),
        "PYTHONDONTWRITEBYTECODE": "1",
        "PYTHONNOUSERSITE": "1",
        "PATH": os.pathsep.join(filter(None, [
            env.get("ONAPP_PG_BIN"), str(python / "bin"), str(runtime / "node/bin"), env.get("PATH"),
        ])),
        "PGHOST": config["database_host"],
        "PGPORT": str(config["database_port"]),
        "PGOPTIONS": f"-c search_path={config['schema']},pg_catalog",
        "TUYU_POSTGRES_ONLY": "1",
        "TUYU_FRAPPE_SITE": config["site"],
        "TUYU_FRAPPE_ASSETS": str(runtime / "bench/sites/assets"),
    })
    return env


def provision(config: dict, sites: Path, python: str, env: dict) -> None:
    site = config["site"]
    schema = config["schema"]
    site_config = sites / site / "site_config.json"
    installed_revision = sites / site / ".onapp-runtime.json"
    with psycopg2.connect(
        host=config["database_host"], port=config["database_port"],
        dbname=config["database"], user=config["database_role"],
        password=config["database_password"],
    ) as connection, connection.cursor() as cursor:
        cursor.execute("SELECT to_regclass(%s) IS NOT NULL", (f'{schema}."tabSingles"',))
        ready = cursor.fetchone()[0]
        cursor.execute("SELECT EXISTS(SELECT 1 FROM pg_tables WHERE schemaname=%s)", (schema,))
        existing = cursor.fetchone()[0]

    if ready:
        if not site_config.is_file():
            raise RuntimeError("应用数据库已有资料，需恢复原站点配置")
        rename_site_database(site_config, config["database"], config["database_role"])
        if installed_revision.is_file() and json.loads(installed_revision.read_text(encoding="utf-8")) == config["revision"]:
            return
    if not ready:
        if existing or site_config.exists():
            raise RuntimeError("应用站点初始化不完整，原资料已保留")
        # 默认引导表示全新站点。--source-sql 是还原备份，会重跑不适用的历史补丁。
        run_bench(python, sites, env, "new-site", site, "--db-type", "postgres",
                  "--db-host", config["database_host"], "--db-port", str(config["database_port"]),
                  "--db-name", config["database"], "--db-user", config["database_role"],
                  "--db-password", config["database_password"],
                  "--admin-password", config["administrator_password"], "--no-setup-db")
    installed = run_bench(python, sites, env, "--site", site, "list-apps", capture=True)
    existing_apps = {line.split()[0] for line in installed.splitlines() if line.strip()}
    for app in config["apps"][1:]:
        if app not in existing_apps:
            run_bench(python, sites, env, "--site", site, "install-app", app)
    if not ready:
        for command in config.get("setup", ()):
            run_bench(python, sites, env, "--site", site, *command)
    run_bench(python, sites, env, "--site", site, "migrate")
    write_private(installed_revision, config["revision"])


def main() -> int:
    config = json.loads(sys.stdin.readline(65536))
    apps = config["apps"]
    schema = config["schema"]
    if not apps or apps[0] != "frappe" or not all(app.isidentifier() and app.isascii() for app in apps) \
            or not schema.isidentifier() or not schema.isascii():
        raise RuntimeError("应用依赖与站点 schema 不符")
    watch_host()
    runtime = Path(config["runtime"]).resolve()
    sites = Path(config["data"]) / "bench/sites"
    sites.mkdir(parents=True, exist_ok=True)
    (sites.parent / "logs").mkdir(exist_ok=True)
    (sites.parent.parent / "logs").mkdir(exist_ok=True)
    # Frappe 迁移钩子和页面资源查询仍按原 bench 布局读取已打包目录。
    for link, source in ((sites.parent / "apps", runtime / "bench/apps"),
                         (sites / "assets", runtime / "bench/sites/assets")):
        if not link.is_symlink() and not link.exists():
            link.symlink_to(source, target_is_directory=True)
        if link.resolve() != source.resolve():
            # 运行件更换位置时，只替换同一模块生成的资产和应用链接。
            module = runtime.parent
            runtime_path = Path("modules") / module.name / "runtime" / source.relative_to(runtime)
            if runtime.name != "runtime" or module.parent.name != "modules" or not link.is_symlink() \
                    or not link.readlink().is_absolute() \
                    or link.readlink().parts[-len(runtime_path.parts):] != runtime_path.parts:
                raise RuntimeError("应用站点资源路径与安装件不一致")
            candidate = link.with_name(f".{link.name}.{os.getpid()}")
            try:
                candidate.symlink_to(source, target_is_directory=True)
                os.replace(candidate, link)
            finally:
                candidate.unlink(missing_ok=True)
    (sites / "apps.txt").write_text("\n".join(config["apps"]) + "\n", encoding="utf-8")
    write_private(sites / "common_site_config.json", {
        "db_type": "postgres",
        "db_schema": config["schema"],
        "db_host": config["database_host"],
        "db_port": config["database_port"],
        "tuyu_single_database": True,
        "tuyu_postgres_backend": True,
        "serve_default_site": True,
        "default_site": config["site"],
        "allowed_referrers": [config["public_origin"]],
        "app_include_js": ["onapp-scanner.bundle.js"],
    })
    script = Path(__file__).resolve().parent
    python = str(runtime / "python/bin" / ("python3.exe" if os.name == "nt" else "python3"))
    env = runtime_environment(config, runtime, script)
    provision(config, sites, python, env)
    return supervise([
        [python, "-B", "-m", "gunicorn", "--bind", f"127.0.0.1:{int(config['port'])}",
         "--certfile", config["certificate"], "--keyfile", config["key"],
         "--workers", "2", "--timeout", "90", "wsgi:application"],
        [python, "-B", str(script / "worker.py")],
    ], sites, env)


def check() -> int:
    """确认独立包内的 Python 和工作台依赖可加载，无需连接机构库。"""
    config = json.loads(sys.stdin.readline(65536))
    runtime = Path(config["runtime"]).resolve()
    script = Path(__file__).resolve().parent
    env = runtime_environment(config, runtime, script)
    with tempfile.TemporaryDirectory() as probe:
        sites = Path(probe) / "sites"
        sites.mkdir()
        (Path(probe) / "logs").mkdir()
        return subprocess.run(
            [sys.executable, "-B", "-c",
             "import importlib, sys; import frappe.app, psycopg2, gunicorn; from PIL import _imaging; "
             "[importlib.import_module(name) for name in sys.argv[1:]]", *config["apps"]],
            cwd=sites, timeout=20, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        ).returncode


if __name__ == "__main__":
    try:
        sys.exit(check() if sys.argv[1:] == ["--check"] else main())
    except Exception as error:
        # 只公开自己定义的状态；数据库驱动异常的原文保留在受控测试侧。
        print(str(error) if isinstance(error, RuntimeError) else "应用运行件初始化失败", file=sys.stderr)
        sys.exit(1)
