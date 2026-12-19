"""在隔离 ERPNext 站点生成已过账的库存和真实岗位，验收分机只创建草稿。"""

import json
import os
import sys
from datetime import date
from typing import Any

import frappe
from frappe.utils.password import update_password


def insert(doctype: str, **fields: Any):
    return frappe.get_doc({"doctype": doctype, **fields}).insert()


def master(doctype: str, name: str, **fields: Any):
    """写入最小主数据夹具，业务单据仍走 ERPNext 原版校验。"""
    if frappe.db.exists(doctype, name):
        return frappe.get_doc(doctype, name)
    document = frappe.get_doc({"doctype": doctype, "name": name, **fields})
    document.db_insert()
    return document


def main() -> None:
    fixture = json.load(sys.stdin)
    frappe.init(site=os.environ["TUYU_FRAPPE_SITE"], sites_path=".")
    frappe.connect()
    try:
        frappe.set_user("Administrator")
        year = date.today().year
        group = "Factory Fixture"
        for doctype, label in [("Item Group", "item_group_name"), ("Territory", "territory_name"),
                               ("Customer Group", "customer_group_name")]:
            master(doctype, group, **{label: group}, is_group=0, lft=1, rgt=2)
        if not frappe.db.exists("UOM", "Nos"):
            master("UOM", "Nos", uom_name="Nos", must_be_whole_number=1)
        master("Fiscal Year", str(year), year=str(year), year_start_date=date(year, 1, 1),
               year_end_date=date(year, 12, 31), disabled=0)
        company = master("Company", fixture["company"], company_name=fixture["company"], abbr="OAF",
                         country="China", default_currency="CNY", enable_perpetual_inventory=0)
        master("Party Type", "Customer", party_type="Customer", account_type="Receivable")
        receivable = master("Account", "Factory Receivable - OAF", account_name="Factory Receivable",
                            company=company.name, account_type="Receivable", account_currency="CNY",
                            root_type="Asset", report_type="Balance Sheet", is_group=0, lft=1, rgt=2)
        income = master("Account", "Factory Income - OAF", account_name="Factory Income",
                        company=company.name, account_currency="CNY", root_type="Income",
                        report_type="Profit and Loss", is_group=0, lft=3, rgt=4)
        cost = master("Cost Center", "Factory Cost - OAF", cost_center_name="Factory Cost",
                      company=company.name, is_group=0, lft=1, rgt=2)
        frappe.db.set_value("Company", company.name, {
            "default_receivable_account": receivable.name,
            "default_income_account": income.name,
            "cost_center": cost.name,
        })
        warehouse = master("Warehouse", fixture["warehouse"] + " - OAF",
                           warehouse_name=fixture["warehouse"], company=company.name, is_group=0, lft=1, rgt=2)
        item = master("Item", fixture["item"], item_code=fixture["item"], item_name=fixture["item"],
                      is_stock_item=1, is_sales_item=1, item_group=group, stock_uom="Nos",
                      valuation_rate=fixture["price"])
        price = "Factory Fixture Selling"
        master("Price List", price, price_list_name=price, enabled=1, selling=1, currency="CNY")
        frappe.db.set_value("Currency", "CNY", "enabled", 1)
        frappe.db.set_single_value("Selling Settings", "selling_price_list", price)
        frappe.defaults.set_global_default("company", company.name)
        frappe.defaults.set_global_default("currency", "CNY")
        customer = master("Customer", fixture["customer"], customer_name=fixture["customer"],
                          customer_type="Individual", customer_group=group, territory=group,
                          default_price_list=price, default_currency="CNY")
        frappe.db.set_value("Customer", customer.name, "default_currency", "CNY")
        master("Item Price", "factory-fixture-price", item_code=item.name, price_list=price,
               price_list_rate=fixture["price"], selling=1, currency="CNY", valid_from=date.today(), uom="Nos")
        frappe.db.set_value("Item Price", "factory-fixture-price", "uom", "Nos")
        if not frappe.db.exists("Stock Entry Type", "Material Receipt"):
            master("Stock Entry Type", "Material Receipt", purpose="Material Receipt", is_standard=1)
        frappe.db.commit()
        receipt = frappe.db.exists("Stock Entry", {"company": company.name, "docstatus": 1})
        if not receipt:
            receipt = insert(
                "Stock Entry", stock_entry_type="Material Receipt", purpose="Material Receipt",
                company=company.name, items=[{
                    "item_code": item.name, "qty": fixture["stock"], "t_warehouse": warehouse.name,
                    "basic_rate": fixture["price"],
                }],
            ).submit().name
        assert frappe.db.exists("Stock Ledger Entry", {"voucher_no": receipt, "item_code": item.name})
        for account, roles in [(fixture["employee"], ["Sales User", "Stock User"]),
                               (fixture["warehouseEmployee"], ["Stock User"])]:
            if not frappe.db.exists("User", account):
                insert("User", email=account, first_name="Factory Fixture",
                       user_type="System User", send_welcome_email=0,
                       roles=[{"role": role} for role in roles])
            update_password(account, fixture["password"])
        frappe.db.commit()
        print("ONAPP-FACTORY:" + json.dumps({"customer": customer.name, "warehouse": warehouse.name}))
    finally:
        frappe.destroy()


if __name__ == "__main__":
    main()
