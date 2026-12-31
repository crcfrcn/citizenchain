"""使用原版 Odoo 初始化机构库并通过回环 TLS 提供工作台。"""

import argparse
import json
import os
import re
import ssl
import sys
from contextlib import closing


def probe(config, database, apps):
    import psycopg2

    with closing(psycopg2.connect(
        dbname=database,
        host=config["db_host"],
        port=config["db_port"],
        user=config["db_user"],
        connect_timeout=5,
    )) as connection, connection.cursor() as cursor:
        cursor.execute("SELECT to_regclass('public.ir_module_module') IS NOT NULL")
        installed = False
        translated = False
        if cursor.fetchone()[0]:
            cursor.execute(
                "SELECT count(*) FROM ir_module_module WHERE name = ANY(%s) AND state = 'installed'",
                (apps,),
            )
            installed = cursor.fetchone()[0] == len(apps)
            if installed and "hotel" in apps:
                cursor.execute(
                    "SELECT EXISTS(SELECT 1 FROM ir_model_data AS data "
                    "JOIN ir_ui_menu AS menu ON menu.id = data.res_id "
                    "WHERE data.module = 'hotel' AND data.model = 'ir.ui.menu' "
                    "AND menu.name->>'zh_CN' = %s)",
                    ("酒店管理",),
                )
                translated = cursor.fetchone()[0]
    print(json.dumps({"installed": installed, "translated": translated}), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", required=True)
    parser.add_argument("--certificate")
    parser.add_argument("--key")
    parser.add_argument("--port", type=int, default=0)
    parser.add_argument("mode", choices=("web", "probe", "cli"))
    parser.add_argument("arguments", nargs=argparse.REMAINDER)
    args = parser.parse_args()

    password = sys.stdin.readline(66).removesuffix("\n")
    if not re.fullmatch(r"[0-9a-f]{64}", password):
        parser.error("机构数据库凭据无效")
    os.environ["PGPASSWORD"] = password

    if args.mode == "cli":
        from odoo.cli import main as odoo_main

        sys.argv[1:] = args.arguments
        odoo_main()
        return

    from odoo.tools import config

    config.parse_config(["-c", args.config], setup_logging=True)
    databases = config["db_name"]
    if len(databases) != 1 or not re.fullmatch(r"[A-Za-z0-9_-]{1,63}", databases[0]):
        parser.error("每个途遇运行进程只能访问一个机构模块库")
    if args.mode == "probe":
        probe(config, databases[0], args.arguments[0].split(","))
        return
    if not 0 <= args.port <= 65535 or not args.certificate or not args.key:
        parser.error("回环 TLS 参数无效")

    from odoo.http import root as application
    from odoo.service.server import RequestHandler
    from werkzeug.serving import make_server

    config["dbfilter"] = rf"\A{re.escape(databases[0])}\Z"
    config["list_db"] = False
    tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    tls.minimum_version = ssl.TLSVersion.TLSv1_2
    tls.load_cert_chain(args.certificate, args.key)
    with make_server(
        "127.0.0.1", args.port, application, threaded=True,
        request_handler=RequestHandler, ssl_context=tls,
    ) as server:
        application.initialize()
        print(json.dumps({"port": server.server_port}), flush=True)
        server.serve_forever()


if __name__ == "__main__":
    main()
