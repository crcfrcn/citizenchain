// 四端共用员工入口。公民 SDK 管理钱包，机构主机管理本机构业务记录。
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:citizen_sdk/citizen_sdk.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

import 'camera.dart';
import 'factory/page.dart';
import 'hotel/page.dart';
import 'local/locale.dart';
import 'network.dart';
import 'food/page.dart';
import 'scanner.dart';
import 'session.dart';
import 'ticket/page.dart';
import 'tour/page.dart';
import 'wallet.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  if (!(Platform.isIOS ||
      Platform.isAndroid ||
      Platform.isMacOS ||
      Platform.isWindows)) {
    throw UnsupportedError('途遇员工只支持 iOS、Android、macOS 和 Windows');
  }
  runApp(const StaffApp());
}

class StaffApp extends StatefulWidget {
  const StaffApp({super.key});
  @override
  State<StaffApp> createState() => _StaffAppState();
}

class _StaffAppState extends State<StaffApp> {
  final navigator = GlobalKey<NavigatorState>();
  CitizenSdk? _sdk;
  bool _starting = true;

  @override
  void initState() {
    super.initState();
    unawaited(_open());
  }

  Future<void> _open() async {
    setState(() => _starting = true);
    CitizenSdk? sdk;
    try {
      sdk = await CitizenSdk.open(
        credentialProvider: (challenge) {
          final context = navigator.currentContext;
          return context == null
              ? Future<Uint8List?>.value()
              : requestWalletCredential(context, challenge);
        },
      );
      await sdk.start();
      if (!mounted) {
        await _close(sdk);
        return;
      }
      setState(() => _sdk = sdk);
    } on Object {
      if (sdk != null) await _close(sdk);
    } finally {
      if (mounted) setState(() => _starting = false);
    }
  }

  Future<void> _close(CitizenSdk sdk) async {
    try {
      await sdk.stop();
    } finally {
      await sdk.close();
    }
  }

  @override
  void dispose() {
    final sdk = _sdk;
    if (sdk != null) unawaited(_close(sdk));
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => MaterialApp(
    title: '途遇员工',
    navigatorKey: navigator,
    supportedLocales: AppLocalizations.supportedLocales,
    localizationsDelegates: const [
      AppLocalizations.delegate,
      GlobalMaterialLocalizations.delegate,
      GlobalWidgetsLocalizations.delegate,
      GlobalCupertinoLocalizations.delegate,
    ],
    theme: ThemeData(
      colorScheme: ColorScheme.fromSeed(seedColor: const Color(0xff146c72)),
    ),
    home: _sdk != null
        ? _StaffHome(sdk: _sdk!)
        : Scaffold(
            appBar: AppBar(title: const Text('途遇员工')),
            body: Center(
              child: _starting
                  ? const CircularProgressIndicator()
                  : FilledButton(
                      onPressed: () => unawaited(_open()),
                      child: const Text('重新连接公民 SDK'),
                    ),
            ),
          ),
  );
}

class _StaffHome extends StatefulWidget {
  const _StaffHome({required this.sdk});
  final CitizenSdk sdk;
  @override
  State<_StaffHome> createState() => _StaffHomeState();
}

class _StaffHomeState extends State<_StaffHome> {
  final _code = TextEditingController();
  final _password = TextEditingController();
  final _cancelWallet = Completer<void>();
  StaffDevice? _device;
  StaffTransport? _transport;
  EmployeeSession? _active;
  List<EmployeeBusinessModule> _modules = [];
  bool _busy = false;
  bool _newPairing = false;
  String _error = '', _identity = '';

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    try {
      final value = await StaffDevice.load();
      if (mounted && !_busy) setState(() => _device = value);
    } on Object {
      if (mounted) setState(() => _error = '无法读取原配对，请重新配对。');
    }
  }

  QrScanner get _qrScanner => Platform.isIOS || Platform.isAndroid
      ? const MobileQrScanner()
      : const DesktopQrScanner();

  Future<void> _scan() async {
    final code = await _qrScanner.scan(
      context,
      title: '扫描配对码',
      instruction: '扫描机构主机出示的途遇员工配对码',
      unavailableMessage: '无法使用摄像头，请粘贴配对码。',
      cancelLabel: '取消',
    );
    if (code != null && mounted) _code.text = code;
  }

  Future<CitizenWalletStateAccount> _wallet() async {
    var state = await widget.sdk.getWalletState().result;
    if (!walletReady(state)) {
      if (!mounted) throw StateError('页面已关闭');
      final action = await showDialog<WalletAction>(
        context: context,
        builder: (context) => AlertDialog(
          title: const Text('连接公民钱包'),
          actions: [
            TextButton(
              onPressed: () =>
                  Navigator.pop(context, WalletAction.importWallet),
              child: const Text('导入'),
            ),
            FilledButton(
              onPressed: () => Navigator.pop(context, WalletAction.create),
              child: const Text('创建'),
            ),
          ],
        ),
      );
      if (!mounted ||
          action == null ||
          !await showWalletDialog(
            context,
            widget.sdk,
            action,
            _cancelWallet.future,
          )) {
        throw StateError('请先连接公民钱包');
      }
      state = await widget.sdk.getWalletState().result;
    }
    final account = state.activeWalletAccount ?? state.defaultAccount;
    if (account == null) throw StateError('没有可用的公民账户');
    return account;
  }

  Future<void> _connect() async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = '';
    });
    StaffTransport? transport;
    try {
      final account = await _wallet();
      final wallet = await widget.sdk.encodeAccountId(account.accountId);
      String? code;
      var device = _newPairing ? null : _device;
      if (device == null) {
        final pairing = StaffPairing.decode(_code.text.trim());
        final fingerprint = await verifyStaffHost(pairing.origin);
        device = StaffDevice(
          pairing.origin,
          pairing.moduleId,
          pairing.institutionCid,
          pairing.grantId,
          requestId(),
          fingerprint,
        );
        code = pairing.inviteCode;
      }
      transport = StaffTransport(device);
      final request = await transport.begin(wallet, code);
      final message = device.signingMessage(request, account.accountId);
      final signature = await widget.sdk.sign(
        accountId: account.accountId, payload: Uint8List.fromList(utf8.encode(message)),
      ).result;
      final wire = '0x${signature.bytes.map((byte) => byte.toRadixString(16).padLeft(2, '0')).join()}';
      final receipt = await transport.login(request['requestId'] as String, wire, _password.text);
      final enabled = (receipt['modules'] as List).cast<String>();
      final modules = EmployeeBusinessModule.available.where((module) => enabled.contains(module.id)).toList();
      if (modules.isEmpty) throw StateError('主机尚未为员工开通应用');
      await device.save();
      if (!mounted) return;
      final connection = transport;
      setState(() {
        _identity = receipt['identity'] as String;
        _device = device;
        _transport = connection;
        _modules = modules;
        _newPairing = false;
        _active = modules.length == 1 ? _session(modules.single, connection) : null;
      });
      transport = null;
      _code.clear();
      _password.clear();
    } on Object catch (error) {
      if (mounted) {
        setState(
          () => _error = error is HttpException
              ? error.message
              : '无法连接员工会话，请检查配对码、钱包、证书或餐饮员工密码。',
        );
      }
    } finally {
      transport?.close();
      if (mounted) setState(() => _busy = false);
    }
  }

  EmployeeSession _session(
    EmployeeBusinessModule module,
    StaffTransport transport,
  ) => EmployeeSession(
    module: module,
    identity: _identity,
    transport: transport,
    logout: (_, _) => transport.logout(),
  );

  Future<void> _signOut() async {
    try {
      await _active?.signOut();
    } finally {
      _transport?.close();
      if (mounted) {
        setState(() {
          _active = null;
          _transport = null;
          _modules = [];
        });
      }
    }
  }

  @override
  void dispose() {
    _cancelWallet.complete();
    _active?.dispose();
    _transport?.close();
    _code.dispose();
    _password.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final session = _active;
    if (session?.module == EmployeeBusinessModule.food) {
      return FoodPage(
        key: ValueKey(session),
        session: session!,
        onSignOut: _signOut,
      );
    }
    if (session?.module == EmployeeBusinessModule.hotel) {
      return HotelPage(key: ValueKey(session), session: session!, onSignOut: _signOut);
    }
    if (session?.module == EmployeeBusinessModule.ticket) {
      return TicketPage(
        key: ValueKey(session),
        session: session!,
        scanner: _qrScanner,
        onSignOut: _signOut,
      );
    }
    if (session?.module == EmployeeBusinessModule.tour) {
      return TourOperationsPage(
        key: ValueKey(session),
        session: session!,
        onSignOut: _signOut,
      );
    }
    if (session?.module == EmployeeBusinessModule.factory) {
      return FactoryPage(
        key: ValueKey(session),
        session: session!,
        onSignOut: _signOut,
      );
    }
    final transport = _transport;
    if (transport != null) {
      return Scaffold(
        appBar: AppBar(title: const Text('途遇员工')),
        body: ListView(
          children: _modules
              .map(
                (module) => ListTile(
                  title: Text(module.title.primary(context)),
                  onTap: () => setState(() {
                    _active = _session(module, transport);
                  }),
                ),
              )
              .toList(),
        ),
      );
    }
    final needsCode = _device == null || _newPairing;
    return Scaffold(
      appBar: AppBar(title: const Text('途遇员工')),
      body: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 480),
          child: ListView(
            shrinkWrap: true,
            padding: const EdgeInsets.all(24),
            children: [
              if (needsCode) ...[
                TextField(
                  controller: _code,
                  enabled: !_busy,
                  decoration: const InputDecoration(labelText: '主机配对码'),
                ),
                OutlinedButton(
                  onPressed: _busy ? null : () => unawaited(_scan()),
                  child: const Text('扫描配对码'),
                ),
              ] else ...[
                Text(_device!.origin.origin),
                Text(_device!.institutionCid),
                TextButton(
                  onPressed: _busy
                      ? null
                      : () => setState(() => _newPairing = true),
                  child: const Text('重新配对'),
                ),
              ],
              TextField(
                controller: _password,
                obscureText: true,
                enabled: !_busy,
                decoration: const InputDecoration(labelText: '餐饮员工密码'),
                onSubmitted: (_) {
                  if (!_busy) unawaited(_connect());
                },
              ),
              const SizedBox(height: 16),
              FilledButton(
                onPressed: _busy ? null : () => unawaited(_connect()),
                child: Text(needsCode ? '配对并登录' : '登录'),
              ),
              if (_busy) const LinearProgressIndicator(),
              if (_error.isNotEmpty)
                Text(
                  _error,
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                ),
            ],
          ),
        ),
      ),
    );
  }
}
