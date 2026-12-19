"""使用已选机构的站点运行 Frappe 后台队列。"""

import os
import time

import frappe
from frappe.utils.tuyu_postgres_backend import run_tuyu_job_once

frappe.init(site=os.environ["TUYU_FRAPPE_SITE"], sites_path=".")
frappe.connect()
while True:
    for queue in ("short", "default", "long"):
        try:
            run_tuyu_job_once(queue)
            frappe.db.commit()
        except Exception:
            # 上游队列保留失败记录。回滚业务连接后继续处理下一项。
            frappe.db.rollback()
    time.sleep(0.25)
