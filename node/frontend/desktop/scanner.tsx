import {WindowNotice} from './MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 管理桌面二维码扫描及地址码识别弹窗。 / Manage desktop QR code scanning and address code recognition pop-up windows.

import { ScannerView, createQrAssembler } from "@citizenchain/protocol";
import { parseAddressQr, type AddressScanResult } from "../client/parseAddressQr";
import { useState, useCallback, useEffect, useRef } from "react";



// 节点产品扫码外壳：视觉遮罩留在产品内，设备识别统一交给仓库共享适配器。 / Node product scanning shell: the visual mask remains in the product, and the device identification is uniformly handed over to the repository sharing adapter.


type ScannerProps = {
  onScan: (data: string) => void;
  onError: (error: string) => void;
};

export function QrScanner({ onScan, onError }: ScannerProps) {
  useTranslation();
  const [ready, setReady] = useState(false);
  const [cameraError, setCameraError] = useState<string | null>(null);

  const session = useRef(0);
  useEffect(() => () => { session.current += 1; }, []);
  const [progress, setProgress] = useState(0);
  const assembler = useRef<ReturnType<typeof createQrAssembler> | null>(null);
  useEffect(() => {
    setProgress(0);
    const current = assembler.current ??= createQrAssembler(setProgress);
    return () => { current.close(); if (assembler.current === current) assembler.current = null; };
  }, [cameraError]);
  const assemble = (raw: string) => (assembler.current ??= createQrAssembler(setProgress))(raw);
  const detected = async (raw: string): Promise<void | false> => {
    const current = session.current;
    try {
      const complete = await assemble(raw);
      if (current !== session.current) return;
      if (complete === null) return false;
      onScan(complete);
    } catch (error) {
      if (current === session.current) onError(String(error));
      return false;
    }
  };
  return (
    <div className="qr-scanner-shell">
    <div className="qr-scanner-wrapper">
      {!cameraError && (
        <ScannerView
          className="qr-scanner-video"
          onRawValue={detected}
          onReady={() => setReady(true)}
          onFailure={(failure) => {
            session.current += 1;
            if (failure.kind === 'camera-unavailable' || failure.kind === 'operation-failed') {
              setReady(false);
              setCameraError(failure.message);
            } else {
              onError(failure.message);
            }
          }}
        />
      )}
      <div className="qr-scanner-overlay">
        {ready ? <div className="qr-scanner-frame" /> : (
          <div className="qr-scanner-notice">
            {cameraError ? <WindowNotice>{cameraError}</WindowNotice> : <p role="status">{t("正在准备摄像头")}</p>}
            {cameraError && (
              <button type="button" className="cancel-button" onClick={() => { session.current += 1; setCameraError(null); }}>
                {t("重新打开相机")}</button>
            )}
          </div>
        )}
      </div>
    </div>
    {/* 进度与左侧有效时间共用画面外的元数据样式，不覆盖摄像头。 / The progress and the effective time on the left share the metadata style outside the screen and do not cover the camera. */}
    <div className="citizen-signature-meta" role="status">
      {progress > 0 && progress < 100 ? t("正在接收签名 {{v0}}%", {v0: progress}) : null}
    </div>
    </div>
  );
}

// 扫码填入地址弹层：复用 QrScanner，解析结果后回调。 / Scan the code to fill in the address pop-up layer: reuse QrScanner, parse the results and call back.


type AddressProps = {
  onResult: (result: AddressScanResult) => void;
  onClose: () => void;
};

export function AddressScanModal({ onResult, onClose }: AddressProps) {
  useTranslation();
  const [error, setError] = useState<string | null>(null);
  const [scanKey, setScanKey] = useState(0);
  useEffect(() => {
    const close = (event: KeyboardEvent) => {if (event.key === 'Escape') {event.stopPropagation();onClose();}};
    document.addEventListener('keydown', close);
    return () => document.removeEventListener('keydown', close);
  }, [onClose]);

  const handleScan = useCallback((data: string) => {
    try {
      const result = parseAddressQr(data);
      onResult(result);
    } catch (e) {
      setError(e instanceof Error ? e.message : '解析失败');
      // 重新挂载 QrScanner 继续扫 / Re-load QrScanner and continue scanning
      setScanKey((k) => k + 1);
    }
  }, [onResult]);

  const handleError = useCallback((msg: string) => {
    setError(msg);
  }, []);

  return (
    <div className="address-scan-modal-mask" onClick={onClose}>
      <div className="address-scan-modal" role="dialog" aria-modal="true" aria-label={t('扫描收款地址二维码')} onClick={(e) => e.stopPropagation()}>
        <p className="qr-instruction">{t("扫描收款地址二维码")}</p>
        <QrScanner key={scanKey} onScan={handleScan} onError={handleError} />
        {error && <WindowNotice>{t(error ?? '')}</WindowNotice>}
      </div>
    </div>
  );
}
