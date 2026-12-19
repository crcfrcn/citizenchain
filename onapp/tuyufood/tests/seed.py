"""为隔离餐饮站点复用原版 URY 的收银员和 POS 配置夹具。"""

import json
import os
import sys

import frappe

frappe.init(site=os.environ["TUYU_FRAPPE_SITE"], sites_path=".")
frappe.connect()

from frappe.utils.password import update_password
from ury.ury.api.self_ordering import generate_qr_token
from ury.ury_pos.test_e2e_p0_p1_flow import TestP0P1EndToEndFlow, TEST_USER_EMAIL

password = json.load(sys.stdin)["password"]
frappe.set_user("Administrator")


def configure_cash(company):
    cash_account = frappe.db.get_value("Company", company, "default_cash_account") or frappe.db.get_value(
        "Account", {"company": company, "account_type": "Cash", "is_group": 0}, "name"
    )
    mode = frappe.get_doc("Mode of Payment", "Cash")
    if not any(row.company == company for row in mode.accounts):
        mode.append("accounts", {"company": company, "default_account": cash_account})
        mode.save(ignore_permissions=True)


try:
    # URY 的 sync_order 和 make_invoice 都使用 ERPNext 的 POS Invoice。
    frappe.db.set_single_value("POS Settings", "invoice_type", "POS Invoice")
    if frappe.db.exists("Item", "Onapp fixture product"):
        configure_cash("URY")
        update_password(TEST_USER_EMAIL, password)
    else:
        case = TestP0P1EndToEndFlow()
        case.company = case._ensure_company()
        configure_cash(case.company.name)
        case.cashier = case._make_cashier_user()
        case.branch = case._make_branch()
        case.restaurant = case._make_restaurant()
        case.pos_profile = case._make_pos_profile()
        customer = frappe.get_doc({
            "doctype": "Customer",
            "customer_name": "Onapp fixture customer",
            "customer_type": "Individual",
            "customer_group": frappe.db.get_value("Customer Group", {"is_group": 0}, "name"),
            "territory": frappe.db.get_value("Territory", {"is_group": 0}, "name"),
        }).insert(ignore_permissions=True)
        profile = case.pos_profile
        profile.customer = customer.name
        profile.append("applicable_for_users", {"user": case.cashier.name, "custom_main_cashier": 1})
        profile.save(ignore_permissions=True)
        update_password(case.cashier.name, password)
        code = "Onapp fixture product"
        frappe.get_doc({
            "doctype": "Item", "item_code": code, "item_name": code,
            "is_stock_item": 0, "stock_uom": "Nos",
            "item_group": frappe.db.get_value("Item Group", {"is_group": 0}, "name"),
        }).insert(ignore_permissions=True)
        frappe.get_doc({
            "doctype": "Item Price", "item_code": code,
            "price_list": profile.selling_price_list, "price_list_rate": 15,
        }).insert(ignore_permissions=True)
        menu = frappe.get_doc({
            "doctype": "URY Menu", "name": "Onapp fixture menu",
            "branch": case.branch.name, "items": [{"item": code, "item_name": code, "rate": 15}],
        }).insert(ignore_permissions=True)
        case.restaurant.db_set("active_menu", menu.name)
        case._make_pos_opening_entry()
        # 独立保存冷启动的会计夹具，后续顾客夹具失败时可复验同一站点。
        frappe.db.commit()
    frappe.set_user("Administrator")
    profile = frappe.get_doc("POS Profile", "_Test E2E P0P1 POS Profile")
    fixture_table = "Onapp fixture table"
    if not frappe.db.exists("URY Table", fixture_table):
        room = frappe.db.get_value("URY Restaurant", profile.restaurant, "default_room")
        frappe.get_doc({
            "doctype": "URY Table", "name": fixture_table, "restaurant": profile.restaurant,
            "restaurant_room": room, "branch": profile.branch, "no_of_seats": 4,
        }).insert(ignore_permissions=True)
    profile_name = "Onapp fixture ordering"
    if not frappe.db.exists("URY Self Ordering Profile", profile_name):
        frappe.get_doc({
            "doctype": "URY Self Ordering Profile", "name": profile_name, "profile_name": profile_name,
            "restaurant": profile.restaurant, "branch": profile.branch, "pos_profile": profile.name,
            "default_customer": profile.customer, "enable_qr_pickup_ordering": 1,
            "enable_qr_table_ordering": 1, "enabled": 1,
        }).insert(ignore_permissions=True)
    if not frappe.db.exists("Web Page", {"route": "fixture-shop"}):
        frappe.get_doc({
            "doctype": "Web Page", "title": "Onapp fixture shop", "route": "fixture-shop",
            "content_type": "HTML", "main_section_html": "<p>Onapp fixture shop</p>",
            "published": 1,
        }).insert(ignore_permissions=True)
    token = generate_qr_token(profile_name, fixture_table)
    frappe.db.commit()
    print("ONAPP-FIXTURE:" + token)
finally:
    frappe.destroy()
