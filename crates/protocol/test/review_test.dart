// 审阅通过、拒签、边界和签名域回归。 / Review approval, rejection, boundaries, and signing domains.
import 'dart:convert';
import 'dart:typed_data';
import 'package:citizen_protocol/review.dart';
import 'package:flutter_test/flutter_test.dart';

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

void main() {
  final context = ReviewContext(
    networkByGenesis: (_) => null,
    encodeAddress: (_, _) => throw StateError('No registered prefix'),
  );
  final service = QrReviewService(context: context);
  final account = '0x${'01' * 32}';
  test('机构逐笔签名审阅完整付款对象和大整数请求号', () {
    final cid = utf8.encode('ZS001-FRG07-249474503-2026');
    final payload = Uint8List.fromList([
      17, 3,
      ...List.filled(15, 0), 128, // 2^127
      0, cid.length << 2, ...cid, // 普通支付
      ...List.filled(32, 1), ...List.filled(32, 2),
      100, ...List.filled(15, 0),
      0, // 无备注
      ...transfer().sublist(51),
    ]);
    final result = service.verifyPayload(SignReviewRequest(
      action: 0x1103, payloadBytes: payload, signerAccountId: account,
      expiresAt: DateTime.now().millisecondsSinceEpoch ~/ 1000 + 60,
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
    final expiry = DateTime.now().millisecondsSinceEpoch ~/ 1000 + 60;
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
    expiresAt: DateTime.now().millisecondsSinceEpoch ~/ 1000 + 120,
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
  test('登录与域签名输入固定，公共包不依赖密钥或轻节点', () {
    final input = request(
      action: QrActions.login,
      payload: Uint8List.fromList(utf8.encode('onchina')),
    );
    expect(service.verifyPayload(input, accountId: account).canSign, isTrue);
    expect(
      utf8.decode(qrSigningBytes(input, accountId: account)),
      'QR_V1|2|shared-review-test|onchina|${input.expiresAt}|${account.substring(2)}',
    );
    expect(
      () => qrSigningBytes(input, accountId: '0x${'03' * 32}'),
      throwsFormatException,
    );
  });
}
