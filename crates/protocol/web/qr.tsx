// 调用公共Rust的WASM，统一二维码播放、绿色静区、会话释放和接收进度。 / Call the WASM of public Rust to unify the progress of QR code playback, green still zone, session release and reception.

import {useEffect, useLayoutEffect, useMemo, useRef, useState} from 'react';
import type {CSSProperties, ReactNode} from 'react';
import {QRCodeSVG} from 'qrcode.react';
import {ScannerController, ScannerFailure, type ScannerCallbacks, type ScannerControllerLike} from './camera';

declare const __CITIZEN_QR_WASM__: string;
type Core = WebAssembly.Exports & {
  memory: WebAssembly.Memory;
  qr_alloc(length: number): number;
  qr_free(pointer: number, length: number): void;
  qr_open(mode: number, input: number, length: number): number;
  qr_step(handle: number, input: number, length: number, output: number, capacity: number): number;
  qr_close(handle: number): void;
};
export type QrProfile = {fragment_bytes: number; interval_ms: number; foreground: string;
  background: string; quiet_zone: number; max_version: number};
type Frame = {text: string; progress: number; animated: boolean; complete: boolean};
let loading: Promise<Core> | undefined;

/** 测试可交付同一正式WASM字节；生产只读取产品构建时内嵌的模块，不请求远端脚本。 / Tests may supply the same release WASM bytes; production reads only the module embedded at product build time and requests no remote scripts. */
export function loadQrTransport(bytes?: Uint8Array): Promise<Core> {
  return loading ??= (async () => {
    const binary = bytes ?? Uint8Array.from(atob(__CITIZEN_QR_WASM__), char => char.charCodeAt(0));
    const result = await WebAssembly.instantiate(binary as BufferSource, {env:{qr_now_ms:()=>performance.now()}});
    const core = result.instance.exports as Core;
    for (const name of ['qr_alloc', 'qr_free', 'qr_open', 'qr_step', 'qr_close']) {
      if (typeof core[name] !== 'function') throw Error('二维码传输模块不完整');
    }
    return core;
  })();
}

function borrow<T>(core: Core, value: Uint8Array, action: (pointer: number) => T): T {
  if (!value.length) return action(0);
  const pointer = core.qr_alloc(value.length);
  if (!pointer) throw Error('二维码消息长度超限');
  try { new Uint8Array(core.memory.buffer, pointer, value.length).set(value); return action(pointer); }
  finally { core.qr_free(pointer, value.length); }
}

export class QrSession {
  private constructor(private readonly core: Core, private handle: number, readonly profile: QrProfile) {}
  static async open(mode: 'encode' | 'decode', text = ''): Promise<QrSession> {
    const core = await loadQrTransport(), input = new TextEncoder().encode(text);
    const handle = borrow(core, input, pointer => core.qr_open(mode === 'encode' ? 1 : 2, pointer, input.length));
    if (!handle) throw Error('二维码会话创建失败');
    try {
      const profile = JSON.parse(new TextDecoder('utf-8', {fatal: true}).decode(QrSession.packet(core, 0, '').subarray(2))) as QrProfile;
      return new QrSession(core, handle, profile);
    } catch (error) { core.qr_close(handle); throw error; }
  }
  private static packet(core: Core, handle: number, text: string): Uint8Array {
    const input = new TextEncoder().encode(text);
    return borrow(core, input, pointer => {
      let capacity = 2048, output = core.qr_alloc(capacity);
      if (!output) throw Error('二维码输出分配失败');
      try {
        let count = core.qr_step(handle, pointer, input.length, output, capacity);
        if (count < -1) {
          core.qr_free(output, capacity); output = 0; capacity = -count;
          if (capacity > 2 * 1024 * 1024 + 2048) throw Error('二维码消息超限');
          output = core.qr_alloc(capacity);
          if (!output) throw Error('二维码输出分配失败');
          count = core.qr_step(handle, pointer, input.length, output, capacity);
        }
        if (count < 2 || count > capacity) throw Error('二维码传输失败');
        const value = new Uint8Array(core.memory.buffer, output, count).slice();
        if (value[0] === 255) throw Error(new TextDecoder().decode(value.subarray(2)) || '二维码会话已关闭');
        return value;
      } finally { if (output) core.qr_free(output, capacity); }
    });
  }
  next(raw = ''): Frame {
    if (!this.handle) throw Error('二维码会话已关闭');
    const value = QrSession.packet(this.core, this.handle, raw);
    return {text: new TextDecoder('utf-8', {fatal: true}).decode(value.subarray(2)), progress: value[1]!,
      animated: value[0] === 1 && value[1] !== 0, complete: value[0] === 2};
  }
  close(): void { const handle = this.handle; this.handle = 0; if (handle) this.core.qr_close(handle); }
}

export function createQrAssembler(onProgress?: (value: number) => void) {
  let session: Promise<QrSession> | undefined, closed = false;
  const accept = async (raw: string): Promise<string | null> => {
    if (closed) throw Error('二维码接收已关闭');
    if (raw.startsWith('GMBQR1:')) throw Error('二维码传输格式已更新');
    // 普通账户、联系人等业务码仍交给所属业务解析；所有签名播放统一使用UR。 / Business-specific parsers still handle ordinary account and contact codes; every signing-code player uses UR.
    if (!raw.toLowerCase().startsWith('ur:')) return raw;
    const current = await (session ??= QrSession.open('decode'));
    if (closed) { current.close(); return null; }
    const value = current.next(raw); onProgress?.(value.progress);
    if (!value.complete) return null;
    current.close(); session = undefined; return value.text;
  };
  return Object.assign(accept, {close: () => { closed = true; void session?.then(value => value.close(), () => {}); session = undefined; }});
}

export function SigningQr({value, size = 320, renderFrame}: {
  value: string; size?: number; renderFrame?: (image: ReactNode) => ReactNode;
}) {
  const [source, setSource] = useState<string | null>(null);
  const [frame, setFrame] = useState<Frame | null>(null), [profile, setProfile] = useState<QrProfile | null>(null);
  const [error, setError] = useState<string | null>(null), [side, setSide] = useState(size);
  const svg = useRef<SVGSVGElement>(null), container = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let active = true, timer: ReturnType<typeof setInterval> | undefined, current: QrSession | undefined;
    setFrame(null);
    setError(null);
    void QrSession.open('encode', value).then(session => {
      if (!active) { session.close(); return; }
      current = session;
      setProfile(session.profile);
      const first = session.next();
      setSource(value);
      setFrame(first);
      if (first.animated) timer = setInterval(() => {
        try {
          setFrame(session.next());
        } catch (failure) {
          clearInterval(timer);
          setError(String(failure));
        }
      }, session.profile.interval_ms);
    }).catch(failure => { if (active) setError(String(failure)); });
    return () => { active = false; clearInterval(timer); current?.close(); };
  }, [value]);
  useLayoutEffect(() => {
    const modules = svg.current?.viewBox?.baseVal?.width;
    if (!modules) return;
    const ratio = window.devicePixelRatio || 1, available = Math.min(size, container.current?.clientWidth || size);
    setSide(Math.floor(available * ratio / modules) * modules / ratio);
  }, [frame?.text, size]);
  const ready = frame !== null && profile !== null && source === value;
  const picture = !error && ready ?
    <QRCodeSVG ref={svg} value={frame.text} size={side} level="M" boostLevel={false}
        minVersion={frame.animated ? profile.max_version : 1} marginSize={profile.quiet_zone}
        fgColor={profile.foreground} bgColor={profile.background} className="citizen-qr-image" />
    : null;
  return <div ref={container} className="citizen-qr">
    <style>{`.citizen-qr{max-width:100%;width:320px;text-align:center}.citizen-qr-image{display:block;margin:auto;max-width:100%;height:auto;shape-rendering:crispEdges}`}</style>
    {renderFrame ? renderFrame(picture) : picture}
    {error && <p role="alert">{error}</p>}
  </div>;
}

export interface ScannerViewProps {
  active?: boolean;
  controller?: ScannerControllerLike;
  className?: string;
  style?: CSSProperties;
  onRawValue: ScannerCallbacks['onRawValue'];
  onReady?: () => void;
  onFailure?: (failure: ScannerFailure) => void;
}

/**
 * 统一 React 摄像头预览组件。 / Unify the React camera preview component.
 *
 * 组件不附带产品样式、不解析 QR_V1；每个业务页面自行决定允许的码型和错误反馈。 / Components do not come with product styles and do not parse QR_V1; each business page decides the allowed code type and error feedback.
 */
export function ScannerView({
  active = true,
  controller: injectedController,
  className,
  style,
  onRawValue,
  onReady,
  onFailure,
}: ScannerViewProps) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const callbacksRef = useRef({ onRawValue, onReady, onFailure });
  const controller = useMemo(
    () => injectedController ?? new ScannerController(),
    [injectedController],
  );

  useEffect(() => {
    callbacksRef.current = { onRawValue, onReady, onFailure };
  }, [onFailure, onRawValue, onReady]);

  useEffect(() => {
    const video = videoRef.current;
    if (!active || video === null) {
      controller.stop();
      return;
    }

    void controller
      .start(video, {
        onRawValue: (raw) => callbacksRef.current.onRawValue(raw),
        onReady: () => callbacksRef.current.onReady?.(),
        onFailure: (failure) => callbacksRef.current.onFailure?.(failure),
      })
      .catch((error: unknown) => {
        const failure =
          error instanceof ScannerFailure
            ? error
            : new ScannerFailure('operation-failed', '启动扫码失败', error);
        callbacksRef.current.onFailure?.(failure);
      });
    return () => controller.stop();
  }, [active, controller]);

  return (
    <video
      ref={videoRef}
      className={className}
      style={style}
      muted
      playsInline
    />
  );
}
