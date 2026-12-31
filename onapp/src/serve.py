"""在本机 TLS 入口运行原版 Odoo WSGI 应用及 WebSocket 处理器。"""

import argparse
import json
import re
import ssl


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", required=True)
    parser.add_argument("--certificate", required=True)
    parser.add_argument("--key", required=True)
    parser.add_argument("--port", type=int, default=0)
    args = parser.parse_args()
    if not 0 <= args.port <= 65535:
        parser.error("回环端口超出范围")

    from odoo.http import root as application
    from odoo.service.server import RequestHandler
    from odoo.tools import config
    from werkzeug.serving import make_server

    config.parse_config(["-c", args.config], setup_logging=True)
    databases = config["db_name"]
    if len(databases) != 1 or not re.fullmatch(r"[A-Za-z0-9_-]{1,63}", databases[0]):
        parser.error("每个途遇运行进程只能访问一个机构模块库")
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
