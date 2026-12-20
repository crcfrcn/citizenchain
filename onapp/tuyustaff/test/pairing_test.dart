// 验证与宿主配对金标的字段、域名和设备编号边界。
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:tuyustaff/network.dart';

void main() {
  final raw = File('test/pairing.json').readAsStringSync();
  test('signing bytes include the origin, institution, device and deadline', () {
    final pair = StaffPairing.decode(raw);
    final device = StaffDevice(pair.origin, pair.moduleId, pair.institutionCid,
      pair.grantId, 'device');
    final request = '00000000-0000-4000-8000-000000000001';
    final account = '0x${'2' * 64}';
    final expires = DateTime.now().millisecondsSinceEpoch ~/ 1000 + 120;
    final challenge = {'requestId':request,'accountId':account,'expiresAt':expires};
    expect(device.signingMessage(challenge, account),
      'TUYUSTAFF|1|https://food.tuyulove.com|tuyufood|fixture-institution|${pair.grantId}|device|$request|$expires|$account');
    expect(() => device.signingMessage({...challenge,'accountId':'another-account'},account),throwsFormatException);
  });
  test('uses the approved hostname and module from a host pairing code', () {
    final result = StaffPairing.decode(raw);
    expect(result.origin.host, 'food.tuyulove.com');
    expect(result.origin.port, 443);
    expect(result.moduleId, 'tuyufood');
    expect(result.grantId.length, 32);
    expect(result.inviteCode.length, 64);
  });
  test(
    'rejects HTTP, account information, query strings and malformed codes',
    () {
      final data = object(jsonDecode(raw));
      for (final origin in [
        'http://food.tuyulove.com',
        'https://user@food.tuyulove.com',
        'https://food.tuyulove.com/path',
        'https://food.tuyulove.com/?token=none',
        'https://food.tuyulove.com:1988',
        'https://food.tuyu.love',
        'https://hotel.tuyulove.com',
      ]) {
        expect(
          () => StaffPairing.decode(jsonEncode({...data, 'origin': origin})),
          throwsFormatException,
        );
      }
      expect(
        () => StaffPairing.decode(jsonEncode({...data, 'inviteCode': 'short'})),
        throwsFormatException,
      );
    },
  );
  test(
    'device and write-request IDs are independent valid version 4 UUIDs',
    () {
      final ids = List.generate(80, (_) => requestId()).toSet();
      expect(ids.length, 80);
      expect(
        ids.every(
          (id) =>
              RegExp(r'^[0-9a-f]{12}4[0-9a-f]{3}[89ab][0-9a-f]{15}$')
                  .hasMatch(id),
        ),
        isTrue,
      );
    },
  );
}
