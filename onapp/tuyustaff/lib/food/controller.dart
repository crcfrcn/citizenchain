// 管理餐饮菜单、桌位和购物车状态，协调下单、订单查询与付款。 / Manage restaurant menus, tables, and cart state, coordinating ordering, order queries, and payment.

import 'package:flutter/foundation.dart';
import 'package:tuyustaff/food/model.dart';
import 'package:tuyustaff/food/repository.dart';

enum FoodStatus { loading, ready, submitting, failed }

final class FoodController extends ChangeNotifier {
  FoodController(this.repository);

  final FoodRepository repository;
  FoodStatus status = FoodStatus.loading;
  FoodPosProfile? profile;
  List<FoodMenuCategory> categories = const [];
  List<FoodMenuItem> menu = const [];
  List<FoodRoom> rooms = const [];
  List<FoodTable> tables = const [];
  List<FoodCartLine> cart = const [];
  FoodOrderType orderType = FoodOrderType.takeAway;
  List<FoodOrderType> orderTypes = const [];
  String? selectedCategory;
  String? selectedRoom;
  String? selectedTable;
  FoodOrderReceipt? receipt;
  FoodOrderReceipt? activeOrder;
  List<FoodOrderReceipt> orders = const [];
  String orderStatus = 'Draft';
  bool ordersLoading = false;
  Object? error;
  int numberOfGuests = 1;
  bool _dirty = false;

  List<FoodMenuItem> get filteredMenu => selectedCategory == null
      ? menu
      : menu.where((item) => item.course == selectedCategory).toList();
  int get itemCount => cart.fold(0, (sum, line) => sum + line.quantity.ceil());
  double get total => cart.fold(0, (sum, line) => sum + line.amount);
  bool get hasUnsavedChanges => _dirty;
  bool get canSubmit =>
      cart.isNotEmpty &&
      _dirty &&
      status == FoodStatus.ready &&
      (orderType != FoodOrderType.dineIn || selectedTable != null);

  Future<void> initialize() async {
    status = FoodStatus.loading;
    error = null;
    notifyListeners();
    try {
      final bootstrap = await repository.loadBootstrap();
      profile = bootstrap.profile;
      orderTypes = bootstrap.orderTypes;
      if (!orderTypes.contains(orderType)) orderType = orderTypes.first;
      categories = bootstrap.categories;
      rooms = bootstrap.rooms;
      selectedRoom = rooms.isEmpty ? null : rooms.first.name;
      await _reloadContext();
      status = FoodStatus.ready;
    } on Object catch (caught) {
      error = caught;
      status = FoodStatus.failed;
    }
    notifyListeners();
  }

  Future<void> selectOrderType(FoodOrderType value) async {
    if (!orderTypes.contains(value)) return;
    orderType = value;
    selectedTable = null;
    await _reloadContext();
    notifyListeners();
  }

  Future<void> selectRoom(String room) async {
    selectedRoom = room;
    selectedTable = null;
    await _reloadContext();
    notifyListeners();
  }

  Future<void> selectTable(String? table) async {
    selectedTable = table;
    activeOrder = null;
    cart = const [];
    _dirty = false;
    if (table != null) {
      try {
        final existing = await repository.loadTableOrder(table);
        if (existing != null) {
          activeOrder = existing.receipt;
          cart = existing.lines;
          numberOfGuests = 1;
        }
      } on Object catch (caught) {
        error = caught;
      }
    }
    notifyListeners();
  }

  void selectCategory(String? category) {
    selectedCategory = category;
    notifyListeners();
  }

  Future<FoodItemOptions> loadOptions(FoodMenuItem item) =>
      repository.loadItemOptions(item, menu);

  void addConfiguredItem({
    required FoodMenuItem item,
    required double quantity,
    required String comment,
    List<FoodMenuItem> addOns = const [],
  }) {
    if (quantity <= 0 || quantity > 99) return;
    _addLine(
      FoodCartLine(item: item, quantity: quantity, comment: comment),
    );
    for (final addOn in addOns) {
      _addLine(
        FoodCartLine(item: addOn, quantity: quantity, isAddOn: true),
      );
    }
    _dirty = true;
    notifyListeners();
  }

  void _addLine(FoodCartLine incoming) {
    final index = cart.indexWhere(
      (line) =>
          line.item.code == incoming.item.code &&
          line.comment == incoming.comment &&
          line.isAddOn == incoming.isAddOn,
    );
    if (index < 0) {
      cart = [...cart, incoming];
      return;
    }
    final updated = [...cart];
    updated[index] = updated[index].copyWith(
      quantity: (updated[index].quantity + incoming.quantity)
          .clamp(0, 99)
          .toDouble(),
    );
    cart = updated;
  }

  void changeQuantity(int index, double delta) {
    if (index < 0 || index >= cart.length) return;
    final quantity = cart[index].quantity + delta;
    if (quantity <= 0) {
      cart = [...cart]..removeAt(index);
    } else if (quantity <= 99) {
      final updated = [...cart];
      updated[index] = updated[index].copyWith(quantity: quantity);
      cart = updated;
    }
    _dirty = true;
    notifyListeners();
  }

  void clearCart() {
    cart = const [];
    _dirty = true;
    notifyListeners();
  }

  void setNumberOfGuests(int value) {
    numberOfGuests = value.clamp(1, 99).toInt();
    notifyListeners();
  }

  Future<FoodOrderReceipt?> submit() async {
    if (!canSubmit || profile == null) return null;
    status = FoodStatus.submitting;
    error = null;
    notifyListeners();
    try {
      receipt = await repository.submitOrder(
        profile: profile!,
        orderType: orderType,
        lines: cart,
        numberOfGuests: numberOfGuests,
        room: orderType == FoodOrderType.dineIn ? selectedRoom : null,
        table: orderType == FoodOrderType.dineIn ? selectedTable : null,
        existingOrder: activeOrder,
      );
      activeOrder = receipt;
      _dirty = false;
      status = FoodStatus.ready;
      notifyListeners();
      return receipt;
    } on Object catch (caught) {
      error = caught;
      status = FoodStatus.ready;
      notifyListeners();
      return null;
    }
  }

  Future<void> loadOrders({String? statusFilter}) async {
    if (statusFilter != null) orderStatus = statusFilter;
    ordersLoading = true;
    error = null;
    notifyListeners();
    try {
      final result = await repository.loadOrders(status: orderStatus);
      orders = result.orders;
    } on Object catch (caught) {
      error = caught;
    } finally {
      ordersLoading = false;
      notifyListeners();
    }
  }

  Future<void> selectOrder(FoodOrderReceipt order) async {
    activeOrder = order;
    orderType = order.orderType ?? (order.table.isEmpty
        ? FoodOrderType.takeAway
        : FoodOrderType.dineIn);
    selectedTable = order.table.isEmpty ? null : order.table;
    try {
      cart = await repository.loadOrderItems(order.name);
      _dirty = false;
    } on Object catch (caught) {
      error = caught;
    }
    notifyListeners();
  }

  Future<bool> pay(
    FoodOrderReceipt order,
    List<FoodPaymentLine> payments,
  ) async {
    final currentProfile = profile;
    if (currentProfile == null) return false;
    status = FoodStatus.submitting;
    error = null;
    notifyListeners();
    try {
      await repository.makePayment(
        profile: currentProfile,
        order: order,
        payments: payments,
      );
      if (activeOrder?.name == order.name) {
        activeOrder = null;
        cart = const [];
        selectedTable = null;
        _dirty = false;
      }
      status = FoodStatus.ready;
      await loadOrders(statusFilter: orderStatus);
      return true;
    } on Object catch (caught) {
      error = caught;
      status = FoodStatus.ready;
      notifyListeners();
      return false;
    }
  }

  Future<void> _reloadContext() async {
    final currentProfile = profile;
    if (currentProfile == null) return;
    menu = await repository.loadMenu(
      profile: currentProfile,
      orderType: orderType,
      room: orderType == FoodOrderType.dineIn ? selectedRoom : null,
    );
    tables = orderType == FoodOrderType.dineIn && selectedRoom != null
        ? await repository.loadTables(selectedRoom!)
        : const [];
    if (selectedCategory != null &&
        !categories.any((category) => category.name == selectedCategory)) {
      selectedCategory = null;
    }
  }
}
