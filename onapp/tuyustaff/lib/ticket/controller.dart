// 保持活动、验票名单、搜索结果和回执的业务范围一致。
import 'package:flutter/foundation.dart';
import 'package:tuyustaff/ticket/model.dart';
import 'package:tuyustaff/ticket/repository.dart';

final class TicketController extends ChangeNotifier {
  TicketController(this.repository);
  final TicketRepository repository;

  TicketPageData<TicketEvent>? events;
  TicketPageData<TicketList>? lists;
  TicketPageData<TicketAttendee>? attendees;
  TicketEvent? event;
  TicketList? list;
  TicketAttendee? scanned;
  String query = '';
  bool busy = false;
  bool _disposed = false;
  String? error;
  String? receipt;

  Future<void> loadEvents([int page = 1]) => _load(() async {
    events = await repository.events(page);
  });

  Future<void> openEvent(TicketEvent value) => _load(() async {
    final result = await repository.lists(value.id, 1);
    event = value;
    lists = result;
  });

  Future<void> loadLists(int page) => _load(() async {
    lists = await repository.lists(event!.id, page);
  });

  Future<void> openList(TicketList value) => _load(() async {
    final result = await repository.attendees(event!.id, value.id);
    list = value;
    attendees = result;
    query = '';
  });

  Future<void> loadPeople(String search, [int page = 1]) => _load(() async {
    attendees = await repository.attendees(
      event!.id,
      list!.id,
      query: search,
      page: page,
    );
    query = search;
    scanned = null;
  });

  Future<void> scan(String raw) => _load(() async {
    scanned = await repository.attendee(event!.id, list!.id, raw.trim());
  });

  Future<void> change(TicketAttendee value) => _load(() async {
    final updated = await repository.change(event!.id, list!.id, value);
    receipt = updated.checked ? '验票成功' : '已撤销验票';
    if (scanned?.id == updated.id) scanned = updated;
    final page = attendees;
    if (page != null) {
      attendees = TicketPageData(
        page.items
            .map((item) => item.id == updated.id ? updated : item)
            .toList(),
        page.page,
        page.lastPage,
      );
    }
    // 验票已确认时保留回执，统计或列表刷新失败只提示刷新。
    try {
      final current = lists;
      if (current != null) {
        lists = await repository.lists(event!.id, current.page);
        for (final updated in lists!.items) {
          if (updated.id == list!.id) {
            list = updated;
            break;
          }
        }
      }
    } on Object {
      error = '验票记录已保存，名单统计稍后刷新';
    }
  });

  void back() {
    if (busy) return;
    receipt = null;
    error = null;
    scanned = null;
    if (list != null) {
      list = null;
      attendees = null;
      query = '';
    } else {
      event = null;
      lists = null;
    }
    _notify();
  }

  Future<void> _load(Future<void> Function() action) async {
    if (busy || _disposed) return;
    busy = true;
    error = null;
    receipt = null;
    _notify();
    try {
      await action();
    } on TicketFailure catch (failure) {
      error = switch (failure.status) {
        400 => '票码格式无效',
        401 => '员工会话已过期，请重新登录',
        403 => '当前账号无权访问该名单',
        404 => '当前名单没有这张票',
        409 => '原版票务拒绝操作，请核对当前验票状态',
        _ => '票务主机暂时不可用',
      };
    } on Object {
      error = '票务主机暂时不可用';
    } finally {
      busy = false;
      _notify();
    }
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
