"""在隔离站点为 Kamra 前台创建本人账号及门店授权。"""
import json
import sys

import frappe
from frappe.utils.password import update_password

inputs = json.load(sys.stdin)
frappe.init(site=inputs["site"], sites_path=".")
frappe.connect()
try:
    frappe.set_user("Administrator")
    employee = inputs["employee"]
    user = frappe.get_doc({
        "doctype": "User",
        "email": employee,
        "first_name": "Onapp Hotel Front Desk",
        "send_welcome_email": 0,
        "user_type": "System User",
        "roles": [{"role": "Front Desk"}],
    }).insert(ignore_permissions=True)
    update_password(user.name, inputs["password"])
    frappe.get_doc({
        "doctype": "User Permission",
        "user": user.name,
        "allow": "Property",
        "for_value": inputs["property"],
        "apply_to_all_doctypes": 1,
    }).insert(ignore_permissions=True)
    frappe.db.commit()
finally:
    frappe.destroy()
