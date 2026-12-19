// 四端共用厂家分机，原版 ERPNext 执行查询、资料校验与单据权限检查。
import 'package:flutter/material.dart';
import 'package:tuyustaff/copy.dart';
import 'package:tuyustaff/factory/model.dart';
import 'package:tuyustaff/factory/repository.dart';
import 'package:tuyustaff/session.dart';

const _search = BilingualCopy(zh: '查询', en: 'Search');
const _more = BilingualCopy(zh: '加载更多', en: 'Load more');
const _empty = BilingualCopy(zh: '没有记录', en: 'No records');
const _error = BilingualCopy(
  zh: '厂家主机暂不可用，请重试',
  en: 'Factory host unavailable. Try again.',
);
const _denied = BilingualCopy(
  zh: '当前 ERPNext 岗位没有此权限',
  en: 'Your ERPNext role lacks permission.',
);
const _invalid = BilingualCopy(
  zh: '请核对公司、仓库、业务编号和数量',
  en: 'Check the company, warehouse, document IDs, and quantity.',
);
const _save = BilingualCopy(zh: '保存草稿', en: 'Save draft');
const _logout = BilingualCopy(zh: '退出登录', en: 'Sign out');
const _qty = BilingualCopy(zh: '数量', en: 'Quantity');
const _sales = BilingualCopy(zh: '新建销售订单草稿', en: 'New sales order draft');
const _receipt = BilingualCopy(zh: '新建入库草稿', en: 'New receipt draft');
const _delivery = BilingualCopy(zh: '交付日期', en: 'Delivery date');

final class FactoryPage extends StatefulWidget {
  const FactoryPage({
    required this.session,
    required this.onSignOut,
    super.key,
  });
  final EmployeeSession session;
  final Future<void> Function() onSignOut;

  @override
  State<FactoryPage> createState() => _FactoryPageState();
}

final class _FactoryPageState extends State<FactoryPage> {
  static const _views = [
    FactoryList.items,
    FactoryList.inventory,
    FactoryList.sales,
    FactoryList.stock,
  ];
  late final _repository = FactoryRepository(widget.session);
  var _revision = 0;

  Future<void> _draft(bool sale) async {
    final document = await Navigator.push<String>(
      context,
      MaterialPageRoute(
        builder: (_) => _Draft(repository: _repository, sale: sale),
      ),
    );
    if (!mounted || document == null) return;
    setState(() => _revision++);
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(document)));
  }

  @override
  Widget build(BuildContext context) => DefaultTabController(
    length: _views.length,
    child: Scaffold(
      appBar: AppBar(
        title: const BilingualText(
          BilingualCopy(zh: '途遇厂家', en: 'Tuyu Factory'),
        ),
        actions: [
          PopupMenuButton<bool>(
            tooltip: _save.primary(context),
            icon: const Icon(Icons.add),
            onSelected: _draft,
            itemBuilder: (context) => const [
              PopupMenuItem(value: true, child: BilingualText(_sales)),
              PopupMenuItem(value: false, child: BilingualText(_receipt)),
            ],
          ),
          IconButton(
            tooltip: _logout.primary(context),
            onPressed: widget.onSignOut,
            icon: const Icon(Icons.logout),
          ),
        ],
        bottom: TabBar(
          isScrollable: true,
          tabs: _views
              .map((view) => Tab(text: view.label.primary(context)))
              .toList(),
        ),
      ),
      body: TabBarView(
        children: _views
            .map(
              (view) => _List(
                key: ValueKey((view, _revision)),
                repository: _repository,
                type: view,
              ),
            )
            .toList(),
      ),
    ),
  );
}

final class _List extends StatefulWidget {
  const _List({required this.repository, required this.type, super.key});
  final FactoryRepository repository;
  final FactoryList type;

  @override
  State<_List> createState() => _ListState();
}

final class _ListState extends State<_List> {
  final _input = TextEditingController();
  List<FactoryRow> _rows = [];
  String _searchTerm = '';
  BilingualCopy? _failure;
  bool _busy = false;
  bool _next = false;

  @override
  void initState() {
    super.initState();
    _load(reset: true);
  }

  @override
  void dispose() {
    _input.dispose();
    super.dispose();
  }

  Future<void> _load({required bool reset}) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _failure = null;
      if (reset) {
        _rows = [];
        _searchTerm = _input.text.trim();
        _next = false;
      }
    });
    try {
      final page = await widget.repository.list(
        widget.type,
        start: _rows.length,
        search: _searchTerm,
      );
      if (!mounted) return;
      setState(() {
        _rows.addAll(page);
        _next = page.length == FactoryRepository.pageSize;
      });
    } on Object catch (error) {
      if (mounted) setState(() => _failure = _message(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) => Column(
    children: [
      Padding(
        padding: const EdgeInsets.all(12),
        child: TextField(
          controller: _input,
          textInputAction: TextInputAction.search,
          onSubmitted: (_) => _load(reset: true),
          maxLength: 140,
          decoration: InputDecoration(
            labelText: _search.primary(context),
            counterText: '',
            suffixIcon: IconButton(
              tooltip: _search.primary(context),
              icon: const Icon(Icons.search),
              onPressed: _busy ? null : () => _load(reset: true),
            ),
          ),
        ),
      ),
      if (_busy) const LinearProgressIndicator(),
      if (_failure case final failure?)
        Padding(
          padding: const EdgeInsets.all(12),
          child: BilingualText(failure),
        ),
      Expanded(
        child: RefreshIndicator(
          onRefresh: () => _load(reset: true),
          child: ListView(
            physics: const AlwaysScrollableScrollPhysics(),
            children: [
              if (!_busy && _rows.isEmpty && _failure == null)
                const ListTile(title: BilingualText(_empty)),
              for (final row in _rows)
                ListTile(
                  title: Text(row.title),
                  subtitle: row.detail.isEmpty ? null : Text(row.detail),
                ),
              if (_next)
                TextButton(
                  onPressed: _busy ? null : () => _load(reset: false),
                  child: const BilingualText(_more),
                ),
            ],
          ),
        ),
      ),
    ],
  );
}

final class _Draft extends StatefulWidget {
  const _Draft({required this.repository, required this.sale});
  final FactoryRepository repository;
  final bool sale;

  @override
  State<_Draft> createState() => _DraftState();
}

final class _DraftState extends State<_Draft> {
  final _selection = <FactoryList, String>{};
  final _quantity = TextEditingController(text: '1');
  DateTime _date = DateTime.now().add(const Duration(days: 1));
  BilingualCopy? _failure;
  bool _saving = false;

  @override
  void dispose() {
    _quantity.dispose();
    super.dispose();
  }

  FactoryList get _target =>
      widget.sale ? FactoryList.customers : FactoryList.warehouses;

  Future<void> _submit() async {
    final company = _selection[FactoryList.companies]?.trim() ?? '';
    final item = _selection[FactoryList.items]?.trim() ?? '';
    final target = _selection[_target]?.trim() ?? '';
    final quantity = double.tryParse(_quantity.text.trim());
    if (company.isEmpty ||
        item.isEmpty ||
        target.isEmpty ||
        quantity == null ||
        !quantity.isFinite ||
        quantity <= 0) {
      setState(() => _failure = _invalid);
      return;
    }
    setState(() {
      _saving = true;
      _failure = null;
    });
    try {
      final id = widget.sale
          ? await widget.repository.sales(
              company: company,
              customer: target,
              item: item,
              quantity: quantity,
              delivery: _date,
              warehouse: _selection[FactoryList.warehouses]?.trim(),
            )
          : await widget.repository.receipt(
              company: company,
              warehouse: target,
              item: item,
              quantity: quantity,
            );
      if (mounted) Navigator.pop(context, id);
    } on Object catch (error) {
      if (mounted) setState(() => _failure = _message(error));
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  Widget _lookup(FactoryList type) => Autocomplete<FactoryRow>(
    displayStringForOption: (row) => row.id,
    optionsBuilder: (input) async {
      final query = input.text.trim();
      if (query.isEmpty || query.runes.length > 140) {
        return const <FactoryRow>[];
      }
      try {
        return await widget.repository.list(type, search: query);
      } on Object {
        return const <FactoryRow>[];
      }
    },
    onSelected: (row) => _selection[type] = row.id,
    fieldViewBuilder: (context, controller, focus, complete) => TextField(
      controller: controller,
      focusNode: focus,
      enabled: !_saving,
      onChanged: (value) => _selection[type] = value,
      onSubmitted: (_) => complete(),
      decoration: InputDecoration(labelText: type.label.primary(context)),
    ),
  );

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: BilingualText(widget.sale ? _sales : _receipt)),
    body: Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: ListView(
          padding: const EdgeInsets.all(20),
          children: [
            _lookup(FactoryList.companies),
            _lookup(_target),
            _lookup(FactoryList.items),
            if (widget.sale) _lookup(FactoryList.warehouses),
            TextField(
              controller: _quantity,
              enabled: !_saving,
              keyboardType: const TextInputType.numberWithOptions(
                decimal: true,
              ),
              decoration: InputDecoration(labelText: _qty.primary(context)),
            ),
            if (widget.sale)
              ListTile(
                title: const BilingualText(_delivery),
                subtitle: Text(
                  MaterialLocalizations.of(context).formatMediumDate(_date),
                ),
                trailing: const Icon(Icons.calendar_month),
                onTap: _saving
                    ? null
                    : () async {
                        final now = DateTime.now();
                        final date = await showDatePicker(
                          context: context,
                          firstDate: now,
                          lastDate: DateTime(now.year + 5),
                          initialDate: _date,
                        );
                        if (date != null && mounted) {
                          setState(() => _date = date);
                        }
                      },
              ),
            if (_failure case final failure?) BilingualText(failure),
            const SizedBox(height: 16),
            FilledButton(
              onPressed: _saving ? null : _submit,
              child: const BilingualText(_save),
            ),
          ],
        ),
      ),
    ),
  );
}

BilingualCopy _message(Object error) => switch (error) {
  FactoryFailure(status: 403) => _denied,
  FactoryFailure(status: 400 || 422) => _invalid,
  _ => _error,
};
