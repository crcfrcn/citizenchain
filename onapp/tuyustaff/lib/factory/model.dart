// 按 ERPNext 原字段读取厂家数据，数量、金额和币种分别保留。
import 'package:tuyustaff/copy.dart';

enum FactoryList {
  items('Item', BilingualCopy(zh: '商品', en: 'Items')),
  inventory('Bin', BilingualCopy(zh: '库存', en: 'Inventory')),
  sales('Sales Order', BilingualCopy(zh: '销售订单', en: 'Sales orders')),
  stock('Stock Entry', BilingualCopy(zh: '库存单', en: 'Stock entries')),
  companies('Company', BilingualCopy(zh: '公司', en: 'Company')),
  customers('Customer', BilingualCopy(zh: '客户', en: 'Customer')),
  warehouses('Warehouse', BilingualCopy(zh: '仓库', en: 'Warehouse'));

  const FactoryList(this.doctype, this.label);
  final String doctype;
  final BilingualCopy label;
  String get path => '/api/resource/$doctype';
}

final class FactoryRow {
  const FactoryRow(this.id, this.title, this.detail);

  factory FactoryRow.fromJson(FactoryList type, Map<String, Object?> data) {
    final id = data['name'] as String;
    final (title, detail) = switch (type) {
      FactoryList.items => (
        data['item_name'],
        [data['item_code'], data['stock_uom']],
      ),
      FactoryList.inventory => (
        data['item_code'],
        [data['warehouse'], data['actual_qty'], data['stock_uom']],
      ),
      FactoryList.sales => (
        id,
        [
          data['customer'],
          data['status'],
          data['grand_total'],
          data['currency'],
        ],
      ),
      FactoryList.stock => (
        id,
        [data['stock_entry_type'], data['posting_date']],
      ),
      FactoryList.companies => (id, const <Object?>[]),
      FactoryList.customers => (data['customer_name'], const <Object?>[]),
      FactoryList.warehouses => (data['warehouse_name'], [data['company']]),
    };
    return FactoryRow(
      id,
      title is String && title.isNotEmpty ? title : id,
      detail.where((value) => value != null && value != '').join(' · '),
    );
  }

  final String id;
  final String title;
  final String detail;
}
