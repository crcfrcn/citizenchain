import {WindowNotice} from './help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 统一呈现待签二维码、响应扫描及签名状态反馈。 / Uniformly present the QR code to be signed, response scan and signature status feedback.

import type { ReactNode } from "react";
import { QrScanner } from "./scanner";
import { SigningQr } from "@citizenchain/protocol";

type ModalProps = {
  open: boolean;
  title: string;
  qrValue?: string;
  scanVersion?: number;
  countdownSeconds?: number;
  status?: CitizenSignatureStatus;
  statusTitle?: string;
  statusMessage?: ReactNode;
  error?: string | null;
  onScan: (responseJson: string) => void;
  onScanError: (error: string) => void;
  onCancel: () => void;
};

/**
 * Node 桌面端统一扫码签名弹窗。 / Node desktop unified code scanning signature pop-up window.
 *
 * 外层弹窗只处理居中遮罩和关闭行为，签名展示交给 / The outer pop-up window only handles the neutral masking and closing behavior, and the signature display is handed over to
 * CitizenSignaturePanel，业务页面只需要传入二维码内容和扫码回调。 / CitizenSignaturePanel, the business page only needs to input the QR code content and scan the code callback.
 */
export function CitizenSignatureModal({
  open,
  title,
  qrValue,
  scanVersion,
  countdownSeconds,
  status,
  statusTitle,
  statusMessage,
  error,
  onScan,
  onScanError,
  onCancel,
}: ModalProps) {
  useTranslation();
  if (!open) return null;

  return (
    <div className="citizen-signature-modal-overlay" onClick={onCancel}>
      <div className="citizen-signature-modal" onClick={(event) => event.stopPropagation()}>
        <div className="citizen-signature-modal-head">
          <h3>{t(title)}</h3>
          <button type="button" className="citizen-signature-modal-close" onClick={onCancel}>
            ×
          </button>
        </div>
        <CitizenSignaturePanel
          qrValue={qrValue}
          scanVersion={scanVersion}
          countdownSeconds={countdownSeconds}
          status={status}
          statusTitle={statusTitle}
          statusMessage={statusMessage}
          error={t(error ?? '')}
          onScan={onScan}
          onScanError={onScanError}
        />
      </div>
    </div>
  );
}

export type CitizenSignatureStatus = 'ready' | 'submitting' | 'success' | 'error';

type PanelProps = {
  qrValue?: string;
  scanVersion?: number;
  countdownSeconds?: number;
  status?: CitizenSignatureStatus;
  statusTitle?: string;
  statusMessage?: ReactNode;
  error?: string | null;
  onScan: (responseJson: string) => void;
  onScanError: (error: string) => void;
};

function defaultStatusTitle(status: CitizenSignatureStatus): string {
  if (status === 'submitting') return '正在识别签名';
  if (status === 'success') return '签名识别成功';
  if (status === 'error') return '签名识别失败';
  return '识别签名';
}

/**
 * 公民钱包扫码签名统一面板。 / CitizenWallet scans the code to sign the unified panel.
 *
 * 复用统一扫码顺序。尚无挑战码时先识别账户码，收到挑战后展示二维码并识别签名回执。
 * 不解析业务载荷、不展示签名账户地址，也不提交链上交易， / Do not analyze the business load, do not display the signed account address, and do not submit on-chain transactions,
 * 避免投票、转账、激活等流程耦合在一起。 / Avoid voting, transfer, activation and other processes being coupled.
 */
export function CitizenSignaturePanel({
  qrValue,
  scanVersion,
  countdownSeconds,
  status = 'ready',
  statusTitle,
  statusMessage,
  error,
  onScan,
  onScanError,
}: PanelProps) {
  useTranslation();
  const title = statusTitle ?? defaultStatusTitle(status);

  return (
    <div className="citizen-signature-panel">
      <section className="citizen-signature-pane citizen-signature-qr-pane">
        <div className="citizen-signature-pane-head">
          <h4>{t("扫码签名")}</h4>
          <p>{t("使用 公民钱包 扫描二维码，完成离线签名。")}</p>
        </div>
        <SigningQr value={qrValue || 'ONSTATE_QR_PLACEHOLDER'} renderFrame={image =>
          <div className="citizen-signature-qr-box" aria-hidden={!qrValue}>
            <div style={qrValue?undefined:{filter:'blur(3px)',opacity:0.4,pointerEvents:'none'}}>{image}</div>
          </div>} />
        <div className="citizen-signature-meta">
          {countdownSeconds != null && (
            <span>{t("有效时间: ")}{countdownSeconds} {t("秒")}</span>
          )}
        </div>
      </section>

      <section className="citizen-signature-pane citizen-signature-scan-pane">
        <div className="citizen-signature-pane-head">
          <h4>{t(qrValue ? "识别签名" : "识别账户码")}</h4>
          <p>{t(qrValue ? "识别 公民钱包 生成的签名二维码。" : "扫描身份CID号绑定的钱包账户码")}</p>
        </div>

        {status === 'ready' ? (
          <>
            <QrScanner key={scanVersion ?? qrValue} onScan={onScan} onError={onScanError} />
            {scanVersion!==undefined && error && <WindowNotice>{error}</WindowNotice>}
          </>
        ) : (
          <div className={`citizen-signature-status citizen-signature-status-${status}`}>
            <strong>{typeof title === 'string' ? t(title) : title}</strong>
            {status === 'error' && error ? <WindowNotice>{t(error ?? '')}</WindowNotice> : statusMessage ? <p>{typeof statusMessage === 'string' ? t(statusMessage) : statusMessage}</p> : null}
          </div>
        )}
      </section>
    </div>
  );
}
