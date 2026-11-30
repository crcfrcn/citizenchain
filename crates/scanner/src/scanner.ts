// 管理浏览器相机和图片识别、设备错误及单次扫码生命周期。 / Manage browser camera and picture recognition, device errors and single scan lifecycle.


const scanIntervalMs = 250;
const cameraStartTimeoutMs = 10_000;

/** 浏览器只使用官方ZXing-C++ 3.1.1 WASM接口；产品决定允许码型。 / The browser only uses the official ZXing-C++ 3.1.1 WASM interface; the product decides to allow the code type. */
export type QrDecoder = (data: Uint8ClampedArray, width: number, height: number) => {data: string} | null;
export type ImageResult = {text: string; format: string; position: unknown; bytes: Uint8Array};
type Results = {size(): number; get(index: number): ImageResult & {error: string}; delete(): void};
type ImageModule = {HEAPU8: Uint8Array; _malloc(size: number): number; _free(pointer: number): void;
  readBarcodesFromPixmap(pointer: number, width: number, height: number, tryHarder: boolean, formats: string, maximum: number): Results};
export type ImageResources = {moduleUrl: string; wasmUrl: string};
const modules = new Map<string, Promise<ImageModule>>();
const defaults = () => ({moduleUrl: new URL('../assets/zxing.mjs', import.meta.url).href,
  wasmUrl: new URL('../assets/zxing.wasm', import.meta.url).href});

async function prepareImageReader(resources = defaults()): Promise<ImageModule> {
  const key = resources.moduleUrl + '\n' + resources.wasmUrl;
  let loading = modules.get(key);
  if (!loading) {
    loading = (async () => {
      const factory = (await import(/* @vite-ignore */ resources.moduleUrl)).default as
        (options: {locateFile: () => string}) => Promise<ImageModule>;
      return factory({locateFile: () => resources.wasmUrl});
    })();
    modules.set(key, loading);
    void loading.catch(() => {if (modules.get(key) === loading) modules.delete(key);});
  }
  return loading;
}

function readPixels(module: ImageModule, data: Uint8ClampedArray, width: number, height: number, formats: string): ImageResult[] {
  if (!Number.isInteger(width) || !Number.isInteger(height) || width < 1 || height < 1 ||
      width > 4096 || height > 4096 || data.length !== width * height * 4) throw Error('二维码图像输入无效');
  const pointer = module._malloc(data.length);
  if (!pointer) throw Error('二维码图像内存不足');
  let results: Results | undefined;
  try {
    module.HEAPU8.set(data, pointer);
    results = module.readBarcodesFromPixmap(pointer, width, height, true, formats, 64);
    const values: ImageResult[] = [];
    for (let i = 0; i < results.size(); i++) {
      const value = results.get(i);
      if (value.error) continue;
      values.push({text: value.text, format: value.format, position: value.position,
        bytes: Uint8Array.from(value.bytes)});
    }
    return values;
  } finally {results?.delete(); module._free(pointer);}
}

/** Frappe等宿主复用同一识别入口；空formats保留原条码格式能力。 / Frappe and other hosts reuse the same identification entrance; empty formats retain the original barcode format ability. */
export async function readImage(data: ImageData, options: {formats?: string; resources?: ImageResources} = {}): Promise<ImageResult[]> {
  return readPixels(await prepareImageReader(options.resources), data.data, data.width, data.height,
    options.formats ?? 'QRCodeModel2');
}

export type ScannerFailureKind =
  | 'insecure-context'
  | 'unsupported'
  | 'permission-denied'
  | 'camera-unavailable'
  | 'no-qr-code'
  | 'disposed'
  | 'operation-failed';

/** 统一扫码设备错误；二维码码型不符属于产品业务页面职责。 / Unified scanning device error; the QR code type does not match the responsibility of the product business page. */
export class ScannerFailure extends Error {
  readonly kind: ScannerFailureKind;
  readonly cause?: unknown;

  constructor(kind: ScannerFailureKind, message: string, cause?: unknown) {
    super(message);
    this.name = 'ScannerFailure';
    this.kind = kind;
    this.cause = cause;
  }
}

export interface ScannerCallbacks {
  /** false 表示尚未收齐、继续扫描；void 表示结束。异步处理期间不识别下一帧。 / False means that it has not been collected yet and continues to scan; void means end. The next frame is not recognized during asynchronous processing. */
  onRawValue: (raw: string) => void | false | Promise<void | false>;
  onReady?: () => void;
  onFailure?: (failure: ScannerFailure) => void;
}

/**
 * 依赖注入口只用于包测试和特殊宿主；业务页面不得注入第二套二维码解码器。 / Dependency injection is reserved for package tests and special hosts; business pages must not inject a second QR decoder.
 */
export interface ScannerControllerDependencies {
  decode?: QrDecoder;
  imageResources?: ImageResources;
  getUserMedia?: (constraints: MediaStreamConstraints) => Promise<MediaStream>;
  createCanvas?: () => HTMLCanvasElement;
  createImageBitmap?: (image: ImageBitmapSource) => Promise<ImageBitmap>;
  requestFrame?: (callback: FrameRequestCallback) => number;
  cancelFrame?: (handle: number) => void;
  isSecureContext?: () => boolean;
}

/** React 组件所需的最小控制器接口，便于产品 Widget 测试注入假设备。 / The minimum controller interface required for React components is convenient for product Widget testing to inject fake devices. */
export interface ScannerControllerLike {
  start(video: HTMLVideoElement, callbacks: ScannerCallbacks): Promise<void>;
  stop(): void;
  dispose(): void;
}

/**
 * 浏览器扫码设备控制器。 / The browser scans the device controller.
 *
 * 摄像头和图片识别都严格使用 `canvas -> ImageData -> ZXing-C++ 3.1.1`。本类不引用 / Camera and picture recognition strictly use `canvas -> ImageData -> ZXing-C++ 3.1.1`. This category is not quoted.
 * 浏览器原生检测 API，只负责设备生命周期、串行结果门控和统一错误。 / The browser's native detection API is only responsible for device lifecycle, serial result gate and unified error.
 */
export class ScannerController implements ScannerControllerLike {
  private readonly decode: QrDecoder;
  private readonly prepare: () => Promise<void>;
  private readonly getUserMedia: (
    constraints: MediaStreamConstraints,
  ) => Promise<MediaStream>;
  private readonly createCanvas: () => HTMLCanvasElement;
  private readonly createBitmap: (
    image: ImageBitmapSource,
  ) => Promise<ImageBitmap>;
  private readonly requestFrame: (callback: FrameRequestCallback) => number;
  private readonly cancelFrame: (handle: number) => void;
  private readonly isSecureContext: () => boolean;

  private stream: MediaStream | null = null;
  private video: HTMLVideoElement | null = null;
  private frameHandle: number | null = null;
  private startupTimer: ReturnType<typeof setTimeout> | null = null;
  private removeMediaListeners: (() => void) | null = null;
  private generation = 0;
  private running = false;
  private disposed = false;
  private claimed = false;

  constructor(dependencies: ScannerControllerDependencies = {}) {
    let module: ImageModule;
    this.prepare = dependencies.decode ? async () => {} : async () => {module = await prepareImageReader(dependencies.imageResources);};
    this.decode = dependencies.decode ?? ((data, width, height) => {
      const value = readPixels(module, data, width, height, 'QRCodeModel2')[0];
      return value ? {data: value.text} : null;
    });
    this.getUserMedia =
      dependencies.getUserMedia ??
      ((constraints) => {
        if (!navigator.mediaDevices?.getUserMedia) {
          throw new ScannerFailure(
            'unsupported',
            '当前运行环境不支持摄像头扫码',
          );
        }
        return navigator.mediaDevices.getUserMedia(constraints);
      });
    this.createCanvas =
      dependencies.createCanvas ?? (() => document.createElement('canvas'));
    this.createBitmap =
      dependencies.createImageBitmap ??
      ((image) => {
        if (typeof globalThis.createImageBitmap !== 'function') {
          throw new ScannerFailure(
            'unsupported',
            '当前运行环境不支持二维码图片识别',
          );
        }
        return globalThis.createImageBitmap(image);
      });
    this.requestFrame =
      dependencies.requestFrame ??
      ((callback) => globalThis.requestAnimationFrame(callback));
    this.cancelFrame =
      dependencies.cancelFrame ??
      ((handle) => globalThis.cancelAnimationFrame(handle));
    this.isSecureContext =
      dependencies.isSecureContext ?? (() => globalThis.isSecureContext);
  }

  async start(
    video: HTMLVideoElement,
    callbacks: ScannerCallbacks,
  ): Promise<void> {
    this.ensureActive();
    if (this.running) return;
    if (!this.isSecureContext()) {
      throw new ScannerFailure(
        'insecure-context',
        '当前页面不是安全环境，无法使用摄像头',
      );
    }

    // 新会话先释放半启动的旧流；完成较晚的旧播放不再拥有当前设备。 / The new session releases the semi-started old stream first; the old playback that is completed later will no longer have the current device.
    this.stop();
    const generation = ++this.generation;
    this.claimed = false;
    let hasFrame = false;
    const fail = (message: string) => {
      if (generation !== this.generation) return;
      this.stop();
      callbacks.onFailure?.(new ScannerFailure('camera-unavailable', message));
    };
    this.startupTimer = setTimeout(
      () => fail('等待摄像头画面超时'),
      cameraStartTimeoutMs,
    );
    try {
      const stream = await this.getUserMedia({
        video: {
          facingMode: 'environment',
          width: { ideal: 1280 },
          height: { ideal: 720 },
        },
        audio: false,
      });
      if (this.disposed || generation !== this.generation) {
        stopTracks(stream);
        return;
      }

      this.stream = stream;
      this.video = video;
      const track = stream.getTracks().find((item) => item.kind === 'video');
      const onEnded = () => fail('摄像头视频流已结束');
      const onMute = () => {
        if (hasFrame) fail('摄像头视频流已中断');
      };
      const onVideoError = () => fail('无法播放摄像头画面');
      track?.addEventListener('ended', onEnded);
      track?.addEventListener('mute', onMute);
      video.addEventListener?.('error', onVideoError);
      this.removeMediaListeners = () => {
        track?.removeEventListener('ended', onEnded);
        track?.removeEventListener('mute', onMute);
        video.removeEventListener?.('error', onVideoError);
      };
      if (track?.readyState === 'ended') {
        onEnded();
        return;
      }
      video.srcObject = stream;
      await video.play();
      if (this.disposed || generation !== this.generation) {
        // 旧会话已由stop/dispose或新start清理，不能停止后来启动的设备。 / The old session has been cleaned up by stop/dispose or new start, and the device that starts later cannot be stopped.
        return;
      }

      const canvas = this.createCanvas();
      const context = getCanvasContext(canvas);
      await this.prepare();
      if (this.disposed || generation !== this.generation) return;
      this.running = true;
      let lastScanAt = Number.NEGATIVE_INFINITY;
      const scanFrame = (timestamp: number) => {
        if (!this.running || generation !== this.generation || this.claimed) return;
        if (timestamp - lastScanAt >= scanIntervalMs) {
          lastScanAt = timestamp;
          let raw: string | null = null;
          try {
            const frame = this.readVideoFrame(video, canvas, context);
            if (frame !== null && !hasFrame) {
              hasFrame = true;
              this.clearStartupTimer();
              callbacks.onReady?.();
            }
            if (!this.running || generation !== this.generation) return;
            raw = frame === null ? null : this.decodeRaw(frame)?.trim() || null;
          } catch {
            // 单帧读取失败不终止摄像头；下一帧继续识别。 / If a single frame reading fails, the camera will not be terminated; the next frame will continue to be recognized.
          }
          if (raw !== null) {
            this.claimed = true;
            const complete = (result: void | false) => {
              if (!this.running || generation !== this.generation) return;
              if (result !== false) {
                this.stop();
                return;
              }
              this.claimed = false;
              this.frameHandle = this.requestFrame(scanFrame);
            };
            const failed = (error: unknown) => {
              if (!this.running || generation !== this.generation) return;
              this.stop();
              callbacks.onFailure?.(new ScannerFailure('operation-failed', '处理二维码失败', error));
            };
            try {
              const result = callbacks.onRawValue(raw);
              if (result && typeof result === 'object') {
                void result.then(complete, failed);
              } else {
                complete(result);
              }
            } catch (error) {
              failed(error);
            }
            return;
          }
        }
        if (this.running && generation === this.generation) {
          this.frameHandle = this.requestFrame(scanFrame);
        }
      };
      this.frameHandle = this.requestFrame(scanFrame);
    } catch (error) {
      if (generation !== this.generation) return;
      this.stop();
      if (error instanceof ScannerFailure) throw error;
      throw mapDeviceFailure(error, '打开摄像头失败');
    }
  }

  stop(): void {
    this.generation += 1;
    this.running = false;
    this.clearStartupTimer();
    this.removeMediaListeners?.();
    this.removeMediaListeners = null;
    if (this.frameHandle !== null) {
      this.cancelFrame(this.frameHandle);
      this.frameHandle = null;
    }
    if (this.stream !== null) {
      stopTracks(this.stream);
      this.stream = null;
    }
    if (this.video !== null) {
      this.video.pause();
      this.video.srcObject = null;
      this.video = null;
    }
  }

  /** 识别业务页面已经选择的本地图片，只返回二维码原始字符串。 / Identify the local pictures that have been selected on the business page, and only return the original string of the QR code. */
  async scanImage(file: File): Promise<string> {
    this.ensureActive();
    if (!isImageFile(file)) {
      throw new ScannerFailure('operation-failed', '请选择二维码图片文件');
    }

    let bitmap: ImageBitmap | null = null;
    try {
      await this.prepare();
      bitmap = await this.createBitmap(file);
      const canvas = this.createCanvas();
      // 相册大图按比例取样，保留原入口可识别大照片的能力。 / The large picture of the album is sampled proportionally, retaining the ability of the original entrance to identify large photos.
      const scale = Math.min(1, 4096 / Math.max(bitmap.width, bitmap.height));
      canvas.width = Math.max(1, Math.round(bitmap.width * scale));
      canvas.height = Math.max(1, Math.round(bitmap.height * scale));
      const context = getCanvasContext(canvas);
      context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
      const image = context.getImageData(0, 0, canvas.width, canvas.height);
      const raw = this.decodeRaw(image)?.trim();
      if (!raw) {
        throw new ScannerFailure('no-qr-code', '图片中未识别到二维码');
      }
      return raw;
    } catch (error) {
      if (error instanceof ScannerFailure) throw error;
      throw mapDeviceFailure(error, '二维码图片识别失败');
    } finally {
      bitmap?.close();
    }
  }

  dispose(): void {
    if (this.disposed) return;
    this.stop();
    this.disposed = true;
  }

  private clearStartupTimer(): void {
    if (this.startupTimer === null) return;
    clearTimeout(this.startupTimer);
    this.startupTimer = null;
  }

  private readVideoFrame(
    video: HTMLVideoElement,
    canvas: HTMLCanvasElement,
    context: CanvasRenderingContext2D,
  ): ImageData | null {
    if (
      video.readyState < video.HAVE_CURRENT_DATA ||
      video.videoWidth <= 0 ||
      video.videoHeight <= 0
    ) {
      return null;
    }
    canvas.width = video.videoWidth;
    canvas.height = video.videoHeight;
    context.drawImage(video, 0, 0, canvas.width, canvas.height);
    return context.getImageData(0, 0, canvas.width, canvas.height);
  }

  private decodeRaw(image: ImageData): string | null {
    return (
      this.decode(image.data, image.width, image.height)?.data ?? null
    );
  }

  private ensureActive(): void {
    if (this.disposed) {
      throw new ScannerFailure('disposed', '扫码设备已经释放');
    }
  }
}

function getCanvasContext(canvas: HTMLCanvasElement): CanvasRenderingContext2D {
  const context = canvas.getContext('2d', { willReadFrequently: true });
  if (context === null) {
    throw new ScannerFailure('unsupported', '当前运行环境不支持画布扫码');
  }
  return context;
}

function isImageFile(file: File): boolean {
  return (
    file.type.startsWith('image/') ||
    /\.(png|jpe?g|webp|gif|bmp)$/i.test(file.name)
  );
}

function stopTracks(stream: MediaStream): void {
  for (const track of stream.getTracks()) track.stop();
}

function mapDeviceFailure(error: unknown, message: string): ScannerFailure {
  const name = error instanceof DOMException ? error.name : '';
  if (name === 'NotAllowedError' || name === 'SecurityError') {
    return new ScannerFailure(
      'permission-denied',
      '无法取得摄像头访问权限。请检查系统授权；若刚安装或更新程序，请完全退出后重新打开。',
      error,
    );
  }
  if (
    name === 'NotFoundError' ||
    name === 'NotReadableError' ||
    name === 'OverconstrainedError'
  ) {
    return new ScannerFailure('camera-unavailable', '摄像头不可用', error);
  }
  return new ScannerFailure('operation-failed', message, error);
}
