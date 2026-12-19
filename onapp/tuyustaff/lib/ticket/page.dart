// 四端共用票务工作台。二维码只提供原版票码，名单和验票结果由主机核对。
import 'package:flutter/material.dart';
import 'package:tuyustaff/scanner.dart';
import 'package:tuyustaff/session.dart';
import 'package:tuyustaff/ticket/controller.dart';
import 'package:tuyustaff/ticket/model.dart';
import 'package:tuyustaff/ticket/repository.dart';

final class TicketPage extends StatefulWidget {
  const TicketPage({
    super.key,
    required this.session,
    required this.scanner,
    required this.onSignOut,
  });

  final EmployeeSession session;
  final QrScanner scanner;
  final Future<void> Function() onSignOut;

  @override
  State<TicketPage> createState() => _TicketPageState();
}

final class _TicketPageState extends State<TicketPage> {
  late final TicketController controller;
  final search = TextEditingController();

  @override
  void initState() {
    super.initState();
    controller = TicketController(TicketRepository(widget.session))
      ..loadEvents();
  }

  @override
  void dispose() {
    search.dispose();
    controller.dispose();
    super.dispose();
  }

  Future<void> _scan() async {
    final value = await widget.scanner.scan(
      context,
      title: '扫描票码',
      instruction: '将入场二维码对准摄像头',
      unavailableMessage: '无法打开摄像头，可直接输入票码',
      cancelLabel: '取消',
    );
    if (mounted && value != null) await controller.scan(value);
  }

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
    animation: controller,
    builder: (context, _) {
      final ticket = controller.list;
      final event = controller.event;
      return Scaffold(
        appBar: AppBar(
          title: Text(ticket?.name ?? event?.title ?? '途遇票务'),
          leading: event == null
              ? null
              : IconButton(
                  onPressed: controller.busy
                      ? null
                      : () {
                          search.clear();
                          controller.back();
                        },
                  tooltip: '返回',
                  icon: const Icon(Icons.arrow_back),
                ),
          actions: [
            IconButton(
              onPressed: widget.onSignOut,
              tooltip: '退出登录',
              icon: const Icon(Icons.logout),
            ),
          ],
        ),
        body: SafeArea(
          child: Column(
            children: [
              if (controller.busy) const LinearProgressIndicator(),
              if (controller.error case final error?)
                ListTile(
                  title: Text(error),
                  leading: const Icon(Icons.info_outline),
                ),
              if (controller.receipt case final receipt?)
                ListTile(
                  title: Text(receipt),
                  leading: const Icon(Icons.check_circle_outline),
                ),
              if (ticket != null) _search(ticket),
              Expanded(child: _entries()),
            ],
          ),
        ),
      );
    },
  );

  Widget _search(TicketList ticket) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
    child: Row(
      children: [
        Expanded(
          child: TextField(
            controller: search,
            enabled: !controller.busy,
            onSubmitted: controller.loadPeople,
            decoration: InputDecoration(
              labelText: '搜索持票人或输入票码',
              helperText: '已入场 ${ticket.checked} / ${ticket.total}',
              suffixIcon: IconButton(
                onPressed: controller.busy
                    ? null
                    : () => controller.loadPeople(search.text.trim()),
                tooltip: '搜索',
                icon: const Icon(Icons.search),
              ),
            ),
          ),
        ),
        IconButton(
          onPressed: controller.busy ? null : _scan,
          tooltip: '扫一扫',
          icon: const Icon(Icons.qr_code_scanner),
        ),
      ],
    ),
  );

  Widget _entries() {
    if (controller.list != null) {
      final scanned = controller.scanned;
      return ListView(
        children: [
          if (scanned != null) _attendee(scanned),
          ...?controller.attendees?.items
              .where((row) => row.id != scanned?.id)
              .map(_attendee),
          _pager(
            controller.attendees,
            (page) => controller.loadPeople(controller.query, page),
          ),
        ],
      );
    }
    if (controller.event != null) {
      return ListView(
        children: [
          ...?controller.lists?.items.map(
            (list) => ListTile(
              title: Text(list.name),
              subtitle: Text('${list.checked} / ${list.total}'),
              onTap: controller.busy ? null : () => controller.openList(list),
            ),
          ),
          _pager(controller.lists, controller.loadLists),
        ],
      );
    }
    return ListView(
      children: [
        ...?controller.events?.items.map(
          (event) => ListTile(
            title: Text(event.title),
            onTap: controller.busy ? null : () => controller.openEvent(event),
          ),
        ),
        _pager(controller.events, controller.loadEvents),
      ],
    );
  }

  Widget _attendee(TicketAttendee item) => ListTile(
    title: Text(item.name.isEmpty ? item.id : item.name),
    subtitle: Text(item.active ? (item.checked ? '已入场' : '待验票') : '无效票'),
    trailing: TextButton(
      onPressed: controller.busy || !item.active
          ? null
          : () => controller.change(item),
      child: Text(item.checked ? '撤销' : '验票'),
    ),
  );

  Widget _pager<T>(TicketPageData<T>? data, Future<void> Function(int) load) {
    if (data == null || data.items.isEmpty) {
      if (controller.busy) return const SizedBox.shrink();
      return const ListTile(title: Text('当前没有记录'));
    }
    if (data.lastPage <= 1) return const SizedBox.shrink();
    return Row(
      mainAxisAlignment: MainAxisAlignment.center,
      children: [
        IconButton(
          onPressed: !controller.busy && data.page > 1
              ? () => load(data.page - 1)
              : null,
          tooltip: '上一页',
          icon: const Icon(Icons.chevron_left),
        ),
        Text('${data.page} / ${data.lastPage}'),
        IconButton(
          onPressed: !controller.busy && data.page < data.lastPage
              ? () => load(data.page + 1)
              : null,
          tooltip: '下一页',
          icon: const Icon(Icons.chevron_right),
        ),
      ],
    );
  }
}
