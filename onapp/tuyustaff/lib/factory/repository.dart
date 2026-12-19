// 通过共用员工会话读取 ERPNext 文档并保存草稿，写入重投沿用原请求号。
import 'dart:convert';

import 'package:tuyustaff/factory/model.dart';
import 'package:tuyustaff/session.dart';

final class FactoryFailure implements Exception {
  const FactoryFailure(this.status);
  final int status;
}

final class FactoryRepository {
  const FactoryRepository(this.session);
  final EmployeeSession session;
  static const pageSize = 30;

  Future<List<FactoryRow>> list(
    FactoryList type, {
    int start = 0,
    String search = '',
  }) async {
    final response = await session.request(
      type.path,
      queryParameters: {
        'start': '$start',
        if (search.isNotEmpty) 'search': search,
      },
    );
    final data = _data(response);
    if (data is! List) throw const FactoryFailure(502);
    return data.map((entry) {
      if (entry is! Map<String, Object?> || entry['name'] is! String) {
        throw const FactoryFailure(502);
      }
      return FactoryRow.fromJson(type, entry);
    }).toList();
  }

  Future<String> sales({
    required String company,
    required String customer,
    required String item,
    required double quantity,
    required DateTime delivery,
    String? warehouse,
  }) => _draft(FactoryList.sales, {
    'company': company,
    'customer': customer,
    'item_code': item,
    'qty': quantity,
    'delivery_date': delivery.toIso8601String().split('T').first,
    if (warehouse != null && warehouse.isNotEmpty) 'warehouse': warehouse,
  });

  Future<String> receipt({
    required String company,
    required String warehouse,
    required String item,
    required double quantity,
  }) => _draft(FactoryList.stock, {
    'company': company,
    't_warehouse': warehouse,
    'item_code': item,
    'qty': quantity,
  });

  Future<String> _draft(FactoryList type, Map<String, Object> document) async {
    final result = _data(
      await session.request(
        type.path,
        method: 'POST',
        body: jsonEncode(document),
      ),
    );
    if (result is! Map<String, Object?> ||
        result['name'] is! String ||
        result['docstatus'] != 0) {
      throw const FactoryFailure(502);
    }
    return result['name'] as String;
  }

  static Object? _data(EmployeeHttpResponse response) {
    if (!response.isSuccess) throw FactoryFailure(response.statusCode);
    final value = response.jsonBody;
    if (value is! Map<String, Object?> || !value.containsKey('data')) {
      throw const FactoryFailure(502);
    }
    return value['data'];
  }
}
