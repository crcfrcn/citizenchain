// 验证Kamra前台、房态和客房操作映射及权限拒绝。 / Verify Kamra front-desk, room-state, and room-operation mappings and permission rejection.

import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:tuyustaff/hotel/model.dart';
import 'package:tuyustaff/hotel/controller.dart';
import 'package:tuyustaff/hotel/repository.dart';
import 'package:tuyustaff/session.dart';

void main() {
  test('maps Kamra front desk and availability contracts', () async {
    final transport = _FakeTransport([
      _json(200, {
        'message': [
          {'name': 'PROP-1', 'property_name': 'Lake Hotel', 'city': 'Hangzhou'},
        ],
      }),
      _json(200, {
        'message': {
          'date': '2026-08-27',
          'arrivals': [
            {
              'name': 'RES-1',
              'guest_name': 'Guest A',
              'room_type': 'King',
              'status': 'Confirmed',
              'check_in_date': '2026-08-27',
              'check_out_date': '2026-08-28',
            },
          ],
          'departures': [],
          'in_house': [],
          'rooms': [
            {
              'name': 'ROOM-101',
              'room_number': '101',
              'room_type': 'King',
              'housekeeping_status': 'Clean',
              'occupancy_status': 'Vacant',
            },
          ],
        },
      }),
      _json(200, {
        'message': {
          'start': '2026-08-27',
          'days': 14,
          'dates': ['2026-08-27'],
          'room_types': [
            {
              'room_type': 'King',
              'room_type_name': 'King Room',
              'total_rooms': 10,
              'cells': [
                {'date': '2026-08-27', 'available': 3, 'rate': 300},
              ],
            },
          ],
        },
      }),
      _json(200, {
        'message': {
          'room_types': [
            {'name': 'King', 'room_type_name': 'King Room'},
          ],
          'meal_plans': [],
        },
      }),
    ]);
    final repository = HotelRepository(_session(transport));

    final properties = await repository.loadProperties();
    final snapshot = await repository.loadSnapshot(properties.single.name);
    final availability = await repository.loadAvailability(
      properties.single.name,
      startDate: '2026-08-27',
    );
    final options = await repository.loadBookingOptions(properties.single.name);

    expect(properties.single.displayName, 'Lake Hotel');
    expect(snapshot.arrivals.single.name, 'RES-1');
    expect(snapshot.rooms.single.housekeepingStatus, 'Clean');
    expect(availability.rows.single.cells.single.available, 3);
    expect(options.roomTypes.single.value, 'King');
    expect(transport.calls.every((call) => call.method == 'GET'), isTrue);
    expect(transport.calls[2].query, {
      'property': 'PROP-1',
      'start_date': '2026-08-27',
      'days': '14',
    });
    expect(transport.calls.every((call) => call.body == null), isTrue);
  });

  test('forwards native Kamra reservation and room actions', () async {
    final transport = _FakeTransport([
      _json(200, {
        'message': {
          'name': 'RES-1',
          'guest': {'full_name': 'Guest A'},
          'room_type': 'King',
          'status': 'Confirmed',
          'check_in_date': '2026-08-27',
          'check_out_date': '2026-08-28',
          'money': {'total': 300, 'paid': 100, 'due': 200},
          'warnings': {'id_document_missing': true, 'id_unverified': false},
          'actions': {'can_check_in': true, 'can_check_out': false},
        },
      }),
      _json(200, {
        'message': {'reservation': 'RES-2', 'room': 'ROOM-102'},
      }),
      _json(200, {
        'message': {'ok': true},
      }),
      _json(200, {
        'message': {'ok': true},
      }),
      _json(200, {
        'message': {'ok': true},
      }),
    ]);
    final repository = HotelRepository(_session(transport));

    final detail = await repository.loadReservationDetail('RES-1');
    final receipt = await repository.createBooking(
      'PROP-1',
      const HotelBookingRequest(
        guestName: 'Guest B',
        roomType: 'King',
        checkInDate: '2026-08-29',
        checkOutDate: '2026-08-30',
        adults: 2,
        children: 0,
      ),
    );
    await repository.checkIn('RES-1');
    await repository.checkOut('RES-1');
    await repository.updateHousekeeping('ROOM-101', 'Inspected');

    expect(detail.canCheckIn, isTrue);
    expect(detail.reservation.guestName, 'Guest A');
    expect(detail.reservation.paidTotal, 100);
    expect(detail.reservation.balanceDue, 200);
    expect(detail.warnings, [HotelWarning.missingIdentity]);
    expect(receipt.reservation, 'RES-2');
    expect(transport.calls[0].query, {'reservation': 'RES-1'});
    expect(
      transport.calls.skip(1).every((call) => call.method == 'POST'),
      isTrue,
    );
    expect(transport.calls[1].endpoint, '/api/method/kamra.api.create_booking');
    final booking =
        jsonDecode(transport.calls[1].body!) as Map<String, Object?>;
    expect(booking['property'], 'PROP-1');
    expect(booking['guest_name'], 'Guest B');
    expect(
      transport.calls.last.endpoint,
      '/api/method/kamra.api.set_housekeeping_status',
    );
  });

  test('preserves Kamra permission denial', () async {
    final repository = HotelRepository(
      _session(
        _FakeTransport([
          _json(403, {'exc_type': 'PermissionError'}),
        ]),
      ),
    );
    await expectLater(
      repository.loadProperties(),
      throwsA(
        isA<HotelRepositoryException>().having(
          (error) => error.failure,
          'failure',
          HotelRepositoryFailure.permissionDenied,
        ),
      ),
    );
  });

  test('initializes property data and refreshes after check-in', () async {
    final dataSource = _FakeDataSource();
    final controller = HotelController(dataSource);
    await controller.initialize();

    expect(controller.status, HotelStatus.ready);
    expect(controller.property?.name, 'PROP-1');
    expect(controller.snapshot?.arrivals.single.name, 'RES-1');

    final succeeded = await controller.checkIn('RES-1');
    expect(succeeded, isTrue);
    expect(dataSource.checkedIn, ['RES-1']);
    expect(dataSource.snapshotLoads, 2);
    controller.dispose();
  });

  test('keeps the accepted booking when the following refresh fails', () async {
    final dataSource = _FakeDataSource();
    final controller = HotelController(dataSource);
    await controller.initialize();
    dataSource.failRefresh = true;
    final accepted = await controller.createBooking(
      const HotelBookingRequest(
        guestName: 'Guest B',
        roomType: 'King',
        checkInDate: '2026-08-29',
        checkOutDate: '2026-08-30',
        adults: 2,
        children: 0,
      ),
    );
    expect(accepted?.reservation, 'RES-2');
    expect(controller.status, HotelStatus.failed);
    expect(dataSource.bookings, 1);
    controller.dispose();
  });
}

EmployeeSession _session(EmployeeHttpTransport transport) => EmployeeSession(
  module: EmployeeBusinessModule.hotel,
  identity: 'frontdesk@example.com',
  transport: transport,
  logout: (_, _) async {},
);

EmployeeHttpResponse _json(int statusCode, Object body) => EmployeeHttpResponse(
  statusCode: statusCode,
  headers: const {},
  body: jsonEncode(body),
);

final class _Call {
  const _Call(this.endpoint, this.method, this.body, this.query);
  final String endpoint;
  final String method;
  final String? body;
  final Map<String, String> query;
}

final class _FakeTransport implements EmployeeHttpTransport {
  _FakeTransport(this.responses);
  final List<EmployeeHttpResponse> responses;
  final List<_Call> calls = [];

  @override
  Future<EmployeeHttpResponse> send(
    EmployeeBusinessModule module,
    String endpoint, {
    String method = 'GET',
    Map<String, String> headers = const {},
    Map<String, String> queryParameters = const {},
    String? body,
  }) async {
    expect(module, EmployeeBusinessModule.hotel);
    calls.add(_Call(endpoint, method, body, queryParameters));
    return responses.removeAt(0);
  }

  @override
  void close() {}
}

final class _FakeDataSource implements HotelDataSource {
  final List<String> checkedIn = [];
  int snapshotLoads = 0;
  int bookings = 0;
  bool failRefresh = false;

  @override
  Future<List<HotelProperty>> loadProperties() async => const [
    HotelProperty(name: 'PROP-1', displayName: 'Lake Hotel', city: 'Hangzhou'),
  ];

  @override
  Future<HotelSnapshot> loadSnapshot(String property) async {
    snapshotLoads += 1;
    if (failRefresh) throw StateError('模拟刷新失败');
    return const HotelSnapshot(
      date: '2026-08-27',
      arrivals: [
        HotelReservation(
          name: 'RES-1',
          guestName: 'Guest A',
          roomType: 'King',
          room: '',
          status: 'Confirmed',
          checkInDate: '2026-08-27',
          checkOutDate: '2026-08-28',
          adults: 1,
          children: 0,
          paidTotal: 0,
          balanceDue: 300,
        ),
      ],
      departures: [],
      inHouse: [],
      rooms: [],
    );
  }

  @override
  Future<HotelAvailability> loadAvailability(
    String property, {
    required String startDate,
    int days = 14,
  }) async => HotelAvailability(
    start: startDate,
    days: days,
    dates: const [],
    rows: const [],
  );

  @override
  Future<HotelBookingOptions> loadBookingOptions(String property) async =>
      const HotelBookingOptions(roomTypes: [], mealPlans: []);

  @override
  Future<void> checkIn(String reservation) async => checkedIn.add(reservation);
  @override
  Future<void> checkOut(String reservation) async {}
  @override
  Future<void> updateHousekeeping(String room, String status) async {}
  @override
  Future<List<HotelGuest>> searchGuests(String query) async => const [];
  @override
  Future<HotelReservationDetail> loadReservationDetail(String reservation) =>
      throw UnimplementedError();
  @override
  Future<HotelBookingReceipt> createBooking(
    String property,
    HotelBookingRequest request,
  ) async {
    bookings++;
    return const HotelBookingReceipt(reservation: 'RES-2', room: '');
  }
}
