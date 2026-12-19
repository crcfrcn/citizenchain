// 复用员工请求、签名会话与重试编号，验票业务由 Hi.Events 执行。
import 'dart:convert';

import 'package:tuyustaff/session.dart';
import 'package:tuyustaff/ticket/model.dart';

final class TicketFailure implements Exception {
  const TicketFailure(this.status);
  final int status;
}

final class TicketRepository {
  const TicketRepository(this.session);
  final EmployeeSession session;

  Future<TicketPageData<TicketEvent>> events(int page) async =>
      _page(await _get('/api/events', {'page': '$page'}), TicketEvent.fromJson);

  Future<TicketPageData<TicketList>> lists(String event, int page) async =>
      _page(
        await _get('/api/events/$event/check-in-lists', {'page': '$page'}),
        TicketList.fromJson,
      );

  Future<TicketPageData<TicketAttendee>> attendees(
    String event,
    String list, {
    String query = '',
    int page = 1,
  }) async => _page(
    await _get(_attendees(event, list), {
      'page': '$page',
      if (query.isNotEmpty) 'query': query,
    }),
    TicketAttendee.fromJson,
  );

  Future<TicketAttendee> attendee(String event, String list, String id) async =>
      TicketAttendee.fromJson(
        ticketObject((await _get(_person(event, list, id)))['data']),
      );

  Future<TicketAttendee> change(
    String event,
    String list,
    TicketAttendee attendee,
  ) async {
    final response = await session.request(
      '${_person(event, list, attendee.id)}/check-in',
      method: 'POST',
      body: jsonEncode({'action': attendee.checked ? 'check-out' : 'check-in'}),
    );
    return TicketAttendee.fromJson(ticketObject(_value(response)['data']));
  }

  Future<TicketJson> _get(
    String path, [
    Map<String, String> query = const {},
  ]) async => _value(await session.request(path, queryParameters: query));

  static TicketJson _value(EmployeeHttpResponse response) {
    if (!response.isSuccess) throw TicketFailure(response.statusCode);
    final json = ticketObject(response.jsonBody);
    if (!json.containsKey('data')) throw const TicketFailure(502);
    return json;
  }

  static TicketPageData<T> _page<T>(
    TicketJson envelope,
    T Function(TicketJson) decode,
  ) {
    final meta = ticketObject(envelope['meta']);
    final data = envelope['data'];
    if (data is! List) throw const TicketFailure(502);
    final current = (meta['current_page'] as num?)?.toInt() ?? 1;
    final next = ticketObject(envelope['links'])['next'] is String;
    return TicketPageData(
      data.map((value) => decode(ticketObject(value))).toList(),
      current,
      (meta['last_page'] as num?)?.toInt() ?? (next ? current + 1 : current),
    );
  }

  static String _attendees(String event, String list) =>
      '/api/events/$event/check-in-lists/$list/attendees';

  static String _person(String event, String list, String id) {
    if (!ticketCode(id)) throw const TicketFailure(400);
    return '${_attendees(event, list)}/$id';
  }
}
