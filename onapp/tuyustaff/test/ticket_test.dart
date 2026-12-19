import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:tuyustaff/session.dart';
import 'package:tuyustaff/ticket/model.dart';
import 'package:tuyustaff/ticket/repository.dart';

void main() {
  test(
    'opens an authorized list and uses the native printed ticket code',
    () async {
      final transport = FakeTransport([
        {
          'data': [
            {'id': 4, 'title': 'Assembly'},
          ],
          'meta': {'current_page': 1, 'last_page': 2},
        },
        {
          'data': [
            {
              'id': 8,
              'name': 'Gate',
              'total_attendees': 1,
              'checked_in_attendees': 0,
            },
          ],
        },
        {'data': person(false)},
        {'data': person(true)},
        {'data': person(false)},
      ]);
      final repository = TicketRepository(session(transport));
      final events = await repository.events(1);
      expect(events.lastPage, 2);
      final event = events.items.single;
      final list = (await repository.lists(event.id, 1)).items.single;
      expect(list.total, 1);
      final attendee = await repository.attendee(event.id, list.id, 'ticket_1');
      expect(attendee.active, isTrue);
      expect(attendee.checked, isFalse);
      final checked = await repository.change(event.id, list.id, attendee);
      expect(checked.checked, isTrue);
      final restored = await repository.change(event.id, list.id, checked);
      expect(restored.checked, isFalse);
      expect(
        transport.calls[2].path,
        '/api/events/4/check-in-lists/8/attendees/ticket_1',
      );
      expect(transport.calls[3].method, 'POST');
      expect(jsonDecode(transport.calls[3].body!), {'action': 'check-in'});
      expect(jsonDecode(transport.calls[4].body!), {'action': 'check-out'});
    },
  );

  test(
    'rejects a URL instead of treating it as a raw ticket identifier',
    () async {
      final transport = FakeTransport([]);
      expect(ticketCode('ticket_1'), isTrue);
      await expectLater(
        TicketRepository(session(transport))
            .attendee('4', '8', 'https://ticket.invalid/x'),
        throwsA(
          isA<TicketFailure>().having(
            (failure) => failure.status,
            'status',
            400,
          ),
        ),
      );
      expect(transport.calls, isEmpty);
    },
  );
}

Map<String, Object?> person(bool checked) => {
  'public_id': 'ticket_1',
  'first_name': 'Onapp',
  'last_name': 'Visitor',
  'status': 'ACTIVE',
  if (checked)
    'check_in': {
      'short_id': 'receipt',
      'checked_in_at': '2026-10-28T12:00:00Z',
    },
};

EmployeeSession session(EmployeeHttpTransport transport) => EmployeeSession(
  module: EmployeeBusinessModule.ticket,
  identity: 'employee@example.invalid',
  transport: transport,
  logout: (_, _) async {},
);

final class FakeTransport implements EmployeeHttpTransport {
  FakeTransport(this.replies);
  final List<Object> replies;
  final List<({String path, String method, String? body})> calls = [];

  @override
  Future<EmployeeHttpResponse> send(
    EmployeeBusinessModule module,
    String endpoint, {
    String method = 'GET',
    Map<String, String> headers = const {},
    Map<String, String> queryParameters = const {},
    String? body,
  }) async {
    expect(module, EmployeeBusinessModule.ticket);
    calls.add((path: endpoint, method: method, body: body));
    return EmployeeHttpResponse(
      statusCode: 200,
      headers: const {},
      body: jsonEncode(replies.removeAt(0)),
    );
  }

  @override
  void close() {}
}
