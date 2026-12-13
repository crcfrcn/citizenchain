import 'dart:convert';
import 'dart:io';

import 'package:citizen_protocol/review.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('protected appointment review distinguishes both pallets and both signed roles', () {
    final fixture = jsonDecode(File('../../runtime/primitives/tests/fixtures/call.json').readAsStringSync()) as Map;
    final text = (fixture['institution_appointment_approval'] as Map)['expected_payload_hex'] as String;
    final payload = [for (var i = 2; i < text.length; i += 2) int.parse(text.substring(i, i + 2), radix: 16)];
    final genesis = payload.sublist(0, 32);
    List<int> scale(String value) => [value.length * 4, ...ascii.encode(value)];
    String hex(List<int> bytes) => '0x${bytes.map((v) => v.toRadixString(16).padLeft(2, '0')).join()}';
    const context = ReviewContext(networkByGenesis: _noNetwork, encodeAddress: _unusedAddress);
    final target = scale('ZS001-FRG07-249474503-2026');
    final actor = scale('ZS001-PRS0W-803866330-2026');
    final person = scale('CN220-CTZN2-198805200-2026');
    final request = payload.sublist(32 + target.length, payload.length - scale('PRESIDENT').length - person.length);
    final tail = [0, 4, 0, 0, 1, 0, 0, 0, 8, 0, 0, 0, ...genesis, ...genesis, 0];
    List<int> proof(String role) => [...scale(role), ...List<int>.filled(32, 4), 1, 1, ...List<int>.filled(64, 7)];
    final governance = [...target, ...actor, ...scale('LR'), ...request];
    final public = PayloadDecoder.decode(hex([30, 13, ...governance, 8, ...proof('LR'), ...proof('PRESIDENT'), ...tail]),
        expectedAction: 'appoint_public_institution', context: context);
    expect(public?.fields['governance_detail'], contains('DIRECTOR'));
    expect(PayloadDecoder.decode(hex([30, 13, ...governance, 8, ...proof('LR'), ...proof('LR'), ...tail]),
        expectedAction: 'appoint_public_institution', context: context), isNull);
    expect(PayloadDecoder.decode(hex([31, 13, ...governance, ...tail]),
        expectedAction: 'appoint_private_institution', context: context), isNull);
    final private = PayloadDecoder.decode(hex([31, 13, ...target, ...actor, ...scale('REGISTRY'),
        1, 0, 1, ...person, ...request.sublist(request.length - 40), ...tail]),
        expectedAction: 'appoint_private_institution', context: context);
    expect(private?.fields['governance_detail'], contains('任命系统管理员'));
  });

  test('direct registry registration reviews the Rust call fixtures', () {
    final file = File('../../runtime/primitives/tests/fixtures/call.json');
    final fixture = jsonDecode(file.readAsStringSync()) as Map<String, dynamic>;
    const context = ReviewContext(
      networkByGenesis: _noNetwork,
      encodeAddress: _unusedAddress,
    );
    final genesis = List<int>.generate(32, (index) => 0x49 ^ index);
    final tail = <int>[
      0, 4, 0, 0, // 永续期、nonce、零小费、元数据模式 / Immortal era, nonce, zero tip, metadata mode
      1, 0, 0, 0, 8, 0, 0, 0, // 规范版本、交易版本 / Spec version, transaction version
      ...genesis, ...genesis, 0,
    ];
    final suffix = tail.map((byte) => byte.toRadixString(16).padLeft(2, '0')).join();
    final rows = (fixture['institution_registrations'] as List)
        .cast<Map<String, dynamic>>();
    expect(rows, hasLength(2));
    for (final row in rows) {
      final action = row['name'] as String;
      final call = row['expected_call_data_hex'] as String;
      final decoded = PayloadDecoder.decode(
        '$call$suffix', expectedAction: action, context: context,
      );
      expect(decoded?.action, action);
      for (final field in (row['fields'] as Map<String, dynamic>).entries) {
        expect(decoded?.fields[field.key], field.value, reason: field.key);
      }
      expect(decoded?.fields['fee_payer_description'], isNotEmpty);
      expect(PayloadDecoder.decode(
        '${call}ff$suffix', expectedAction: action, context: context,
      ), isNull);
    }
    final appointments = (fixture['cases'] as List).cast<Map<String, dynamic>>()
        .where((row) => row['call_index'] == 9 && [30, 31].contains(row['pallet_index']));
    expect(appointments, hasLength(2));
    for (final row in appointments) {
      final call = row['expected_call_data_hex'] as String;
      final action = row['name'] as String;
      final decoded = PayloadDecoder.decode(
        '$call$suffix', expectedAction: action, context: context,
      );
      expect(decoded?.action, action);
      expect(decoded?.fields['governance_detail'], contains('R_EXISTING'));
      expect(decoded?.fields['expected_state_hash'], '0x${'ab' * 32}');
      expect(PayloadDecoder.decode(
        '${call}0102000000$suffix', expectedAction: action, context: context,
      ), isNull);
    }
  });
}

ReviewNetwork? _noNetwork(String? _) => null;
String _unusedAddress(List<int> _, int __) => '';
