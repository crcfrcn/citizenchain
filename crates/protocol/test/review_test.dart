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
  test('每个已登记动作按声明提供唯一且可显示的必需字段', () {
    final required = GeneratedQrActionRegistry.requiredFieldsByCode;
    expect(required.keys, unorderedEquals(GeneratedQrActionRegistry.actionKeyByCode.keys));
    for (final row in required.entries) {
      expect(row.value.toSet(), hasLength(row.value.length), reason: '${row.key}');
      expect(row.value.every(GeneratedQrActionRegistry.hasFieldLabel), isTrue);
    }
    for (final code in [33, 0x1700]) {
      expect(required[code], containsAll(['recipient_kind', 'recipient_account_id']));
    }
  });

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
    expect(result.entries.where((e) => e.value == account).map((e) => e.key),
        ['signer_public_key', 'institution_account_id']);
    expect(result.entries.singleWhere((e) => e.key == 'actor_cid_number').label, '操作机构身份CID号');
    expect(result.decoded!.fields['recipient_account_id'], '0x${'02' * 32}');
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
  test('普通转账仅列实际字段，签名账户去重，展示清单不可改写', () {
    final input = request();
    final result = service.verifyPayload(input);
    final rows = result.entries;
    expect(rows.map((e) => e.key), [
      'action_type', 'genesis_hash', 'signer_public_key', 'recipient_account_id',
      'amount_yuan', 'fee_yuan', 'spec_version', 'transaction_version', 'fee_policy',
    ]);
    expect(rows.first.value, result.actionLabel);
    expect(rows[1].value, '0x${'11' * 32}');
    expect(rows[2].value, account);
    expect(rows[3].value, '0x${'02' * 32}');
    expect(rows.map((e) => e.label), contains('收款账户'));
    expect(() => rows.clear(), throwsUnsupportedError);
    expect(result.decoded!.fields['remark'], '');
    expect(service.verifyPayload(input, accountId: '0x${'03' * 32}').entries, isEmpty);
    final digest = service.verifyPayload(request(action: 7, payload: Uint8List(32)));
    expect(digest.entries.map((e) => e.key), ['action_type', 'signer_public_key', 'wasm_hash']);
  });

  test('跨链按目标前缀显示收款人，未登记目标保留原地址，发行精度独立', () {
    final local = _OffbankNetwork();
    final target = _OffbankNetwork(byte: 34, prefix: 23, title: '目标');
    final issuer = _OffbankNetwork(byte: 51, prefix: 24, title: '发行', tokenDecimals: 3);
    final networks = {for (final n in [local, target, issuer]) n.genesisHash: n};
    final reviewer = QrReviewService(context: ReviewContext(
      // 模拟宿主对未知目标错误返回本链，审阅层仍须拒用错误前缀。
      networkByGenesis: (hash) => networks[hash] ?? local, encodeAddress: encodeCc58Address,
    ));
    for (final known in [true, false]) {
      final raw = Uint8List.fromList([
        28, 2, ...List.filled(32, known ? 34 : 68), ...List.filled(32, 51),
        ...List.filled(32, 2), ...List.filled(16, 255),
        ...List.filled(8, 255), ...transfer().sublist(51),
      ]);
      final input = request(action: 0x1c02, payload: raw);
      final result = reviewer.verifyPayload(input);
      expect(result.canSign, isTrue, reason: result.rejectReason);
      final values = {for (final e in result.entries) e.key: e.value};
      expect(values.keys.take(6), ['action_type', 'genesis_hash', 'destination_genesis_hash',
        'asset_origin', 'signer_public_key', 'recipient_account_id']);
      expect(values['asset_origin'], issuer.title);
      expect(values['destination_genesis_hash'], known ? target.title : '0x${'44' * 32}');
      expect(values['signer_public_key'], encodeCc58Address(List.filled(32, 1), 42));
      expect(values['recipient_account_id'], known
          ? encodeCc58Address(List.filled(32, 2), 23) : '0x${'02' * 32}');
      expect(values['transfer_amount'], contains('340282366920938463463374607431768211.455'));
      expect(values['expires_at'], contains('18446744073709551615'));
      expect(values.containsKey('asset_description'), isFalse);
      expect(qrSigningBytes(input, accountId: account), raw);
    }
  });

  test('广场秒和毫秒期限按封套核对同一时刻，不改变原始整数', () {
    final end = DateTime.now().millisecondsSinceEpoch ~/ 1000 + 240;
    List<int> text(String s) => [
      if (s.length < 64) s.length << 2 else ...[((s.length << 2) | 1) & 255, s.length >> 6],
      ...ascii.encode(s),
    ];
    final times = <String>{};
    for (final n in [end, end * 1000]) {
      final bytes = Uint8List.fromList([
        ...text('delete_account'), ...text(account), ...text('challenge'),
        ...(ByteData(8)..setUint64(0, n, Endian.little)).buffer.asUint8List(),
      ]);
      final result = service.verifyPayload(SignReviewRequest(action: QrActions.squareAccountAction,
          payloadBytes: bytes, signerAccountId: account, expiresAt: end));
      expect(result.canSign, isTrue, reason: result.rejectReason);
      expect(result.decoded!.fields['expires_at'], n.toString());
      expect(result.entries.where((e) => e.key == 'action_type'), hasLength(1));
      times.add(result.entries.singleWhere((e) => e.key == 'expires_at').value);
    }
    expect(times, hasLength(1));
    expect(times.single, matches(RegExp(r'\d{4}-\d\d-\d\d \d\d:\d\d:\d\d UTC[+-]\d\d:\d\d')));
  });

  test('投票意见只翻译展示值，签入的布尔值保持不变', () {
    for (final approve in [true, false]) {
      final input = request(action: 0x1400, payload: Uint8List.fromList([
        20, 0, 1, ...List.filled(15, 0), 1, 8, ...ascii.encode('LR'),
        approve ? 1 : 0, ...transfer().sublist(51),
      ]));
      final result = service.verifyPayload(input);
      expect(result.canSign, isTrue, reason: result.rejectReason);
      expect(result.entries.singleWhere((e) => e.key == 'approve').value, approve ? '赞成' : '反对');
      expect(result.decoded!.fields['approve'], approve.toString());
    }
  });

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
    expect(review.entries.first.value, 'Transfer');
    expect(review.entries.singleWhere((e) => e.key == 'remark').value, 'Keep {arg0} 原文');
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
      ('onstate', '链上中国平台'),
      ('https://private.crcfrcn.com', '私权机构工作台'),
      ('https://offbank.crcfrcn.com', '清算行经营工作台'),
      ('https://personal.crcfrcn.com', '个人应用'),
      ('https://food.tuyulove.com', '途遇餐饮'),
      ('https://hotel.tuyulove.com', '途遇酒店'),
      ('https://ticket.tuyulove.com', '途遇票务'),
      ('https://tour.tuyulove.com', '途遇旅行'),
      ('https://factory.tuyulove.com', '途遇厂家'),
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
      'https://offbanks.crcfrcn.com',
      'https://offbank.crcfrcn.com.evil.invalid',
      'https://private.crcfrcn.com/',
      'https://private.crcfrcn.com.evil.invalid',
      'onstate|https://personal.crcfrcn.com',
      'http://food.tuyulove.com',
      'https://food.tuyulove.com/',
      'https://food.tuyulove.com:443',
      'https://food.tuyulove.com.evil.invalid',
      'https://preview.food.tuyulove.com',
      'https://help.tuyulove.com',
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
  String withEmptyRepresentativeName(String payload, DecodedPayload decoded, {bool both = true}) {
    String encode(String text) {
      final bytes = utf8.encode(text);
      expect(bytes.length, lessThan(64));
      return hex([bytes.length << 2, ...bytes]).substring(2);
    }
    final family = encode(decoded.fields['representative_family_name']!);
    final given = encode(decoded.fields['representative_given_name']!);
    final cid = encode(decoded.fields['representative_person_cid']!);
    final old = '$family$given$cid';
    expect(payload.contains(old), isTrue);
    return payload.replaceFirst(old, '${both ? '0000' : '00$given'}$cid');
  }

  const schoolCids = [
    'GD001-SUN01-376193214-2026', 'GD001-JUN01-376193214-2026',
    'GD001-SFSC1-376193214-2026', 'GD001-JSCH1-376193214-2026',
  ];
  test('自主注册审阅 Runtime 31:7 金标并拒绝股份公司、分支和四类学校', () {
    final fixtures = jsonDecode(File('../../runtime/genesis/gold/call.json').readAsStringSync()) as Map;
    for (final name in ['self_registration', 'self_registration_minimum']) {
      final call = (fixtures[name] as Map)['expected_call_data_hex'] as String;
      final genesis = '11' * 32;
      final tail = '000400000100000008000000$genesis${genesis}00';
      const context = ReviewContext(networkByGenesis: _noNetwork, encodeAddress: _unusedAddress);
      final decoded = PayloadDecoder.decode('$call$tail', expectedAction: 'self_registration', context: context);
      expect(QrActions.isChainAction(0x1f07), isTrue);
      expect(decoded?.fields['cid_number'], 'GD001-SFLP3-446948617-2026');
      final unnamed = withEmptyRepresentativeName(call, decoded!);
      final reviewed = PayloadDecoder.decode('$unnamed$tail', expectedAction: 'self_registration', context: context);
      expect(reviewed?.fields['representative_family_name'], '');
      expect(reviewed?.fields['representative_given_name'], '');
      final partial = withEmptyRepresentativeName(call, decoded, both: false);
      expect(PayloadDecoder.decode('$partial$tail', expectedAction: 'self_registration', context: context), isNull);
      expect(decoded?.fields['registry_scope'], 'GD001');
      expect(decoded?.fields['registration_total_yuan'], '100.10');
      expect(decoded?.fields['recipient_account_id'], '0x${'32' * 32}');
      expect(PayloadDecoder.decode('${call.substring(0, call.length - 64)}$tail',
          expectedAction: 'self_registration', context: context), isNull);
      expect(decoded?.fields['institution_code'], 'SFLP');
      expect(decoded?.fields.containsKey('parent_cid_number'), isFalse);
      for (final forbidden in ['GD001-UNIN5-376193214-2026', 'GD001-SFGF0-376193214-2026', ...schoolCids]) {
        final altered = call.replaceFirst(hex(utf8.encode('GD001-SFLP3-446948617-2026')).substring(2), hex(utf8.encode(forbidden)).substring(2));
        expect(PayloadDecoder.decode('$altered$tail', expectedAction: 'self_registration', context: context), isNull);
      }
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
      final unnamed = withEmptyRepresentativeName(payload, decoded!);
      final reviewed = PayloadDecoder.decode(unnamed, expectedAction: 'self_registration_approval', context: context);
      expect(reviewed?.fields['representative_family_name'], '');
      expect(reviewed?.fields['representative_given_name'], '');
      expect(reviewed?.fields['account_id'], signer);
      expect(hex(qrSigningBytes(SignReviewRequest(action: 32, payloadBytes: bytes,
        signerAccountId: signer, expiresAt: 2000000000), accountId: signer)), golden['expected_digest_hex']);
      expect(PayloadDecoder.decode('${payload}01', expectedAction: 'self_registration_approval', context: context), isNull);
      for (final schoolCid in schoolCids) {
        final altered = payload.replaceFirst(
          hex(utf8.encode('GD001-SFLP3-446948617-2026')).substring(2),
          hex(utf8.encode(schoolCid)).substring(2),
        );
        expect(altered, isNot(payload));
        expect(PayloadDecoder.decode(altered, expectedAction: 'self_registration_approval', context: context), isNull);
      }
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

  test('居民迁居回签只允许选中的钱包、正确的链和同一截止时间', () {
    final document = jsonDecode(File('../../runtime/genesis/gold/call.json').readAsStringSync());
    final row = document['change_residence'];
    final raw = row['expected_payload_hex'] as String;
    final bytes = Uint8List.fromList([for (var i = 2; i < raw.length; i += 2)
      int.parse(raw.substring(i, i + 2), radix: 16)]);
    final genesis = _OffbankNetwork(byte: 0x11);
    final expiry = DateTime.now().millisecondsSinceEpoch ~/ 1000 + 240;
    ByteData.sublistView(bytes).setUint64(bytes.length - 8, expiry, Endian.little);
    final service = QrReviewService(context: ReviewContext(
      networkByGenesis: (hash) => hash == genesis.genesisHash ? genesis : null,
      encodeAddress: _unusedAddress,
    ));
    SignReviewRequest request(List<int> payload, {int wallet = 0x31, int? end}) => SignReviewRequest(
      action: 40, signerAccountId: hex(List.filled(32, wallet)),
      payloadBytes: Uint8List.fromList(payload), expiresAt: end ?? expiry, requestId: 'registry-details-fixture',
    );
    final good = service.verifyPayload(request(bytes));
    expect(good.canSign, isTrue);
    expect(good.decoded?.fields['residence'], 'GD001 / 001');
    expect(good.decoded?.fields['cid_number'], 'CN220-CTZN2-198805200-2026');
    expect(service.verifyPayload(request(bytes, wallet: 0x32)).canSign, isFalse);
    expect(service.verifyPayload(request(bytes, end: expiry + 1)).canSign, isFalse);
    expect(service.verifyPayload(request([...bytes, 0])).canSign, isFalse);
    final wrongChain = Uint8List.fromList(bytes)..[16] = 0xff;
    expect(service.verifyPayload(request(wrongChain)).canSign, isFalse);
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
    expect(rows, hasLength(3));
    for (final row in rows) {
      final action = row['name'] == 'register_private_institution_registered_trade'
          ? 'register_private_institution' : row['name'] as String;
      final call = row['expected_call_data_hex'] as String;
      final decoded = PayloadDecoder.decode(
        '$call$suffix', expectedAction: action, context: context,
      );
      expect(decoded?.action, action);
      expect(decoded?.fields['actor_role_code'],
          action == 'register_public_institution' ? 'LR' : 'SYSTEM_ADINISTRATOR');
      for (final field in (row['fields'] as Map<String, dynamic>).entries) {
        expect(decoded?.fields[field.key], field.value, reason: field.key);
      }
      if (action == 'register_private_institution') {
        final name = utf8.encode(decoded!.fields['trade_name']!);
        final encodedName = <int>[name.length * 4, ...name]
            .map((byte) => byte.toRadixString(16).padLeft(2, '0')).join();
        final trade = RegExp('010[012]$encodedName').allMatches(call)
            .where((match) => match.start.isEven).single;
        final area = trade.start + 2;
        for (final mode in ['03', '04', '05', '06']) {
          final updated = call.replaceRange(area, area + 2, mode);
          expect(PayloadDecoder.decode('$updated$suffix',
              expectedAction: action, context: context)?.fields['trade_name'],
              decoded.fields['trade_name']);
        }
        final invalid = call.replaceRange(area, area + 2, '07');
        expect(PayloadDecoder.decode('$invalid$suffix',
            expectedAction: action, context: context), isNull);
      }
      final unnamed = withEmptyRepresentativeName(call, decoded!);
      final reviewed = PayloadDecoder.decode('$unnamed$suffix', expectedAction: action, context: context);
      if (action == 'register_private_institution') {
        expect(reviewed?.fields['representative_family_name'], '');
        expect(reviewed?.fields['representative_given_name'], '');
        final partial = withEmptyRepresentativeName(call, decoded, both: false);
        expect(PayloadDecoder.decode('$partial$suffix', expectedAction: action, context: context), isNull);
      } else {
        expect(reviewed, isNull);
      }
      expect(decoded?.fields['fee_payer_description'], isNotEmpty);
      expect(decoded?.fields['payer_account_id'], '0x${'31' * 32}');
      expect(decoded?.fields['recipient_account_id'], '0x${'32' * 32}');
      expect(decoded?.fields['registration_total_yuan'],
          action == 'register_public_institution' ? '10010.00' : '100.10');
      if (action == 'register_public_institution') {
        expect(decoded?.fields['governance_detail'], contains('Payment operator'));
        expect(decoded?.fields['governance_detail'], contains('CN220-CTZN2-198805200-2026'));
      }

      expect(PayloadDecoder.decode(
        '${call}ff$suffix', expectedAction: action, context: context,
      ), isNull);
    }

    final renameRows = (fixture['institution_names'] as List)
        .cast<Map<String, dynamic>>();
    expect(renameRows, hasLength(2));
    for (final row in renameRows) {
      final action = row['name'] as String;
      final call = row['expected_call_data_hex'] as String;
      final decoded = PayloadDecoder.decode(
        '$call$suffix', expectedAction: action, context: context,
      );
      expect(decoded?.action, action);
      if (action == 'update_public_institution_info') {
        for (final field in (row['fields'] as Map<String, dynamic>).entries) {
          expect(decoded?.fields[field.key], field.value, reason: field.key);
        }
      } else {
        final change = row['fields']['change'] as Map;
        expect(decoded?.fields['actor_role_code'], row['fields']['role']);
        expect(decoded?.fields['account_id'], change['signer']);
        expect(decoded?.fields['signer_role'], change['role']);
        expect(decoded?.fields['registration_area'], change['area']);
        expect(decoded?.fields['target_registry_cid'], change['registrar']);
        expect(decoded?.fields['full_name'], change['names'][0]);
        expect(decoded?.fields['short_name_en'], change['names'][5]);
      }
      expect(PayloadDecoder.decode(
        '${call}ff$suffix', expectedAction: action, context: context,
      ), isNull);
    }

  });
}

class _OffbankNetwork implements ReviewNetwork {
  _OffbankNetwork({int byte = 17, int prefix = 42, this.title = 'fixture', this.tokenDecimals = 2})
      : genesisHash = hex(List.filled(32, byte)), cc58Format = prefix;
  @override final String genesisHash;
  @override String get id => 'fixture';
  @override String get name => id;
  @override final String title;
  @override String get countryCode => 'CN';
  @override Map<String,String> get countryName => const {};
  @override final int cc58Format;
  @override String get tokenSymbol => '元';
  @override final int tokenDecimals;
}

void reviewCitizenPay() {
  test('银行登录只允许指定链、银行、钱包和短期挑战，签名保持 QR_V1 原文', () {
    final doc = jsonDecode(File('../../runtime/genesis/gold/domain.json').readAsStringSync());
    final row = doc['offbank_login'];
    final wallet = row['wallet'] as String;
    final system = row['system'] as String;
    final network = _OffbankNetwork();
    final service = QrReviewService(context: ReviewContext(
      networkByGenesis: (hash) => hash == network.genesisHash ? network : null,
      encodeAddress: _unusedAddress));
    SignReviewRequest login(String target, int end, {String? id}) => SignReviewRequest(
      action: 1, signerAccountId: wallet, payloadBytes: Uint8List.fromList(utf8.encode(target)),
      expiresAt: end, requestId: id ?? row['login_id']);
    final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    final result = service.verifyPayload(login(system, now+300));
    expect(result.canSign, isTrue);
    expect(result.entries.map((e) => e.key), [
      'action_type', 'genesis_hash', 'signer_public_key', 'system',
      'offbank_cid_number', 'expires_at', 'login_scope',
    ]);
    expect(result.entries.singleWhere((e) => e.key == 'expires_at').value, contains(' UTC'));
    expect(result.decoded!.fields['login_scope'], '仅查询和准备办理');
    expect(result.decoded!.fields['offbank_cid_number'], system.split('/').last);
    expect(hex(qrSigningBytes(login(system, row['expires_at_ms'] ~/ 1000), accountId: wallet)),
        '0x${row['message_hex']}');
    for (final bad in [login(system, now), login(system, now+610), login(system, now+10, id:'AB'*32),
      login('$system/', now+10), login(system.replaceFirst('0x11','0x22'),now+10),
      login(system.replaceFirst('SFGF','CTZN'),now+10),login('https://offbank.example',now+10)]) {
      expect(service.verifyPayload(bad).canSign, isFalse);
    }
  });
  test('持续授权和单次付款逐字节核对金标，拒绝错动作和非法资金原文', () {
    final doc=jsonDecode(File('../../runtime/genesis/gold/domain.json').readAsStringSync()) as Map;
    const context=ReviewContext(networkByGenesis:_noNetwork,encodeAddress:_unusedAddress);
    expect(QrActions.actionKeyForCode(34), isNull);
    for (final row in [...doc['vectors'],...doc['mandate_vectors'],...doc['payment_vectors']]) {
      if (!['0x27','0x29'].contains(row['op_tag'])) continue;
      final single=row['op_tag']=='0x29';
      final action=single?35:33;
      final text=row['scale_payload_hex'] as String;
      final bytes=Uint8List.fromList([for(var i=0;i<text.length;i+=2) int.parse(text.substring(i,i+2),radix:16)]);
      final key=QrActions.actionKeyForCode(action)!;
      final decoded=PayloadDecoder.decode(hex(bytes),expectedAction:key,context:context)!;
      final chain = _OffbankNetwork();
      final liveBytes = Uint8List.fromList(bytes);
      final deadline = DateTime.now().millisecondsSinceEpoch ~/ 1000 + 240;
      final trailing = single ? 40 : 57;
      final deadlineOffset = bytes.length - trailing - 8;
      ByteData.sublistView(liveBytes).setUint64(deadlineOffset, deadline * 1000 + 123, Endian.little);
      ByteData.sublistView(liveBytes).setUint64(bytes.length - 8, deadline * 1000 + 123 + 86400000, Endian.little);
      final accepted = QrReviewService(context: ReviewContext(
        networkByGenesis: (h) => h == chain.genesisHash ? chain : null,
        encodeAddress: encodeCc58Address,
      )).verifyPayload(SignReviewRequest(action: action, payloadBytes: liveBytes,
          signerAccountId: hex(List.filled(32, 161)), expiresAt: deadline));
      expect(accepted.canSign, isTrue, reason: accepted.rejectReason);
      final keys = accepted.entries.map((e) => e.key).toList();
      expect(keys.toSet(), hasLength(keys.length));
      expect(keys, containsAll(GeneratedQrActionRegistry.requiredFieldsByCode[action]!));
      expect(keys, isNot(contains('citizenpay_expected_signer')));
      expect(keys.last, 'funding_scope');
      expect(accepted.entries.singleWhere((e) => e.key == 'valid_until_ms').value, contains('.123 UTC'));
      if (action == 33) {
        expect(accepted.entries.singleWhere((e) => e.key == 'payer_cid').label, '付款方身份CID号');
        expect(keys.indexOf('recipient_cid_number'), lessThan(keys.indexOf('payer_account_id')));
        expect(keys.indexOf('amount_yuan'), lessThan(keys.indexOf('max_fee_yuan')));
      }
      if (single) {
        expect(decoded.fields['funding_scope'], contains('仅本次付款'));
        expect(decoded.fields['offbank_cid_number'] != decoded.fields['recipient_offbank_cid'], row['name']=='cross_offbank');
        expect(decoded.fields.containsKey('request_id'), isTrue);
        expect(decoded.fields.containsKey('authorization_id'), isFalse);
        final network = _OffbankNetwork();
        final end = DateTime.now().millisecondsSinceEpoch ~/ 1000 + 300;
        final live = Uint8List.fromList(bytes);
        ByteData.sublistView(live).setUint64(live.length-48,end*1000,Endian.little);
        ByteData.sublistView(live).setUint64(live.length-8,end*1000+86400000,Endian.little);
        final service = QrReviewService(context:ReviewContext(
          networkByGenesis:(h)=>h == network.genesisHash ? network : null, encodeAddress:_unusedAddress));
        bool allow(Uint8List raw,int expiry) => service.verifyPayload(SignReviewRequest(
          action:35,payloadBytes:raw,signerAccountId:hex(List.filled(32,161)),expiresAt:expiry)).canSign;
        expect(allow(live,end),isTrue);
        expect(allow(live,end+1),isFalse);
        expect(allow(live,end-400),isFalse);
        expect(allow(Uint8List.fromList(live)..[0]=22,end),isFalse);
        expect(allow(Uint8List.fromList(live)..fillRange(live.length-80,live.length-48,0),end),isFalse);
      } else {
        final scope = decoded.reviewFields['funding_scope'];
        expect(scope, contains('可撤销'));
        expect(scope, contains('每次固定金额'));
        expect(scope, contains('累计上限（含手续费）'));
        expect(scope, contains('有效至'));
        final altered=Uint8List.fromList(bytes)..[deadlineOffset-1]=2;
        expect(PayloadDecoder.decode(hex(altered),expectedAction:key,context:context),isNull);
        expect(decoded.fields['recipient_kind'],row['op_tag']=='0x27' && row['name']=='OP_SIGN_CITIZENPAY_AUTHORIZE'?'机构':'个人');
      }
      final wallet=hex(List.filled(32,161));
      final request=SignReviewRequest(action:action,payloadBytes:bytes,signerAccountId:wallet,expiresAt:1896048300);
      expect(hex(qrSigningBytes(request,accountId:wallet)), '0x${row['message_hex']}');
      expect(()=>qrSigningBytes(request,accountId:hex(List.filled(32,1))),throwsFormatException);
      for (final wrong in [bytes.sublist(0,32),[...bytes,0],bytes.sublist(1)]) {
        expect(PayloadDecoder.decode(hex(wrong),expectedAction:key,context:context),isNull);
      }
      for (final other in [33, 35].where((code) => code != action)) {
        expect(PayloadDecoder.decode(hex(bytes), expectedAction: QrActions.actionKeyForCode(other),
            context: context), isNull);
      }
      // 创世哈希后紧跟付款行 CID。拒绝非法银行和非最短 SCALE 长度。
      final length = bytes[32] >> 2;
      final idStart = deadlineOffset - 32 - (action == 33 ? 1 : 0);
      for (final invalid in <List<int>>[
        Uint8List.fromList(bytes)..[33] = 0,
        [...bytes.take(32), (length << 2) | 1, 0, ...bytes.skip(33)],
        Uint8List.fromList(bytes)..fillRange(idStart, idStart + 32, 0),
        bytes.sublist(0, bytes.length - 1),
          // 编号前依次为本金与费用上限，均为小端 u128。
          Uint8List.fromList(bytes)..fillRange(idStart - 32, idStart - 16, 0),
          Uint8List.fromList(bytes)..fillRange(idStart - 16, idStart, 255),
      ]) {
        expect(PayloadDecoder.decode(hex(invalid), expectedAction: key, context: context),
            isNull, reason: row['name'] as String);
      }
    }
  });
  final context = ReviewContext(
    networkByGenesis: (_) => null,
    encodeAddress: (_, _) => '',
  );
  // 清算行签名长度按 SCALE Compact 编码，超过 255 的值也必须逐字节写入。
  List<int> vec(String text) => [text.length << 2, ...text.codeUnits];
  List<int> le(int value, int width) => List.generate(width, (i) => (value >> (8 * i)) & 0xff);
  final offbank = vec('AH001-SCB0N-202605010-2026');
  final role = vec('OFFBANK_OPERATOR');
  final genesis = List<int>.filled(32, 0x49);
  DecodedPayload? decode(List<int> call) {
    final raw = [...call, 0, 4, 0, 0, ...le(13, 4), ...le(12, 4), ...genesis, ...genesis, 0];
    return PayloadDecoder.decode('0x${raw.map((b) => b.toRadixString(16).padLeft(2, '0')).join()}',
        context: context);
  }

  test('清算登记联署的链、到期时间及签名域与 Runtime 逐字节一致', () {
    final network=_OffbankNetwork();
    final wallet=hex(List.filled(32,1));
    final service=QrReviewService(context:ReviewContext(
      networkByGenesis:(h)=>h==network.genesisHash?network:null,encodeAddress:_unusedAddress));
    SignReviewRequest request(int expiry,int envelope) => SignReviewRequest(action:36,
      signerAccountId:wallet, expiresAt:envelope, payloadBytes:Uint8List.fromList([
        ...List.filled(32,17),19,7,...offbank,...vec('LR'),...List.filled(32,1),
        ...vec('12D3KooW12345678901234567890123456789012345678'),...vec('offbank.example'),216,38,
        0,225,245,5,...List.filled(12,0),...List.filled(32,7),
        for(var i=0;i<8;i++) (expiry>>(8*i))&255,1,0,0,0,...vec('LR'),...vec('CN220-CTZN2-198805200-2026')]));
    expect(hex(qrSigningBytes(request(1900000000,1900000000),accountId:wallet)), '0x1ea8ce7b02b48f9e1fdb8ef8f35361b91e2c0cd4ee7ede4452535d2e9ec642a7');
    final end=DateTime.now().millisecondsSinceEpoch~/1000+300;
    expect(service.verifyPayload(request(end,end)).canSign,isTrue);
    expect(service.verifyPayload(request(end,end+1)).canSign,isFalse);
    expect(service.verifyPayload(request(end-400,end-400)).canSign,isFalse);
  });

  test('清算行端点修改联署的审阅和 Runtime 金标一致', () {
    final network = _OffbankNetwork();
    final payer = hex(List.filled(32, 1));
    final service = QrReviewService(context: ReviewContext(
      networkByGenesis:(h)=>h==network.genesisHash?network:null,encodeAddress:_unusedAddress));
    SignReviewRequest request(int expiry, {int action = 39, int? envelope}) => SignReviewRequest(
      action:action,signerAccountId:payer,expiresAt:envelope??expiry,payloadBytes:Uint8List.fromList([
        ...List.filled(32,17),19,8,...offbank,...vec('LR'),...List.filled(32,1),
        ...vec('12D3KooW12345678901234567890123456789012345678'),...List.filled(32,3),
        ...vec('offbank.example'),...le(9944,2),...vec('new.example'),...le(9443,2),
        ...List.filled(32,7),...le(expiry,8),...le(1,4),...vec('LR'),...vec('CN220-CTZN2-198805200-2026'),
    ]));
    expect(hex(qrSigningBytes(request(1900000000),accountId:payer)),'0x22a9cfb46b63419eed48ae29ececaf170da56a33ff1bc058e9718a3dd00abc65');
    final end = DateTime.now().millisecondsSinceEpoch ~/ 1000 + 300;
    final result = service.verifyPayload(request(end));
    expect(result.canSign,isTrue,reason:result.rejectReason);
    expect(result.decoded?.fields['actor_cid_number'],'AH001-SCB0N-202605010-2026');
    expect(result.decoded?.fields['rpc_domain'],'offbank.example');
    expect(result.decoded?.fields['new_domain'],'new.example');
    expect(result.decoded?.fields['new_port'],'9443');
    expect(service.verifyPayload(request(end,action:36)).canSign,isFalse);
    expect(service.verifyPayload(request(end,envelope:end+1)).canSign,isFalse);
    expect(service.verifyPayload(request(end-400)).canSign,isFalse);
  });

  test('清算注销联署原文及全额归主账户金标，禁止替换收款人和复用登记签名',(){
    final network=_OffbankNetwork();
    final service=QrReviewService(context:ReviewContext(networkByGenesis:(h)=>h==network.genesisHash?network:null,encodeAddress:_unusedAddress));
    final payer=hex(List.filled(32,1));
    final cid=vec('GD001-SFGF0-123456789-2026');
    final source=[183, 117, 111, 93, 148, 238, 103, 158, 243, 199, 76, 229, 120, 245, 68, 230, 150, 54, 37, 113, 224, 137, 10, 156, 213, 26, 180, 80, 212, 233, 138, 153];
    final main=[230, 183, 201, 71, 199, 162, 15, 158, 25, 45, 237, 121, 40, 231, 146, 207, 90, 128, 155, 136, 191, 174, 66, 122, 82, 98, 138, 218, 192, 17, 127, 201];
    List<int> value(int v,int size)=>[for(var i=0;i<size;i++)(v>>(i*8))&255];
    SignReviewRequest request(int expiry,{int action=37,bool swap=false})=>SignReviewRequest(
      action:action,signerAccountId:payer,expiresAt:expiry,payloadBytes:Uint8List.fromList([
        ...List.filled(32,17),19,9,...cid,...vec('LR'),...List.filled(32,1),
        ...vec('12D3KooW12345678901234567890123456789012345678'),...vec('offbank.example'),216,38,
        ...List.filled(32,3),...source,...(swap?List.filled(32,5):main),...value(99999991,16),
        ...List.filled(32,7),...value(expiry,8),1,0,0,0,...vec('LR'),...vec('CN220-CTZN2-198805200-2026')]));
    expect(hex(qrSigningBytes(request(1900000000),accountId:payer)),'0xfb0ba12e523b23e3462476c9f3934d4ebad51d0c4934546a0b9ef532ffed91eb');
    final end=DateTime.now().millisecondsSinceEpoch~/1000+300;
    final result=service.verifyPayload(request(end));
    expect(result.canSign,isTrue,reason:result.rejectReason);
    expect(result.decoded?.fields['recipient_account_id'],hex(main));
    expect(service.verifyPayload(request(end,swap:true)).canSign,isFalse);
    expect(service.verifyPayload(request(end,action:36)).canSign,isFalse);
    expect(service.verifyPayload(request(end-400)).canSign,isFalse);
    List<int> seat(int id)=>[...vec('SYSTEM_ADINISTRATOR'),...List.filled(32,id),1,1,...List.filled(64,7)];
    DecodedPayload? read(List<int> call)=>PayloadDecoder.decode(hex([...call,0,4,0,0,...le(13,4),...le(12,4),...genesis,...genesis,0]),
      context:context.withNetwork(network));
    final old=[19,9,...cid,...vec('SYSTEM_ADINISTRATOR')];
    final call=[...old,...value(99999991,16),...List.filled(32,7),...value(end,8),8,...seat(1),...seat(2)];
    expect(read(old),isNull);
    expect(read(call)?.fields['recipient_account_id'],hex(main));
    expect(read([...call,0]),isNull);
    for(final action in [0,1]){
      final withdraw=[17,action,if(action==1)...le(7,16),5,...List.filled(32,3),...cid,...source,...main,...le(100,16),0];
      expect(read(withdraw)?.summary,contains('清算行经营提款'));
      expect(read([...withdraw,1]),isNull);
      expect(read([...withdraw]..[withdraw.length-81]^=1),isNull);
    }
  });

  test('清算注册必须完整展示注资并拒绝缺席及截断', () {
    List<int> seat(String role, int wallet) => [...vec(role),...List.filled(32,wallet),1,1,...List.filled(64,7)];
    final prefix = [19,7,...offbank,...vec('LR'),...vec('12D3KooW12345678901234567890123456789012345678'),
      ...vec('offbank.example'),216,38];
    final tail = [...List.filled(32,1),...le(90,8),8,...seat('LR',1),...seat('SYSTEM_ADINISTRATOR',2)];
    final call = [...prefix,0,225,245,5,...List.filled(12,0),...tail];
    expect(decode(call)?.action,'register_offbank');
    expect(decode([...prefix,255,224,245,5,...List.filled(12,0),...tail]),isNull);
    expect(decode(call.sublist(0,call.length-1)),isNull);
    expect(decode(prefix),isNull);
  });

  test('零钱包开户、充值、提现及销户严格核对字段边界', () {
    List<int> approval(int fee, [int size = 64]) => [
      ...le(2, 8), ...le(3, 8), ...le(fee, 16), ...le(90, 4), ...role,
      ...List.filled(32, 7),
      if (fee == 0) 0 else ...[4, ...genesis, ...le(100, 16), ...le(fee, 16)],
      ...le(size * 4 + 1, 2), ...List.filled(size, 8),
    ];
    for (final row in [
      ([19, 0, ...offbank, ...le(0, 16)], 'open_offbank'),
      ([19, 0, ...offbank, ...le(100, 16)], 'open_offbank'),
      ([19, 1, ...offbank, ...le(100, 16)], 'deposit_offbank'),
      ([19, 2, ...offbank, ...le(100, 16), ...approval(1)], 'withdraw_offbank'),
      ([19, 3, ...offbank, ...approval(0)], 'close_offbank'),
    ]) {
      final review = decode(row.$1);
      expect(review?.action, row.$2);
      expect(review?.fields['offbank_cid_number'], 'AH001-SCB0N-202605010-2026');
      if (row.$1[1] >= 2) {
        expect(review?.fields['withdraw_id'], '3');
        expect(review?.fields['approval_height'], '90');
        final result = QrReviewService(context: context).verifyPayload(SignReviewRequest(
          action: (19 << 8) | row.$1[1], signerAccountId: hex(genesis), expiresAt: 1900000000,
          payloadBytes: Uint8List.fromList([...row.$1, ...transfer().sublist(51)]),
        ));
        expect(result.canSign, isTrue, reason: result.rejectReason);
        expect(result.entries.singleWhere((e) => e.key == 'approval_height').value, '90');
        if (row.$1[1] == 2) {
          expect(review?.fields['allocation_count'], '1');
        }
      }
      expect(decode([...row.$1, 255]), isNull);
      expect(decode(row.$1.sublist(0, row.$1.length - 1)), isNull);
    }
    for (final size in [63, 64, 65, 3309, 5260, 5261, 5262]) {
      final valid = size == 64 || size == 5261;
      expect(decode([19, 2, ...offbank, ...le(100, 16), ...approval(1, size)]) != null, valid);
      expect(decode([19, 3, ...offbank, ...approval(0, size)]) != null, valid);
    }
    expect(decode([19, 1, ...offbank, ...le(0, 16)]), isNull);
    expect(decode([19, 3, ...offbank, ...approval(1)]), isNull);
    expect(decode([19, 6, ...le(35, 4)]), isNull);
  });

  test('撤销资金授权审阅核对银行和授权号', () {
    final bank = vec('GD001-SFGF0-123456789-2026');
    final id = List<int>.filled(32, 9);
    final call = [19, 10, ...bank, ...genesis, ...id];
    final raw = PayloadDecoder.decode(hex(call), expectedAction: 'revoke_offbank', context: context);
    expect(raw?.fields['authorization_id'], hex(id));
    expect(decode(call)?.action, 'revoke_offbank');
    expect(decode([...call, 255]), isNull);
    expect(decode([19, 10, ...bank, ...genesis, ...List<int>.filled(32, 0)]), isNull);
  });

  List<int> userProof(int amount, int fee) {
    final cid = vec('GD001-SFGF0-123456789-2026');
    final payload = [ ...genesis, ...cid, ...genesis, ...cid, ...List<int>.filled(32, 8),
      ...le(amount, 16), ...le(fee, 16), ...genesis, ...le(1896048300000, 8), ...genesis, ...le(1896134700000, 8) ];
    return [4, ...genesis, 0, ...le(payload.length * 4 + 1, 2), ...payload,
      1, 1, ...List<int>.filled(64, 7), 4, ...genesis, ...le(amount, 16), ...le(fee, 16)];
  }

  test('结算按项审阅并拒绝重复地址、错误签名长度和尾随数据', () {
    final header = [19, 4, ...offbank, ...role, ...genesis, ...le(1, 8), ...genesis];
    final item = [1, ...vec('CN220-CTZN2-198805200-2026'), ...genesis, ...le(100, 16), ...le(2, 16)];
    final row = [...genesis, ...le(100, 16), ...le(2, 16)];
    final allocations = [4, ...row];
    final signature = [1, 1, ...List.filled(64, 7)];
    for (final size in [64, 65, 3309, 5260, 5261, 5262]) {
      final data = [...header, 4, ...item, ...allocations, ...userProof(100, 2), ...le(size * 4 + 1, 2), ...List.filled(size, 7)];
      expect(decode(data) != null, size == 64 || size == 5261);
    }
    final call = [...header, 4, ...item, ...allocations, ...userProof(100, 2), ...signature];
    expect(decode(call)?.fields['batch_items'], contains('CN220-CTZN2-198805200-2026'));
    expect(decode([...header, 8, ...item, ...item, ...allocations, ...userProof(100, 2), ...signature]), isNull);
    expect(decode([...header, 4, ...item, 8, ...row, ...row, ...userProof(100, 2), ...signature]), isNull);
    final wrongAmount = [...allocations]..[33] = 99;
    expect(decode([...header, 4, ...item, ...wrongAmount, ...userProof(100, 2), ...signature]), isNull);
    expect(decode([...header, 4, ...item, 0]), isNull);
    expect(decode([...call, 255]), isNull);
  });

  test('19:4 纯手续费只允许本行 0x07 地址、正费用和已知网络', () {
    final cid = vec('GD001-SFGF0-123456789-2026');
    final address = [183, 117, 111, 93, 148, 238, 103, 158, 243, 199, 76, 229, 120, 245, 68, 230, 150, 54, 37, 113, 224, 137, 10, 156, 213, 26, 180, 80, 212, 233, 138, 153];
    final oldPay = [171, 130, 76, 91, 118, 82, 132, 201, 225, 175, 141, 66, 228, 81, 39, 141, 89, 97, 80, 88, 168, 88, 102, 145, 124, 204, 218, 249, 86, 184, 213, 202];
    final header = [19,4,...cid,...role,...genesis,...le(1,8),...genesis,4];
    List<int> build(int kind,List<int> target,List<int> wallet,int fee) => [
      ...header,kind,...target,...wallet,...le(0,16),...le(fee,16),
      4,...genesis,...le(0,16),...le(fee,16),...userProof(100, fee),1,1,...List.filled(64,7)
    ];
    DecodedPayload? read(List<int> call) {
      final raw = [...call,0,4,0,0,...le(13,4),...le(12,4),...genesis,...genesis,0];
      return PayloadDecoder.decode(hex(raw),context:context.withNetwork(_OffbankNetwork()));
    }
    final good=build(0,cid,address,10);
    expect(read(good)?.fields['batch_items'],contains('本行纯手续费'));
    expect(decode(good),isNull);
    final selfTransfer=List<int>.from(good)..[header.length+1+cid.length+32]=1;
    for (final bad in [selfTransfer,build(0,cid,oldPay,10),build(0,cid,[29, 141, 107, 117, 83, 123, 15, 231, 230, 124, 243, 248, 16, 178, 181, 80, 181, 243, 214, 99, 224, 21, 202, 39, 23, 3, 17, 151, 115, 8, 238, 18],10),build(0,cid,address,0),build(1,cid,address,10),
      build(2,cid,address,10),build(0,offbank,address,10),build(0,cid,genesis,10)]) {
      expect(read(bad),isNull);
    }
  });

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
      expect(action, 'citizenpay_once');
      expect(decoded?.fields['recipient_cid_number'], row['recipient_cid']);
      expect(
        PayloadDecoder.decode(
          payload + 'ff' + suffix,
          expectedAction: action,
          context: context,
        ),
        isNull,
      );
      const accountOffset = 2 + 2 * 2;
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
