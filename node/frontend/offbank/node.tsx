import {WindowNotice} from '../desktop/help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 节点清算行 HTTPS 设置与注销。

import { signatureSecondsRemaining } from '../client/qr';

import {formatBalance} from "../client/format";
import { IdentityCidText } from '../client/cid';
import { sanitizeError } from "../client/tauri";
import { roleSigners as selectedRoleSigners } from "../institution/assignments";
import {InstitutionBackButton} from '../institution/assignments.tsx';
import { rolesApi } from "../institution/roles";
import { accountIdToCc58 } from "../client/cc58";
import { CitizenSignatureModal } from "../desktop/signing";
import type { RoleSigner } from "../institution/council";
import type { VoteSignRequestResult } from "../client/signing";
import { offbankApi, type HttpsStatus, waitOffbank, OffbankFailure, type ExitSnapshot, type Registration, type Approval } from "./api";
import type { ConnectivityTestReport } from './types';
// 注销先由机构岗位联署，再由发起钱包签署交易。
import { useCallback, useEffect, useRef, useState } from 'react';

export function validOffbankPort(port: number) {
  return Number.isInteger(port) && (port === 443 || (port >= 1024 && port <= 65535));
}

const connectivityRequests = new Map<string, Promise<ConnectivityTestReport>>();

function lastConnectivity(key: string): boolean | null {
  try {
    const saved = localStorage.getItem(key);
    return saved === 'true' ? true : saved === 'false' ? false : null;
  } catch {
    return null;
  }
}

// 文件暂存在当前页面，完整身份交给本机原生端校验并切换监听。
export function OffbankHttpsRows({cid,domain,port,peerId,registeredAt,busy,onBusyChange}:{
  cid:string;domain:string;port:number;peerId:string;registeredAt:number;busy:boolean;onBusyChange:(busy:boolean)=>void;
}) {
  // 按登记实例和端点保存实测结果，换行、重新登记或更换端点时各自核对。
  const connectivityKey = 'offbank.connectivity:' + JSON.stringify([cid, registeredAt, peerId, domain, port]);
  const [status,setStatus]=useState<HttpsStatus>();
  const [loaded,setLoaded]=useState(false);
  const [connectivity,setConnectivity]=useState(()=>({key:connectivityKey, passed:lastConnectivity(connectivityKey)}));
  const [feedback,setFeedback]=useState('');
  const [probeFeedback,setProbeFeedback]=useState('');
  const observing=useRef<Promise<ConnectivityTestReport>|null>(null);
  const certificateInput=useRef<HTMLInputElement>(null);
  const privateInput=useRef<HTMLInputElement>(null);
  const files=useRef<{certificate?:File;privateKey?:File}>({});

  useEffect(()=>{
    let active=true;
    offbankApi.httpsStatus(cid).then(value=>{
      if(active)setStatus(value);
    }).catch(error=>{
      if(active)setFeedback(sanitizeError(error));
    }).finally(()=>{
      if(active)setLoaded(true);
    });
    return ()=>{active=false;};
  },[cid]);

  async function upload(file:File|undefined,kind:'certificate'|'privateKey'){
    if(!file||busy)return;
    if(file.size>(kind==='certificate'?262144:131072)){
      setFeedback(kind==='certificate'?'证书链过长':'私钥文件过长');
      return;
    }
    files.current[kind]=file;
    const {certificate,privateKey}=files.current;
    if((!certificate&&!status?.certificatePresent)||(!privateKey&&!status?.privateKeyPresent)){
      setFeedback(certificate?'请选择对应的私钥':'请选择对应的证书');
      return;
    }
    onBusyChange(true);
    setFeedback('');
    try {
      const next=await offbankApi.configureHttps({
        action:'register',cid,domain,port,listen:status?.listen??'127.0.0.1:8443',enabled:true,
        certificate:certificate?await certificate.text():undefined,
        privateKey:privateKey?await privateKey.text():undefined,
      });
      setStatus(next);
      files.current={};
    } catch(error){
      setFeedback(sanitizeError(error));
    } finally {
      onBusyChange(false);
    }
  }

  const observeConnectivity=useCallback(async (request:Promise<ConnectivityTestReport>)=>{
    if(observing.current===request)return;
    observing.current=request;
    setProbeFeedback('');
    try {
      const report=await request;
      if(observing.current!==request)return;
      setConnectivity({key:connectivityKey,passed:report.allOk});
      if(!report.allOk)setProbeFeedback(report.checks.filter(check=>!check.ok).map(check=>check.detail||check.label).join('；'));
    } catch(error){
      // 调用中断没有生成探测报告，继续显示最后一次实测结果。
      if(observing.current===request)setProbeFeedback(sanitizeError(error));
    } finally {
      if(observing.current===request)observing.current=null;
    }
  },[connectivityKey]);

  useEffect(()=>{
    const request=connectivityRequests.get(connectivityKey);
    if(request)void observeConnectivity(request);
    return ()=>{observing.current=null;};
  },[connectivityKey,observeConnectivity]);

  function testConnectivity(){
    let request=connectivityRequests.get(connectivityKey);
    if(!request){
      request=offbankApi.testOffbankEndpointConnectivity(domain,port,peerId,cid).then(report=>{
        try {localStorage.setItem(connectivityKey,String(report.allOk));}
        catch { /* 本机存储不可用时仍展示当前探测报告。 */ }
        return report;
      }).finally(()=>{connectivityRequests.delete(connectivityKey);});
      connectivityRequests.set(connectivityKey,request);
    }
    void observeConnectivity(request);
  }

  const passed=connectivity.key===connectivityKey?connectivity.passed:lastConnectivity(connectivityKey);
  const notice=[feedback,probeFeedback].filter(Boolean).join('；');
  return <>
    <tr><th scope="row">HTTPS 源站证书</th>
      <td>{!loaded?'读取中…':!status?'读取失败':status.certificatePresent?'已上传':'未上传'}</td>
      <td><button type="button" disabled={busy||!loaded} onClick={()=>certificateInput.current?.click()}>上传证书</button>
        <input hidden ref={certificateInput} type="file" accept=".pem,.crt" aria-label="选择证书文件"
          onChange={event=>{void upload(event.target.files?.[0],'certificate');event.target.value='';}}/></td></tr>
    <tr><th scope="row">HTTPS 源站私钥</th>
      <td>{!loaded?'读取中…':!status?'读取失败':status.privateKeyPresent?'已上传':'未上传'}</td>
      <td><button type="button" disabled={busy||!loaded} onClick={()=>privateInput.current?.click()}>上传私钥</button>
        <input hidden ref={privateInput} type="file" accept=".pem,.key" aria-label="选择私钥文件"
          onChange={event=>{void upload(event.target.files?.[0],'privateKey');event.target.value='';}}/></td></tr>
    <tr><th scope="row">HTTPS 连通状态</th><td role="status">{passed===null?'未测试':passed?'已测试':'未连通'}</td>
      <td><button type="button" onClick={testConnectivity}>连通测试</button></td></tr>
    {notice&&<tr><td colSpan={3}><WindowNotice>{notice}</WindowNotice></td></tr>}
  </>;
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
      <InstitutionBackButton inset={false} onBack={onBack}/>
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
