import {WindowNotice} from '../desktop/help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 节点清算行 HTTPS 设置与注销。

import { signatureSecondsRemaining } from '../client/qr';

import {formatBalance} from "../client/format";
import { IdentityCidText } from '../client/cid';
import { sanitizeError } from "../client/tauri";
import { roleSigners as selectedRoleSigners } from "../institution/assignments";
import { rolesApi } from "../institution/roles";
import { accountIdToCc58 } from "../client/cc58";
import { CitizenSignatureModal } from "../desktop/signing";
import type { RoleSigner } from "../institution/council";
import type { VoteSignRequestResult } from "../client/signing";
import { offbankApi, type HttpsAction, type HttpsStatus, waitOffbank, OffbankFailure, type ExitSnapshot, type Registration, type Approval } from "./api";
// 注销先由机构岗位联署，再由发起钱包签署交易。
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';

export function validOffbankPort(port: number) {
  return Number.isInteger(port) && (port === 443 || (port >= 1024 && port <= 65535));
}

export function OffbankRegistrationStatus({peer,status,action}:{peer:string;status:string;action:ReactNode}) {
  return <>
    <div className="offbank-registration-status">
      <div className="offbank-registration-status-info">
        <span>本节点P2P地址</span><span aria-hidden="true">/</span><span role="status">{status}</span>
      </div>
      {action}
    </div>
    {peer&&<code className="offbank-registration-peer" title={peer}>{peer}</code>}
  </>;
}

// 凭据可先输入或导入，选中机构后才交给本机原生端保存。
export function OffbankHttps({ cid, domain, port, onRestore, registrationStatus }: {
  cid: string; domain: string; port: number;
  onRestore?: (domain: string, port: number) => void;
  registrationStatus?: {peer:string;action:ReactNode};
}) {
  const [savedStatus, setSavedStatus] = useState<{cid:string;value:HttpsStatus} | null>(null);
  const status = savedStatus?.cid === cid ? savedStatus.value : null;
  const statusRevision = useRef(0);
  const currentCid = useRef(cid);
  currentCid.current = cid;
  const [listen, setListen] = useState('127.0.0.1:8443');
  const [localDomain, setLocalDomain] = useState(domain);
  const [localPort, setLocalPort] = useState(String(port));
  const [pending, setPending] = useState<HttpsAction>();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState('');
  const certificate = useRef<HTMLTextAreaElement>(null);
  const privateKey = useRef<HTMLInputElement>(null);
  const certificateFile = useRef<HTMLInputElement>(null);
  const privateFile = useRef<HTMLInputElement>(null);
  async function loadCredential(file:File|undefined,isPrivate:boolean) {
    if(!file)return;
    if(file.size>(isPrivate?131072:262144)) {setFeedback('文件过长');return;}
    try{
      const value=await file.text();
      if(isPrivate&&privateKey.current)privateKey.current.value='pem-base64:'+btoa(value);
      if(!isPrivate&&certificate.current)certificate.current.value=value;
    }catch{setFeedback('证书或私钥文件读取失败');}
  }
  const refresh = async (action?: HttpsAction) => {
    if (!cid || busy) return;
    setBusy(true);
    setPending(action);
    setFeedback('');
    try {
      const origin = action === 'keychain';
      const host = origin ? 'offbanks.crcfrcn.com' : action === 'server' && onRestore ? domain.trim() : status?.domain || (onRestore ? domain : localDomain).trim();
      const publicPort = origin ? 443 : action === 'server' && onRestore ? port : status?.domain ? status.port : onRestore ? port : Number(localPort);
      const enabled = action === 'stop' ? false : origin || action === 'server' || action === 'start' || !!status?.enabled;
      if (action && (!host || !validOffbankPort(publicPort))) {
        throw Error('请填写公网域名及有效端口');
      }
      const entered = action === 'server' ? {
        ...(certificate.current?.value ? {certificate:certificate.current.value} : {}),
        ...(privateKey.current?.value ? {privateKey:privateKey.current.value} : {}),
      } : {};
      if (privateKey.current) privateKey.current.value='';
      // 用户发起保存或启停后，先前的状态读取不能覆盖新回执。
      statusRevision.current++;
      const current = action
        ? await offbankApi.configureHttps({ cid, domain: host, port: publicPort, listen: origin ? '127.0.0.1:8443' : listen.trim(), enabled, action, ...entered })
        : await offbankApi.httpsStatus(cid);
      if (currentCid.current !== cid) return;
      setSavedStatus({cid,value:current});
      setListen(current.listen);
      if (current.domain) {
        setLocalDomain(current.domain);
        setLocalPort(String(current.port));
      }
      // 监听身份变化后，登记必须重新完成自测。
      if (action) onRestore?.(current.domain,current.port);
      if (!action && current.domain && current.domain !== 'offbank.crcfrcn.com' &&
          (!domain.trim() || domain === 'offbanks.crcfrcn.com')) onRestore?.(current.domain, current.port);
      if (action === 'reload') setFeedback('已重新加载证书');
    } catch (e) {
      if (currentCid.current === cid) setFeedback(sanitizeError(e));
    } finally {
      setPending(undefined);
      setBusy(false);
    }
  };
  const inRegistration = !!registrationStatus;
  useEffect(()=>{
    if(!inRegistration||!cid)return;
    let current=true;
    const revision=statusRevision.current;
    offbankApi.httpsStatus(cid).then(value=>{
      if(!current||revision!==statusRevision.current)return;
      setSavedStatus({cid,value});
      setListen(value.listen);
      if(value.domain){
        setLocalDomain(value.domain);
        setLocalPort(String(value.port));
        onRestore?.(value.domain,value.port);
      }
    }).catch(error=>{if(current&&revision===statusRevision.current)setFeedback(sanitizeError(error));});
    return ()=>{current=false;};
    // 只在首次关联所选机构时读取实际 HTTPS 状态，避免每次表单刷新都覆盖输入。
  },[cid,inRegistration]);
  const statusText = !cid ? 'HTTPS未启动' : pending === 'stop' ? '正在停止 HTTPS' : pending === 'reload' ? '正在重新加载证书' :
    pending === 'keychain' || pending === 'start' ? '正在启动 HTTPS' :
    status?.running ? (status.funds ? '资金服务可用' : '仅身份自测') :
    status?.enabled ? 'HTTPS 启动失败' : inRegistration || !status?.domain ? 'HTTPS未启动' : 'HTTPS 已停止';
  return <fieldset disabled={busy} className="form-group">
    <div className="offbank-registration-grid">
      <div><label>HTTPS 证书<textarea ref={certificate} rows={2} spellCheck={false} autoComplete="off"/></label>
        <input hidden ref={certificateFile} type="file" accept=".pem,.crt" onChange={e=>{void loadCredential(e.target.files?.[0],false);e.target.value='';}}/>
        <button type="button" onClick={()=>certificateFile.current?.click()}>上传证书</button></div>
      <div><label>HTTPS 私钥<input ref={privateKey} type="password" autoComplete="off" spellCheck={false}
        onPaste={event=>{
          const pem=event.clipboardData.getData('text');
          if (/-----BEGIN [A-Z ]*PRIVATE KEY-----/.test(pem)) {
            event.preventDefault();
            // 单行密码框不保留换行，用编码标记原文交给本机原生端。
            try {event.currentTarget.value='pem-base64:'+btoa(pem);} catch {setFeedback('私钥必须是 PEM 文本');}
          }
        }}/></label>
        <input hidden ref={privateFile} type="file" accept=".pem,.key" onChange={e=>{void loadCredential(e.target.files?.[0],true);e.target.value='';}}/>
        <button type="button" onClick={()=>privateFile.current?.click()}>上传私钥</button></div>
    </div>
    <button type="button" disabled={!cid} onClick={()=>refresh('server')}>保存 HTTPS 身份</button>
    {registrationStatus && <OffbankRegistrationStatus {...registrationStatus} status={statusText}/>}
    <button type="button" disabled={!cid} onClick={() => refresh()}>{status ? '刷新 HTTPS 状态' : '清算行 HTTPS 设置'}</button>
    {status && <>
      {!inRegistration && <p>{status.running || status.domain ? statusText : '未关联机构'}</p>}
      {status.keychain && !status.domain &&
        <button type="button" onClick={() => refresh('keychain')}>关联机构并启动 HTTPS</button>}
      {!onRestore && !status.domain && <>
          <label>公网域名<input value={localDomain} onChange={e => setLocalDomain(e.target.value)}/></label>
          <label>公网端口<input type="number" min={443} max={65535} value={localPort} onChange={e => setLocalPort(e.target.value)}/></label>
      </>}
      {!inRegistration && <label>本机监听地址<input value={listen} onChange={e => setListen(e.target.value)}/></label>}
      {status.domain && <>
        {!status.running && <button type="button" onClick={() => refresh('start')}>启动 HTTPS</button>}
        {(status.running || status.enabled) && <button type="button" onClick={() => refresh('stop')}>停止 HTTPS</button>}
        {status.running && status.keychain &&
          <button type="button" onClick={() => refresh('reload')}>重新加载证书</button>}
        <button type="button" onClick={() => refresh('trust')}>{status.trusted ? '更新客户端 CA' : '导入客户端 CA'}</button>
        {status.trusted && <button type="button" onClick={() => refresh('client')}>
          {status.client ? '更新银行间客户端身份' : '导入银行间客户端身份'}
        </button>}
      </>}
    </>}
    {feedback && <WindowNotice tone="info">{feedback}</WindowNotice>}
  </fieldset>;
}

type Props = {
  cidNumber: string;
  fullName: string;
  exit: ExitSnapshot;
  onBack: () => void;
  onSuccess: () => void;
};

type Step = 'form' | 'qr' | 'submit' | 'done' | 'error';

export function OffbankUnregisterPage({ cidNumber, fullName, onBack, onSuccess, exit }: Props) {
  useTranslation();
  const [step, setStep] = useState<Step>('form');
  const [error, setError] = useState<string | null>(null);

  const [ready,setReady]=useState(false);
  const [draft,setDraft]=useState<Registration|null>(null);
  const [approval,setApproval]=useState<Approval|null>(null);
  const [member,setMember]=useState<RoleSigner|null>(null);
  const [roster,setRoster]=useState<RoleSigner[]>([]);

  // 按人员与岗位选择激活记录；同一钱包的不同岗位分别展示。 / Activate the record according to the selection of personnel and positions; different positions in the same wallet are displayed separately.
  const [signers, setSigners] = useState<RoleSigner[]>([]);
  const [selectedSigner, setSelectedSigner] = useState<RoleSigner | null>(null);

  // QR 流程 / QR process
  const [signRequest, setSignRequest] = useState<VoteSignRequestResult | null>(null);
  const [countdown, setCountdown] = useState(0);
  const [cursor,setCursor]=useState(0);
  const [txHash, setTxHash] = useState<string | null>(null);

  const signRequestRef = useRef(signRequest);
  signRequestRef.current = signRequest;

  // 注销只使用机构当前岗位及匹配的激活记录。
  useEffect(() => {
    let cancelled = false;
    setSigners([]);
    setSelectedSigner(null);
    Promise.all([
      rolesApi.getRoleAccess(cidNumber, { cidNumber }),
      rolesApi.getInstitutionRoles({cidNumber}),
    ]).then(([aa, state]) => {
      if (cancelled) return;
      const roles=(state?.roles??[]).filter(r=>r.active && ['LR','SYSTEM_ADINISTRATOR'].includes(r.roleCode));
      const matches=selectedRoleSigners(roles,aa);
      setRoster(roles.flatMap(r=>r.assignments.filter(a=>a.effective && a.accountId).map(a=>({
        accountId:a.accountId!,personCid:a.personCid,roleCode:r.roleCode,roleName:r.roleName,permissions:r.permissions
      }))));
      if (state?.cidNumber !== cidNumber) throw new Error('机构岗位响应不匹配');
      setSigners(matches);
      if (matches.length === 1) setSelectedSigner(matches[0]);
    }).catch(e => { if (!cancelled) setError(sanitizeError(e)); });
    return () => { cancelled = true; };
  }, [cidNumber]);

  useEffect(() => {
    const active=approval?.qr??signRequest;
    if (step !== 'qr' || !active) return;
    if (countdown <= 0) {
      setError('签名请求已过期,请重新生成');
      setStep('error');
      return;
    }
    const t = setTimeout(() => setCountdown(signatureSecondsRemaining(active.requestJson)), 1000);
    return () => clearTimeout(t);
  }, [step, countdown, signRequest,approval]);

  async function collect(signer: RoleSigner) {
    if (!selectedSigner) return;
    setError(null);
    try {
      setStep('submit');
      // 注销目标从链上快照核验，登记用的端点参数不参与该动作。
      const result=await offbankApi.offbankApproval(selectedSigner.accountId,cidNumber,selectedSigner.roleCode,
        '', '', 0, exit.balance,draft,signer.roleCode,signer.personCid,true);
      if(!result.qr) throw new Error("缺少联署签名请求");
      setMember(signer);
      setSignRequest(null);
      setApproval(result);
      setCountdown(signatureSecondsRemaining(result.qr.requestJson));
      setStep('qr');
    } catch(e){setError(sanitizeError(e));setStep('error');}
  }

  const startSign = useCallback(async () => {
    if (!selectedSigner || !draft) {
      setError('请先完成机构联署');
      return;
    }
    setError(null);
    setSignRequest(null);
    setCountdown(0);
    setStep('qr');
    try {
      const r = await offbankApi.buildUnregisterOffbankRequest(
        selectedSigner.accountId,cidNumber,selectedSigner.roleCode,draft);
      setSignRequest(r);
      setCountdown(signatureSecondsRemaining(r.requestJson));
    } catch (e) {
      setError(sanitizeError(e));
      setStep('error');
    }
  }, [selectedSigner,cidNumber,draft]);

  const confirm = useCallback(async(hash:string,from:number)=>{
    setStep('submit');setError(null);
    try{
      await waitOffbank(hash,from,['closed']);
      setStep('done');
      setTimeout(onSuccess,1500);
    }catch(e){
      if(e instanceof OffbankFailure){setTxHash(null);setDraft(null);setReady(false);}
      setError(sanitizeError(e));setStep('error');
    }
  },[onSuccess]);

  const handleScan = useCallback(async (responseJson: string) => {
    if(approval?.qr && member && selectedSigner){
      const d=approval.draft;
      const updated={...d,receipts:[...d.receipts,{role:member.roleCode,person:member.personCid,requestId:approval.qr.requestId,response:responseJson}]};
      setStep('submit');
      setApproval(null);
      try {
        const checked=await offbankApi.offbankApproval(selectedSigner.accountId,cidNumber,selectedSigner.roleCode,
          '', '', 0, d.amount,updated,null,null,true);
        setDraft(checked.draft);
        setReady(checked.ready);
        setStep('form');
      } catch(e){setError(sanitizeError(e));setStep('error');}
      return;
    }
    const sr = signRequestRef.current;
    if (!sr || !selectedSigner || !draft) return;
    setStep('submit');
    try {
      const {cursor}=await offbankApi.result(null,0);
      const r = await offbankApi.submitUnregisterOffbank(sr.requestId,selectedSigner.accountId,
        sr.expectedPayloadHash,cidNumber,selectedSigner.roleCode,draft,sr.signNonce,sr.signBlockNumber,responseJson);
      setTxHash(r.txHash);
      setCursor(cursor);
      await confirm(r.txHash,cursor);
    } catch (e) {
      setError(sanitizeError(e));
      setStep('error');
    }
  }, [selectedSigner,cidNumber,confirm,approval,member,draft]);

  return (
    <>
      <button className="back-button" onClick={onBack}>{t("← 返回")}</button>
      <div className="institution-list-header">
        <h2>{t("reviewDeregisterOffbank")}</h2>
        <span className="institution-list-summary">{fullName} (<IdentityCidText value={cidNumber} />)</span>
      </div>

      {step === 'form' || step === 'error' ? (
        <>
          <dl>
            <dt>清算账户</dt><dd>{accountIdToCc58(exit.source)}</dd>
            <dt>全部余额转入机构主账户</dt><dd>{accountIdToCc58(exit.main)} · {formatBalance(exit.balance)}</dd>
            <dt>发起钱包支付交易费</dt><dd>{formatBalance(exit.exitFee)}</dd>
          </dl>
          {txHash ? <button onClick={()=>confirm(txHash,cursor)}>查询原交易</button> : <>
          <fieldset disabled={!!draft}>
          <div className="form-group">
            <label>{t("已授权岗位")}</label>
            {signers.length === 0 ? (
              <p className="muted">{t("本机构尚无可发起注销的有效岗位，请先完成岗位激活。")}</p>
            ) : signers.length === 1 ? (
              <code className="institution-card-address">{accountIdToCc58(signers[0].accountId)}</code>
            ) : (
              <select
                value={selectedSigner ? `${selectedSigner.personCid}:${selectedSigner.roleCode}` : ''}
                onChange={(e) => {
                  const found = signers.find(a => `${a.personCid}:${a.roleCode}` === e.target.value);
                  setSelectedSigner(found ?? null);
                }}
              >
                <option value="">{t("— 选择岗位 —")}</option>
                {signers.map((a) => (
                  <option key={`${a.personCid}:${a.roleCode}`} value={`${a.personCid}:${a.roleCode}`}>
                    {a.roleName} · {accountIdToCc58(a.accountId)}
                  </option>
                ))}
              </select>
            )}
          </div>

          </fieldset>
          {draft && <>
            <p>已收集 {draft.receipts.length} 份联署回执</p>
            {!ready && roster.filter(s=>!draft.receipts.some(r=>r.role===s.roleCode && r.person===s.personCid)).map(s=>
              <button key={s.personCid+s.roleCode} onClick={()=>collect(s)}>联署 {s.roleName} · {s.personCid}</button>)}
            <button onClick={()=>{setDraft(null);setReady(false);setError(null);setStep('form');}}>重新联署</button>
          </>}
          <div className="form-actions">
            <button
              className="primary-button"
              onClick={()=>draft ? startSign() : selectedSigner && collect(selectedSigner)}
              disabled={!selectedSigner || (!!draft && !ready)}
            >
              {draft?t('扫码签名并提交'):'发起联署'}</button>
          </div>

          </>}
          {txHash && <code>{txHash}</code>}
          {error && <WindowNotice>{t(error ?? '')}</WindowNotice>}
        </>
      ) : null}

      <CitizenSignatureModal
        open={step === 'qr' && (approval!=null || signRequest != null)}
        title={approval ? `注销联署 · ${member?.roleName} · 发起人交易费 ${formatBalance(approval.fee)} · 清算账户 ${accountIdToCc58("0x"+approval.reserve)}` : t("reviewDeregisterOffbank")}
        qrValue={approval?.qr?.requestJson ?? signRequest?.requestJson ?? ''}
        countdownSeconds={countdown}
        onScan={handleScan}
        onScanError={(e) => { setError(e); setStep('error'); }}
        onCancel={() => {setApproval(null);setStep('form');}}
      />

      {step === 'submit' && (
        <div className="modal-overlay">
          <div className="modal-content">
            <p>{txHash?"等待最终确认":t("正在办理…")}</p>
            {txHash && <code>{txHash}</code>}
          </div>
        </div>
      )}

      {step === 'done' && txHash && (
        <div className="modal-overlay">
          <div className="modal-content">
            <p>{t("注销完成，余额已转入机构主账户")}</p>
            <code className="institution-card-address">{txHash}</code>
          </div>
        </div>
      )}
    </>
  );
}
