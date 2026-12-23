import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 协调转账审阅、冷热签名、提交和执行结果展示。 / Coordinate transfer review, hot and cold signature, submission and implementation result display.

import { signatureSecondsRemaining } from '../client/citizenQr';
import { accountIdToCc58 } from "../client/cc58";
import { sanitizeError } from "../client/tauri";
import { CitizenSignaturePanel } from "../desktop/signing";
import { transactionApi as api } from "./api";
import { formatFen, quoteTransfers } from "./fee";
import type { SignMode, TransferSignRequestResult, TransferSubmitResult, TransferDraft, Wallet } from "./types";
import { useState, useEffect, useRef, useCallback } from 'react';
type Props = {
  wallet: Wallet;
    executionFee?: boolean;
    mode: TransferDraft['mode'];
    transfers: TransferDraft['transfers'];
  onClose: () => void;
  // 提交成功返回交易哈希时通知一次，与用户如何关闭弹窗无关。 / It is notified once when the submission successfully returns to the transaction hash, which has nothing to do with how the user closes the pop-up window.
    onSuccess: (result: TransferSubmitResult) => void;
};
type FlowStep = 'confirm' | 'qr' | 'submit' | 'done' | 'error';
function signModeLabel(signMode: SignMode): string {
  switch (signMode) {
    case 'hot':
      return '热签（矿工钱包签名）';
    case 'cold':
      return '冷签（公民钱包离线签名）';
    default:
      throw new Error(t("不支持的 signMode: {{v0}}", {v0: String(signMode)}));
  }
}
function confirmButtonLabel(signMode: SignMode): string {
  switch (signMode) {
    case 'hot':
      return '确认并提交';
    case 'cold':
      return '确认转账';
    default:
      throw new Error(t("不支持的 signMode: {{v0}}", {v0: String(signMode)}));
  }
}
export function TransferSigningFlow({ wallet, executionFee = true, mode, transfers, onClose, onSuccess }: Props) {
  useTranslation();
  const [step, setStep] = useState<FlowStep>('confirm');
  const [signRequest, setSignRequest] = useState<TransferSignRequestResult | null>(null);
  const [requestJson, setRequestJson] = useState('');
  const [countdown, setCountdown] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [txHash, setTxHash] = useState<string | null>(null);
  const [unlockPassword, setUnlockPassword] = useState('');
  const [busy, setBusy] = useState(false);
  // 状态更新前也可能重复点击或扫码；提交成功后保持锁定至关闭，失败才允许重试。 / You may also click or scan the code repeatedly before the status update; after successful submission, keep pinned until closed, and fail to allow retry.
  const inFlight = useRef(false);
  const signRequestRef = useRef(signRequest);
  signRequestRef.current = signRequest;
  const isHot = wallet.signMode === 'hot';
    const quote = quoteTransfers(transfers);
  useEffect(() => {
        if (step !== 'qr' || !requestJson)
            return;
    if (countdown <= 0) {
      setError('签名请求已过期，请重新操作');
      setStep('error');
      return;
    }
    const timer = setTimeout(() => setCountdown(signatureSecondsRemaining(requestJson)), 1000);
    return () => clearTimeout(timer);
  }, [step, countdown, requestJson]);
  const handleConfirm = useCallback(async () => {
        if (inFlight.current)
            return;
    inFlight.current = true;
    setBusy(true);
    setError(null);
    let submitted = false;
    try {
      switch (wallet.signMode) {
        case 'hot': {
          if (!unlockPassword.trim()) {
            setError('请输入设备开机密码');
            return;
          }
          setStep('submit');
                    const result = await api.submitHotTransfer(wallet.accountId, mode, transfers, unlockPassword);
          setUnlockPassword('');
          setTxHash(result.txHash);
          setStep('done');
          submitted = true;
                    onSuccess(result);
          return;
        }
        case 'cold': {
                    const result = await api.buildColdTransferRequest(wallet.accountId, mode, transfers);
          setSignRequest(result);
          setRequestJson(result.requestJson);
          setCountdown(signatureSecondsRemaining(result.requestJson));
          setStep('qr');
          return;
        }
        default:
          throw new Error(t("不支持的 signMode: {{v0}}", {v0: String(wallet.signMode)}));
      }
        }
        catch (e) {
      setError(sanitizeError(e));
      setStep('error');
        }
        finally {
      inFlight.current = submitted;
      setBusy(false);
    }
    }, [wallet.accountId, wallet.signMode, mode, transfers, unlockPassword, onSuccess]);
  const handleScanResult = useCallback(async (responseText: string) => {
        if (inFlight.current)
            return;
    if (wallet.signMode !== 'cold') {
      setError('只有 Cold 钱包可以提交离线扫码签名');
      setStep('error');
      return;
    }
    const req = signRequestRef.current;
    if (!req) {
      setError('签名请求数据丢失，请重试');
      setStep('error');
      return;
    }
    inFlight.current = true;
    setStep('submit');
    try {
            const result = await api.submitColdTransfer(wallet.accountId, req.requestId, req.expectedPayloadHash, req.callDataHex, req.signNonce, req.signBlockNumber, responseText);
      setTxHash(result.txHash);
      setStep('done');
            onSuccess(result);
        }
        catch (e) {
      inFlight.current = false;
      setError(sanitizeError(e));
      setStep('error');
    }
  }, [wallet.accountId, wallet.signMode, onSuccess]);
    return (<div className="transfer-signing-overlay">
      <div className={`transfer-signing-modal ${step === 'qr' ? 'signature-flow-modal' : ''}`}>
        {/* 统一右上角关闭叉 / Unify the closed fork in the upper right corner */}
        <div className="transfer-signing-header">
          <h3>{t("转账")}</h3>
          <span className="transfer-signing-close" onClick={onClose}>&times;</span>
        </div>

        {step === 'confirm' && (<div className="transfer-signing-body">
            <div className="transfer-signing-summary">
              <div className="transfer-signing-row">
                <span className="transfer-signing-label">{t("付款地址")}</span>
                <span className="transfer-signing-value">{accountIdToCc58(wallet.accountId)}</span>
              </div>
              <div className="transfer-signing-row"><span className="transfer-signing-label">{t("交易模式")}</span><span className="transfer-signing-value">{mode === 'batch_all' ? t("整批成功") : mode === 'force_batch' ? t("逐笔成功") : mode === 'batch' ? t("遇错停止") : t("单笔转账")}</span></div>
              {transfers.map((item, index) => <div className="transfer-signing-item" key={index}>
                {mode !== 'transfer' && <strong>{t("第")}{index + 1}{t("笔")}</strong>}
                <div className="transfer-signing-row"><span className="transfer-signing-label">{t("收款地址")}</span><span className="transfer-signing-value">{item.toAddress}</span></div>
                {mode !== 'transfer' && <div>{t("金额：")}{formatFen(item.amountFen)} {t("元")}</div>}
                {item.remark && <div className="transfer-signing-row"><span className="transfer-signing-label">{t("备注")}</span><span className="transfer-signing-value">{item.remark}</span></div>}
              </div>)}
              <div className="transfer-signing-row"><span className="transfer-signing-label">{t("转账金额")}</span><span className="transfer-signing-value">{formatFen(quote.amount)} {t("元")}</span></div>
              <div className="transfer-signing-row"><span className="transfer-signing-label">{t("预估手续费")}</span><span className="transfer-signing-value">{formatFen(quote.fee)} {t("元（全部成功）")}</span></div>
              <div className="transfer-signing-row"><span className="transfer-signing-label">{t("合计")}</span><span className="transfer-signing-value">{formatFen(quote.total)} {t("元")}</span></div>
              {(!executionFee || mode === 'batch_all') && <p>{!executionFee ? t("当前Runtime按历史规则外层预扣，执行失败仍收费。") : t("任一笔失败，整批本金、手续费和分账一起回滚。")}</p>}
              <div className="transfer-signing-row">
                <span className="transfer-signing-label">{t("签名方式")}</span>
                <span className="transfer-signing-value">{t(signModeLabel(wallet.signMode) ?? '')}</span>
              </div>
            </div>
            {isHot && (<div className="transfer-signing-password">
                <label>{t("设备开机密码")}</label>
                <input type="password" value={unlockPassword} onChange={(e) => setUnlockPassword(e.target.value)} placeholder={t("请输入设备开机密码")} autoFocus/>
              </div>)}
            {error && <WindowNotice>{t(error ?? '')}</WindowNotice>}
            <div className="transfer-signing-actions">
              <button className="transfer-signing-confirm" onClick={handleConfirm} disabled={busy || (isHot && !unlockPassword.trim())}>
                {t(confirmButtonLabel(wallet.signMode) ?? '')}
              </button>
              <button className="cancel-button" onClick={onClose}>{t("取消")}</button>
            </div>
          </div>)}

        {step === 'qr' && (<div className="transfer-signing-body">
            <CitizenSignaturePanel qrValue={requestJson} countdownSeconds={countdown} onScan={handleScanResult} onScanError={(e) => { setError(e); setStep('error'); }}/>
          </div>)}

        {step === 'submit' && (<div className="transfer-signing-body">
            <p className="qr-instruction">{t("提交中...")}</p>
          </div>)}

        {step === 'done' && (<div className="transfer-signing-body">
            <div className="transfer-success">
              <WindowNotice tone="success">{t("转账已提交")}</WindowNotice>
              {txHash && <code className="tx-hash">{t("交易哈希: ")}{txHash}</code>}
            </div>
            <button className="transfer-signing-confirm" onClick={onClose}>
              {t("完成")}</button>
          </div>)}

        {step === 'error' && (<div className="transfer-signing-body">
            <WindowNotice>{t(error ?? '')}</WindowNotice>
            <button className="transfer-signing-confirm" onClick={() => { setError(null); setStep('confirm'); }}>
              {t("重试")}</button>
          </div>)}
          </div>
    </div>);
}
