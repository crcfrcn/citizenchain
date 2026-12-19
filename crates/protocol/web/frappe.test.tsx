// @vitest-environment jsdom
// 将固定 Frappe 原入口与实际构建的 Desk 扫码资产一起执行。
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, isAbsolute, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { compileFunction, constants } from 'node:vm';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { code128Image } from './fixtures';

const protocol = process.cwd();
const lock = JSON.parse(readFileSync(resolve(protocol, '../../../onapp/tuyufood/sources.lock.json'), 'utf8')).apps.frappe;
const sourcePath = 'frappe/public/js/frappe/scanner/index.js';

function fixture() {
  const source = process.env.ONAPP_TEST_FRAPPE_SOURCE;
  const runtime = process.env.ONAPP_TEST_FRAPPE_RUNTIME;
  if (!source || !runtime || !isAbsolute(source) || !isAbsolute(runtime)) {
    throw Error('Frappe 联验需要固定源码检出和已构建运行件的绝对路径');
  }
  const git = (args: string[]) => execFileSync('git', ['-C', source, ...args], { encoding: 'utf8' });
  expect(git(['rev-parse', 'HEAD']).trim()).toBe(lock.commit);
  const stock = git(['show', `${lock.commit}:${sourcePath}`]);
  expect(readFileSync(join(runtime, 'bench/apps/frappe', sourcePath), 'utf8')).toBe(stock);
  const assets = join(runtime, 'bench/sites/assets');
  const entries = JSON.parse(readFileSync(join(assets, 'assets.json'), 'utf8'));
  const url = entries['onapp-scanner.bundle.js'] as string;
  expect(url).toMatch(/^\/assets\/frappe\/onapp\/[0-9a-f]{64}\/scanner\.js$/u);
  const scanner = join(assets, url.slice('/assets/'.length));
  for (const name of ['zxing.mjs', 'zxing.wasm']) {
    expect(readFileSync(join(dirname(scanner), name))).toEqual(readFileSync(join(protocol, name)));
  }
  return { stock, scanner };
}

function host(options: { multiple?: boolean } = {}) {
  const { stock, scanner } = fixture();
  const image = code128Image();
  const track = { stop: vi.fn() }, element = document.createElement('div');
  const area = {
    empty: vi.fn(() => { element.replaceChildren(); return area; }),
    append: vi.fn((child: Node) => { element.append(child); return area; }),
  };
  const media = vi.fn().mockResolvedValue({ getTracks: () => [track] });
  vi.stubGlobal('navigator', { mediaDevices: { getUserMedia: media } });
  const make = document.createElement.bind(document);
  vi.spyOn(document, 'createElement').mockImplementation(((tag: string) => {
    const value = make(tag);
    if (tag === 'video') {
      Object.defineProperties(value, {
        videoWidth: { value: image.width }, videoHeight: { value: image.height }, readyState: { value: 2 },
      });
      (value as HTMLVideoElement).play = vi.fn().mockResolvedValue(undefined);
    }
    return value;
  }) as typeof document.createElement);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    drawImage: vi.fn(), getImageData: () => image,
  } as unknown as CanvasRenderingContext2D);
  vi.spyOn(document, 'currentScript', 'get').mockReturnValue({ src: pathToFileURL(scanner).href } as HTMLScriptElement);
  const frappe = { provide: vi.fn(), ui: { Scanner: null as any }, dom: { set_unique_id: () => 'scanner-fixture' } };
  new Function('frappe', '$', stock)(frappe, () => area);
  const original = frappe.ui.Scanner;
  compileFunction(readFileSync(scanner, 'utf8'), ['frappe'], {
    filename: scanner,
    importModuleDynamically: constants.USE_MAIN_CONTEXT_DEFAULT_LOADER,
  })(frappe);
  const onScan = vi.fn();
  const controller = new frappe.ui.Scanner({ container: element, on_scan: onScan, ...options });
  expect(controller).toBeInstanceOf(original);
  expect(controller.make_dialog).toBe(original.prototype.make_dialog);
  return { controller, onScan, media, track, element };
}

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('链上应用固定 Frappe 扫码入口', () => {
  it('以随包 WASM 解码一维码，保留原回调并释放相机', async () => {
    const h = host();
    await h.controller.start_scan();
    expect(h.onScan).toHaveBeenCalledExactlyOnceWith({
      decodedText: '2001', result: { text: '2001', format: 'Code 128', points: expect.anything() },
    });
    expect(h.track.stop).toHaveBeenCalledOnce();
    expect(h.element.children).toHaveLength(0);
  });

  it('连续扫码保留 250 像素指示框和 10fps，关闭后释放设备', async () => {
    vi.useFakeTimers();
    const h = host({ multiple: true });
    await h.controller.start_scan();
    expect(h.element.querySelector('div[style*="250px"]')).not.toBeNull();
    await vi.advanceTimersByTimeAsync(99);
    expect(h.onScan).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(h.onScan).toHaveBeenCalledTimes(2);
    h.controller.stop_scan();
    await vi.advanceTimersByTimeAsync(1000);
    expect(h.onScan).toHaveBeenCalledTimes(2);
    expect(h.track.stop).toHaveBeenCalledOnce();
  });

  it('取消后立即回收迟到的设备，并允许权限失败后重试', async () => {
    const h = host();
    let release!: (value: unknown) => void;
    h.media.mockImplementationOnce(() => new Promise(resolve => { release = resolve; }));
    const opening = h.controller.start_scan();
    h.controller.stop_scan();
    release({ getTracks: () => [h.track] });
    await opening;
    expect(h.track.stop).toHaveBeenCalledOnce();
    expect(h.onScan).not.toHaveBeenCalled();
    h.media.mockRejectedValueOnce(new DOMException('denied', 'NotAllowedError'));
    await h.controller.start_scan();
    expect(h.controller.is_alive).toBe(false);
    expect(h.element.children).toHaveLength(0);
    await h.controller.start_scan();
    expect(h.onScan).toHaveBeenCalledOnce();
    expect(h.track.stop).toHaveBeenCalledTimes(2);
  });
});
