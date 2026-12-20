// 验证公共签名审阅及各业务载荷。 / Verify shared signature review and business payloads.
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:citizen_protocol/review.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('通用签名审阅', reviewCommon);
  group('公民身份登记', reviewCitizenRegistration);
  group('机构登记及任免', reviewInstitutionRegistration);
  group('公民付', reviewCitizenPay);
}

Uint8List transfer({String remark = ''}) {
  final note = utf8.encode(remark);
  return Uint8List.fromList([
    4,
    0,
    ...List.filled(32, 2),
    0xd2,
    4,
    ...List.filled(14, 0),
    note.length << 2,
    ...note,
    0,
    0,
    0,
    0,
    1,
    0,
    0,
    0,
    4,
    0,
    0,
    0,
    ...List.filled(32, 0x11),
    ...List.filled(32, 0x11),
    0,
  ]);
}

void reviewCommon() {
  final context = ReviewContext(
    networkByGenesis: (_) => null,
    encodeAddress: (_, _) => throw StateError('No registered prefix'),
  );
  final service = QrReviewService(context: context);
  final account = '0x${'01' * 32}';
  test('机构逐笔签名审阅完整付款对象和大整数请求号', () {
    final cid = utf8.encode('ZS001-FRG07-249474503-2026');
    final payload = Uint8List.fromList([
      17, 1,
      ...List.filled(15, 0), 128, // 2^127
      0, cid.length << 2, ...cid, // 普通支付
      ...List.filled(32, 1), ...List.filled(32, 2),
      100, ...List.filled(15, 0),
      0, // 无备注
      ...transfer().sublist(51),
    ]);
    final result = service.verifyPayload(SignReviewRequest(
      action: 0x1101, payloadBytes: payload, signerAccountId: account,
      expiresAt: DateTime.now().millisecondsSinceEpoch ~/ 1000 + maxQrRequestLifetimeSeconds,
    ));
    expect(result.canSign, isTrue);
    expect(result.decoded!.fields['proposal_id'], (BigInt.one << 127).toString());
    expect(result.decoded!.fields['actor_cid_number'], utf8.decode(cid));
    expect(result.decoded!.fields['institution_account_id'], account);
    expect(result.decoded!.fields['beneficiary_account_id'], '0x${'02' * 32}');
  });

  test('本地岗位签署完整显示节点变更并拒绝尾随数据', () {
    final cid = utf8.encode('ZS001-FRG07-249474503-2026');
    final person = utf8.encode('CN220-CTZN2-198805200-2026');
    final detail = utf8.encode('{"node":"fixture","change":"local role"}');
    final role = utf8.encode('LR');
    final expiry = DateTime.now().millisecondsSinceEpoch ~/ 1000 + maxQrRequestLifetimeSeconds;
    final expires = ByteData(8)..setUint64(0, expiry, Endian.little);
    final payload = Uint8List.fromList([
      ...List.filled(32, 17), cid.length << 2, ...cid,
      detail.length << 2, ...detail, ...expires.buffer.asUint8List(),
      role.length << 2, ...role, person.length << 2, ...person,
    ]);
    OfflineSignVerification review(Uint8List bytes) => service.verifyPayload(SignReviewRequest(
      action: QrActions.localRoleApproval, payloadBytes: bytes,
      signerAccountId: account, expiresAt: expiry,
    ));
    expect(review(payload).decoded?.fields['governance_detail'], utf8.decode(detail));
    expect(review(Uint8List.fromList([...payload, 0])).status, SignDecisionStatus.reject);
  });

  test('占号二维码只授权明确列出的三个不同绑定账户', () {
    final cid = utf8.encode('CN220-CTZN2-198805200-2026');
    final expiry =
        DateTime.now().millisecondsSinceEpoch ~/ 1000 + maxQrRequestLifetimeSeconds;
    final expires = ByteData(8)..setUint64(0, expiry, Endian.little);
    final bytes = Uint8List.fromList([
      ...List.filled(32, 17), cid.length << 2, ...cid,
      ...List.filled(32, 1), ...List.filled(32, 2), ...List.filled(32, 3),
      0, ...expires.buffer.asUint8List(),
    ]);
    OfflineSignVerification verify(String signer, Uint8List payload) => service.verifyPayload(
      SignReviewRequest(
        action: QrActions.citizenOccupy, payloadBytes: payload,
        signerAccountId: signer, expiresAt: expiry,
      ),
    );
    expect(verify('0x${'02' * 32}', bytes).status, SignDecisionStatus.normal);
    expect(verify('0x${'03' * 32}', bytes).status, SignDecisionStatus.normal);
    expect(verify(account, bytes).status, SignDecisionStatus.normal);
    expect(verify('0x${'04' * 32}', bytes).status, SignDecisionStatus.reject);
    bytes.fillRange(33 + cid.length + 64, 33 + cid.length + 96, 2);
    expect(verify('0x${'02' * 32}', bytes).status, SignDecisionStatus.reject);
  });
  SignReviewRequest request({
    int action = 0x0400,
    Uint8List? payload,
    String? signer,
  }) => SignReviewRequest(
    action: action,
    payloadBytes: payload ?? transfer(),
    signerAccountId: signer ?? account,
    requestId: 'shared-review-test',
    expiresAt: DateTime.now().millisecondsSinceEpoch ~/ 1000 + maxQrRequestLifetimeSeconds,
  );
  test('完整转账显示所有登记字段，签名仍使用原完整载荷', () {
    final input = request();
    final review = service.verifyPayload(input, accountId: account);
    expect(review.canSign, isTrue);
    expect(review.actionLabel, '转账');
    expect(review.decoded!.fields['amount_yuan'], contains('1234（最小单位）'));
    for (final key in [
      'recipient_account_id',
      'amount_yuan',
      'remark',
      'fee_yuan',
      'fee_policy',
    ]) {
      expect(review.decoded!.reviewFields, contains(key));
      expect(GeneratedQrActionRegistry.fieldLabelForKey(key), isNotNull);
    }
    expect(qrSigningBytes(input, accountId: account), input.payloadBytes);
  });
  test('译文只用于审阅，金额精度、付款与收款账户、备注和签名字节不变', () {
    final input = request(payload: transfer(remark: 'Keep {arg0} 原文'));
    const translations = {
      '转账': 'Transfer',
      '{arg0}（最小单位）': '{arg0} (base units)',
      '原生资产': 'native asset',
      '，备注：{arg0}': ', memo: {arg0}',
      '转账 {arg0} {arg1} 给 {arg2}{arg3}': 'Transfer {arg0} {arg1} to {arg2}{arg3}',
      '签名请求指定的账户与所选账户不一致，已拒绝签名': 'Signing refused: wrong signing account.',
    };
    final localized = QrReviewService(context: ReviewContext(
      networkByGenesis: (_) => null,
      encodeAddress: (_, _) => throw StateError('No registered prefix'),
      translate: (message, values) => (translations[message] ?? message)
          .replaceAllMapped(RegExp(r'\{arg(\d+)\}'), (match) => values[int.parse(match[1]!)]),
    ));
    final reference = service.verifyPayload(input, accountId: account);
    final review = localized.verifyPayload(input, accountId: account);
    expect(review.canSign, reference.canSign);
    expect(review.actionLabel, 'Transfer');
    expect(review.decoded!.summary, contains('Transfer 1234 (base units) native asset'));
    expect(review.decoded!.summary, contains('memo: Keep {arg0} 原文'));
    for (final key in ['account_id', 'recipient_account_id', 'remark', 'genesis_hash']) {
      expect(review.decoded!.fields[key], reference.decoded!.fields[key]);
    }
    expect(qrSigningBytes(input, accountId: account), input.payloadBytes);
    final refused = localized.verifyPayload(input, accountId: '0x${'03' * 32}');
    expect(refused.canSign, isFalse);
    expect(refused.rejectReason, 'Signing refused: wrong signing account.');
  });
  test('错误动作、账户、裸哈希、截断和尾随字节均拒绝', () {
    expect(service.verifyPayload(request(action: 0x0500)).canSign, isFalse);
    expect(
      service.verifyPayload(request(), accountId: '0x${'03' * 32}').canSign,
      isFalse,
    );
    for (final payload in [
      Uint8List(32),
      transfer().sublist(0, 50),
      Uint8List.fromList([...transfer(), 0]),
    ]) {
      expect(service.verifyPayload(request(payload: payload)).canSign, isFalse);
    }
  });
  test('登录审阅和待签原文绑定到所选应用', () {
    for (final (system, label) in [
      ('onchina', '链上中国平台'),
      ('https://private.crcfrcn.com', '私权机构工作台'),
      ('https://personal.crcfrcn.com', '个人应用'),
    ]) {
      final input = request(
        action: QrActions.login,
        payload: Uint8List.fromList(utf8.encode(system)),
      );
      final review = service.verifyPayload(input, accountId: account);
      expect(review.canSign, isTrue);
      expect(review.decoded!.summary, '登录$label');
      expect(review.decoded!.fields['system'], label);
      expect(
        utf8.decode(qrSigningBytes(input, accountId: account)),
        'QR_V1|2|shared-review-test|$system|${input.expiresAt}|${account.substring(2)}',
      );
      expect(
        () => qrSigningBytes(input, accountId: '0x${'03' * 32}'),
        throwsFormatException,
      );
    }
    for (final invalid in [
      'https://private.crcfrcn.com/',
      'https://private.crcfrcn.com.evil.invalid',
      'onstate|https://personal.crcfrcn.com',
    ]) {
      final input = request(
        action: QrActions.login,
        payload: Uint8List.fromList(utf8.encode(invalid)),
      );
      expect(service.verifyPayload(input, accountId: account).canSign, isFalse);
      expect(() => qrSigningBytes(input, accountId: account), throwsFormatException);
    }
  });
}

List<int> compact(int value) =>
    value < 64 ? [value << 2] : [((value << 2) | 1) & 255, value >> 6];

List<int> text(String value) {
  final bytes = utf8.encode(value);
  return [...compact(bytes.length), ...bytes];
}

List<int> u32(int value) =>
    (ByteData(4)..setUint32(0, value, Endian.little)).buffer.asUint8List();

String hex(List<int> bytes) =>
    '0x${bytes.map((byte) => byte.toRadixString(16).padLeft(2, '0')).join()}';

ReviewNetwork? _noNetwork(String? _) => null;
String _unusedAddress(List<int> _, int __) => '';

void reviewCitizenRegistration() {
  const context = ReviewContext(
    networkByGenesis: _noNetwork,
    encodeAddress: _unusedAddress,
  );
  final service = QrReviewService(context: context);
  final genesis = List<int>.filled(32, 0x11);
  final signer = hex(List<int>.filled(32, 0x33));
  OfflineSignVerification review(
    int action,
    List<int> bytes, {
    String? activeAccount,
    String? requestedAccount,
  }) => service.verifyPayload(
    SignReviewRequest(
      action: action,
      payloadBytes: Uint8List.fromList(bytes),
      signerAccountId: requestedAccount ?? signer,
      expiresAt: 1800000000,
    ),
    accountId: activeAccount ?? requestedAccount ?? signer,
  );
  test('real-name authorization and admin call review the signed registry and archive', () {
    const cid = 'CN220-NATP1-100000001-2026';
    const registrar = 'ZS001-FRG07-249474503-2026';
    final commitment = List<int>.filled(32, 0x77);
    final payload = [
      ...text(cid),
      ...List<int>.filled(32, 0x33),
      ...text(registrar),
      ...commitment,
      ...text('43'),
      ...text('4301'),
      ...List<int>.filled(8, 0),
      ...u32(1800000000),
      ...u32(0),
    ];
    final authorization = [...utf8.encode('CID_REAL_NAME_V1'), ...genesis, ...payload];
    final realNameAction = GeneratedQrActionRegistry.actionCodeForKey('citizen_real_name')!;
    final authorized = review(realNameAction, authorization);
    expect(authorized.canSign, isTrue, reason: authorized.rejectReason);
    expect(authorized.decoded?.reviewFields['actor_cid_number'], registrar);
    expect(authorized.decoded?.reviewFields['archive_commitment'], hex(commitment));
    expect(review(QrActions.citizenIdentity, authorization).canSign, isFalse);
    for (final byte in [0x66, 0x77]) {
      final backup = List<int>.filled(32, byte);
      final backupAuthorization = [...authorization];
      final accountOffset = utf8.encode('CID_REAL_NAME_V1').length + genesis.length + text(cid).length;
      backupAuthorization.setRange(accountOffset, accountOffset + 32, backup);
      final decoded = review(realNameAction, backupAuthorization, requestedAccount: hex(backup));
      expect(decoded.canSign, isTrue, reason: decoded.rejectReason);
      expect(decoded.decoded?.reviewFields['account_id'], hex(backup));
      expect(review(realNameAction, backupAuthorization).canSign, isFalse);
    }

    List<int> call(String actor) => [
      10, 12, ...text(actor), ...text('registry'), ...payload,
      ...compact(64), ...List<int>.filled(64, 0x42),
      0, 4, 0, 0, ...u32(12), ...u32(11), ...genesis, ...genesis, 0,
    ];
    final admin = review(0x0a0c, call(registrar));
    expect(admin.canSign, isTrue, reason: admin.rejectReason);
    expect(admin.decoded?.reviewFields['actor_cid_number'], registrar);
    expect(review(0x0a0c, call('NX013-CREGN-937676656-2026')).canSign, isFalse);
  });

  for (final candidate in [false, true]) {
    final action = candidate
        ? 'upgrade_to_candidate_identity'
        : 'register_voting_identity';
    final identity = [
      ...text('CTZN-430100-0001'),
      ...List<int>.filled(32, 0x22),
      ...u32(20260630),
      ...u32(20360630),
      0,
      ...text('43'),
      ...text('0100'),
      ...text('001'),
      if (candidate) ...[
        ...text('43'),
        ...text('0100'),
        ...text('002'),
        ...text('测'),
        ...text('试公民'),
        1,
        ...u32(20000101),
      ],
      ...List<int>.filled(8, 0),
      ...u32(1800000000),
      ...u32(0),
    ];
    test('$action citizen QR passes review with a different bound signer', () {
      final authorization = [...genesis, ...identity];
      final result = review(QrActions.citizenIdentity, authorization);
      expect(result.canSign, isTrue, reason: result.rejectReason);
      expect(
        result.decoded?.action,
        candidate ? 'citizen_candidate_identity' : 'citizen_identity',
      );
      expect(
        result.decoded?.reviewFields['authorization_expires_at'],
        isNotEmpty,
      );
      expect(
        review(
          QrActions.citizenIdentity,
          authorization,
          activeAccount: hex(List<int>.filled(32, 0x44)),
        ).canSign,
        isFalse,
      );
    });

    test('$action admin QR reviews sr25519 and ML-DSA envelopes', () {
      final callAction = candidate
          ? QrActions.upgradeToCandidateIdentity
          : QrActions.registerVotingIdentity;
      final otherCallAction = candidate
          ? QrActions.registerVotingIdentity
          : QrActions.upgradeToCandidateIdentity;
      final tail = [
        0,
        4,
        0,
        0,
        ...u32(12),
        ...u32(11),
        ...genesis,
        ...genesis,
        0,
      ];
      for (final size in [64, 5261]) {
        final call = [
          10,
          candidate ? 1 : 0,
          ...text('ZS001-FRG07-249474503-2026'),
          ...text('REGISTRAR'),
          ...identity,
          ...compact(size),
          ...List<int>.filled(size, 0xaa),
        ];
        final full = [...call, ...tail];
        final reviewed = review(callAction, full);
        expect(reviewed.canSign, isTrue, reason: reviewed.rejectReason);
        expect(reviewed.decoded?.action, action);
        expect(reviewed.decoded?.fields['citizen_signature_len'], '$size');
        expect(
          reviewed.decoded?.reviewFields['authorization_expires_at'],
          isNotEmpty,
        );
        expect(review(otherCallAction, full).canSign, isFalse);
        expect(review(callAction, call).canSign, isFalse);
        expect(
          review(callAction, [...call.take(call.length - 1), ...tail]).canSign,
          isFalse,
        );
      }
    });
  }
}

void reviewInstitutionRegistration() {
  test('自主注册审阅 Runtime 31:7 金标、上级和当前资料', () {
    final fixtures = jsonDecode(File('../../runtime/genesis/gold/call.json').readAsStringSync()) as Map;
    for (final name in ['self_registration', 'self_registration_minimum']) {
      final call = (fixtures[name] as Map)['expected_call_data_hex'] as String;
      final genesis = '11' * 32;
      final tail = '000400000100000008000000$genesis${genesis}00';
      const context = ReviewContext(networkByGenesis: _noNetwork, encodeAddress: _unusedAddress);
      final decoded = PayloadDecoder.decode('$call$tail', expectedAction: 'self_registration', context: context);
      expect(QrActions.isChainAction(0x1f07), isTrue);
      expect(decoded?.fields['cid_number'], 'GD001-UNIN5-376193214-2026');
      expect(decoded?.fields['registry_scope'], 'GD001');
      expect(decoded?.fields['institution_code'], 'UNIN');
      expect(decoded?.fields['parent_cid_number'], 'GD001-SFGQ6-535265949-2026');
      expect(decoded?.fields['representative_person_cid'], 'CN220-CTZN2-198805200-2026');
      expect(decoded?.fields['governance_detail'], contains('CN951-CTZN1-539598435-2026'));
      expect(PayloadDecoder.decode('$call$tail', expectedAction: 'register_private_institution', context: context), isNull);
      expect(PayloadDecoder.decode('${call}ff$tail', expectedAction: 'self_registration', context: context), isNull);
    }
  });

  test('系统管理员审阅实际席位并与 Runtime 金标摘要一致', () {
    final fixtures = jsonDecode(File('../../runtime/genesis/gold/call.json').readAsStringSync()) as Map;
    for (final name in ['self_registration_approval', 'self_registration_approval_minimum']) {
      final golden = fixtures[name] as Map;
      final payload = golden['expected_payload_hex'] as String;
      final bytes = Uint8List.fromList([for (var i = 2; i < payload.length; i += 2) int.parse(payload.substring(i, i + 2), radix: 16)]);
      const context = ReviewContext(networkByGenesis: _noNetwork, encodeAddress: _unusedAddress);
      final decoded = PayloadDecoder.decode(payload, expectedAction: 'self_registration_approval', context: context);
      final signer = '0x${'a1' * 32}';
      expect(QrActions.isChainAction(32), isFalse);
      expect(decoded?.fields['account_id'], signer);
      expect(decoded?.fields['actor_role_code'], 'SYSTEM_ADINISTRATOR');
      expect(decoded?.fields['signing_person_cid'], 'CN220-CTZN2-198805200-2026');
      expect(hex(qrSigningBytes(SignReviewRequest(action: 32, payloadBytes: bytes,
        signerAccountId: signer, expiresAt: 2000000000), accountId: signer)), golden['expected_digest_hex']);
      expect(PayloadDecoder.decode('${payload}01', expectedAction: 'self_registration_approval', context: context), isNull);
    }
  });

  test('federal registry approval reviews the officer and protected appointment', () {
    final fixture = jsonDecode(File('../../runtime/genesis/gold/call.json').readAsStringSync()) as Map;
    final payload = (fixture['federal_registry_appointment_approval'] as Map)['expected_payload_hex'] as String;
    const context = ReviewContext(networkByGenesis: _noNetwork, encodeAddress: _unusedAddress);
    final review = PayloadDecoder.decode(payload, expectedAction: 'federal_registry_appointment_approval', context: context);
    expect(review?.fields['cid_number'], 'NX013-CREGN-937676656-2026');
    expect(review?.fields['actor_role_code'], 'FEDERAL_REGISTRY_COMMISSIONER');
    expect(review?.fields['governance_detail'], contains('任命系统管理员'));
    expect(PayloadDecoder.decode(payload, expectedAction: 'institution_appointment_approval', context: context), isNull);
  });

  test('Presidential Office configuration uses its own call and approval digest', () {
    final fixture = jsonDecode(File('../../runtime/genesis/gold/call.json').readAsStringSync()) as Map;
    final vector = fixture['presidential_configuration_approval'] as Map;
    final payloadHex = vector['expected_payload_hex'] as String;
    final payload = Uint8List.fromList([
      for (var i = 2; i < payloadHex.length; i += 2) int.parse(payloadHex.substring(i, i + 2), radix: 16),
    ]);
    const context = ReviewContext(networkByGenesis: _noNetwork, encodeAddress: _unusedAddress);
    final approval = PayloadDecoder.decode(payloadHex, expectedAction: 'presidential_configuration_approval', context: context);
    expect(approval?.fields['cid_number'], 'ZS001-FRG07-249474503-2026');
    expect(approval?.fields['actor_role_code'], 'PRESIDENT');
    expect(approval?.fields['governance_detail'], contains('Payment operator'));
    expect(PayloadDecoder.decode(payloadHex, expectedAction: 'institution_configuration_approval', context: context), isNull);
    final genesis = payloadHex.substring(2, 66);
    final call = PayloadDecoder.decode(
      '${vector['expected_call_data_hex']}000400000100000008000000$genesis${genesis}00',
      expectedAction: 'configure_presidential_institution',
      context: context,
    );
    expect(call?.fields['actor_role_code'], 'LR');
    expect(call?.fields['governance_detail'], contains('Payment operator'));
    expect(payload.length, greaterThan(32));
  });

  test('protected appointment review distinguishes both pallets and both signed roles', () {
    final fixture = jsonDecode(File('../../runtime/genesis/gold/call.json').readAsStringSync()) as Map;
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
    final public = PayloadDecoder.decode(hex([30, 2, ...governance, 8, ...proof('LR'), ...proof('PRESIDENT'), ...tail]),
        expectedAction: 'appoint_public_institution', context: context);
    expect(public?.fields['governance_detail'], contains('DIRECTOR'));
    expect(PayloadDecoder.decode(hex([30, 2, ...governance, 8, ...proof('LR'), ...proof('LR'), ...tail]),
        expectedAction: 'appoint_public_institution', context: context), isNull);
    expect(PayloadDecoder.decode(hex([31, 2, ...governance, ...tail]),
        expectedAction: 'appoint_private_institution', context: context), isNull);
    final private = PayloadDecoder.decode(hex([31, 2, ...scale('NX013-SFLPQ-000000001-2026'), ...scale('NX013-CREGN-937676656-2026'),
        ...scale('CITY_REGISTRY_COMMISSIONER'), 1, 0, 1, ...person, ...request.sublist(request.length - 40), 0, ...tail]),
        expectedAction: 'appoint_private_institution', context: context);
    expect(private, isNull);
  });

  test('city registry approval binds the acting city registry and displays it in the wallet', () {
    final fixture = jsonDecode(File('../../runtime/genesis/gold/call.json').readAsStringSync()) as Map;
    final vector = fixture['city_registry_appointment_approval'] as Map;
    final payload = vector['expected_payload_hex'] as String;
    const context = ReviewContext(networkByGenesis: _noNetwork, encodeAddress: _unusedAddress);
    final reviewed = PayloadDecoder.decode(payload, expectedAction: 'city_registry_appointment_approval', context: context);
    expect(reviewed?.fields['actor_cid_number'], 'NX013-CREGN-937676656-2026');
    expect(reviewed?.fields['actor_role_code'], 'CITY_REGISTRY_COMMISSIONER');
    expect(reviewed?.fields['governance_detail'], contains('任命系统管理员'));
    expect(PayloadDecoder.decode(payload, expectedAction: 'federal_registry_appointment_approval', context: context), isNull);
    final genesis = payload.substring(2, 66);
    final call = PayloadDecoder.decode(
      '${vector['expected_call_data_hex']}000400000100000008000000$genesis${genesis}00',
      expectedAction: 'appoint_public_institution', context: context,
    );
    expect(call?.fields['actor_cid_number'], reviewed?.fields['actor_cid_number']);
    expect(call?.fields['governance_detail'], reviewed?.fields['governance_detail']);
  });

  test('direct registry registration reviews the Rust call fixtures', () {
    final file = File('../../runtime/genesis/gold/call.json');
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
      if (action == 'register_public_institution') {
        expect(decoded?.fields['governance_detail'], contains('Payment operator'));
        expect(decoded?.fields['governance_detail'], contains('CN220-CTZN2-198805200-2026'));
      }

      expect(PayloadDecoder.decode(
        '${call}ff$suffix', expectedAction: action, context: context,
      ), isNull);
    }

  });
}

void reviewCitizenPay() {
  final context = ReviewContext(
    networkByGenesis: (_) => null,
    encodeAddress: (_, _) => '',
  );
  test('CitizenPay reviews all Runtime call coordinates', () {
    final source = File('../../runtime/genesis/gold/call.json');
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
      expect(decoded?.fields['payer_cid'], row['payer_cid']);
      if (row['payer_cid'] != null) {
        expect(PayloadDecoder.decode(
          payload.substring(0, payload.length - 2) + suffix,
          expectedAction: action,
          context: context,
        ), isNull);
      }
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
}
