import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:tuyustaff/copy.dart';
import 'package:tuyustaff/food/controller.dart';
import 'package:tuyustaff/food/model.dart';
import 'package:tuyustaff/food/repository.dart';
import 'package:tuyustaff/session.dart';

// 展示餐饮菜单、订单类型和桌位，配置菜品规格及数量。 / Display restaurant menus, order types, and tables, configuring dish variants and quantities.

final class FoodPage extends StatefulWidget {
  const FoodPage({
    required this.session,
    required this.onSignOut,
    super.key,
  });

  final EmployeeSession session;
  final Future<void> Function() onSignOut;

  @override
  State<FoodPage> createState() => _RestaurantPageState();
}

final class _RestaurantPageState extends State<FoodPage> {
  static const _title = BilingualCopy(zh: '餐厅点餐', en: 'Restaurant ordering');
  static const _retry = BilingualCopy(zh: '重新加载', en: 'Reload');
  static const _failed = BilingualCopy(
    zh: '无法读取餐厅配置，请检查员工权限和 POS 配置。',
    en: 'Restaurant configuration could not be loaded. Check employee permissions and the POS profile.',
  );
  static const _all = BilingualCopy(zh: '全部', en: 'All');
  static const _cart = BilingualCopy(zh: '查看订单', en: 'View order');
  static const _signOut = BilingualCopy(zh: '退出', en: 'Sign out');
  static const _orders = BilingualCopy(zh: '订单', en: 'Orders');
  static const _quantity = BilingualCopy(zh: '数量', en: 'Quantity');
  static const _note = BilingualCopy(zh: '备注', en: 'Note');
  static const _variants = BilingualCopy(zh: '规格', en: 'Variants');
  static const _addOns = BilingualCopy(zh: '加料', en: 'Add-ons');
  static const _add = BilingualCopy(zh: '加入订单', en: 'Add to order');
  static const _cancel = BilingualCopy(zh: '取消', en: 'Cancel');

  late final FoodController _controller = FoodController(
    FoodRepository(widget.session),
  );

  @override
  void initState() {
    super.initState();
    _controller.initialize();
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  Future<void> _configureItem(FoodMenuItem item) async {
    FoodItemOptions options;
    try {
      options = await _controller.loadOptions(item);
    } on Object {
      options = const FoodItemOptions(variants: [], addOns: []);
    }
    if (!mounted) return;
    var selectedItem = item;
    var quantity = 1;
    final selectedAddOns = <String>{};
    final note = TextEditingController();
    final variants = <FoodMenuItem>[
      item,
      ...options.variants.where((variant) => variant.code != item.code),
    ];
    await showDialog<void>(
      context: context,
      builder: (dialogContext) => StatefulBuilder(
        builder: (context, setDialogState) => AlertDialog(
          title: Text(item.name),
          content: SizedBox(
            width: 540,
            child: SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (variants.length > 1) ...[
                    const BilingualText(_variants),
                    const SizedBox(height: 8),
                    Wrap(
                      spacing: 8,
                      children: variants
                          .map(
                            (variant) => ChoiceChip(
                              label: Text(
                                '${variant.name} ${variant.price.toStringAsFixed(2)}',
                              ),
                              selected: selectedItem.code == variant.code,
                              onSelected: (_) =>
                                  setDialogState(() => selectedItem = variant),
                            ),
                          )
                          .toList(growable: false),
                    ),
                    const SizedBox(height: 18),
                  ],
                  if (options.addOns.isNotEmpty) ...[
                    const BilingualText(_addOns),
                    const SizedBox(height: 8),
                    Wrap(
                      spacing: 8,
                      children: options.addOns
                          .map(
                            (addOn) => FilterChip(
                              label: Text(
                                '${addOn.name} +${addOn.price.toStringAsFixed(2)}',
                              ),
                              selected: selectedAddOns.contains(addOn.code),
                              onSelected: (selected) => setDialogState(() {
                                selected
                                    ? selectedAddOns.add(addOn.code)
                                    : selectedAddOns.remove(addOn.code);
                              }),
                            ),
                          )
                          .toList(growable: false),
                    ),
                    const SizedBox(height: 18),
                  ],
                  Row(
                    children: [
                      const Expanded(child: BilingualText(_quantity)),
                      IconButton(
                        onPressed: quantity > 1
                            ? () => setDialogState(() => quantity -= 1)
                            : null,
                        icon: const Icon(Icons.remove_circle_outline),
                      ),
                      Text('$quantity'),
                      IconButton(
                        onPressed: quantity < 99
                            ? () => setDialogState(() => quantity += 1)
                            : null,
                        icon: const Icon(Icons.add_circle_outline),
                      ),
                    ],
                  ),
                  const SizedBox(height: 12),
                  TextField(
                    controller: note,
                    maxLength: 100,
                    decoration: const InputDecoration(
                      border: OutlineInputBorder(),
                      label: BilingualText(_note),
                    ),
                  ),
                ],
              ),
            ),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(dialogContext).pop(),
              child: const BilingualText(_cancel),
            ),
            FilledButton(
              onPressed: () {
                _controller.addConfiguredItem(
                  item: selectedItem,
                  quantity: quantity.toDouble(),
                  comment: note.text.trim(),
                  addOns: options.addOns
                      .where((addOn) => selectedAddOns.contains(addOn.code))
                      .toList(growable: false),
                );
                Navigator.of(dialogContext).pop();
              },
              child: const BilingualText(_add),
            ),
          ],
        ),
      ),
    );
    note.dispose();
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
    animation: _controller,
    builder: (context, _) {
      return Scaffold(
        appBar: AppBar(
          title: const BilingualText(_title),
          actions: [
            Center(child: Text(widget.session.identity)),
            const SizedBox(width: 10),
            TextButton(
              onPressed: () => Navigator.of(context).push(
                MaterialPageRoute<void>(
                  builder: (_) => FoodOrdersPage(controller: _controller),
                ),
              ),
              child: const BilingualText(_orders),
            ),
            TextButton(
              onPressed: widget.onSignOut,
              child: const BilingualText(_signOut),
            ),
          ],
        ),
        body: SafeArea(child: _body(context)),
        bottomNavigationBar: MediaQuery.sizeOf(context).width < 900
            ? SafeArea(
                child: Padding(
                  padding: const EdgeInsets.all(12),
                  child: FilledButton.icon(
                    onPressed: () => Navigator.of(context).push(
                      MaterialPageRoute<void>(
                        builder: (_) =>
                            FoodCartPage(controller: _controller),
                      ),
                    ),
                    icon: const Icon(Icons.shopping_cart_outlined),
                    label: BilingualText(
                      BilingualCopy(
                        zh: '${_cart.zh}（${_controller.itemCount}）',
                        en: '${_cart.en} (${_controller.itemCount})',
                      ),
                    ),
                  ),
                ),
              )
            : null,
      );
    },
  );

  Widget _body(BuildContext context) {
    if (_controller.status == FoodStatus.loading) {
      return const Center(child: CircularProgressIndicator());
    }
    if (_controller.status == FoodStatus.failed) {
      return Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const BilingualText(_failed, textAlign: TextAlign.center),
            const SizedBox(height: 16),
            OutlinedButton(
              onPressed: _controller.initialize,
              child: const BilingualText(_retry),
            ),
          ],
        ),
      );
    }
    final wide = MediaQuery.sizeOf(context).width >= 900;
    final controls = _RestaurantContextPanel(controller: _controller);
    final menu = _menuPanel(context);
    if (!wide) {
      return Column(
        children: [
          controls,
          Expanded(child: menu),
        ],
      );
    }
    return Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SizedBox(width: 250, child: controls),
        const VerticalDivider(width: 1),
        Expanded(child: menu),
        const VerticalDivider(width: 1),
        SizedBox(
          width: 390,
          child: FoodCartPanel(controller: _controller),
        ),
      ],
    );
  }

  Widget _menuPanel(BuildContext context) => Column(
    children: [
      SizedBox(
        height: 58,
        child: ListView(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
          scrollDirection: Axis.horizontal,
          children: [
            Padding(
              padding: const EdgeInsets.only(right: 8),
              child: ChoiceChip(
                selected: _controller.selectedCategory == null,
                onSelected: (_) => _controller.selectCategory(null),
                label: const BilingualText(_all),
              ),
            ),
            ..._controller.categories.map(
              (category) => Padding(
                padding: const EdgeInsets.only(right: 8),
                child: ChoiceChip(
                  selected: _controller.selectedCategory == category.name,
                  onSelected: (_) => _controller.selectCategory(category.name),
                  label: Text(category.label),
                ),
              ),
            ),
          ],
        ),
      ),
      Expanded(
        child: LayoutBuilder(
          builder: (context, constraints) {
            final columns = constraints.maxWidth >= 900
                ? 4
                : constraints.maxWidth >= 560
                ? 3
                : 2;
            return GridView.builder(
              padding: const EdgeInsets.all(14),
              gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
                crossAxisCount: columns,
                crossAxisSpacing: 12,
                mainAxisSpacing: 12,
                childAspectRatio: 1.15,
              ),
              itemCount: _controller.filteredMenu.length,
              itemBuilder: (context, index) {
                final item = _controller.filteredMenu[index];
                return Card(
                  clipBehavior: Clip.antiAlias,
                  child: InkWell(
                    onTap: () => _configureItem(item),
                    child: Padding(
                      padding: const EdgeInsets.all(14),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Icon(
                            item.specialDish
                                ? Icons.local_fire_department_outlined
                                : Icons.restaurant_menu_rounded,
                          ),
                          const Spacer(),
                          Text(
                            item.name,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: Theme.of(context).textTheme.titleMedium
                                ?.copyWith(fontWeight: FontWeight.w800),
                          ),
                          Text(
                            '${_controller.profile!.currency} ${item.price.toStringAsFixed(2)}',
                          ),
                        ],
                      ),
                    ),
                  ),
                );
              },
            );
          },
        ),
      ),
    ],
  );
}

final class _RestaurantContextPanel extends StatelessWidget {
  const _RestaurantContextPanel({required this.controller});

  static const _type = BilingualCopy(zh: '订单方式', en: 'Order type');
  static const _dineIn = BilingualCopy(zh: '堂食', en: 'Dine in');
  static const _takeAway = BilingualCopy(zh: '外带', en: 'Take away');
  static const _delivery = BilingualCopy(zh: '配送', en: 'Delivery');
  static const _room = BilingualCopy(zh: '区域', en: 'Room');
  static const _table = BilingualCopy(zh: '桌台', en: 'Table');
  static const _guests = BilingualCopy(zh: '用餐人数', en: 'Guests');

  final FoodController controller;

  @override
  Widget build(BuildContext context) => SingleChildScrollView(
    padding: const EdgeInsets.all(14),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const BilingualText(_type),
        const SizedBox(height: 8),
        SegmentedButton<FoodOrderType>(
          segments: controller.orderTypes.map((type) => switch (type) {
            FoodOrderType.takeAway => const ButtonSegment(value:FoodOrderType.takeAway,
                label:BilingualText(_takeAway),icon:Icon(Icons.shopping_bag_outlined)),
            FoodOrderType.dineIn => const ButtonSegment(value:FoodOrderType.dineIn,
                label:BilingualText(_dineIn),icon:Icon(Icons.table_restaurant_outlined)),
            FoodOrderType.delivery => const ButtonSegment(value:FoodOrderType.delivery,
                label:BilingualText(_delivery),icon:Icon(Icons.delivery_dining_outlined)),
          }).toList(growable:false),
          selected: {controller.orderType},
          onSelectionChanged: (selection) =>
              controller.selectOrderType(selection.first),
        ),
        if (controller.orderType == FoodOrderType.dineIn) ...[
          const SizedBox(height: 18),
          const BilingualText(_room),
          const SizedBox(height: 6),
          DropdownButtonFormField<String>(
            initialValue: controller.selectedRoom,
            items: controller.rooms
                .map(
                  (room) => DropdownMenuItem(
                    value: room.name,
                    child: Text(room.name),
                  ),
                )
                .toList(growable: false),
            onChanged: (room) {
              if (room != null) controller.selectRoom(room);
            },
          ),
          const SizedBox(height: 18),
          const BilingualText(_table),
          const SizedBox(height: 8),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: controller.tables
                .map(
                  (table) => ChoiceChip(
                    label: Text(table.name),
                    selected: controller.selectedTable == table.name,
                    onSelected: (_) => controller.selectTable(table.name),
                    avatar: Icon(
                      table.occupied
                          ? Icons.lock_outline
                          : Icons.chair_outlined,
                      size: 18,
                    ),
                  ),
                )
                .toList(growable: false),
          ),
          const SizedBox(height: 18),
          Row(
            children: [
              const Expanded(child: BilingualText(_guests)),
              IconButton(
                onPressed: controller.numberOfGuests > 1
                    ? () => controller.setNumberOfGuests(
                        controller.numberOfGuests - 1,
                      )
                    : null,
                icon: const Icon(Icons.remove_circle_outline),
              ),
              Text('${controller.numberOfGuests}'),
              IconButton(
                onPressed: () =>
                    controller.setNumberOfGuests(controller.numberOfGuests + 1),
                icon: const Icon(Icons.add_circle_outline),
              ),
            ],
          ),
        ],
      ],
    ),
  );
}

// 展示餐饮购物车和金额，提交已配置的菜品订单。 / Display the restaurant cart and amount, and submit configured dish orders.

final class FoodCartPage extends StatelessWidget {
  const FoodCartPage({required this.controller, super.key});

  static const _cart = BilingualCopy(zh: '当前订单', en: 'Current order');

  final FoodController controller;

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const BilingualText(_cart)),
    body: SafeArea(
      child: AnimatedBuilder(
        animation: controller,
        builder: (context, _) => FoodCartPanel(controller: controller),
      ),
    ),
  );
}

final class FoodCartPanel extends StatelessWidget {
  const FoodCartPanel({required this.controller, super.key});

  static const _empty = BilingualCopy(
    zh: '还没有添加菜品',
    en: 'No items have been added',
  );
  static const _addOn = BilingualCopy(zh: '加料', en: 'Add-on');
  static const _total = BilingualCopy(zh: '合计', en: 'Total');
  static const _clear = BilingualCopy(zh: '清空', en: 'Clear');
  static const _submitLabel = BilingualCopy(zh: '提交订单', en: 'Submit order');
  static const _submitting = BilingualCopy(zh: '正在提交', en: 'Submitting');
  static const _chooseTable = BilingualCopy(
    zh: '堂食订单必须先选择桌台。',
    en: 'Select a table before submitting a dine-in order.',
  );
  static const _failed = BilingualCopy(
    zh: '订单提交失败，请检查权限、桌台状态或重新加载。',
    en: 'Order submission failed. Check permissions, table state, or reload.',
  );
  static const _success = BilingualCopy(zh: '订单已提交', en: 'Order submitted');
  static const _saved = BilingualCopy(zh: '已保存订单', en: 'Saved order');
  static const _payment = BilingualCopy(zh: '进入收银', en: 'Proceed to payment');

  final FoodController controller;

  Future<void> _submit(BuildContext context) async {
    if (!controller.canSubmit) {
      ScaffoldMessenger.of(context)
          .showSnackBar(const SnackBar(content: BilingualText(_chooseTable)));
      return;
    }
    final receipt = await controller.submit();
    if (!context.mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: BilingualText(receipt == null ? _failed : _success)),
    );
    if (receipt != null && Navigator.of(context).canPop()) {
      Navigator.of(context).pop();
    }
  }

  @override
  Widget build(BuildContext context) {
    final currency = controller.profile?.currency ?? '';
    return Padding(
      padding: const EdgeInsets.all(16),
      child: Column(
        children: [
          Row(
            children: [
              Expanded(
                child: BilingualText(
                  _total,
                  primaryStyle: Theme.of(context).textTheme.titleLarge,
                ),
              ),
              Text(
                '$currency ${controller.total.toStringAsFixed(2)}',
                style: Theme.of(context).textTheme.titleLarge
                    ?.copyWith(fontWeight: FontWeight.w900),
              ),
            ],
          ),
          const Divider(height: 28),
          if (controller.activeOrder != null) ...[
            ListTile(
              contentPadding: EdgeInsets.zero,
              leading: const Icon(Icons.receipt_long_outlined),
              title: const BilingualText(_saved),
              subtitle: Text(controller.activeOrder!.name),
              trailing: FilledButton(
                onPressed: controller.hasUnsavedChanges
                    ? null
                    : () => Navigator.of(context).push(
                        MaterialPageRoute<void>(
                          builder: (_) => FoodPaymentPage(
                            controller: controller,
                            order: controller.activeOrder!,
                          ),
                        ),
                      ),
                child: const BilingualText(_payment),
              ),
            ),
            const Divider(),
          ],
          Expanded(
            child: controller.cart.isEmpty
                ? const Center(
                    child: BilingualText(_empty, textAlign: TextAlign.center),
                  )
                : ListView.separated(
                    itemCount: controller.cart.length,
                    separatorBuilder: (_, _) => const Divider(),
                    itemBuilder: (context, index) {
                      final line = controller.cart[index];
                      return ListTile(
                        contentPadding: EdgeInsets.zero,
                        title: Text(line.item.name),
                        subtitle: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            if (line.isAddOn) const BilingualText(_addOn),
                            if (line.comment.isNotEmpty) Text(line.comment),
                            Text('$currency ${line.amount.toStringAsFixed(2)}'),
                          ],
                        ),
                        trailing: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            IconButton(
                              onPressed: () =>
                                  controller.changeQuantity(index, -1),
                              icon: const Icon(Icons.remove_circle_outline),
                            ),
                            Text(line.quantity.toStringAsFixed(0)),
                            IconButton(
                              onPressed: () =>
                                  controller.changeQuantity(index, 1),
                              icon: const Icon(Icons.add_circle_outline),
                            ),
                          ],
                        ),
                      );
                    },
                  ),
          ),
          const SizedBox(height: 12),
          Row(
            children: [
              OutlinedButton(
                onPressed: controller.cart.isEmpty
                    ? null
                    : controller.clearCart,
                child: const BilingualText(_clear),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: FilledButton.icon(
                  onPressed: controller.cart.isEmpty
                      ? null
                      : () => _submit(context),
                  icon: controller.status == FoodStatus.submitting
                      ? const SizedBox.square(
                          dimension: 18,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        )
                      : const Icon(Icons.send_rounded),
                  label: BilingualText(
                    controller.status == FoodStatus.submitting
                        ? _submitting
                        : _submitLabel,
                  ),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

// 展示餐饮订单列表并打开选中订单。 / Display restaurant orders and open the selected order.

final class FoodOrdersPage extends StatefulWidget {
  const FoodOrdersPage({required this.controller, super.key});
  final FoodController controller;

  @override
  State<FoodOrdersPage> createState() => _RestaurantOrdersPageState();
}

final class _RestaurantOrdersPageState extends State<FoodOrdersPage> {
  static const _title = BilingualCopy(zh: '餐厅订单', en: 'Restaurant orders');
  static const _draft = BilingualCopy(zh: '草稿', en: 'Draft');
  static const _unbilled = BilingualCopy(zh: '未结账', en: 'Unbilled');
  static const _paid = BilingualCopy(zh: '最近支付', en: 'Recently paid');
  static const _empty = BilingualCopy(zh: '没有相关订单', en: 'No matching orders');
  static const _open = BilingualCopy(zh: '打开订单', en: 'Open order');
  static const _checkout = BilingualCopy(zh: '收银', en: 'Payment');

  @override
  void initState() {
    super.initState();
    widget.controller.loadOrders();
  }

  Future<void> _openOrder(FoodOrderReceipt order) async {
    await widget.controller.selectOrder(order);
    if (mounted) Navigator.of(context).pop();
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
    animation: widget.controller,
    builder: (context, _) => Scaffold(
      appBar: AppBar(title: const BilingualText(_title)),
      body: SafeArea(
        child: Column(
          children: [
            Padding(
              padding: const EdgeInsets.all(14),
              child: SegmentedButton<String>(
                segments: const [
                  ButtonSegment(value: 'Draft', label: BilingualText(_draft)),
                  ButtonSegment(
                    value: 'Unbilled',
                    label: BilingualText(_unbilled),
                  ),
                  ButtonSegment(
                    value: 'Recently Paid',
                    label: BilingualText(_paid),
                  ),
                ],
                selected: {widget.controller.orderStatus},
                onSelectionChanged: (selection) =>
                    widget.controller.loadOrders(statusFilter: selection.first),
              ),
            ),
            Expanded(
              child: widget.controller.ordersLoading
                  ? const Center(child: CircularProgressIndicator())
                  : widget.controller.orders.isEmpty
                  ? const Center(child: BilingualText(_empty))
                  : ListView.builder(
                      padding: const EdgeInsets.all(14),
                      itemCount: widget.controller.orders.length,
                      itemBuilder: (context, index) {
                        final order = widget.controller.orders[index];
                        final currency =
                            widget.controller.profile?.currency ?? '';
                        return Card(
                          child: ListTile(
                            title: Text(order.name),
                            subtitle: Text(
                              '${order.table.isEmpty ? order.status : order.table} · '
                              '$currency ${order.roundedTotal.toStringAsFixed(2)}',
                            ),
                            trailing: Wrap(
                              spacing: 8,
                              children: [
                                OutlinedButton(
                                  onPressed: () => _openOrder(order),
                                  child: const BilingualText(_open),
                                ),
                                if (order.status != 'Paid' &&
                                    order.status != 'Recently Paid')
                                  FilledButton(
                                    onPressed: () => Navigator.of(context).push(
                                      MaterialPageRoute<void>(
                                        builder: (_) => FoodPaymentPage(
                                          controller: widget.controller,
                                          order: order,
                                        ),
                                      ),
                                    ),
                                    child: const BilingualText(_checkout),
                                  ),
                              ],
                            ),
                          ),
                        );
                      },
                    ),
            ),
          ],
        ),
      ),
    ),
  );
}

// 展示订单应付金额，录入支付方式和金额并提交收款。 / Display the amount due, accept payment methods and amounts, and submit payment collection.

final class FoodPaymentPage extends StatefulWidget {
  const FoodPaymentPage({
    required this.controller,
    required this.order,
    super.key,
  });

  final FoodController controller;
  final FoodOrderReceipt order;

  @override
  State<FoodPaymentPage> createState() => _RestaurantPaymentPageState();
}

final class _RestaurantPaymentPageState extends State<FoodPaymentPage> {
  static const _title = BilingualCopy(zh: '订单收银', en: 'Order payment');
  static const _methods = BilingualCopy(zh: '支付方式', en: 'Payment methods');
  static const _total = BilingualCopy(zh: '应收金额', en: 'Amount due');
  static const _entered = BilingualCopy(zh: '已输入金额', en: 'Entered amount');
  static const _pay = BilingualCopy(zh: '确认收款', en: 'Confirm payment');
  static const _processing = BilingualCopy(zh: '正在收款', en: 'Processing');
  static const _noModes = BilingualCopy(
    zh: '当前 POS Profile 没有配置支付方式。',
    en: 'No payment methods are configured for this POS Profile.',
  );
  static const _short = BilingualCopy(
    zh: '输入的收款金额不足。',
    en: 'The entered payment amount is insufficient.',
  );
  static const _opening = BilingualCopy(
    zh: '当前员工尚未完成 POS 开班，不能收银。',
    en: 'This employee has no open POS shift and cannot take payment.',
  );
  static const _failed = BilingualCopy(
    zh: '收银失败，请检查权限和订单状态。',
    en: 'Payment failed. Check permissions and order status.',
  );

  final Map<String, TextEditingController> _amounts = {};
  bool _processingPayment = false;
  BilingualCopy? _error;

  @override
  void initState() {
    super.initState();
    final modes = widget.controller.profile?.paymentModes ?? const <String>[];
    for (final mode in modes) {
      _amounts[mode] = TextEditingController();
    }
    if (modes.isNotEmpty) {
      final defaultMode = modes.contains('Cash') ? 'Cash' : modes.first;
      _amounts[defaultMode]!.text = widget.order.roundedTotal.toStringAsFixed(
        2,
      );
    }
  }

  @override
  void dispose() {
    for (final controller in _amounts.values) {
      controller.dispose();
    }
    super.dispose();
  }

  double get _enteredTotal => _amounts.values.fold(
    0,
    (sum, controller) => sum + (double.tryParse(controller.text) ?? 0),
  );

  Future<void> _submit() async {
    if (_enteredTotal + 0.005 < widget.order.roundedTotal) {
      setState(() => _error = _short);
      return;
    }
    final payments = _amounts.entries
        .map(
          (entry) => FoodPaymentLine(
            mode: entry.key,
            amount: double.tryParse(entry.value.text) ?? 0,
          ),
        )
        .where((line) => line.amount > 0)
        .toList(growable: false);
    setState(() {
      _processingPayment = true;
      _error = null;
    });
    final success = await widget.controller.pay(widget.order, payments);
    if (!mounted) return;
    if (success) {
      Navigator.of(context).pop(true);
      return;
    }
    final caught = widget.controller.error;
    setState(() {
      _processingPayment = false;
      _error =
          caught is FoodRepositoryException &&
              caught.failure == FoodRepositoryFailure.posOpeningRequired
          ? _opening
          : _failed;
    });
  }

  @override
  Widget build(BuildContext context) {
    final currency = widget.controller.profile?.currency ?? '';
    return Scaffold(
      appBar: AppBar(title: const BilingualText(_title)),
      body: SafeArea(
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 680),
            child: ListView(
              padding: const EdgeInsets.all(24),
              children: [
                Card(
                  child: Padding(
                    padding: const EdgeInsets.all(20),
                    child: Column(
                      children: [
                        Text(widget.order.name),
                        const SizedBox(height: 12),
                        const BilingualText(
                          _total,
                          textAlign: TextAlign.center,
                        ),
                        Text(
                          '$currency ${widget.order.roundedTotal.toStringAsFixed(2)}',
                          style: Theme.of(context).textTheme.headlineMedium
                              ?.copyWith(fontWeight: FontWeight.w900),
                        ),
                      ],
                    ),
                  ),
                ),
                const SizedBox(height: 18),
                const BilingualText(_methods),
                const SizedBox(height: 10),
                if (_amounts.isEmpty)
                  const Card(
                    child: Padding(
                      padding: EdgeInsets.all(20),
                      child: BilingualText(_noModes),
                    ),
                  ),
                ..._amounts.entries.map(
                  (entry) => Padding(
                    padding: const EdgeInsets.only(bottom: 12),
                    child: TextField(
                      controller: entry.value,
                      enabled: !_processingPayment,
                      keyboardType: const TextInputType.numberWithOptions(
                        decimal: true,
                      ),
                      inputFormatters: [
                        FilteringTextInputFormatter.allow(
                          RegExp(r'^\d*\.?\d{0,2}'),
                        ),
                      ],
                      onChanged: (_) => setState(() {}),
                      decoration: InputDecoration(
                        border: const OutlineInputBorder(),
                        labelText: entry.key,
                        suffixText: currency,
                      ),
                    ),
                  ),
                ),
                if (_amounts.isNotEmpty) ...[
                  Row(
                    children: [
                      const Expanded(child: BilingualText(_entered)),
                      Text(
                        '$currency ${_enteredTotal.toStringAsFixed(2)}',
                        style: Theme.of(context).textTheme.titleLarge,
                      ),
                    ],
                  ),
                  if (_error != null) ...[
                    const SizedBox(height: 12),
                    BilingualText(
                      _error!,
                      primaryStyle: TextStyle(
                        color: Theme.of(context).colorScheme.error,
                      ),
                      secondaryStyle: TextStyle(
                        color: Theme.of(context).colorScheme.error,
                        fontSize: 11,
                      ),
                    ),
                  ],
                  const SizedBox(height: 18),
                  FilledButton.icon(
                    onPressed: _processingPayment ? null : _submit,
                    icon: _processingPayment
                        ? const SizedBox.square(
                            dimension: 18,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : const Icon(Icons.payments_outlined),
                    label: BilingualText(
                      _processingPayment ? _processing : _pay,
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
