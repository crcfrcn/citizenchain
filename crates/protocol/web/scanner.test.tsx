// @vitest-environment jsdom
// 验证扫码控制器、预览组件、传输会话和静态图像金标。 / Verify the scanner, preview, transport sessions and image fixtures.

import { readFileSync } from 'node:fs';
import { act, render, waitFor } from '@testing-library/react';
import { StrictMode } from 'react';
import { describe, expect, it, vi } from 'vitest';
import {
  createQrAssembler, loadQrTransport, QrSession, readImage, ScannerController,
  ScannerFailure, ScannerView, SigningQr,
  type QrDecoder, type ScannerCallbacks, type ScannerControllerLike,
} from './index';

const resourceRoot = new URL(import.meta.url);
const imageResources = {
  moduleUrl: new URL('zxing.mjs', resourceRoot).href,
  wasmUrl: new URL('zxing.wasm', resourceRoot).href,
};

describe('ScannerController', () => {
  it('摄像头帧严格经 canvas 和 ZXing-C++ 3.1.1，首次识别后停止设备', async () => {
    const harness = createHarness(() => ({ data: ' QR_V1 ' }));
    const detected: string[] = [];
    let readyCount = 0;

    await harness.controller.start(harness.video, {
      onRawValue: (raw) => { detected.push(raw); },
      onReady: () => readyCount += 1,
    });
    expect(readyCount).toBe(0);
    expect(harness.frames).toHaveLength(1);

    harness.frames[0]?.(0);
    expect(readyCount).toBe(1);
    expect(detected).toEqual(['QR_V1']);
    expect(harness.context.drawImage).toHaveBeenCalledOnce();
    expect(harness.context.getImageData).toHaveBeenCalledOnce();
    expect(harness.track.stop).toHaveBeenCalledOnce();
    expect(harness.video.srcObject).toBeNull();

    harness.frames[0]?.(1);
    expect(detected).toEqual(['QR_V1']);
  });

  it('停止发生在摄像头异步打开之前时，迟到的媒体轨道也会释放', async () => {
    let resolveStream: ((stream: MediaStream) => void) | undefined;
    const pending = new Promise<MediaStream>((resolve) => {
      resolveStream = resolve;
    });
    const track = { stop: vi.fn() };
    const controller = new ScannerController({
      getUserMedia: () => pending,
      isSecureContext: () => true,
    });
    const video = fakeVideo();

    const starting = controller.start(video, { onRawValue: () => {} });
    controller.stop();
    resolveStream?.({ getTracks: () => [track] } as unknown as MediaStream);
    await starting;

    expect(track.stop).toHaveBeenCalledOnce();
    expect(video.play).not.toHaveBeenCalled();
  });

  it('相册图片与摄像头复用同一 canvas 和 ZXing-C++ 3.1.1 解码器', async () => {
    const decoder = vi.fn<QrDecoder>(() => ({ data: 'image-value' }));
    const context = fakeContext();
    const bitmap = {
      width: 40,
      height: 30,
      close: vi.fn(),
    } as unknown as ImageBitmap;
    const controller = new ScannerController({
      decode: decoder,
      createCanvas: () => fakeCanvas(context),
      createImageBitmap: async () => bitmap,
      isSecureContext: () => true,
    });

    const raw = await controller.scanImage(
      new File(['image'], 'qr.png', { type: 'image/png' }),
    );

    expect(raw).toBe('image-value');
    expect(context.drawImage).toHaveBeenCalledOnce();
    expect(context.getImageData).toHaveBeenCalledOnce();
    expect(decoder).toHaveBeenCalledOnce();
    expect(bitmap.close).toHaveBeenCalledOnce();
  });

  it('无二维码与摄像头权限拒绝映射为稳定错误类型', async () => {
    const context = fakeContext();
    const bitmap = {
      width: 20,
      height: 20,
      close: vi.fn(),
    } as unknown as ImageBitmap;
    const noQrController = new ScannerController({
      decode: () => null,
      createCanvas: () => fakeCanvas(context),
      createImageBitmap: async () => bitmap,
      isSecureContext: () => true,
    });
    await expect(
      noQrController.scanImage(
        new File(['image'], 'empty.png', { type: 'image/png' }),
      ),
    ).rejects.toMatchObject({ kind: 'no-qr-code' });

    const deniedController = new ScannerController({
      getUserMedia: async () => {
        throw new DOMException('denied', 'NotAllowedError');
      },
      isSecureContext: () => true,
    });
    await expect(
      deniedController.start(fakeVideo(), { onRawValue: () => {} }),
    ).rejects.toEqual(
      expect.objectContaining<Partial<ScannerFailure>>({
        kind: 'permission-denied',
        message: '无法取得摄像头访问权限。请检查系统授权；若刚安装或更新程序，请完全退出后重新打开。',
        cause: expect.objectContaining({ name: 'NotAllowedError', message: 'denied' }),
      }),
    );
  });

  it('非图片和释放后的调用从严拒绝', async () => {
    const controller = new ScannerController({ isSecureContext: () => true });
    await expect(
      controller.scanImage(new File(['text'], 'qr.txt', { type: 'text/plain' })),
    ).rejects.toMatchObject({ kind: 'operation-failed' });

    controller.dispose();
    expect(() => controller.dispose()).not.toThrow();
    await expect(
      controller.start(fakeVideo(), { onRawValue: () => {} }),
    ).rejects.toMatchObject({ kind: 'disposed' });
  });
});

function createHarness(decode: QrDecoder) {
  const frames: FrameRequestCallback[] = [];
  const track = { stop: vi.fn() };
  const stream = { getTracks: () => [track] } as unknown as MediaStream;
  const context = fakeContext();
  const video = fakeVideo();
  const controller = new ScannerController({
    decode,
    getUserMedia: async () => stream,
    createCanvas: () => fakeCanvas(context),
    requestFrame: (callback) => {
      frames.push(callback);
      return frames.length;
    },
    cancelFrame: vi.fn(),
    isSecureContext: () => true,
  });
  return { controller, context, frames, track, video };
}

function fakeCanvas(context: CanvasRenderingContext2D): HTMLCanvasElement {
  return {
    width: 0,
    height: 0,
    getContext: vi.fn(() => context),
  } as unknown as HTMLCanvasElement;
}

function fakeContext(): CanvasRenderingContext2D {
  return {
    drawImage: vi.fn(),
    getImageData: vi.fn(
      () =>
        ({
          data: new Uint8ClampedArray(16),
          width: 2,
          height: 2,
        }) as ImageData,
    ),
  } as unknown as CanvasRenderingContext2D;
}

function fakeVideo(): HTMLVideoElement {
  return {
    HAVE_CURRENT_DATA: 2,
    readyState: 4,
    videoWidth: 2,
    videoHeight: 2,
    srcObject: null,
    play: vi.fn(async () => {}),
    pause: vi.fn(),
  } as unknown as HTMLVideoElement;
}

// 摄像头资源与时间边界由真实控制器处理，假设备只提供可控异步点。 / Camera resources and time boundaries are handled by real controllers, and fake devices only provide controllable asynchronous points.
describe('ScannerController 生命周期边界', () => {
  it('不安全上下文在请求设备之前拒绝，已运行时重复start不重复预览', async () => {
    const media = vi.fn();
    const insecure = new ScannerController({ isSecureContext: () => false, getUserMedia: media });
    await expect(insecure.start(fakeVideo(), { onRawValue: vi.fn() })).rejects.toMatchObject({ kind: 'insecure-context' });
    expect(media).not.toHaveBeenCalled();
    const h = createHarness(() => null); const ready = vi.fn();
    await h.controller.start(h.video, { onRawValue: vi.fn(), onReady: ready });
    await h.controller.start(h.video, { onRawValue: vi.fn(), onReady: ready });
    expect(h.video.play).toHaveBeenCalledOnce(); expect(h.frames).toHaveLength(1);
    h.frames[0]?.(0);
    expect(ready).toHaveBeenCalledOnce();
    h.controller.stop(); h.controller.stop(); expect(h.track.stop).toHaveBeenCalledOnce();
  });

  it('首帧超时释放媒体流，迟到的解码帧不能恢复旧会话', async () => {
    vi.useFakeTimers();
    const harness = createHarness(() => ({ data: 'late' }));
    const ready = vi.fn();
    const found = vi.fn();
    const failed = vi.fn();
    try {
      Object.defineProperty(harness.video, 'readyState', { value: 0, configurable: true });
      await harness.controller.start(harness.video, { onRawValue: found, onReady: ready, onFailure: failed });
      harness.frames[0]?.(0);
      await vi.advanceTimersByTimeAsync(10_000);
      expect(failed).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ kind: 'camera-unavailable' }));
      expect(harness.track.stop).toHaveBeenCalledOnce();
      Object.defineProperty(harness.video, 'readyState', { value: 2 });
      harness.frames[harness.frames.length - 1]?.(11_000);
      expect(ready).not.toHaveBeenCalled();
      expect(found).not.toHaveBeenCalled();
    } finally {
      harness.controller.stop();
      vi.useRealTimers();
    }
  });

  it.each(['mute', 'ended'])('视频流 %s 后释放摄像头并只报告一次', async (eventName) => {
    const track = Object.assign(new EventTarget(), { kind: 'video', readyState: 'live', stop: vi.fn() });
    const video = fakeVideo();
    const failed = vi.fn();
    const frames: FrameRequestCallback[] = [];
    const controller = new ScannerController({
      getUserMedia: async () => ({ getTracks: () => [track] }) as unknown as MediaStream,
      createCanvas: () => fakeCanvas(fakeContext()),
      requestFrame: (callback) => frames.push(callback),
      cancelFrame: vi.fn(),
      isSecureContext: () => true,
      decode: () => null,
    });
    await controller.start(video, { onRawValue: vi.fn(), onFailure: failed });
    frames[0]?.(0);
    track.dispatchEvent(new Event(eventName));
    track.dispatchEvent(new Event('ended'));
    expect(failed).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ kind: 'camera-unavailable' }));
    expect(track.stop).toHaveBeenCalledOnce();
    expect(video.srcObject).toBeNull();
  });

  it('节流边界为250毫秒，停止后的旧帧不继续解码', async () => {
    const decode = vi.fn<QrDecoder>(() => null); const h = createHarness(decode);
    await h.controller.start(h.video, { onRawValue: vi.fn() });
    for (const time of [0, 100, 249, 250, 499, 500]) h.frames[h.frames.length - 1]?.(time);
    expect(decode).toHaveBeenCalledTimes(3);
    h.controller.stop(); h.frames[h.frames.length - 1]?.(750); expect(decode).toHaveBeenCalledTimes(3);
  });

  it('视频未就绪和单帧读取异常均不产生结果，后续好帧仍可识别', async () => {
    const decode = vi.fn<QrDecoder>(() => ({ data: 'next-frame' })); const h = createHarness(decode); const found = vi.fn();
    Object.defineProperty(h.video, 'readyState', { value: 0, configurable: true });
    await h.controller.start(h.video, { onRawValue: found }); h.frames[h.frames.length - 1]?.(0);
    expect(decode).not.toHaveBeenCalled();
    Object.defineProperty(h.video, 'readyState', { value: 4, configurable: true });
    vi.mocked(h.context.getImageData).mockImplementationOnce(() => { throw new Error('temporary read error'); });
    h.frames[h.frames.length - 1]?.(250); expect(found).not.toHaveBeenCalled();
    h.frames[h.frames.length - 1]?.(500); expect(found).toHaveBeenCalledExactlyOnceWith('next-frame'); expect(h.track.stop).toHaveBeenCalledOnce();
  });

  it('释放时仍在等待媒体设备，迟到流被释放且不启动播放', async () => {
    let finish!: (stream: MediaStream) => void;
    const track = { stop: vi.fn() }; const video = fakeVideo();
    const c = new ScannerController({ isSecureContext: () => true, getUserMedia: () => new Promise(resolve => { finish = resolve; }) });
    const pending = c.start(video, { onRawValue: vi.fn() }); c.dispose();
    finish({ getTracks: () => [track] } as unknown as MediaStream); await pending;
    expect(track.stop).toHaveBeenCalledOnce(); expect(video.play).not.toHaveBeenCalled();
    await expect(c.scanImage(new File([], 'qr.png', { type: 'image/png' }))).rejects.toMatchObject({ kind: 'disposed' });
  });

  it('画布不可用时释放已经取得的摄像头，不保留半启动状态', async () => {
    const track = { stop: vi.fn() }; const video = fakeVideo();
    const c = new ScannerController({ isSecureContext: () => true, getUserMedia: async () => ({ getTracks: () => [track] }) as unknown as MediaStream, createCanvas: () => ({ getContext: () => null }) as unknown as HTMLCanvasElement });
    await expect(c.start(video, { onRawValue: vi.fn() })).rejects.toMatchObject({ kind: 'unsupported' });
    expect(track.stop).toHaveBeenCalledOnce(); expect(video.srcObject).toBeNull();
  });

  it.each([['SecurityError', 'permission-denied'], ['NotFoundError', 'camera-unavailable'], ['NotReadableError', 'camera-unavailable'], ['OverconstrainedError', 'camera-unavailable']])('设备%s映射为%s且保留原原因', async (name, kind) => {
    const failure = new DOMException('synthetic-device-failure', name);
    const c = new ScannerController({ isSecureContext: () => true, getUserMedia: async () => { throw failure; } });
    await expect(c.start(fakeVideo(), { onRawValue: vi.fn() })).rejects.toMatchObject({ kind, cause: failure });
  });

  it('相册各失败路径均关闭位图，后缀图片可走同一识别路径', async () => {
    for (const failure of ['empty', 'draw', 'canvas'] as const) {
      const bitmap = { width: 2, height: 2, close: vi.fn() }; const context = fakeContext();
      if (failure === 'draw') vi.mocked(context.drawImage).mockImplementation(() => { throw new Error('synthetic draw failure'); });
      const c = new ScannerController({ decode: () => null, createImageBitmap: async () => bitmap as unknown as ImageBitmap, createCanvas: () => failure === 'canvas' ? ({ getContext: () => null }) as unknown as HTMLCanvasElement : fakeCanvas(context) });
      await expect(c.scanImage(new File([], 'qr.PNG'))).rejects.toMatchObject({ kind: failure === 'empty' ? 'no-qr-code' : failure === 'canvas' ? 'unsupported' : 'operation-failed' });
      expect(bitmap.close).toHaveBeenCalledOnce();
    }
  });

  it('旧播放完成不能终止停止后重新启动的新摄像头', async () => {
    let finishPlay!: () => void; const oldVideo = fakeVideo(); const newVideo = fakeVideo();
    vi.mocked(oldVideo.play).mockImplementationOnce(() => new Promise<void>(resolve => { finishPlay = resolve; }));
    const oldTrack = { stop: vi.fn() }, newTrack = { stop: vi.fn() };
    const getUserMedia = vi.fn().mockResolvedValueOnce({ getTracks: () => [oldTrack] }).mockResolvedValueOnce({ getTracks: () => [newTrack] });
    const c = new ScannerController({ getUserMedia, isSecureContext: () => true, createCanvas: () => fakeCanvas(fakeContext()), requestFrame: () => 1, cancelFrame: vi.fn(), decode: () => null });
    const old = c.start(oldVideo, { onRawValue: vi.fn() }); await Promise.resolve();
    c.stop(); await c.start(newVideo, { onRawValue: vi.fn() });
    finishPlay(); await old;
    expect(newTrack.stop).not.toHaveBeenCalled(); expect(newVideo.srcObject).not.toBeNull();
    c.dispose(); expect(newTrack.stop).toHaveBeenCalledOnce();
  });
});

it.each([[0,0,0],[0,122,116]])('默认ZXing-C++ 3.1.1真实解码摄像头与图片的同一金标，颜色%s/%s/%s', async (red,green,blue) => {
  const image = qrImage([red,green,blue]); const context = fakeContext(); vi.mocked(context.getImageData).mockReturnValue(image);
  const bitmap = { width: image.width, height: image.height, close: vi.fn() };
  const track = { stop: vi.fn() }; const frames: FrameRequestCallback[] = []; const video = fakeVideo();
  Object.defineProperty(video, 'videoWidth', { value: image.width }); Object.defineProperty(video, 'videoHeight', { value: image.height });
  // 不注入decode，明确使用生产默认的ZXing-C++ 3.1.1。 / Do not inject decode, and clearly use the production default ZXing-C++ 3.1.1.
  const controller = new ScannerController({ imageResources, isSecureContext: () => true, getUserMedia: async () => ({ getTracks: () => [track] }) as unknown as MediaStream, createCanvas: () => fakeCanvas(context), createImageBitmap: async () => bitmap as unknown as ImageBitmap, requestFrame: callback => { frames.push(callback); return frames.length; }, cancelFrame: vi.fn() });
  expect(await controller.scanImage(new File([], 'fixture.png', { type: 'image/png' }))).toBe('QR_V1');
  expect(bitmap.close).toHaveBeenCalledOnce();
  const found = vi.fn(); await controller.start(video, { onRawValue: found }); frames[0]?.(0);
  expect(found).toHaveBeenCalledExactlyOnceWith('QR_V1'); expect(track.stop).toHaveBeenCalledOnce(); controller.dispose();
});


it.each([[false, false], [false, true], [true, true]])('半启动重启(stop=%s，同video=%s)只清理旧设备', async (stopBefore, sameVideo) => {
  const oldVideo = fakeVideo(), newVideo = sameVideo ? oldVideo : fakeVideo();
  let finish!: () => void;
  vi.mocked(oldVideo.play).mockImplementationOnce(() => new Promise<void>(resolve => { finish = resolve; }));
  const oldTrack = { stop: vi.fn() }, nextTrack = { stop: vi.fn() };
  const oldStream = { getTracks: () => [oldTrack] }, nextStream = { getTracks: () => [nextTrack] };
  const media = vi.fn().mockResolvedValueOnce(oldStream).mockResolvedValueOnce(nextStream);
  const c = new ScannerController({ isSecureContext: () => true, getUserMedia: media, createCanvas: () => fakeCanvas(fakeContext()), requestFrame: () => 1, cancelFrame: vi.fn(), decode: () => null });
  const pending = c.start(oldVideo, { onRawValue: vi.fn() }); await Promise.resolve();
  if (stopBefore) c.stop();
  await c.start(newVideo, { onRawValue: vi.fn() });
  expect(oldTrack.stop).toHaveBeenCalledOnce(); finish(); await pending;
  expect(nextTrack.stop).not.toHaveBeenCalled(); expect(newVideo.srcObject).toBe(nextStream);
  c.dispose(); expect(nextTrack.stop).toHaveBeenCalledOnce();
});

// 多帧只改变设备结果门控；仍使用同一摄像头与原250毫秒扫描间隔。 / Multiple frames only change the device's result gate control; still use the same camera to scan the original 250 millisecond interval.
describe('连续扫码与异步会话', () => {
  it('明确未收齐继续同一设备，完成只交付一次并停止', async () => {
    const h = createHarness(() => ({ data: 'frame' }));
    const found = vi.fn().mockReturnValueOnce(false);
    await h.controller.start(h.video, { onRawValue: found });
    h.frames[0]?.(0);
    expect(h.track.stop).not.toHaveBeenCalled(); expect(h.frames).toHaveLength(2);
    h.frames[1]?.(250);
    expect(found).toHaveBeenCalledTimes(2); expect(h.track.stop).toHaveBeenCalledOnce();
    h.frames[1]?.(500); expect(found).toHaveBeenCalledTimes(2);
    expect(h.video.play).toHaveBeenCalledOnce();
  });

  it('等待组帧期间不重入，缺帧返回后才继续扫描', async () => {
    const h = createHarness(() => ({ data: 'frame' }));
    let finish!: (result: void | false) => void;
    const found = vi.fn(() => new Promise<void | false>(resolve => { finish = resolve; }));
    await h.controller.start(h.video, { onRawValue: found });
    h.frames[0]?.(0); h.frames[0]?.(250);
    expect(found).toHaveBeenCalledOnce(); expect(h.frames).toHaveLength(1);
    expect(h.track.stop).not.toHaveBeenCalled();
    finish(false); await Promise.resolve();
    expect(h.frames).toHaveLength(2);
    h.frames[1]?.(500); expect(found).toHaveBeenCalledTimes(2);
    finish(); await Promise.resolve(); expect(h.track.stop).toHaveBeenCalledOnce();
  });

  it.each([false, undefined] as const)('取消后的迟到结果%s不会恢复摄像头', async result => {
    const h = createHarness(() => ({ data: 'frame' }));
    let finish!: (result: void | false) => void;
    const found = vi.fn(() => new Promise<void | false>(resolve => { finish = resolve; }));
    await h.controller.start(h.video, { onRawValue: found }); h.frames[0]?.(0);
    h.controller.stop(); finish(result); await Promise.resolve();
    expect(h.track.stop).toHaveBeenCalledOnce(); expect(h.frames).toHaveLength(1);
    h.frames[0]?.(500); expect(found).toHaveBeenCalledOnce();
  });

  it('旧异步失败不能停止新会话或向新会话报告错误', async () => {
    const oldTrack = { stop: vi.fn() }, nextTrack = { stop: vi.fn() };
    const media = vi.fn().mockResolvedValueOnce({ getTracks: () => [oldTrack] }).mockResolvedValueOnce({ getTracks: () => [nextTrack] });
    const frames: FrameRequestCallback[] = []; const failed = vi.fn();
    let reject!: (error: Error) => void;
    const controller = new ScannerController({ getUserMedia: media, isSecureContext: () => true, createCanvas: () => fakeCanvas(fakeContext()),
      requestFrame: callback => { frames.push(callback); return frames.length; }, cancelFrame: vi.fn(), decode: () => ({ data: 'frame' }) });
    await controller.start(fakeVideo(), { onRawValue: () => new Promise<void>((_, fail) => { reject = fail; }), onFailure: failed });
    frames[0]?.(0); controller.stop();
    await controller.start(fakeVideo(), { onRawValue: vi.fn(), onFailure: failed });
    reject(new Error('old request failed')); await Promise.resolve();
    expect(failed).not.toHaveBeenCalled(); expect(nextTrack.stop).not.toHaveBeenCalled();
    frames[1]?.(250); expect(nextTrack.stop).toHaveBeenCalledOnce();
    expect(oldTrack.stop).toHaveBeenCalledOnce();
  });

  it.each(['sync', 'async'])('%s处理失败只报告一次且释放摄像头', async mode => {
    const h = createHarness(() => ({ data: 'frame' })); const failed = vi.fn();
    const error = new Error('invalid frame');
    await h.controller.start(h.video, { onRawValue: () => { if (mode === 'sync') throw error; return Promise.reject(error); }, onFailure: failed });
    h.frames[0]?.(0); await Promise.resolve();
    expect(failed).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ kind: 'operation-failed', cause: error }));
    expect(h.track.stop).toHaveBeenCalledOnce(); expect(h.frames).toHaveLength(1);
    h.frames[0]?.(500); expect(failed).toHaveBeenCalledOnce();
  });

  it('通过公共UR恢复完成后才交付业务结果', async () => {
    const message='complete payload'.repeat(100), encoder=await QrSession.open('encode',message);
    const first=encoder.next().text, count=Number(first.split('/')[1]!.split('-')[1]);
    const raws=[first,...Array.from({length:count-1},()=>encoder.next().text)];encoder.close();
    let index=0;const h=createHarness(()=>({data:raws[index++]!})),delivered=vi.fn();
    const assemble=createQrAssembler();
    await h.controller.start(h.video,{onRawValue:async(raw):Promise<void|false>=>{
      const complete=await assemble(raw);if(complete===null)return false;delivered(complete);
    }});
    for(let n=0;n<raws.length;n++){
      h.frames[n]?.(n*800);
      if(n+1<raws.length){await vi.waitFor(()=>expect(h.frames).toHaveLength(n+2));expect(delivered).not.toHaveBeenCalled();}
    }
    await vi.waitFor(()=>expect(delivered).toHaveBeenCalledExactlyOnceWith(message));
    expect(h.track.stop).toHaveBeenCalledOnce();expect(h.video.play).toHaveBeenCalledOnce();assemble.close();
  });
});

describe('公共UR接收会话',()=>{
  async function frames(text:string){const encoder=await QrSession.open('encode',text);const first=encoder.next().text;
    const count=first.split('/').length===3?Number(first.split('/')[1]!.split('-')[1]):1;
    const result=[first,...Array.from({length:count-1},()=>encoder.next().text)];encoder.close();return result;}
  it('普通业务码不改变原文，静态UR恢复后才交付',async()=>{
    const accept=createQrAssembler();expect(await accept('account-code')).toBe('account-code');
    const [frame]=await frames('public short response');expect(await accept(frame!)).toBe('public short response');accept.close();
  });
  it('重复及乱序不提前完成，恢复后报告100进度',async()=>{
    const text='public-pq-response'.repeat(700),raw=await frames(text),progress=vi.fn(),accept=createQrAssembler(progress);
    expect(await accept(raw[0]!)).toBeNull();expect(await accept(raw[0]!)).toBeNull();
    let result:string|null=null;for(const frame of raw.slice(1).reverse())result=await accept(frame);
    expect(result).toBe(text);expect(progress).toHaveBeenLastCalledWith(100);accept.close();
  });
  it('拒绝混入其他消息，但保留本消息已收片段',async()=>{
    const a=await frames('message-a'.repeat(800)),b=await frames('message-b'.repeat(800)),accept=createQrAssembler();
    await accept(a[0]!);await expect(accept(b[0]!)).rejects.toThrow('不属于');
    let result:string|null=null;for(const frame of a.slice(1))result=await accept(frame);
    expect(result).toBe('message-a'.repeat(800));accept.close();
  });
  it('超时清除旧消息，允许重新接收新的消息',async()=>{
    const time=vi.spyOn(performance,'now').mockReturnValue(0),accept=createQrAssembler();
    try{const a=await frames('message-a'.repeat(800)),b=await frames('message-b'.repeat(800));
      await accept(a[0]!);time.mockReturnValue(300001);let result:string|null=null;
      for(const frame of b)result=await accept(frame);expect(result).toBe('message-b'.repeat(800));
    }finally{accept.close();time.mockRestore();}
  });
  it('坏帧不破坏后续接收，关闭后不能继续使用',async()=>{
    const accept=createQrAssembler();await expect(accept('UR:CITIZEN/INVALID')).rejects.toThrow();
    expect(await accept((await frames('valid message'))[0]!)).toBe('valid message');
    accept.close();await expect(accept('account-code')).rejects.toThrow('关闭');
  });
  it('保留输入长度、类型及分片边界校验',async()=>{
    const accept=createQrAssembler();await expect(accept('UR:CITIZEN/'+ 'A'.repeat(2049))).rejects.toThrow();
    await expect(accept('UR:BYTES/INVALID')).rejects.toThrow();
    await expect(accept('GMBQR1:invalid')).rejects.toThrow();
    const encoder=await QrSession.open('encode','x'.repeat(30000));let largest=0;
    for(let n=0;n<80;n++)largest=Math.max(largest,encoder.next().text.length);
    expect(largest).toBeLessThanOrEqual(2048);encoder.close();accept.close();
  });
});


it('相册大图同比例取样，不因图像接口尺寸限制丢失原扫码入口', async () => {
  const context = fakeContext(), canvas = fakeCanvas(context);
  const bitmap = {width: 8192, height: 4096, close: vi.fn()};
  const decode = vi.fn<QrDecoder>(() => ({data: 'large-photo-value'}));
  const controller = new ScannerController({decode, createCanvas: () => canvas,
    createImageBitmap: async () => bitmap as unknown as ImageBitmap});
  expect(await controller.scanImage(new File([], 'large.png', {type: 'image/png'}))).toBe('large-photo-value');
  expect(canvas.width).toBe(4096); expect(canvas.height).toBe(2048);
  expect(context.drawImage).toHaveBeenCalledWith(bitmap, 0, 0, 4096, 2048);
  expect(bitmap.close).toHaveBeenCalledOnce(); controller.dispose();
});


// 直接使用正式资源，覆盖模块失败后的重试和Frappe保留的一维码能力。 / Directly use official resources to cover the retry after module failure and the one-dimensional code ability retained by Frappe.
describe('官方WASM资源与全码型入口', () => {
  it('首次模块初始化失败后清除失败承诺，再次调用真实官方模块成功', async () => {
    const real = imageResources;
    const source = `let attempts=0;export default async options=>{if(++attempts===1)throw Error('finite first load failure');return (await import(${JSON.stringify(real.moduleUrl)})).default(options);}`;
    const retry = {...real,moduleUrl:'data:text/javascript,' + encodeURIComponent(source)};
    const image = {data:new Uint8ClampedArray(4).fill(255),width:1,height:1} as ImageData;
    await expect(readImage(image,{resources:retry})).rejects.toThrow('finite first load failure');
    await expect(readImage(image,{resources:retry})).resolves.toEqual([]);
  });
  it('Frappe全码型保留Code128，扫码签名入口仍限定QR', async () => {
    // 真源：ZXing-C++ 3.1.1 test/unit/oned/ODCode128ReaderTest.cpp的2001样例。 / True source: 2001 sample of ZXing-C++ 3.1.1 test/unit/oned/ODCode128ReaderTest.cpp.
    const runs = [10,2,1,1,2,3,2,2,2,1,2,3,1,2,2,2,1,2,2,3,1,1,2,2,2,2,3,3,1,1,1,2,10];
    const row:number[]=[];
    runs.forEach((count,index)=>row.push(...Array(count*3).fill(index%2===0?255:0)));
    const width=row.length,height=96,data=new Uint8ClampedArray(width*height*4).fill(255);
    for(let y=8;y<height-8;y++)for(let x=0;x<width;x++){
      const at=(y*width+x)*4;data[at]=data[at+1]=data[at+2]=row[x]!;
    }
    const image={data,width,height} as ImageData;
    const values=await readImage(image,{formats:'',resources:imageResources});
    expect(values.map(value=>value.text)).toEqual(['2001']);
    expect(values[0]?.format).toBe('Code 128');
    expect(await readImage(image,{resources:imageResources})).toEqual([]);
  });
});


// 直接执行两份Frappe正式入口，只有物理相机和DOM容器由测试控制。 / Directly execute two official entrances of Frappe, and only the physical camera and DOM container are controlled by the test.
for (const path of [
  '../../../../tuyubooking/upstream/frappe/frappe/public/js/frappe/scanner/index.js',
  '../../../../tuyufactory/imported/frappe/frappe/public/js/frappe/scanner/index.js',
]) describe(`Frappe正式扫码入口 ${path}`, () => {
  async function host(options: {multiple?: boolean} = {}) {
    const image=qrImage([0,122,116]), track={stop:vi.fn()}, element=document.createElement('div');
    const area={empty:vi.fn(()=>{element.replaceChildren();return area;}),append:vi.fn((child:Node)=>{element.append(child);return area;})};
    const media=vi.fn().mockResolvedValue({getTracks:()=>[track]});
    vi.stubGlobal('navigator',{mediaDevices:{getUserMedia:media}});
    const make=document.createElement.bind(document);
    vi.spyOn(document,'createElement').mockImplementation(((tag:string,...args:unknown[])=>{
      const value=make(tag,...args as []);
      if(tag==='video'){
        Object.defineProperties(value,{videoWidth:{value:image.width},videoHeight:{value:image.height},readyState:{value:2}});
        (value as HTMLVideoElement).play=vi.fn().mockResolvedValue(undefined);
      }
      return value;
    }) as typeof document.createElement);
    vi.spyOn(HTMLCanvasElement.prototype,'getContext').mockReturnValue({drawImage:vi.fn(),getImageData:()=>image} as unknown as CanvasRenderingContext2D);
    const decode=vi.fn(async (data:ImageData,options:{formats:string;resources:unknown})=>readImage(data,{formats:options.formats,
      resources:imageResources}));
    const frappe={provide:vi.fn(),ui:{} as {Scanner:new(options:unknown)=>any},dom:{set_unique_id:()=> 'scanner-fixture'}};
    const source=readFileSync(new URL(path,import.meta.url),'utf8');
    expect(source.startsWith('import {readImage} from "@gmb/protocol/image";')).toBe(true);
    new Function('readImage','frappe','$',source.replace(/^import[^\n]+\n/,''))(decode,frappe,()=>area);
    const onScan=vi.fn(),scanner=new frappe.ui.Scanner({container:element,on_scan:onScan,...options});
    return {scanner,onScan,decode,media,track,element};
  }
  function cleanup(){vi.useRealTimers();vi.restoreAllMocks();vi.unstubAllGlobals();}
  it('单次扫码原文仍在result.text，使用全码型与正式资源并释放设备',async()=>{
    try{const h=await host();await h.scanner.start_scan();
      expect(h.onScan).toHaveBeenCalledOnce();
      expect(h.onScan.mock.calls[0]?.[0]).toMatchObject({decodedText:'QR_V1',result:{text:'QR_V1'}});
      expect(h.decode.mock.calls[0]?.[1]).toEqual({formats:'',resources:{moduleUrl:'/assets/frappe/node_modules/@gmb/protocol/zxing.mjs',wasmUrl:'/assets/frappe/node_modules/@gmb/protocol/zxing.wasm'}});
      expect(h.track.stop).toHaveBeenCalledOnce();expect(h.element.children).toHaveLength(0);
    }finally{cleanup();}
  });
  it('连续扫码保留250像素指示框和10fps节奏，关闭停止后续识别',async()=>{
    try{vi.useFakeTimers();const h=await host({multiple:true});await h.scanner.start_scan();
      expect(h.element.querySelector('div[style*="250px"]')?.getAttribute('style')).toContain('width: 250px');
      expect(h.onScan).toHaveBeenCalledTimes(1);await vi.advanceTimersByTimeAsync(99);
      expect(h.onScan).toHaveBeenCalledTimes(1);await vi.advanceTimersByTimeAsync(1);
      expect(h.onScan).toHaveBeenCalledTimes(2);h.scanner.stop_scan();await vi.advanceTimersByTimeAsync(1000);
      expect(h.onScan).toHaveBeenCalledTimes(2);expect(h.track.stop).toHaveBeenCalledOnce();
    }finally{cleanup();}
  });
  it('取消后迟到的设备立即释放，不交付扫码结果',async()=>{
    try{const h=await host();let release!:(value:unknown)=>void;
      h.media.mockImplementation(()=>new Promise(resolve=>{release=resolve;}));
      const opening=h.scanner.start_scan();h.scanner.stop_scan();release({getTracks:()=>[h.track]});await opening;
      expect(h.track.stop).toHaveBeenCalledOnce();expect(h.decode).not.toHaveBeenCalled();expect(h.onScan).not.toHaveBeenCalled();
    }finally{cleanup();}
  });
  it('物理相机拒绝后释放半初始化窗口，允许重新开启',async()=>{
    try{const h=await host();h.media.mockRejectedValueOnce(new DOMException('denied','NotAllowedError'));
      await h.scanner.start_scan();expect(h.scanner.is_alive).toBe(false);expect(h.element.children).toHaveLength(0);
      await h.scanner.start_scan();expect(h.onScan).toHaveBeenCalledOnce();expect(h.track.stop).toHaveBeenCalledOnce();
    }finally{cleanup();}
  });
});

describe('ScannerView', () => {
  it('严格模式下码框只显示二维码，每800毫秒自动切换且卸载释放资源', async () => {
    await loadQrTransport();
    vi.useFakeTimers();
    const next=vi.spyOn(QrSession.prototype,'next'),close=vi.spyOn(QrSession.prototype,'close');
    const view=render(<StrictMode><SigningQr value={'public-sign-response'.repeat(100)} renderFrame={image => <div data-testid="qr-frame">{image}</div>}/></StrictMode>);
    try{
      await act(async()=>{for(let n=0;n<6;n++)await Promise.resolve()});
      expect(view.container.querySelector('svg path[fill="#007A74"]')).not.toBeNull();
      expect(view.getByTestId('qr-frame').querySelector('svg')).not.toBeNull();
      expect(view.getByTestId('qr-frame').textContent).toBe('');
      expect(view.queryAllByRole('button')).toHaveLength(0);
      expect(next).toHaveBeenCalledTimes(1);
      act(()=>vi.advanceTimersByTime(799));expect(next).toHaveBeenCalledTimes(1);
      act(()=>vi.advanceTimersByTime(1));expect(next).toHaveBeenCalledTimes(2);
      const second=view.container.querySelector('svg')!.innerHTML;
      act(()=>vi.advanceTimersByTime(800));expect(next).toHaveBeenCalledTimes(3);
      expect(view.container.querySelector('svg')!.innerHTML).not.toBe(second);
      view.unmount();act(()=>vi.runOnlyPendingTimers());
      expect(next).toHaveBeenCalledTimes(3);expect(close.mock.calls.length).toBeGreaterThanOrEqual(2);
    }finally{view.unmount();next.mockRestore();close.mockRestore();vi.useRealTimers();}
  });
  it('启用时启动统一控制器，停用和卸载时停止但不释放注入设备', async () => {
    const controller = new FakeController();
    const onRawValue = vi.fn();
    const view = render(
      <ScannerView controller={controller} onRawValue={onRawValue} />,
    );

    await waitFor(() => expect(controller.start).toHaveBeenCalledOnce());
    expect(controller.video).toBeInstanceOf(HTMLVideoElement);
    controller.callbacks?.onRawValue('raw-value');
    expect(onRawValue).toHaveBeenCalledWith('raw-value');

    view.rerender(
      <ScannerView
        active={false}
        controller={controller}
        onRawValue={onRawValue}
      />,
    );
    expect(controller.stop).toHaveBeenCalled();
    view.unmount();
    expect(controller.dispose).not.toHaveBeenCalled();
  });

  it('控制器启动失败统一交给 onFailure', async () => {
    const failure = new ScannerFailure(
      'camera-unavailable',
      '摄像头不可用',
    );
    const controller = new FakeController(failure);
    const onFailure = vi.fn();
    render(
      <ScannerView
        controller={controller}
        onRawValue={() => {}}
        onFailure={onFailure}
      />,
    );

    await waitFor(() => expect(onFailure).toHaveBeenCalledWith(failure));
  });
});

class FakeController implements ScannerControllerLike {
  readonly start = vi.fn(
    async (video: HTMLVideoElement, callbacks: ScannerCallbacks) => {
      this.video = video;
      this.callbacks = callbacks;
      if (this.failure !== undefined) throw this.failure;
    },
  );
  readonly stop = vi.fn();
  readonly dispose = vi.fn();
  video?: HTMLVideoElement;
  callbacks?: ScannerCallbacks;

  constructor(private readonly failure?: ScannerFailure) {}
}

it('更新回调使用最新函数，不重启设备；换控制器只停止旧控制器', async () => {
  const old = new FakeController(); const next = new FakeController(); const first = vi.fn(), latest = vi.fn();
  const view = render(<ScannerView controller={old} onRawValue={first} />);
  await waitFor(() => expect(old.start).toHaveBeenCalledOnce());
  view.rerender(<ScannerView controller={old} onRawValue={latest} />);
  old.callbacks?.onRawValue('new-callback'); expect(latest).toHaveBeenCalledExactlyOnceWith('new-callback'); expect(first).not.toHaveBeenCalled(); expect(old.start).toHaveBeenCalledOnce();
  view.rerender(<ScannerView controller={next} onRawValue={latest} />);
  await waitFor(() => expect(next.start).toHaveBeenCalledOnce()); expect(old.stop).toHaveBeenCalled();
  view.unmount(); expect(next.stop).toHaveBeenCalled(); expect(old.dispose).not.toHaveBeenCalled(); expect(next.dispose).not.toHaveBeenCalled();
});

it('未知启动错误转为统一错误对象，active=false不请求启动', async () => {
  const failure = new Error('synthetic failure'); const controller = new FakeController(); controller.start.mockRejectedValue(failure);
  const onFailure = vi.fn(); const view = render(<ScannerView active={false} controller={controller} onRawValue={vi.fn()} onFailure={onFailure} />);
  expect(controller.start).not.toHaveBeenCalled();
  view.rerender(<ScannerView controller={controller} onRawValue={vi.fn()} onFailure={onFailure} />);
  await waitFor(() => expect(onFailure).toHaveBeenCalledWith(expect.objectContaining({ kind: 'operation-failed', cause: failure })));
  view.unmount();
});

it('异步未收齐结果原样传给控制器，不重启或重建设备', async () => {
  const controller = new FakeController(); let finish!: (result: false) => void;
  const pending = new Promise<false>(resolve => { finish = resolve; });
  const onRawValue = vi.fn(() => pending);
  const view = render(<ScannerView controller={controller} onRawValue={onRawValue} />);
  await waitFor(() => expect(controller.start).toHaveBeenCalledOnce());
  const returned = controller.callbacks?.onRawValue('partial frame');
  expect(returned).toBe(pending); finish(false); await expect(returned).resolves.toBe(false);
  expect(controller.start).toHaveBeenCalledOnce(); expect(controller.stop).not.toHaveBeenCalled();
  view.unmount(); expect(controller.stop).toHaveBeenCalledOnce();
});

// 静态扫码金标：既有@rc-component/qrcode 1.1.3公开QRCodeSVG输出，内容QR_V1。 / Static scanning golden fixtures: existing @rc-component/qrcode 1.1.3 public QRCodeSVG output, content QR_V1.
// 运行测试不依赖编码器；这里只展开黑白网格，真正解码使用包内ZXing-C++ 3.1.1。 / Running the test does not rely on the encoder; only the black and white grid is deployed here, and the real decoding uses ZXing-C++ 3.1.1 in the package.
const modules = [
  '00000000000000000000000000000',
  '00000000000000000000000000000',
  '00000000000000000000000000000',
  '00000000000000000000000000000',
  '00001111111001110011111110000',
  '00001000001010100010000010000',
  '00001011101011101010111010000',
  '00001011101010100010111010000',
  '00001011101010001010111010000',
  '00001000001011011010000010000',
  '00001111111010101011111110000',
  '00000000000000010000000000000',
  '00000010011111010101111100000',
  '00000111100110011001000100000',
  '00000011101100111101110010000',
  '00000100100000000101010100000',
  '00000000101100011101101110000',
  '00000000000011010010011100000',
  '00001111111011100000000010000',
  '00001000001011110100110100000',
  '00001011101000110000001010000',
  '00001011101000110100010000000',
  '00001011101010000001110110000',
  '00001000001001001111000000000',
  '00001111111001111111100010000',
  '00000000000000000000000000000',
  '00000000000000000000000000000',
  '00000000000000000000000000000',
  '00000000000000000000000000000',
];
function qrImage(color: readonly number[] = [0, 0, 0]): ImageData {
  const scale = 4, width = modules.length * scale;
  const data = new Uint8ClampedArray(width * width * 4);
  for (let y = 0; y < width; y += 1) for (let x = 0; x < width; x += 1) {
    const value = modules[Math.floor(y / scale)]?.[Math.floor(x / scale)] === '1' ? 0 : 255;
    const offset = (y * width + x) * 4;
    data[offset] = value === 0 ? color[0]! : 255; data[offset + 1] = value === 0 ? color[1]! : 255; data[offset + 2] = value === 0 ? color[2]! : 255; data[offset + 3] = 255;
  }
  return { data, width, height: width } as ImageData;
}
