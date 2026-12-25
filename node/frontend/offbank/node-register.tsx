import { formatAmount } from "../client/format";
import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 填写清算行节点资料，检测连通性并冷签登记。

import { signatureSecondsRemaining } from '../client/citizenQr';

import {formatBalance} from "../client/format";
import { IdentityCidText } from '../client/identityCid';
import { sanitizeError } from "../client/tauri";
import { roleSigners as selectedRoleSigners } from "../institution/assignments";
import { rolesApi } from "../institution/roles";
import { accountIdToCc58 } from "../client/cc58";
import { CitizenSignatureModal } from "../desktop/signing";
import type { RoleSigner } from "../institution/council";
import type { VoteSignRequestResult } from "../client/signing";
import { offbankApi, type HttpsAction, type HttpsStatus, waitOffbank, OffbankFailure, type ExitSnapshot, type Registration, type Approval } from "./api";
import type { ConnectivityTestReport } from "./types";
// 先由发起人及其余有效席位联署，再由同一发起钱包签署注资交易。
import { useCallback, useEffect, useRef, useState } from 'react';

export function validOffbankPort(port: number) {
  return Number.isInteger(port) && (port === 443 || (port >= 1024 && port <= 65535));
}

// 证书和私钥在系统选择器中导入，前端仅接收配置状态。
export function OffbankHttps({ cid, domain, port, onRestore, peerLine }: {
  cid: string; domain: string; port: number;
  onRestore?: (domain: string, port: number) => void;
  peerLine?: string;
}) {
  const [status, setStatus] = useState<HttpsStatus | null>(null);
  const [listen, setListen] = useState('127.0.0.1:8443');
  const [localDomain, setLocalDomain] = useState(domain);
  const [localPort, setLocalPort] = useState(String(port));
  const [pending, setPending] = useState<HttpsAction>();
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState('');
  const refresh = async (action?: HttpsAction) => {
    if (busy) return;
    setBusy(true);
    setPending(action);
    setFeedback('');
    try {
      const origin = action === 'keychain';
      const host = origin ? 'offbanks.crcfrcn.com' : status?.domain || (onRestore ? domain : localDomain).trim();
      const publicPort = origin ? 443 : status?.domain ? status.port : onRestore ? port : Number(localPort);
      const enabled = action === 'stop' ? false : origin || action === 'start' || !!status?.enabled;
      if (action && (!host || !validOffbankPort(publicPort))) {
        throw Error('请填写公网域名及有效端口');
      }
      const current = action
        ? await offbankApi.configureHttps({ cid, domain: host, port: publicPort, listen: origin ? '127.0.0.1:8443' : listen.trim(), enabled, action })
        : await offbankApi.httpsStatus(cid);
      setStatus(current);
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
      setFeedback(sanitizeError(e));
    } finally {
      setPending(undefined);
      setBusy(false);
    }
  };
  useEffect(()=>{
    if(!peerLine)return;
    let current=true;
    offbankApi.httpsStatus(cid).then(value=>{
      if(!current)return;
      setStatus(value);
      setListen(value.listen);
      if(value.domain){
        setLocalDomain(value.domain);
        setLocalPort(String(value.port));
        onRestore?.(value.domain,value.port);
      }
    }).catch(error=>{if(current)setFeedback(sanitizeError(error));});
    return ()=>{current=false;};
    // 只在首次关联所选机构时读取实际 HTTPS 状态，避免每次表单刷新都覆盖输入。
  },[cid,peerLine]);
  const statusText = pending === 'stop' ? '正在停止 HTTPS' : pending === 'reload' ? '正在重新加载证书' :
    pending === 'keychain' || pending === 'start' ? '正在启动 HTTPS' :
    status?.running ? (status.funds ? '资金服务可用' : '仅身份自测') :
    status?.enabled ? 'HTTPS 启动失败' : peerLine || !status?.domain ? 'HTTPS 未启动' : 'HTTPS 已停止';
  return <fieldset disabled={busy} className="form-group">
    {peerLine && <div className="offbank-registration-status"><span>{peerLine}</span><span role="status">{statusText}</span></div>}
    <button type="button" onClick={() => refresh()}>{status ? '刷新 HTTPS 状态' : '清算行 HTTPS 设置'}</button>
    {status && <>
      {!peerLine && <p>{status.running || status.domain ? statusText : '未关联机构'}</p>}
      {status.keychain && !status.domain &&
        <button type="button" onClick={() => refresh('keychain')}>关联机构并启动 HTTPS</button>}
      {!status.keychain && <>
        {!onRestore && !status.domain && <>
          <label>公网域名<input value={localDomain} onChange={e => setLocalDomain(e.target.value)}/></label>
          <label>公网端口<input type="number" min={443} max={65535} value={localPort} onChange={e => setLocalPort(e.target.value)}/></label>
        </>}
        <label>本机监听地址<input value={listen} onChange={e => setListen(e.target.value)}/></label>
        <button type="button" onClick={() => refresh('server')}>导入服务端证书和私钥</button>
      </>}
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
  exit?:ExitSnapshot;
  onBack: () => void;
  onSuccess: () => void;
};

type Step = 'form' | 'testing' | 'tested' | 'qr' | 'submit' | 'done' | 'error';

export function OffbankDeclareNodePage({ cidNumber, fullName, onBack, onSuccess, exit }: Props) {
  useTranslation();
  const [step, setStep] = useState<Step>('form');
  const [error, setError] = useState<string | null>(null);

  const title=exit?"注销清算行":"声明清算行节点";
  // 表单 / Form
  const [peerId, setPeerId] = useState('');
  const [rpcDomain, setRpcDomain] = useState('offbanks.crcfrcn.com');
  const [rpcPort, setRpcPort] = useState<string>('443');
  const [amount,setAmount]=useState('1000000');
  const [ready,setReady]=useState(false);
  const [draft,setDraft]=useState<Registration|null>(null);
  const [approval,setApproval]=useState<Approval|null>(null);
  const [member,setMember]=useState<RoleSigner|null>(null);
  const [roster,setRoster]=useState<RoleSigner[]>([]);
  const [report, setReport] = useState<ConnectivityTestReport | null>(null);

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

  // 初始化：读取本机 PeerId、现行岗位及匹配的激活记录。 / Initialization: Read the local PeerId, the current position and the matching activation record.
  useEffect(() => {
    let cancelled = false;
    setReport(null);
    setSigners([]);
    setSelectedSigner(null);
    Promise.all([
      offbankApi.queryLocalPeerId().catch(() => ''),
      rolesApi.getRoleAccess(cidNumber, { cidNumber }),
      rolesApi.getInstitutionRoles({cidNumber}),
    ]).then(([pid, aa, state]) => {
      if (cancelled) return;
      setPeerId(pid);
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

  const runConnectivityTest = useCallback(async () => {
    setError(null);
    if (!peerId) {
      setError('本机 PeerId 尚未取到,请确认节点正在运行');
      return;
    }
    if (!rpcDomain.trim()) {
      setError('请填写对外 RPC 域名');
      return;
    }
    const portNum = Number(rpcPort);
    if (!validOffbankPort(portNum)) {
      setError('HTTPS 端口必须是 443 或 1024–65535');
      return;
    }
    setStep('testing');
    try {
      const r = await offbankApi.testOffbankEndpointConnectivity(rpcDomain.trim(), portNum, peerId, cidNumber);
      setReport(r);
      setStep('tested');
    } catch (e) {
      setError(sanitizeError(e));
      setStep('form');
    }
  }, [peerId, rpcDomain, rpcPort, cidNumber]);

  async function collect(signer: RoleSigner) {
    if (!selectedSigner || (!exit && !report?.allOk)) return;
    setError(null);
    try {
      if(!exit && !/^[1-9][0-9]{0,36}(?:[.][0-9]{1,2})?$/.test(amount)) throw new Error('请输入整分金额');
      const [yuan,fen='']=amount.split('.');
      const value=exit?BigInt(exit.balance):BigInt(yuan)*100n+BigInt(fen.padEnd(2,'0'));
      if(!exit && value<100000000n)throw new Error('最低注资一百万元');
      setStep('submit');
      const result=await offbankApi.offbankApproval(selectedSigner.accountId,cidNumber,selectedSigner.roleCode,
        peerId,rpcDomain.trim(),Number(rpcPort),value.toString(),draft,signer.roleCode,signer.personCid,!!exit);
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
    if (!exit && !report?.allOk) {
      setError('连通性自测未全部通过,无法提交');
      return;
    }
    const portNum = Number(rpcPort);
    setError(null);
    setSignRequest(null);
    setCountdown(0);
    setStep('qr');
    try {
      const r = exit ? await offbankApi.buildUnregisterOffbankRequest(
        selectedSigner.accountId,cidNumber,selectedSigner.roleCode,draft) : await offbankApi.buildRegisterOffbankRequest(
        selectedSigner.accountId,
        cidNumber,
        selectedSigner.roleCode,
        peerId,
        rpcDomain.trim(),
        portNum, draft,
      );
      setSignRequest(r);
      setCountdown(signatureSecondsRemaining(r.requestJson));
    } catch (e) {
      setError(sanitizeError(e));
      setStep('error');
    }
  }, [selectedSigner, report, cidNumber, peerId, rpcDomain, rpcPort,draft,exit]);

  const confirm = useCallback(async(hash:string,from:number)=>{
    setStep('submit');setError(null);
    try{
      await waitOffbank(hash,from,[exit?'closed':'registered']);
      setStep('done');
      setTimeout(onSuccess,1500);
    }catch(e){
      if(e instanceof OffbankFailure){setTxHash(null);setDraft(null);setReady(false);}
      setError(sanitizeError(e));setStep('error');
    }
  },[exit,onSuccess]);

  const handleScan = useCallback(async (responseJson: string) => {
    if(approval?.qr && member && selectedSigner){
      const d=approval.draft;
      const updated={...d,receipts:[...d.receipts,{role:member.roleCode,person:member.personCid,requestId:approval.qr.requestId,response:responseJson}]};
      setStep('submit');
      setApproval(null);
      try {
        const checked=await offbankApi.offbankApproval(selectedSigner.accountId,cidNumber,selectedSigner.roleCode,
          peerId,rpcDomain.trim(),Number(rpcPort),d.amount,updated,null,null,!!exit);
        setDraft(checked.draft);
        setReady(checked.ready);
        setStep('tested');
      } catch(e){setError(sanitizeError(e));setStep('error');}
      return;
    }
    const sr = signRequestRef.current;
    if (!sr || !selectedSigner || !draft) return;
    setStep('submit');
    try {
      const {cursor}=await offbankApi.result(null,0);
      const r = exit ? await offbankApi.submitUnregisterOffbank(sr.requestId,selectedSigner.accountId,
        sr.expectedPayloadHash,cidNumber,selectedSigner.roleCode,draft,sr.signNonce,sr.signBlockNumber,responseJson)
        : await offbankApi.submitRegisterOffbank(
        sr.requestId,
        selectedSigner.accountId,
        sr.expectedPayloadHash,
        cidNumber,
        selectedSigner.roleCode,
        peerId,
        rpcDomain.trim(),
        Number(rpcPort),
        draft, sr.signNonce,
        sr.signBlockNumber,
        responseJson,
      );
      setTxHash(r.txHash);
      setCursor(cursor);
      await confirm(r.txHash,cursor);
    } catch (e) {
      setError(sanitizeError(e));
      setStep('error');
    }
  }, [selectedSigner, cidNumber, peerId, rpcDomain, rpcPort, confirm,approval,member,draft,exit]);

  return (
    <>
      <button className="back-button" onClick={onBack}>{t("← 返回")}</button>
      <div className="institution-list-header">
        <h2>{t(title)}</h2>
        <span className="institution-list-summary">{fullName} (<IdentityCidText value={cidNumber} />)</span>
      </div>

      {step === 'form' || step === 'testing' || step === 'tested' || step === 'error' ? (
        <>
          {exit && <dl>
            <dt>清算账户</dt><dd>{accountIdToCc58(exit.source)}</dd>
            <dt>全部余额转入机构主账户</dt><dd>{accountIdToCc58(exit.main)} · {formatBalance(exit.balance)}</dd>
            <dt>发起钱包支付交易费</dt><dd>{formatBalance(exit.exitFee)}</dd>
          </dl>}
          {txHash ? <button onClick={()=>confirm(txHash,cursor)}>查询原交易</button> : <>
          <fieldset disabled={!!draft || step==='testing'}>
          {!exit && <>
          <div className="form-group">
            <label>注册注资（元）<input inputMode="decimal" value={(formatAmount(amount) ?? "")} onChange={e=>setAmount(e.target.value.replace(/,/g, ""))}/></label>
          </div>
          <div className="form-group">
            <label>{t("本机 PeerId(自动获取,不可改)")}</label>
            <code className="institution-card-address">{peerId || t("加载中…")}</code>
          </div>
          <div className="form-group">
            <label>{t("对外 RPC 域名")}</label>
            <input
              type="text"
              placeholder={t("例如 offbank.example.com")}
              value={rpcDomain}
              onChange={(e) => {setRpcDomain(e.target.value);setReport(null);}}
            />
          </div>
          <div className="form-group">
            <label>{t("RPC 端口")}</label>
            <input
              type="number"
              min={443}
              max={65535}
              value={rpcPort}
              onChange={(e) => {setRpcPort(e.target.value);setReport(null);}}
            />
          </div>
          <OffbankHttps key={cidNumber} cid={cidNumber} domain={rpcDomain} port={Number(rpcPort)}
            onRestore={(domain, port) => {setRpcDomain(domain);setRpcPort(String(port));setReport(null);}}/>
          </>}
          <div className="form-group">
            <label>{t("已授权岗位")}</label>
            {signers.length === 0 ? (
              <p className="muted">{t("本机构尚无可声明节点的有效激活记录，请先在岗位任职页完成激活。")}</p>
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
            <button onClick={()=>{setDraft(null);setReady(false);setError(null);setStep('tested');}}>重新联署</button>
          </>}
          <div className="form-actions">
            {!exit && <button className="secondary-button" onClick={runConnectivityTest} disabled={!!draft || step === 'testing'}>
              {step === 'testing' ? t("自测中…") : t("运行连通性自测")}
            </button>}
            <button
              className="primary-button"
              onClick={()=>draft ? startSign() : selectedSigner && collect(selectedSigner)}
              disabled={(!exit && !report?.allOk) || !selectedSigner || (!!draft && !ready)}
            >
              {draft?t('扫码签名并提交'):'发起联署'}</button>
          </div>

          {report && (
            <div className="connectivity-report">
              <h3>{t("自测结果 ")}{report.allOk ? '✅' : '❌'}</h3>
              <ul>
                {report.checks.map((c, i) => (
                  <li key={i} className={c.ok ? 'ok' : 'fail'}>
                    <strong>{t(c.label)}</strong>:{c.ok ? t("通过") : (c.detail ?? t("失败"))}
                  </li>
                ))}
              </ul>
            </div>
          )}

          </>}
          {txHash && <code>{txHash}</code>}
          {error && <WindowNotice>{t(error ?? '')}</WindowNotice>}
        </>
      ) : null}

      <CitizenSignatureModal
        open={step === 'qr' && (approval!=null || signRequest != null)}
        title={approval ? `${exit?"注销":"注册"}联署 · ${member?.roleName} · 发起人交易费 ${formatBalance(approval.fee)} · 清算账户 ${accountIdToCc58("0x"+approval.reserve)}` : t(title)}
        qrValue={approval?.qr?.requestJson ?? signRequest?.requestJson ?? ''}
        countdownSeconds={countdown}
        onScan={handleScan}
        onScanError={(e) => { setError(e); setStep('error'); }}
        onCancel={() => {setApproval(null);setStep('tested');}}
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
            <p>{t(exit?"注销完成，余额已转入机构主账户":"注册完成")}</p>
            <code className="institution-card-address">{txHash}</code>
          </div>
        </div>
      )}
    </>
  );
}
