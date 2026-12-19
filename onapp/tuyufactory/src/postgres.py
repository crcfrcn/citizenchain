"""厂家运行件修正原版库存关账查询在 PostgreSQL 下的隐式排序。"""

from functools import wraps
from inspect import signature

from frappe.database.postgres.database import PostgresDatabase
from frappe.database.utils import DefaultOrderBy

_get_values = PostgresDatabase.get_values
_arguments = signature(_get_values)


@wraps(_get_values)
def get_values(self, doctype, filters=None, fieldname="name", *args, **kwargs):
    if doctype == "Period Closing Voucher" and (
        fieldname == [{"MAX": "period_end_date"}] or fieldname == ({"MAX": "period_end_date"},)
    ):
        # 单行 MAX 聚合不按原始行的 creation 排序，其余过滤、权限及查询执行沿用 Frappe。
        call = _arguments.bind(self, doctype, filters, fieldname, *args, **kwargs)
        if call.arguments.get("order_by", DefaultOrderBy) == DefaultOrderBy:
            call.arguments["order_by"] = None
        return _get_values(*call.args, **call.kwargs)
    return _get_values(self, doctype, filters, fieldname, *args, **kwargs)


PostgresDatabase.get_values = get_values
