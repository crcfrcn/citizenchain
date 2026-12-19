// 定义餐饮菜单、规格、桌位、订单和支付数据模型。 / Define restaurant menus, variants, tables, orders, and payment models.

enum FoodOrderType {
  dineIn('Dine In'),
  takeAway('Take Away'),
  delivery('Delivery');

  const FoodOrderType(this.upstreamValue);
  final String upstreamValue;

  static FoodOrderType? parse(Object? value) {
    for (final type in values) {
      if (type.upstreamValue == value) return type;
    }
    return null;
  }
}

final class FoodPosProfile {
  const FoodPosProfile({
    required this.name,
    required this.branch,
    required this.company,
    required this.defaultCustomer,
    required this.currency,
    required this.cashier,
    required this.waiter,
    required this.owner,
    required this.paymentModes,
  });

  factory FoodPosProfile.fromUpstream(
    Map<String, Object?> limited,
    Map<String, Object?> full,
  ) => FoodPosProfile(
    name: _string(limited['pos_profile'] ?? full['name']),
    branch: _string(limited['branch'] ?? full['branch']),
    company: _string(limited['company'] ?? full['company']),
    defaultCustomer: _string(full['customer']),
    currency: _string(full['currency'], fallback: 'CNY'),
    cashier: _string(limited['cashier']),
    waiter: _string(limited['waiter']),
    owner: _string(limited['owner']),
    paymentModes: _list(full['payments'])
        .map(_map)
        .map((row) => _string(row['mode_of_payment']))
        .where((mode) => mode.isNotEmpty)
        .toList(growable: false),
  );

  final String name;
  final String branch;
  final String company;
  final String defaultCustomer;
  final String currency;
  final String cashier;
  final String waiter;
  final String owner;
  final List<String> paymentModes;
}

final class FoodMenuCategory {
  const FoodMenuCategory({required this.name, required this.label});

  factory FoodMenuCategory.fromJson(Map<String, Object?> json) =>
      FoodMenuCategory(
        name: _string(json['name']),
        label: _string(json['label'] ?? json['name']),
      );

  final String name;
  final String label;
}

final class FoodMenuItem {
  const FoodMenuItem({
    required this.code,
    required this.name,
    required this.price,
    required this.course,
    required this.courseLabel,
    required this.description,
    required this.specialDish,
  });

  factory FoodMenuItem.fromJson(Map<String, Object?> json) =>
      FoodMenuItem(
        code: _string(json['item']),
        name: _string(json['item_name'] ?? json['item']),
        price: _number(json['rate']),
        course: _string(json['course']),
        courseLabel: _string(json['course_label'] ?? json['course']),
        description: _string(json['description']),
        specialDish: _integer(json['special_dish']) == 1,
      );

  final String code;
  final String name;
  final double price;
  final String course;
  final String courseLabel;
  final String description;
  final bool specialDish;
}

final class FoodItemOptions {
  const FoodItemOptions({required this.variants, required this.addOns});

  final List<FoodMenuItem> variants;
  final List<FoodMenuItem> addOns;
}

final class FoodRoom {
  const FoodRoom({required this.name, required this.branch});

  factory FoodRoom.fromJson(Map<String, Object?> json) => FoodRoom(
    name: _string(json['name']),
    branch: _string(json['branch']),
  );

  final String name;
  final String branch;
}

final class FoodTable {
  const FoodTable({
    required this.name,
    required this.room,
    required this.occupied,
    required this.seats,
  });

  factory FoodTable.fromJson(Map<String, Object?> json) =>
      FoodTable(
        name: _string(json['name']),
        room: _string(json['restaurant_room']),
        occupied: _integer(json['occupied']) == 1,
        seats: _integer(json['no_of_seats']),
      );

  final String name;
  final String room;
  final bool occupied;
  final int seats;
}

final class FoodCartLine {
  const FoodCartLine({
    required this.item,
    required this.quantity,
    this.comment = '',
    this.isAddOn = false,
  });

  final FoodMenuItem item;
  final double quantity;
  final String comment;
  final bool isAddOn;

  double get amount => item.price * quantity;

  FoodCartLine copyWith({double? quantity, String? comment}) =>
      FoodCartLine(
        item: item,
        quantity: quantity ?? this.quantity,
        comment: comment ?? this.comment,
        isAddOn: isAddOn,
      );
}

final class FoodOrderReceipt {
  const FoodOrderReceipt({
    required this.name,
    required this.status,
    required this.total,
    required this.roundedTotal,
    required this.customer,
    required this.table,
    required this.modified,
    this.orderType,
  });

  factory FoodOrderReceipt.fromJson(Map<String, Object?> json) =>
      FoodOrderReceipt(
        name: _string(json['name']),
        status: _string(json['status'], fallback: 'Draft'),
        total: _number(json['grand_total'] ?? json['total']),
        roundedTotal: _number(
          json['rounded_total'] ?? json['grand_total'] ?? json['total'],
        ),
        customer: _string(json['customer']),
        table: _string(json['restaurant_table']),
        modified: _string(json['modified']),
        orderType: FoodOrderType.parse(json['order_type']),
      );

  final String name;
  final FoodOrderType? orderType;
  final String status;
  final double total;
  final double roundedTotal;
  final String customer;
  final String table;
  final String modified;
}

final class FoodOrderRecord {
  const FoodOrderRecord({required this.receipt, required this.lines});

  factory FoodOrderRecord.fromJson(Map<String, Object?> json) =>
      FoodOrderRecord(
        receipt: FoodOrderReceipt.fromJson(json),
        lines: _list(json['items'])
            .map(_map)
            .map(
              (row) => FoodCartLine(
                item: FoodMenuItem(
                  code: _string(row['item_code'] ?? row['item']),
                  name: _string(
                    row['item_name'] ?? row['item_code'] ?? row['item'],
                  ),
                  price: _number(row['rate']),
                  course: '',
                  courseLabel: '',
                  description: _string(row['description']),
                  specialDish: false,
                ),
                quantity: _number(row['qty']),
                comment: _string(row['comment']),
              ),
            )
            .toList(growable: false),
      );

  final FoodOrderReceipt receipt;
  final List<FoodCartLine> lines;
}

final class FoodOrderPage {
  const FoodOrderPage({required this.orders, required this.hasMore});
  final List<FoodOrderReceipt> orders;
  final bool hasMore;
}

final class FoodPaymentLine {
  const FoodPaymentLine({required this.mode, required this.amount});
  final String mode;
  final double amount;

  Map<String, Object?> toJson() => {'mode_of_payment': mode, 'amount': amount};
}

final class FoodBootstrap {
  const FoodBootstrap({
    required this.profile,
    required this.categories,
    required this.rooms,
    this.orderTypes = const [FoodOrderType.takeAway, FoodOrderType.dineIn],
  });

  final FoodPosProfile profile;
  final List<FoodMenuCategory> categories;
  final List<FoodRoom> rooms;
  final List<FoodOrderType> orderTypes;
}

String _string(Object? value, {String fallback = ''}) {
  final result = value?.toString().trim() ?? '';
  return result.isEmpty ? fallback : result;
}

double _number(Object? value) {
  if (value is num) return value.toDouble();
  return double.tryParse(value?.toString() ?? '') ?? 0;
}

int _integer(Object? value) {
  if (value is num) return value.toInt();
  return int.tryParse(value?.toString() ?? '') ?? 0;
}

List<Object?> _list(Object? value) =>
    value is List ? value.cast<Object?>() : const [];

Map<String, Object?> _map(Object? value) =>
    value is Map ? value.cast<String, Object?>() : const {};
