import 'dart:convert';
import 'dart:typed_data';

import 'package:citizen_protocol/review.dart';
import 'package:flutter_test/flutter_test.dart';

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

ReviewNetwork? noNetwork(String? _) => null;
String unusedAddress(List<int> _, int __) => '';

void main() {
  const context = ReviewContext(
    networkByGenesis: noNetwork,
    encodeAddress: unusedAddress,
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
