import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示GRANDPA轮换或紧急恢复，协调冷签及生效状态读取。 / Show GRANDPA rotation or emergency recovery, and coordinate cold signature and effective status reading.

import { signatureSecondsRemaining } from '../client/citizenQr';

import { sanitizeError } from "../client/tauri";
import { accountIdToCc58 } from "../client/cc58";
import { CitizenSignaturePanel } from "../desktop/signing";
import { TransferProposalDialog, type TransferProposalStep } from "../multisig/TransferProposalDialog";
import type { RoleSigner } from "../institution/council";
import { grandpaKeyChangeApi as api } from "./api";
import type { GrandpaChangeKind, GrandpaKeyChangeRequest, GrandpaKeyChangeStatus } from "./types";
import { useCallback, useEffect, useRef, useState } from 'react';

type Props = {
  actorCidNumber: string;
  institutionName: string;
  roleSigners: RoleSigner[];
  onBack: () => void;
  onSuccess: () => void;
};

function kindLabel(kind: GrandpaChangeKind | null): string {
  return kind === 'emergency_recovery' ? '紧急恢复（本机构内部投票）' : '正常更换（单个委员）';
}

export function GrandpaKeyChangePage({
  actorCidNumber,
  institutionName,
  roleSigners,
  onBack,
  onSuccess,
}: Props) {
  useTranslation();
  // 正常轮换与紧急恢复共用一次管理员二维码签名流程，差异只由链端操作类型决定。 / Normal rotation and emergency recovery share the administrator QR code signature process, and the difference is only determined by the chain operation type.
  const [changeKind, setChangeKind] = useState<GrandpaChangeKind>('routine_rotation');
  const [selectedSignerAccountId, setSelectedSignerAccountId] = useState(
    roleSigners.length === 1 ? roleSigners[0].accountId : '',
  );
  const [unlockPassword, setUnlockPassword] = useState('');
  const [step, setStep] = useState<TransferProposalStep>('form');
  const [request, setRequest] = useState<GrandpaKeyChangeRequest | null>(null);
  const [countdown, setCountdown] = useState(0);
  const [txHash, setTxHash] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [building, setBuilding] = useState(false);
  const [status, setStatus] = useState<GrandpaKeyChangeStatus | null>(null);

  const requestRef = useRef(request);
  const signerRef = useRef(selectedSignerAccountId);
  requestRef.current = request;
  signerRef.current = selectedSignerAccountId;

  useEffect(() => {
    api.getStatus().then(setStatus).catch((cause) => setError(sanitizeError(cause)));
  }, []);

  useEffect(() => {
    if (step !== 'qr' || !request) return;
    if (countdown <= 0) {
      setError('管理员交易签名请求已过期；候选新私钥会在证明窗口过期后自动清理。');
      setStep('error');
      return;
    }
    const timer = window.setTimeout(() => setCountdown(signatureSecondsRemaining(request!.requestJson)), 1000);
    return () => window.clearTimeout(timer);
  }, [step, countdown, request]);

  const buildRequest = useCallback(async () => {
    if (!selectedSignerAccountId || !unlockPassword) return;
    setBuilding(true);
    setError(null);
    try {
      const built = await api.buildRequest(
        actorCidNumber,
        selectedSignerAccountId,
        changeKind === 'emergency_recovery',
        unlockPassword,
      );
      setUnlockPassword('');
      setRequest(built);
      setCountdown(signatureSecondsRemaining(built.requestJson));
      setStep('qr');
    } catch (cause) {
      setError(sanitizeError(cause));
      setStep('error');
    } finally {
      setBuilding(false);
    }
  }, [actorCidNumber, selectedSignerAccountId, changeKind, unlockPassword]);

  const submit = useCallback(async (responseJson: string) => {
    const currentRequest = requestRef.current;
    const signer = signerRef.current;
    if (!currentRequest || !signer) {
      setError('换钥签名请求数据丢失，请重新操作。');
      setStep('error');
      return;
    }
    setStep('submit');
    try {
      const result = await api.submit(
        currentRequest.requestId,
        signer,
        currentRequest.expectedPayloadHash,
        currentRequest.signNonce,
        currentRequest.signBlockNumber,
        responseJson,
      );
      setTxHash(result.txHash);
      setStep('done');
      setStatus(await api.getStatus());
    } catch (cause) {
      setError(sanitizeError(cause));
      setStep('error');
    }
  }, []);

  const showingPending = status?.pending && step === 'form';

  return (
    <TransferProposalDialog
      title={t("验证密钥")}
      institutionName={institutionName}
      step={showingPending ? 'done' : step}
      generating={building}
      signDisabled={!selectedSignerAccountId || !unlockPassword}
      onCancel={onBack}
      onSign={buildRequest}
      onComplete={showingPending ? onBack : onSuccess}
      completeLabel={showingPending ? t("关闭") : undefined}
    >
      {showingPending && status ? (
        <>
          <div className="warning">
            {t("本机已有")}{t(kindLabel(status.changeKind) ?? '')}{t("流程，旧、新私钥正在同时保留。 finalized 确认新 authority 生效后，节点会自动删除旧私钥并重启。")}</div>
          <div className="institution-detail-grid">
            <div className="metric-card">
              <div className="metric-label">{t("旧 GRANDPA 公钥")}</div>
              <code>{status.oldPublicKey ?? '—'}</code>
            </div>
            <div className="metric-card">
              <div className="metric-label">{t("新 GRANDPA 公钥")}</div>
              <code>{status.newPublicKey ?? '—'}</code>
            </div>
          </div>
          {status.txHash ? <code className="tx-hash">{t("交易哈希: ")}{status.txHash}</code> : (
            <p className="no-data">{t("管理员交易尚未提交；请在当前签名会话中继续完成。")}</p>
          )}
        </>
      ) : (
        <>
          <p className="upgrade-proposal-hint">
            {t("正常更换由单个委员发起并要求旧、新 GRANDPA 私钥共同签名；旧私钥不可用时， 才选择紧急恢复并进入本机构委员内部投票。这里不使用联合投票。")}</p>

          {step === 'form' && (
            <div className="create-proposal-form">
              {error && <div className="error">{t(error ?? '')}</div>}
              <div className="wallet-form-field">
                <label htmlFor="grandpa-change-kind">{t("更换路径")}</label>
                <select
                  id="grandpa-change-kind"
                  value={changeKind}
                  onChange={(event) => setChangeKind(event.target.value as GrandpaChangeKind)}
                  disabled={building}
                >
                  <option value="routine_rotation">{t("正常更换：单个委员 + 旧/新私钥签名")}</option>
                  <option value="emergency_recovery">{t("紧急恢复：旧私钥不可用 + 本机构内部投票")}</option>
                </select>
              </div>

              {changeKind === 'emergency_recovery' && (
                <div className="warning">
                  {t("仅在旧私钥已经丢失或无法签名时使用。NRC 只由 NRC 委员内部投票； 各 PRC 只由本 PRC 委员内部投票。")}</div>
              )}

              <div className="wallet-form-field">
                <label htmlFor="grandpa-change-signer">{t("发起委员")}</label>
                <select
                  id="grandpa-change-signer"
                  value={selectedSignerAccountId}
                  onChange={(event) => setSelectedSignerAccountId(event.target.value)}
                  disabled={roleSigners.length <= 1 || building}
                >
                  {roleSigners.length !== 1 && <option value="">{t("请选择…")}</option>}
                  {roleSigners.map((admin) => (
                    <option key={admin.accountId} value={admin.accountId}>
                      {accountIdToCc58(admin.accountId)}
                    </option>
                  ))}
                </select>
              </div>

              <div className="wallet-form-field">
                <label htmlFor="grandpa-change-password">{t("本机解锁密码")}</label>
                <input
                  id="grandpa-change-password"
                  type="password"
                  value={unlockPassword}
                  onChange={(event) => setUnlockPassword(event.target.value)}
                  autoComplete="current-password"
                  disabled={building}
                />
              </div>
            </div>
          )}

          {step === 'qr' && request && (
            <div className="vote-signing-body">
              <div className="warning">
                {t("新私钥已写入本机 keystore，旧私钥仍保留。新公钥：")}{request.newPublicKey}
              </div>
              <CitizenSignaturePanel
                qrValue={request.requestJson}
                countdownSeconds={countdown}
                onScan={submit}
                onScanError={(message) => {
                  setError(message);
                  setStep('error');
                }}
              />
            </div>
          )}

          {step === 'submit' && <p className="qr-instruction">{t("正在验签并提交换钥交易…")}</p>}

          {step === 'done' && (
            <div className="vote-success">
              <p>{changeKind === 'emergency_recovery' ? t("紧急恢复提案已进入本机构内部投票。") : t("正常更换已调度延迟生效。")}</p>
              {txHash && <code className="tx-hash">{t("交易哈希: ")}{txHash}</code>}
              <p>{t("finalized 确认新 authority 后，本机将自动删除旧私钥并重启节点。")}</p>
            </div>
          )}

          {step === 'error' && (
            <div className="vote-signing-body">
              <div className="error">{t(error ?? '')}</div>
            </div>
          )}
        </>
      )}
    </TransferProposalDialog>
  );
}
