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
  for (final candidate in [false, true]) {
    final action = candidate
        ? 'upgrade_to_candidate_identity'
        : 'register_voting_identity';
    test('$action reviews both sr25519 and ML-DSA registration signatures', () {
      final prefix = [
        10,
        if (candidate) 1 else 0,
        ...text('ZS001-FRG07-249474503-2026'),
        ...text('REGISTRAR'),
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
      for (final size in [64, 5261]) {
        final call = [
          ...prefix,
          ...compact(size),
          ...List<int>.filled(size, 0xaa),
        ];
        final decoded = PayloadDecoder.decode(
          hex(call),
          expectedAction: action,
          context: context,
        );
        expect(decoded?.fields['citizen_signature_len'], '$size');
        expect(
          PayloadDecoder.decode(
            hex(call.sublist(0, call.length - 1)),
            expectedAction: action,
            context: context,
          ),
          isNull,
        );
      }
    });
  }
}
