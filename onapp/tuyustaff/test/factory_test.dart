import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:tuyustaff/factory/model.dart';
import 'package:tuyustaff/factory/repository.dart';
import 'package:tuyustaff/session.dart';

void main() {
  test('保留 ERPNext 库存数量、原币订单金额和分页条件', () async {
    final transport = _Transport([
      (
        200,
        {
          'data': [
            {
              'name': 'bin',
              'item_code': 'I-1',
              'warehouse': 'Main',
              'actual_qty': 12.5,
              'stock_uom': 'Nos',
            },
          ],
        },
      ),
      (
        200,
        {
          'data': [
            {
              'name': 'SO-1',
              'customer': 'Customer',
              'grand_total': 30.25,
              'currency': 'CNY',
              'status': 'Draft',
            },
          ],
        },
      ),
    ]);
    final repository = _repository(transport);
    final stock = (await repository.list(
      FactoryList.inventory,
      start: 30,
      search: 'I-1',
    )).single;
    final sale = (await repository.list(FactoryList.sales)).single;
    expect(stock.title, 'I-1');
    expect(stock.detail, 'Main · 12.5 · Nos');
    expect(sale.detail, 'Customer · Draft · 30.25 · CNY');
    expect(transport.calls.first.query, {'start': '30', 'search': 'I-1'});
    expect(transport.calls.map((entry) => entry.path), [
      '/api/resource/Bin',
      '/api/resource/Sales Order',
    ]);
  });

  test('按原版编号确认两种草稿，拒绝把已过账回执当作草稿', () async {
    final transport = _Transport([
      (
        200,
        {
          'data': {'name': 'SO-1', 'docstatus': 0},
        },
      ),
      (
        200,
        {
          'data': {'name': 'SE-2', 'docstatus': 0},
        },
      ),
      (
        200,
        {
          'data': {'name': 'SE-3', 'docstatus': 1},
        },
      ),
    ]);
    final repository = _repository(transport);
    final order = await repository.sales(
      company: 'Company',
      customer: 'Customer',
      item: 'I-1',
      quantity: 2,
      delivery: DateTime(2026, 12, 28),
      warehouse: 'Main',
    );
    Future<String> intake() => repository.receipt(
      company: 'Company',
      warehouse: 'Main',
      item: 'I-1',
      quantity: 3,
    );
    expect(order, 'SO-1');
    expect(await intake(), 'SE-2');
    await expectLater(
      intake(),
      throwsA(
        isA<FactoryFailure>().having(
          (failure) => failure.status,
          'status',
          502,
        ),
      ),
    );
    expect(transport.calls.every((entry) => entry.method == 'POST'), isTrue);
    expect(transport.calls.first.body, {
      'company': 'Company',
      'customer': 'Customer',
      'item_code': 'I-1',
      'qty': 2,
      'delivery_date': '2026-12-28',
      'warehouse': 'Main',
    });
    expect(transport.calls[1].body, {
      'company': 'Company',
      'item_code': 'I-1',
      't_warehouse': 'Main',
      'qty': 3,
    });
  });
}

FactoryRepository _repository(EmployeeHttpTransport transport) =>
    FactoryRepository(
      EmployeeSession(
        module: EmployeeBusinessModule.factory,
        identity: 'employee@example.invalid',
        transport: transport,
        logout: (_, _) async {},
      ),
    );

final class _Transport implements EmployeeHttpTransport {
  _Transport(this.replies);
  final List<(int, Map<String, Object?>)> replies;
  final calls =
      <
        ({String path, String method, Map<String, String> query, Object? body})
      >[];

  @override
  Future<EmployeeHttpResponse> send(
    EmployeeBusinessModule module,
    String endpoint, {
    String method = 'GET',
    Map<String, String> headers = const {},
    Map<String, String> queryParameters = const {},
    String? body,
  }) async {
    expect(module, EmployeeBusinessModule.factory);
    calls.add((
      path: endpoint,
      method: method,
      query: queryParameters,
      body: body == null ? null : jsonDecode(body),
    ));
    final (status, response) = replies.removeAt(0);
    return EmployeeHttpResponse(
      statusCode: status,
      headers: const {},
      body: jsonEncode(response),
    );
  }

  @override
  void close() {}
}
