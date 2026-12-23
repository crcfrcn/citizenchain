import {WindowNotice} from '../desktop/MetricHelp';
import { t } from 'i18next';
import { useTranslation } from 'react-i18next';
import { useEffect, useRef, useState } from 'react';
import { signatureSecondsRemaining } from '../client/citizenQr';
import { sanitizeError } from '../client/tauri';
import { accountIdToCc58 } from '../client/cc58';
import type { VoteSignRequestResult } from '../client/signing';
import { CitizenSignaturePanel } from '../desktop/signing';
import { TransferProposalDialog, type TransferProposalStep } from '../multisig/TransferProposalDialog';
import type { RoleSigner } from '../institution/council';
import { grandpaKeyChangeApi as api } from './api';
import type { GrandpaApprovalRequest, GrandpaApprovalSigner, GrandpaChangeKind, GrandpaGovernanceMode, GrandpaKeyChangeRequest, GrandpaKeyChangeStatus } from './types';

type Props = {
  actorCidNumber: string;
  institutionName: string;
  roleSigners: RoleSigner[];
  onBack: () => void;
  onSuccess: () => void;
};

type Scan = { approval: GrandpaApprovalRequest; signer: GrandpaApprovalSigner }
  | { transaction: VoteSignRequestResult };

const admin = 'SYSTEM_ADINISTRATOR';
const roleLabel = (role: string) => role === 'LR' ? t("法定代表人") : t("系统管理员");
const signerKey = (role: string, person: string) => `${role}:${person}`;

export function GrandpaKeyChangePage({ actorCidNumber, institutionName, roleSigners, onBack, onSuccess }: Props) {
  useTranslation();
  const [changeKind, setChangeKind] = useState<GrandpaChangeKind>('routine_rotation');
  const [mode, setMode] = useState<GrandpaGovernanceMode>('lr_administrators');
  const [selectedKey, setSelectedKey] = useState(roleSigners.length === 1
    ? signerKey(roleSigners[0].roleCode, roleSigners[0].personCid) : '');
  const [unlockPassword, setUnlockPassword] = useState('');
  const [step, setStep] = useState<TransferProposalStep>('form');
  const [draft, setDraft] = useState<GrandpaKeyChangeRequest>();
  const [approved, setApproved] = useState<string[]>([]);
  const [ready, setReady] = useState(false);
  const [scan, setScan] = useState<Scan>();
  const [countdown, setCountdown] = useState(0);
  const [txHash, setTxHash] = useState<string>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<GrandpaKeyChangeStatus>();
  const lock = useRef(false);
  const actors = roleSigners.filter(signer => mode === 'lr_administrators' || signer.roleCode === admin);
  const actor = actors.find(signer => signerKey(signer.roleCode, signer.personCid) === selectedKey);
  const qr = scan && ('approval' in scan ? scan.approval.requestJson : scan.transaction.requestJson);
  const showingPending = status?.pending && !draft && step === 'form';

  useEffect(() => {
    api.getStatus().then(setStatus).catch(cause => setError(sanitizeError(cause)));
  }, []);

  useEffect(() => {
    if (!qr) return;
    const tick = () => setCountdown(signatureSecondsRemaining(qr));
    tick();
    const timer = window.setInterval(tick, 1000);
    return () => window.clearInterval(timer);
  }, [qr]);

  async function run(action: () => Promise<void>) {
    if (lock.current) return;
    lock.current = true;
    setBusy(true);
    setError('');
    try { await action(); }
    catch (cause) { setError(sanitizeError(cause)); }
    finally { lock.current = false; setBusy(false); }
  }

  function prepare() {
    return run(async () => {
      if (draft) {
        if (!ready) return;
        const transaction = await api.prepareSubmission(draft.draftId);
        setScan({ transaction });
        setStep('qr');
        return;
      }
      if (!actor || !unlockPassword) return;
      const result = await api.buildRequest(actorCidNumber, actor.accountId, actor.roleCode,
        changeKind === 'emergency_recovery', mode, unlockPassword);
      setUnlockPassword('');
      setDraft(result);
    });
  }

  function requestApproval(signer: GrandpaApprovalSigner) {
    return run(async () => {
      if (!draft) return;
      setScan({ signer, approval: await api.approval(draft.draftId, signer) });
      setStep('qr');
    });
  }

  function scanned(response: string) {
    return run(async () => {
      if (!draft || !scan || !qr || signatureSecondsRemaining(qr) <= 0) return;
      if ('approval' in scan) {
        const enough = await api.accept(draft.draftId, scan.approval.requestId, response);
        setApproved(values => [...values, signerKey(scan.signer.role, scan.signer.person)]);
        setReady(enough);
        setScan(undefined);
        setStep('form');
        return;
      }
      if (!actor) return;
      setStep('submit');
      try {
        const result = await api.submit(scan.transaction, actor.accountId, response);
        setTxHash(result.txHash);
        setScan(undefined);
        setStep('done');
      } catch (cause) {
        setStep('qr');
        throw cause;
      }
    });
  }

  return (
    <TransferProposalDialog title={t("验证密钥")} institutionName={institutionName}
      step={showingPending ? 'done' : step} generating={busy}
      signDisabled={draft ? !ready : !actor || !unlockPassword}
      onCancel={onBack} onSign={prepare} onComplete={showingPending ? onBack : onSuccess}
      completeLabel={showingPending ? t("关闭") : undefined}>
      {error && <WindowNotice>{t(error)}</WindowNotice>}
      {showingPending && status && <section>
        <p>{t("本机已有待生效换钥")}</p>
        <code>{status.newPublicKey}</code>
        {status.txHash && <code>{status.txHash}</code>}
      </section>}
      {!showingPending && step === 'form' && !draft && <div className="create-proposal-form">
        <label>{t("更换路径")}
          <select value={changeKind} onChange={event => setChangeKind(event.target.value as GrandpaChangeKind)} disabled={busy}>
            <option value="routine_rotation">{t("正常更换")}</option>
            <option value="emergency_recovery">{t("紧急恢复")}</option>
          </select>
        </label>
        <label>{t("机构联署方式")}
          <select value={mode} disabled={busy} onChange={event => { setMode(event.target.value as GrandpaGovernanceMode); setSelectedKey(''); }}>
            <option value="lr_administrators">{t("法定代表人与系统管理员")}</option>
            <option value="all_administrators">{t("全部系统管理员")}</option>
          </select>
        </label>
        <label>{t("提交人")}
          <select value={selectedKey} disabled={busy} onChange={event => setSelectedKey(event.target.value)}>
            <option value="">{t("请选择…")}</option>
            {actors.map(signer => <option key={signerKey(signer.roleCode, signer.personCid)} value={signerKey(signer.roleCode, signer.personCid)}>
              {roleLabel(signer.roleCode)} {accountIdToCc58(signer.accountId)}
            </option>)}
          </select>
        </label>
        <label>{t("本机解锁密码")}
          <input type="password" value={unlockPassword} autoComplete="current-password"
            onChange={event => setUnlockPassword(event.target.value)} disabled={busy} />
        </label>
      </div>}
      {step === 'form' && draft && <section>
        <code>{draft.newPublicKey}</code>
        <p>{t("已签署")} {approved.length}/{draft.signers.length}</p>
        {draft.signers.map(signer => {
          const key = signerKey(signer.role, signer.person);
          return <button key={key} disabled={busy || approved.includes(key)} onClick={() => void requestApproval(signer)}>
            {roleLabel(signer.role)} {signer.person} {t(approved.includes(key) ? "已签署" : "收签")}
          </button>;
        })}
      </section>}
      {step === 'qr' && qr && <section className="vote-signing-body">
        <CitizenSignaturePanel qrValue={qr} countdownSeconds={countdown} onScan={scanned} onScanError={setError} />
        <button disabled={busy} onClick={() => { setScan(undefined); setStep('form'); }}>{t("返回联署")}</button>
      </section>}
      {step === 'submit' && <p className="qr-instruction">{t("正在验签并提交换钥交易…")}</p>}
      {step === 'done' && <div className="vote-success">
        <WindowNotice tone="success">{t("换钥已调度延迟生效")}</WindowNotice>
        {txHash && <code className="tx-hash">{txHash}</code>}
      </div>}
    </TransferProposalDialog>
  );
}
