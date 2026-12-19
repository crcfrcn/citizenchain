"""在站点的内部 HTTPS 连接上提供原版应用和静态资源。"""

import os
from pathlib import Path

from frappe.app import application as frappe_application
from werkzeug.middleware.shared_data import SharedDataMiddleware

assets = Path(os.environ["TUYU_FRAPPE_ASSETS"]).resolve()
if not (assets / "assets.json").is_file():
    raise RuntimeError("缺少站点静态资源索引")

application = SharedDataMiddleware(
    frappe_application, {"/assets": str(assets)}, cache=True, cache_timeout=31_536_000
)
