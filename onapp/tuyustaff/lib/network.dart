// 配对先验证主机域名和证书。员工票据只保存在进程内。
import 'dart:convert';
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:path_provider/path_provider.dart';

import 'session.dart';

String requestId() {
  final random = Random.secure();
  final bytes = List<int>.generate(16, (_) => random.nextInt(256));
  bytes[6] = (bytes[6] & 15) | 64;
  bytes[8] = (bytes[8] & 63) | 128;
  return bytes.map((v) => v.toRadixString(16).padLeft(2, '0')).join();
}

Map<String, Object?> object(Object? value) {
  if (value is Map<String, Object?>) return value;
  throw const FormatException('主机回执无效');
}

Uri hostUrl(Object? raw) {
  final url = Uri.parse(raw as String);
  if (url.scheme != 'https' ||
      url.host.isEmpty ||
      url.userInfo.isNotEmpty ||
      (url.path.isNotEmpty && url.path != '/') ||
      url.hasFragment ||
      url.hasQuery) {
    throw const FormatException('主机地址无效');
  }
  return url;
}

final class StaffPairing {
  const StaffPairing(
    this.origin,
    this.moduleId,
    this.institutionCid,
    this.grantId,
    this.inviteCode,
  );
  factory StaffPairing.decode(String raw) {
    if (raw.length > 4096) throw const FormatException('配对码过长');
    final data = object(jsonDecode(raw));
    final code = data['inviteCode'] as String;
    final grant = data['grantId'] as String;
    if (!RegExp(r'^[0-9a-f]{64}$').hasMatch(code) ||
        !RegExp(r'^[0-9a-f]{32}$').hasMatch(grant)) {
      throw const FormatException('配对码无效');
    }
    return StaffPairing(
      hostUrl(data['origin']),
      data['moduleId'] as String,
      data['institutionCid'] as String,
      grant,
      code,
    );
  }

  final Uri origin;
  final String moduleId, institutionCid, grantId, inviteCode;
}

final class StaffDevice {
  const StaffDevice(
    this.origin,
    this.moduleId,
    this.institutionCid,
    this.grantId,
    this.deviceId,
    this.fingerprint,
  );
  final Uri origin;
  final String moduleId, institutionCid, grantId, deviceId, fingerprint;

  String signingMessage(Map<String, Object?> challenge, String accountId) {
    final request = challenge['requestId'] as String;
    final expires = challenge['expiresAt'] as int;
    final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    if (challenge['accountId'] != accountId ||
        !RegExp(r'^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$').hasMatch(request) ||
        expires <= now || expires > now + 180) {
      throw const FormatException('员工签名请求已过期或与钱包不符');
    }
    return ['TUYUSTAFF', '1', origin.origin, moduleId, institutionCid,
      grantId, deviceId, request, expires, accountId].join('|');
  }

  static Future<File> file() async =>
      File('${(await getApplicationSupportDirectory()).path}/staff.json');

  static Future<StaffDevice?> load() async {
    final path = await file();
    if (!await path.exists()) return null;
    final data = object(jsonDecode(await path.readAsString()));
    return StaffDevice(
      hostUrl(data['origin']),
      data['moduleId'] as String,
      data['institutionCid'] as String,
      data['grantId'] as String,
      data['deviceId'] as String,
      data['certificateSha256'] as String,
    );
  }

  // 本机只记可公开的配对资料，邀请码、密码和票据由调用进程临时持有。
  Future<void> save() async {
    final path = await file();
    final temporary = File('${path.path}.${requestId()}');
    try {
      await temporary.writeAsString(
        jsonEncode({
          'origin': origin.origin,
          'moduleId': moduleId,
          'institutionCid': institutionCid,
          'grantId': grantId,
          'deviceId': deviceId,
          'certificateSha256': fingerprint,
        }),
        flush: true,
      );
      await temporary.rename(path.path);
    } finally {
      if (await temporary.exists()) await temporary.delete();
    }
  }
}

String certificateFingerprint(X509Certificate? certificate) {
  if (certificate == null) throw const HandshakeException('主机未出示证书');
  return sha256.convert(certificate.der).toString();
}

Future<String> verifyStaffHost(Uri origin) async {
  final client = HttpClient()..connectionTimeout = const Duration(seconds: 5);
  client.findProxy = (_) => 'DIRECT';
  try {
    return await (() async {
      final request = await client.getUrl(
        origin.replace(path: '/api/onapp/health'),
      );
      request.followRedirects = false;
      final response = await request.close();
      if (response.statusCode != 204) throw const HttpException('应用主机未就绪');
      final fingerprint = certificateFingerprint(response.certificate);
      await response.drain<void>();
      return fingerprint;
    })().timeout(const Duration(seconds: 8));
  } finally {
    client.close(force: true);
  }
}

final class StaffTransport implements EmployeeHttpTransport {
  StaffTransport(this.device)
    : _client = HttpClient(context: SecurityContext(withTrustedRoots: false)) {
    if (!RegExp(r'^[a-f0-9]{64}$').hasMatch(device.fingerprint)) {
      throw const FormatException('证书指纹无效');
    }
    _client.findProxy = (_) => 'DIRECT';
    _client.connectionTimeout = const Duration(seconds: 5);
    // 首次配对已经用系统信任根验证域名。后续在握手中核对原证书。
    _client.badCertificateCallback = (cert, host, port) {
      final time = DateTime.now();
      return host == device.origin.host &&
          port == device.origin.port &&
          certificateFingerprint(cert) == device.fingerprint &&
          !time.isBefore(cert.startValidity) &&
          time.isBefore(cert.endValidity);
    };
  }

  final StaffDevice device;
  final HttpClient _client;
  final _pending = <String, String>{};
  String? _token;

  Map<String, Object?> get identity => {
    'institutionCid': device.institutionCid,
    'grantId': device.grantId,
    'deviceId': device.deviceId,
  };

  Future<Map<String, Object?>> begin(String wallet, String? invite) async =>
      _expect(
        await _post('challenge', {
          ...identity,
          'walletCode': wallet,
          'inviteCode': ?invite,
        }),
      );

  Future<Map<String, Object?>> login(
    String request,
    String signature,
    String password,
  ) async {
    final receipt = _expect(
      await _post('session', {
        ...identity,
        'requestId': request,
        'signature': signature,
        'password': password,
      }),
    );
    _token = receipt['token'] as String;
    return receipt;
  }

  Map<String, Object?> _expect(EmployeeHttpResponse response) {
    final result = object(response.jsonBody);
    if (!response.isSuccess) {
      throw HttpException(result['message'] as String? ?? '员工请求失败');
    }
    return result;
  }

  @override
  Future<EmployeeHttpResponse> send(
    EmployeeBusinessModule module,
    String endpoint, {
    String method = 'GET',
    Map<String, String> headers = const {},
    Map<String, String> queryParameters = const {},
    String? body,
  }) async {
    if (module.id != device.moduleId || _token == null) {
      throw StateError('员工会话未启用该应用');
    }
    final payload = {
      'path': endpoint,
      'method': method,
      'query': queryParameters,
      'body': body == null ? null : jsonDecode(body),
    };
    final mutating =
        method == 'POST' && endpoint != '/api/method/frappe.client.get_list';
    final key = jsonEncode(payload);
    final id = mutating ? _pending.putIfAbsent(key, requestId) : null;
    final response = await _post('call', payload, id: id);
    if (mutating &&
        response.statusCode < 500 &&
        response.statusCode != 409 &&
        response.statusCode != 401) {
      _pending.remove(key);
    }
    return response;
  }

  Future<EmployeeHttpResponse> _post(
    String endpoint,
    Map<String, Object?> payload, {
    String? id,
  }) async {
    return (() async {
      final req = await _client.postUrl(
        device.origin.replace(path: '/api/staff/$endpoint'),
      );
      req.followRedirects = false;
      req.headers.contentType = ContentType.json;
      final token = _token;
      if (token != null) {
        req.headers.set(HttpHeaders.authorizationHeader, 'Bearer $token');
        req.headers.set('x-staff-institution', device.institutionCid);
      }
      if (id != null) req.headers.set('idempotency-key', id);
      req.write(jsonEncode(payload));
      final res = await req.close();
      if (certificateFingerprint(res.certificate) != device.fingerprint) {
        throw const HandshakeException('应用主机证书已变更');
      }
      if (res.statusCode >= 300 && res.statusCode < 400) {
        throw const HttpException('应用主机返回了跳转');
      }
      final bytes = BytesBuilder(copy: false);
      await for (final chunk in res) {
        if (bytes.length + chunk.length > 8 * 1024 * 1024) {
          throw const FormatException('应用主机回执过大');
        }
        bytes.add(chunk);
      }
      return EmployeeHttpResponse(
        statusCode: res.statusCode,
        headers: const {},
        body: utf8.decode(bytes.takeBytes()),
      );
    })().timeout(const Duration(seconds: 85));
  }

  Future<void> logout() async {
    if (_token != null) await _post('logout', {});
  }

  @override
  void close() {
    _token = null;
    _pending.clear();
    _client.close(force: true);
  }
}
