// 定义员工业务模块、HTTP传输和会话，管理请求及注销释放。 / Define employee business modules, HTTP transport, and sessions, managing requests and logout cleanup.

import 'dart:convert';

import 'package:tuyustaff/copy.dart';

final class EmployeeBusinessModule {
  const EmployeeBusinessModule(this.id, this.title);
  static const food = EmployeeBusinessModule(
    'tuyufood',
    BilingualCopy(zh: '途遇餐饮', en: 'Tuyu Restaurant'),
  );
  static const hotel = EmployeeBusinessModule(
    'tuyuhotel',
    BilingualCopy(zh: '途遇酒店', en: 'Tuyu Hotel'),
  );
  static const ticket = EmployeeBusinessModule(
    'tuyuticket',
    BilingualCopy(zh: '途遇票务', en: 'Tuyu Ticketing'),
  );
  static const tour = EmployeeBusinessModule(
    'tuyutour',
    BilingualCopy(zh: '途遇活动', en: 'Tuyu Tours'),
  );
  static const factory = EmployeeBusinessModule(
    'tuyufactory',
    BilingualCopy(zh: '途遇厂家', en: 'Tuyu Factory'),
  );
  static const available = [food, hotel, ticket, tour, factory];
  final String id;
  final BilingualCopy title;
}

final class EmployeeHttpResponse {
  const EmployeeHttpResponse({
    required this.statusCode,
    required this.headers,
    required this.body,
  });

  final int statusCode;
  final Map<String, List<String>> headers;
  final String body;

  bool get isSuccess => statusCode >= 200 && statusCode < 300;

  Object? get jsonBody {
    if (body.isEmpty) return null;
    try {
      return jsonDecode(body);
    } on FormatException {
      return null;
    }
  }
}

abstract interface class EmployeeHttpTransport {
  Future<EmployeeHttpResponse> send(
    EmployeeBusinessModule module,
    String endpoint, {
    String method = 'GET',
    Map<String, String> headers = const {},
    Map<String, String> queryParameters = const {},
    String? body,
  });

  void close();
}

typedef EmployeeLogout = Future<void> Function(
  EmployeeHttpTransport transport,
  Map<String, String> authorizationHeaders,
);

/// Module-scoped process-only session. It never contains the password.
final class EmployeeSession {
  EmployeeSession({
    required this.module,
    required this.identity,
    required this.transport,
    required this.logout,
    Map<String, String> authorizationHeaders = const {},
  }) : _authorizationHeaders = Map.unmodifiable(authorizationHeaders);

  final EmployeeBusinessModule module;
  final String identity;
  final EmployeeHttpTransport transport;
  final EmployeeLogout logout;
  final Map<String, String> _authorizationHeaders;
  bool _closed = false;

  Future<EmployeeHttpResponse> request(
    String endpoint, {
    String method = 'GET',
    Map<String, String> headers = const {},
    Map<String, String> queryParameters = const {},
    String? body,
  }) {
    if (_closed) throw StateError('Employee session is closed');
    return transport.send(
      module,
      endpoint,
      method: method,
      headers: {..._authorizationHeaders, ...headers},
      queryParameters: queryParameters,
      body: body,
    );
  }

  Future<void> signOut() async {
    if (_closed) return;
    _closed = true;
    try {
      await logout(transport, _authorizationHeaders);
    } finally {
      transport.close();
    }
  }

  void dispose() {
    if (_closed) return;
    _closed = true;
    transport.close();
  }
}
