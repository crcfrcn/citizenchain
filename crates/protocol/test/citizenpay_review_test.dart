import 'dart:convert';
import 'dart:io';

import 'package:citizen_protocol/review.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  final context = ReviewContext(
    networkByGenesis: (_) => null,
    encodeAddress: (_, _) => '',
  );
  test('CitizenPay reviews all Runtime call coordinates', () {
    final source = File('../../runtime/primitives/tests/fixtures/call.json');
    final rows =
        (jsonDecode(source.readAsStringSync()) as Map)['citizenpay'] as List;
    final genesis = List<int>.generate(32, (index) => 0x49 ^ index);
    final tail = [
      0,
      4,
      0,
      0,
      13,
      0,
      0,
      0,
      12,
      0,
      0,
      0,
      ...genesis,
      ...genesis,
      0,
    ];
    final suffix = tail
        .map((value) => value.toRadixString(16).padLeft(2, '0'))
        .join();
    for (final row in rows) {
      final payload = row['expected_call_data_hex'] as String;
      final action = row['action'] as String;
      final decoded = PayloadDecoder.decode(
        payload + suffix,
        expectedAction: action,
        context: context,
      );
      expect(decoded?.action, action);
      expect(decoded?.fields['payer_account_id'], '0x${'11' * 32}');
      expect(decoded?.fields['recipient_account_id'], row['recipient_account_id']);
      if (action != 'citizenpay_terminate') {
        expect(decoded?.fields['recipient_cid_number'], row['recipient_cid']);
      }
      expect(
        PayloadDecoder.decode(
          payload + 'ff' + suffix,
          expectedAction: action,
          context: context,
        ),
        isNull,
      );
      final accountOffset = action == 'citizenpay_terminate'
          ? 2 + 2 * 34
          : 2 + 2 * 2;
      final same = payload.replaceRange(
        accountOffset + 64,
        accountOffset + 128,
        '11' * 32,
      );
      expect(
        PayloadDecoder.decode(
          same + suffix,
          expectedAction: action,
          context: context,
        ),
        isNull,
      );
    }
  });
  test('Citizen App membership reviews the signed order and both renewal boundaries', () {
    final source = File('../../runtime/primitives/tests/fixtures/call.json');
    final rows = (jsonDecode(source.readAsStringSync()) as Map)['citizen_app_membership'] as List;
    final genesis = '49' * 32;
    final suffix = '000400000d0000000c000000$genesis${genesis}00';
    expect(rows, hasLength(3));
    for (final row in rows) {
      final call = row['expected_call_data_hex'] as String;
      final action = row['action'] as String;
      final decoded = PayloadDecoder.decode(call + suffix, expectedAction: action, context: context);
      expect(decoded?.action, action);
      expect(decoded?.fields['cid_number'], row['payer_cid']);
      expect(decoded?.fields['recipient_account_id'], row['recipient_account_id']);
      expect(decoded?.fields['membership_renewal_amount'], contains('120'));
      if (row['call_index'] == 4) {
        expect(decoded?.fields['amount_yuan'], contains('25'));
        expect(decoded?.fields['membership_previous_due'], '1709247600000');
        expect(decoded?.fields['membership_new_due'], '1711926000000');
      }
      expect(PayloadDecoder.decode(call + 'ff' + suffix, expectedAction: action, context: context), isNull);
    }
  });

}
