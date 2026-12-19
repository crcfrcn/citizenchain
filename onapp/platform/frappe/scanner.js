// 保留固定版 Frappe 的对话框和回调，以公民协议读取全部码型。
import { readImage } from '../../../crates/protocol/web/camera.ts';

const base = document.currentScript.src;
const resources = {
  moduleUrl: new URL('zxing.mjs', base).href,
  wasmUrl: new URL('zxing.wasm', base).href,
};

frappe.ui.Scanner = class extends frappe.ui.Scanner {
  scan() {
    void this.start_scan();
  }

  async start_scan() {
    if (this.is_alive) return;
    const session = Symbol();
    this.session = session;
    this.is_alive = true;
    const active = () => this.session === session;
    const video = document.createElement('video');
    video.setAttribute('playsinline', '');
    video.muted = true;
    video.style.width = '100%';
    const frame = document.createElement('div');
    frame.style.cssText = 'position:relative;width:100%';
    const guide = document.createElement('div');
    guide.style.cssText = 'position:absolute;left:50%;top:50%;width:250px;height:250px;max-width:100%;max-height:100%;transform:translate(-50%,-50%);border:2px solid white;box-sizing:border-box;pointer-events:none';
    frame.append(video, guide);
    this.$scan_area.empty().append(frame);

    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        video: { facingMode: 'environment' },
        audio: false,
      });
      if (!active()) {
        stream.getTracks().forEach(track => track.stop());
        return;
      }
      this.handler = stream;
      video.srcObject = stream;
      await video.play();
      if (!active()) return;
      const canvas = document.createElement('canvas');
      const context = canvas.getContext('2d', { willReadFrequently: true });
      if (!context) throw new Error('无法初始化扫码画面');
      const frameReady = async () => {
        if (!active()) return;
        let result;
        if (video.readyState >= 2 && video.videoWidth && video.videoHeight) {
          canvas.width = video.videoWidth;
          canvas.height = video.videoHeight;
          try {
            context.drawImage(video, 0, 0, canvas.width, canvas.height);
            [result] = await readImage(context.getImageData(0, 0, canvas.width, canvas.height), {
              formats: '', resources,
            });
          } catch {
            // 单帧无法读取时继续采集。
          }
        }
        if (!active()) return;
        if (result) {
          try {
            this.options.on_scan?.({
              decodedText: result.text,
              result: { text: result.text, format: result.format, points: result.position },
            });
          } catch (error) {
            console.error(error);
          }
          if (!active()) return;
          if (!this.options.multiple) {
            this.stop_scan();
            this.hide_dialog();
            return;
          }
        }
        this.timer = setTimeout(frameReady, 100);
      };
      await frameReady();
    } catch {
      if (active()) {
        this.stop_scan();
        this.hide_dialog();
      }
    }
  }

  stop_scan() {
    this.session = null;
    this.is_alive = false;
    clearTimeout(this.timer);
    this.timer = null;
    this.handler?.getTracks().forEach(track => track.stop());
    this.handler = null;
    this.$scan_area?.empty();
  }
};
