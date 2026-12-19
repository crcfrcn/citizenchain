// 使用移动设备相机扫描二维码并返回原始内容。 / Scan QR codes with the mobile device camera and return their original contents.

import 'package:flutter/material.dart';

import 'dart:async';
import 'dart:io';
import 'dart:isolate';
import 'dart:typed_data';

import 'package:camera/camera.dart';
import 'package:citizen_sdk/citizen_sdk.dart';
import 'package:tuyustaff/scanner.dart';

/// iOS and Android scanner. QR values stay in the current App process.
final class MobileQrScanner implements QrScanner {
  const MobileQrScanner();

  @override
  Future<String?> scan(
    BuildContext context, {
    required String title,
    required String instruction,
    required String unavailableMessage,
    required String cancelLabel,
  }) => Navigator.of(context).push<String>(
    MaterialPageRoute(
      fullscreenDialog: true,
      builder: (_) => _MobileScannerPage(
        title: title,
        instruction: instruction,
        unavailableMessage: unavailableMessage,
        cancelLabel: cancelLabel,
      ),
    ),
  );
}

final class _MobileScannerPage extends StatefulWidget {
  const _MobileScannerPage({
    required this.title,
    required this.instruction,
    required this.unavailableMessage,
    required this.cancelLabel,
  });

  final String title;
  final String instruction;
  final String unavailableMessage;
  final String cancelLabel;

  @override
  State<_MobileScannerPage> createState() => _MobileScannerPageState();
}

final class _MobileScannerPageState extends State<_MobileScannerPage>
    with WidgetsBindingObserver {
  CameraController? _controller;
  Future<void> _pending = Future.value();
  bool _resolved = false, _failed = false, _decoding = false, _paused = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    unawaited(_start());
  }

  Future<void> _start() =>
      _pending = _pending.catchError((Object _) {}).then((_) async {
        if (!mounted || _resolved || _paused || _controller != null) {
          return;
        }
        try {
          await _open();
        } on Object {
          if (mounted) setState(() => _failed = true);
        }
      });

  Future<void> _open() async {
    final devices = await availableCameras();
    if (!mounted || _paused) return;
    if (devices.isEmpty) {
      setState(() => _failed = true);
      return;
    }
    final device = devices.firstWhere(
      (item) => item.lensDirection == CameraLensDirection.back,
      orElse: () => devices.first,
    );
    final camera = CameraController(
      device,
      ResolutionPreset.high,
      enableAudio: false,
      imageFormatGroup: Platform.isIOS
          ? ImageFormatGroup.bgra8888
          : ImageFormatGroup.yuv420,
    );
    try {
      await camera.initialize();
      if (!mounted || _paused) {
        await camera.dispose();
        return;
      }
      setState(() => _controller = camera);
      await camera.startImageStream(
        (frame) => unawaited(_detect(frame, camera)),
      );
    } on Object {
      await camera.dispose();
      if (mounted) {
        setState(() {
          _controller = null;
          _failed = true;
        });
      }
    }
  }

  Future<void> _detect(CameraImage image, CameraController owner) async {
    if (_resolved ||
        _failed ||
        _decoding ||
        !mounted ||
        _paused ||
        _controller != owner) {
      return;
    }
    _decoding = true;
    try {
      final width = image.width,
          height = image.height,
          plane = image.planes.first;
      final pixels = Uint8List(width * height);
      for (var y = 0; y < height; y++) {
        for (var x = 0; x < width; x++) {
          final target = y * width + x;
          if (image.format.group == ImageFormatGroup.bgra8888) {
            final at = y * plane.bytesPerRow + x * 4;
            pixels[target] =
                (306 * plane.bytes[at + 2] +
                    601 * plane.bytes[at + 1] +
                    117 * plane.bytes[at] +
                    512) >>
                10;
          } else {
            pixels[target] = plane
                .bytes[y * plane.bytesPerRow + x * (plane.bytesPerPixel ?? 1)];
          }
        }
      }
      final values = await Isolate.run(
        () => CitizenQrImage.decodeLuminance(
          data: pixels,
          width: width,
          height: height,
          rowStride: width,
        ),
      );
      if (_resolved ||
          !mounted ||
          values.isEmpty ||
          values.first.trim().isEmpty) {
        return;
      }
      _resolved = true;
      await _controller?.stopImageStream();
      if (mounted) Navigator.of(context).pop(values.first);
    } on Object {
      // 不可读的单帧继续采集，设备启动错误仍由原有不可用界面处理。 / Continue capture for an unreadable frame; the existing unavailable UI still handles device-startup errors.
    } finally {
      _decoding = false;
    }
  }

  Future<void> _stop() =>
      _pending = _pending.catchError((Object _) {}).then((_) async {
        final camera = _controller;
        _controller = null;
        await camera?.dispose();
      });

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _paused = state != AppLifecycleState.resumed;
    if (state == AppLifecycleState.resumed) {
      unawaited(_start());
    } else {
      unawaited(_stop());
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    unawaited(_stop());
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(
      title: Text(widget.title),
      leading: IconButton(
        onPressed: () => Navigator.of(context).pop(),
        tooltip: widget.cancelLabel,
        icon: const Icon(Icons.close_rounded),
      ),
    ),
    body: Stack(
      fit: StackFit.expand,
      children: [
        if (!_failed)
          _controller == null
              ? const ColoredBox(color: Colors.black)
              : LayoutBuilder(
                  builder: (context, constraints) => ClipRect(
                    child: SizedBox.expand(
                      child: FittedBox(
                        fit: BoxFit.cover,
                        child: SizedBox(
                          width:
                              (MediaQuery.maybeOrientationOf(context) ==
                                  Orientation.landscape
                              ? _controller!.value.previewSize!.width
                              : _controller!.value.previewSize!.height),
                          height:
                              (MediaQuery.maybeOrientationOf(context) ==
                                  Orientation.landscape
                              ? _controller!.value.previewSize!.height
                              : _controller!.value.previewSize!.width),
                          child: CameraPreview(_controller!),
                        ),
                      ),
                    ),
                  ),
                )
        else
          ColoredBox(
            color: Colors.black,
            child: Center(
              child: Padding(
                padding: const EdgeInsets.all(28),
                child: Text(
                  widget.unavailableMessage,
                  textAlign: TextAlign.center,
                  style: const TextStyle(color: Colors.white),
                ),
              ),
            ),
          ),
        if (!_failed)
          Center(
            child: Container(
              width: 270,
              height: 270,
              decoration: BoxDecoration(
                border: Border.all(color: Colors.white, width: 3),
                borderRadius: BorderRadius.circular(28),
              ),
            ),
          ),
        Align(
          alignment: Alignment.bottomCenter,
          child: SafeArea(
            child: Container(
              margin: const EdgeInsets.all(20),
              padding: const EdgeInsets.all(16),
              decoration: BoxDecoration(
                color: Colors.black.withValues(alpha: 0.72),
                borderRadius: BorderRadius.circular(18),
              ),
              child: Text(
                widget.instruction,
                textAlign: TextAlign.center,
                style: const TextStyle(color: Colors.white),
              ),
            ),
          ),
        ),
      ],
    ),
  );
}
