// 设置只维护本机清算行的 HTTPS 身份与节点端点。
import {useEffect,useId,useState} from 'react';
import {sanitizeError} from '../client/tauri';
import {institutionReadApi} from '../institution/api';
import type {InstitutionDetail} from '../institution/types';
import {OffbankHttpsRows,OffbankUnregisterPage,validOffbankPort} from './node';
import {offbankApi,OffbankFailure,waitOffbank,type Result,type ExitSnapshot} from './api';
import {WindowNotice} from '../desktop/help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
import {accountIdToCc58} from '../client/cc58';
import {rolesApi} from '../institution/roles';
import {roleSigners,canPropose,type RoleSigner} from '../institution/assignments';
import type {VoteSignRequestResult} from '../client/signing';
import {CitizenSignatureModal} from '../desktop/signing';
import {InstitutionBackButton} from '../institution';
import {signatureSecondsRemaining} from '../client/qr';
import type {OffbankNodeOnChainInfo} from './types';

export function OffbankSettings({cid,onBack,onDeregistered}:{cid:string;onBack:()=>void;onDeregistered:()=>void}) {
  const [data,setData]=useState<{node:OffbankNodeOnChainInfo;detail:InstitutionDetail}|null>(null);
  const [error,setError]=useState('');

  useEffect(()=>{
    let active=true;
    setData(null);setError('');
    Promise.all([offbankApi.queryOffbankNodeInfo(cid),institutionReadApi.fetchInstitutionDetail(cid)])
      .then(([node,detail])=>{
        if(!active)return;
        if(!node||!detail)throw Error('未找到本机清算行登记');
        setData({node,detail});
      }).catch(e=>{if(active)setError(sanitizeError(e));});
    return ()=>{active=false;};
  },[cid]);

  return <>
    <InstitutionBackButton onBack={onBack}/>
    <h2>清算行设置</h2>
    {error&&<p role="alert">{error}</p>}
    {!data&&!error&&<p role="status">加载中…</p>}
    {data&&<SettingsTable detail={data.detail} node={data.node} onDeregistered={onDeregistered}/>}
  </>;
}

// 节点端点更新与注销沿用本行岗位权限和原签署流程。
function SettingsTable({detail,node,onDeregistered}:{detail:InstitutionDetail;node:OffbankNodeOnChainInfo;onDeregistered:()=>void}){
  useTranslation();
  const cid=detail.cidNumber;
  const [endpoint,setEndpoint]=useState({domain:node.rpcDomain,port:node.rpcPort});
  const [editing,setEditing]=useState(false);
  const [httpsBusy,setHttpsBusy]=useState(false);
  const [access,setAccess]=useState<RoleSigner[]|'loading'|'failed'>('loading');
  const [exit,setExit]=useState<ExitSnapshot|null>(null);
  const [domain,setDomain]=useState(node.rpcDomain),[port,setPort]=useState(String(node.rpcPort));
  const [operator,setOperator]=useState('');
  const [pending,setPending]=useState<{qr:VoteSignRequestResult;actor:RoleSigner}|null>(null);
  const [seconds,setSeconds]=useState(0);
  const [busy,setBusy]=useState(false),[error,setError]=useState(''),[result,setResult]=useState('');
  const members=Array.isArray(access)?access:[];
  const managers=members.filter(m=>m.roleCode==='LR'||m.roleCode==='SYSTEM_ADINISTRATOR');
  const operators=members.filter(m=>canPropose(m,'offbank',51));
  const updater=operators.find(m=>m.accountId+':'+m.roleCode===operator);
  const permissionId=useId();
  const permissionReason=access==='loading'?'正在读取签署权限…':access==='failed'?'签署权限读取失败':
    !updater?'本机没有已激活且具备端点更新权限的签署钱包':'';
  type Tracking={hash:string;cursor:number;states:Result['state'][]};
  const [tracking,setTracking]=useState<Tracking|null>(null);
  const locked=busy||!!pending||!!tracking||httpsBusy;
  useEffect(()=>{
    let live=true;
    setAccess('loading');
    rolesApi.getRoleAccess(cid,{cidNumber:cid}).then(records=>{
      if(!live)return;
      const list=roleSigners(detail.roles,records);
      setAccess(list);
      const first=list.find(m=>canPropose(m,'offbank',51));
      setOperator(first?first.accountId+':'+first.roleCode:'');
    }).catch(e=>{
      if(!live)return;
      setAccess('failed');
      setError(sanitizeError(e));
    });
    return ()=>{live=false;};
  },[cid,detail]);
  useEffect(()=>{
    if(!pending)return;
    const timer=setInterval(()=>{
      const remaining=signatureSecondsRemaining(pending.qr.requestJson);
      setSeconds(remaining);
      if(remaining<=0){setPending(null);setError('签名请求已过期');}
    },1000);
    return ()=>clearInterval(timer);
  },[pending]);
  async function run(op:()=>Promise<void>){
    if(busy)return;
    setBusy(true);setError('');
    try{await op();}catch(e){setError(sanitizeError(e));}finally{setBusy(false);}
  }
  function scan(actor:RoleSigner,qr:VoteSignRequestResult){
    setSeconds(signatureSecondsRemaining(qr.requestJson));setPending({actor,qr});
  }
  async function update(){
    if(!updater)return;
    if(!validOffbankPort(Number(port)))throw Error('HTTPS 端口必须是 443 或 1024–65535');
    const check=await offbankApi.testOffbankEndpointConnectivity(domain.trim(),Number(port),node.peerId,cid);
    if(!check.allOk)throw Error('端点自测未通过');
    scan(updater,await offbankApi.buildUpdateOffbankEndpointRequest(updater.accountId,cid,updater.roleCode,domain.trim(),Number(port)));
  }
  async function submit(response:string){
    if(!pending)return;
    const {actor,qr}=pending;
    setPending(null);
    const {cursor}=await offbankApi.result(null,0);
    const reply=await offbankApi.submitUpdateOffbankEndpoint(qr.requestId,actor.accountId,qr.expectedPayloadHash,
        cid,actor.roleCode,domain.trim(),Number(port),qr.signNonce,qr.signBlockNumber,response);
    setResult('等待最终确认 '+reply.txHash);
    const request:Tracking={hash:reply.txHash,cursor,states:['updated']};
    setTracking(request);
    await confirm(request);
  }
  async function confirm(request:Tracking){
    await waitOffbank(request.hash,request.cursor,request.states).catch(e=>{
      if(e instanceof OffbankFailure){setTracking(null);setResult('');}
      throw e;
    });
    setTracking(null);
    // 收到该交易的最终事件后，设置表和后续探测才切换到新端点。
    setEndpoint({domain:domain.trim(),port:Number(port)});
    setEditing(false);
    setResult('端点已更新');
  }
  async function beginExit(){
    const snapshot = await offbankApi.exitSnapshot(cid);
    if(snapshot.count!=='0'||snapshot.liability!=='0')throw Error('仍有开户或用户负债，不能注销');
    setExit(snapshot);
  }
  if(exit)return <OffbankUnregisterPage cidNumber={cid} fullName={detail.fullName} exit={exit}
    onBack={()=>setExit(null)} onSuccess={onDeregistered}/>;
  return <>
    {error&&<WindowNotice>{error}</WindowNotice>}
    {result&&<WindowNotice tone="info">{result}</WindowNotice>}
    <table className="offbank-settings-table" aria-label="节点配置">
      <thead><tr><th scope="col">名称</th><th scope="col">值</th><th scope="col">操作</th></tr></thead>
      <tbody>
        <tr><th scope="row">公网域名和端口</th>
          <td>{editing ? <div className="offbank-settings-endpoint">
            <label>域名<input disabled={locked} value={domain} onChange={e=>setDomain(e.target.value)}/></label>
            <label>端口<input disabled={locked} inputMode="numeric" value={port} onChange={e=>setPort(e.target.value)}/></label>
            <label>签署岗位<select disabled={locked} value={operator} onChange={e=>setOperator(e.target.value)}>
              {operators.map(m=><option key={m.accountId+m.roleCode} value={m.accountId+':'+m.roleCode}>
                {m.roleName} {accountIdToCc58(m.accountId)}</option>)}
            </select></label>
          </div> : <code>{endpoint.domain}:{endpoint.port}</code>}</td>
          <td>{editing ? <>
            {tracking&&!busy
              ? <button type="button" onClick={()=>void run(()=>confirm(tracking))}>查询原交易</button>
              : <button type="button" disabled={locked||!updater} onClick={()=>void run(update)}>自测并签署更新</button>}
            <button type="button" disabled={locked} onClick={()=>setEditing(false)}>取消</button>
          </> : <>
            {/* 编辑入口始终可见，只有具备端点更新权限的签署钱包才能启用。 */}
            <button type="button" disabled={locked||!updater} aria-describedby={permissionReason?permissionId:undefined} onClick={()=>{
              setDomain(endpoint.domain);setPort(String(endpoint.port));setEditing(true);setResult('');
            }}>修改</button>
            {permissionReason&&<div id={permissionId} className="offbank-settings-permission">{permissionReason}</div>}
          </>}</td></tr>
        <OffbankHttpsRows key={endpoint.domain+':'+endpoint.port} cid={cid} domain={endpoint.domain}
          port={endpoint.port} peerId={node.peerId} registeredAt={node.registeredAt}
          busy={locked||editing} onBusyChange={setHttpsBusy}/>
      </tbody>
    </table>
    {managers.length>0&&<button type="button" className="offbank-settings-exit" disabled={locked||editing}
      onClick={()=>void run(beginExit)}>{t('reviewDeregisterOffbank')}</button>}
    <CitizenSignatureModal open={!!pending} title="更新节点" qrValue={pending?.qr.requestJson??''}
      countdownSeconds={seconds} onScan={v=>run(()=>submit(v))} onScanError={e=>{setError(sanitizeError(e));setPending(null);}}
      onCancel={()=>setPending(null)}/>
  </>;
}
