import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 采集升级原因、WASM及PoW参数，审阅并冷签运行时升级提案。 / Collect the reasons for upgrading, WASM and PoW parameters, review and sign the upgrade proposal at runtime.

import { signatureSecondsRemaining } from '../client/citizenQr';

import { sanitizeError } from "../client/tauri";
import { accountIdToCc58 } from "../client/cc58";
import { CitizenSignaturePanel } from "../desktop/signing";
import { TransferProposalDialog, type TransferProposalStep } from "../multisig/TransferProposalDialog";
import { runtimeUpgradeApi as api } from "./api";
import type { RoleSigner } from "../institution/council";
import type { PowDifficultyParams, ProposeUpgradeRequestResult } from "./api";
// 运行期协议升级页：提交 WASM 提案,走联合投票流程。 / Operation period agreement upgrade page: submit the WASM proposal and go through the joint voting process.
import { useState, useEffect, useRef, useCallback } from 'react';
import { open } from '@tauri-apps/plugin-dialog';

type Props = {
  actorCidNumber: string;
  institutionName: string;
  roleSigners: RoleSigner[];
  onBack: () => void;
  onSuccess: () => void;
};

export function ProtocolUpgradeProposalPage({ actorCidNumber, institutionName, roleSigners, onBack, onSuccess }: Props) {
  useTranslation();
  const [wasmPath, setWasmPath] = useState('');
  const [wasmFileName, setWasmFileName] = useState('');
  const [reason, setReason] = useState('');
  const [selectedSignerAccountId, setSelectedSignerAccountId] = useState(
    roleSigners.length === 1 ? roleSigners[0].accountId : ''
  );
  const [step, setStep] = useState<TransferProposalStep>('form');
  const [signRequest, setSignRequest] = useState<ProposeUpgradeRequestResult | null>(null);
  const [requestJson, setRequestJson] = useState('');
  const [countdown, setCountdown] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [txHash, setTxHash] = useState<string | null>(null);
  const [building, setBuilding] = useState(false);
  const [powParams, setPowParams] = useState<PowDifficultyParams | null>(null);
  const [showPowAdvanced, setShowPowAdvanced] = useState(false);
  const [powLoadError, setPowLoadError] = useState<string | null>(null);
  const [loadingPowParams, setLoadingPowParams] = useState(true);

  const signRequestRef = useRef(signRequest);
  const selectedSignerAccountIdRef = useRef(selectedSignerAccountId);
  const wasmPathRef = useRef(wasmPath);
  const reasonRef = useRef(reason);
  const powParamsRef = useRef(powParams);
  signRequestRef.current = signRequest;
  selectedSignerAccountIdRef.current = selectedSignerAccountId;
  wasmPathRef.current = wasmPath;
  reasonRef.current = reason;
  powParamsRef.current = powParams;

  const loadPowParams = useCallback(async () => {
    setLoadingPowParams(true);
    try {
      setPowParams(await api.getPowDifficultyParams());
      setPowLoadError(null);
    } catch (e) {
      setPowLoadError(sanitizeError(e));
    } finally {
      setLoadingPowParams(false);
    }
  }, []);

  useEffect(() => { void loadPowParams(); }, [loadPowParams]);

  useEffect(() => {
    if (step !== 'qr' || !requestJson) return;
    if (countdown <= 0) { setError('签名请求已过期，请重新操作'); setStep('error'); return; }
    const timer = setTimeout(() => setCountdown(signatureSecondsRemaining(requestJson)), 1000);
    return () => clearTimeout(timer);
  }, [step, countdown, requestJson]);

  const handlePickFile = useCallback(async () => {
    try {
      const selected = await open({
        title: '选择 runtime WASM 文件',
        filters: [{ name: 'WASM', extensions: ['wasm'] }],
        multiple: false,
        directory: false,
      });
      if (selected) {
        setWasmPath(selected);
        const parts = selected.replace(/\\/g, '/').split('/');
        setWasmFileName(parts[parts.length - 1] || selected);
      }
    } catch (e) {
      setError(sanitizeError(e));
    }
  }, []);

  const handleBuildRequest = useCallback(async () => {
    if (!wasmPath.trim() || !selectedSignerAccountId || !reason.trim() || !powParams) return;
    const reasonBytes = new TextEncoder().encode(reason.trim()).length;
    if (reasonBytes > 1024) {
      setError(t("升级理由不能超过 1024 字节，当前 {{v0}} 字节", {v0: reasonBytes}));
      return;
    }
    if (Object.values(powParams).some((value) => !Number.isSafeInteger(value) || value < 1)) {
      setError('PoW 参数必须是可准确表示的正整数');
      return;
    }
    if (powParams.paramsVersion > 0xffffffff || powParams.algorithmVersion > 0xffff
      || powParams.adjustmentInterval > 0xffffffff) {
      setError('PoW 参数超出链上字段范围');
      return;
    }
    setBuilding(true);
    setError(null);
    try {
      const result = await api.buildProposeUpgradeRequest(
        selectedSignerAccountId,
        actorCidNumber,
        wasmPath.trim(),
        reason.trim(),
        powParams,
      );
      setSignRequest(result);
      setRequestJson(result.requestJson);
      setCountdown(signatureSecondsRemaining(result.requestJson));
      setStep('qr');
    } catch (e) {
      setError(sanitizeError(e));
      setStep('error');
    } finally {
      setBuilding(false);
    }
  }, [actorCidNumber, wasmPath, selectedSignerAccountId, reason, powParams]);

  const handleScanResult = useCallback(async (responseText: string) => {
    const req = signRequestRef.current;
    const signerAccountId = selectedSignerAccountIdRef.current;
    const path = wasmPathRef.current.trim();
    const reasonVal = reasonRef.current.trim();
    const params = powParamsRef.current;
    if (!req || !signerAccountId || !params) { setError('签名请求数据丢失，请重试'); setStep('error'); return; }
    setStep('submit');
    try {
      const result = await api.submitProposeUpgrade(
        req.requestId, signerAccountId, req.expectedPayloadHash,
        actorCidNumber,
        path, reasonVal, params,
        req.signNonce, req.signBlockNumber, responseText,
      );
      setTxHash(result.txHash);
      setStep('done');
    } catch (e) {
      setError(sanitizeError(e));
      setStep('error');
    }
  }, [actorCidNumber]);

  const canSubmit = wasmPath.trim() && selectedSignerAccountId && reason.trim() && powParams;

  return (
    <TransferProposalDialog
      title={t("协议升级")}
      institutionName={institutionName}
      step={step}
      generating={building}
      signDisabled={!canSubmit}
      onCancel={onBack}
      onSign={handleBuildRequest}
      onComplete={onSuccess}
      onRetry={() => { setError(null); setStep('form'); }}
    >
      <p className="upgrade-proposal-hint">
        {t("提交运行期协议升级提案，进入联合投票流程。")}</p>

      {step === 'form' && (
        <div className="create-proposal-form">
          {error && <WindowNotice>{t(error ?? '')}</WindowNotice>}
          {powLoadError && (
            <WindowNotice>
              {t(powLoadError ?? '')}{' '}
              <button type="button" className="metric-help-button"
                onClick={() => { void loadPowParams(); }} disabled={loadingPowParams}>
                {t("重试读取")}</button>
            </WindowNotice>
          )}

          <div className="wallet-form-field">
            <label htmlFor="upgrade-reason">{t("升级理由")}</label>
            <textarea
              id="upgrade-reason"
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              placeholder={t("请输入本次升级的理由说明")}
              rows={6}
              maxLength={1024}
              disabled={building}
            />
          </div>

          <div className="wallet-form-field">
            <label>{t("Runtime WASM 文件")}</label>
            <div className="upgrade-file-picker">
              <button className="upgrade-file-button" onClick={handlePickFile} disabled={building}>
                {t("选择文件")}</button>
              <span className="upgrade-file-name">
                {wasmFileName || t("未选择文件")}
              </span>
            </div>
          </div>

          {powParams && (
            <div className="wallet-form-field">
              <div className="metric-label metric-label-with-help" style={{ justifyContent: 'space-between' }}>
                <span>{t("设置 PoW 参数")}</span>
                <button
                  type="button"
                  className="metric-help-button"
                  aria-expanded={showPowAdvanced}
                  aria-controls="upgrade-pow-params"
                  onClick={() => setShowPowAdvanced((shown) => !shown)}
                  disabled={building}
                >
                  {t("高级设置")}</button>
              </div>
              <div id="upgrade-pow-params" hidden={!showPowAdvanced}>
                {([
                  ['paramsVersion', t("参数版本")],
                  ['algorithmVersion', t("算法版本")],
                  ['targetBlockTimeMs', t("平均目标时间（毫秒）")],
                  ['adjustmentInterval', t("调整窗口（块）")],
                  ['maxAdjustUpFactor', t("最大上调倍率")],
                  ['maxAdjustDownDivisor', t("最大下调分母")],
                ] as const).map(([field, label]) => (
                  <label key={field}>{t(label)}
                    <input
                      type="number"
                      min={1}
                      value={powParams[field]}
                      onChange={(e) => setPowParams({
                        ...powParams,
                        [field]: Number(e.target.value),
                      })}
                      disabled={building}
                    />
                  </label>
                ))}
              </div>
            </div>
          )}

          <div className="wallet-form-field">
            <label htmlFor="upgrade-signer">{t("发起岗位人员")}</label>
            {roleSigners.length === 0 ? (
              <p className="upgrade-no-wallet">{t("无已授权岗位")}</p>
            ) : (
              <select
                id="upgrade-signer"
                value={selectedSignerAccountId}
                onChange={(e) => setSelectedSignerAccountId(e.target.value)}
                disabled={roleSigners.length <= 1 || building}
              >
                {roleSigners.length === 1 ? (
                  <option value={roleSigners[0].accountId}>{accountIdToCc58(roleSigners[0].accountId)}</option>
                ) : (
                  <>
                    <option value="">{t("请选择…")}</option>
                    {roleSigners.map((w) => (
                      <option key={w.accountId} value={w.accountId}>{accountIdToCc58(w.accountId)}</option>
                    ))}
                  </>
                )}
              </select>
            )}
          </div>
        </div>
      )}

      {step === 'qr' && (
        <div className="vote-signing-body">
          <CitizenSignaturePanel
            qrValue={requestJson}
            countdownSeconds={countdown}
            onScan={handleScanResult}
            onScanError={(e) => { setError(e); setStep('error'); }}
          />
        </div>
      )}

      {step === 'submit' && (
        <div className="vote-signing-body">
          <p className="qr-instruction">{t("正在验证签名并提交升级提案…")}</p>
        </div>
      )}

      {step === 'done' && (
        <div className="vote-signing-body">
          <div className="vote-success">
            <WindowNotice tone="success">{t("升级提案交易已提交")}</WindowNotice>
            {txHash && <code className="tx-hash">{t("交易哈希: ")}{txHash}</code>}
          </div>
          <p className="upgrade-done-note">{t("等待链上确认，最终确认后可在提案列表查看。")}</p>
        </div>
      )}

      {step === 'error' && (
        <div className="vote-signing-body">
          <WindowNotice>{t(error ?? '')}</WindowNotice>
        </div>
      )}
    </TransferProposalDialog>
  );
}
