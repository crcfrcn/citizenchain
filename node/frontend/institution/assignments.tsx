import {WindowNotice} from '../desktop/help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 默认页保留委员或董事席位及钱包激活，其他页签展示本机构的有效任职。
import {useState,useEffect,useId,useRef} from 'react';
import {useDesktopReads} from './council';
import {rolesApi} from './roles';
import {assignmentRows,type RoleAccess,type RoleAccessRequest,type InstitutionRef,type InstitutionRolesState,type AssignmentRow} from './assignments';
import {accountIdToCc58} from '../client/cc58';
import {formatBalance} from '../client/format';
import {IdentityCidText} from '../client/cid';
import {CitizenSignatureModal} from '../desktop/signing';
import {sanitizeError} from '../client/tauri';
import './styles.css';

export function InstitutionTriangle({left=false}:{left?:boolean}){
 return <svg className={left?'institution-triangle institution-triangle-left':'institution-triangle'} width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
  <path d="M4 2.5 9 6 4 9.5Z" fill="none" stroke="currentColor" strokeWidth="1.25" strokeLinejoin="round"/>
 </svg>;
}

export function InstitutionBackButton({onBack}:{onBack:()=>void}){
 useTranslation();
 return <button type="button" className="back-button institution-return" onClick={onBack}><InstitutionTriangle left/>{t("返回")}</button>;
}

function formatDay(day: number): string {
  if (!day) return '';
  const date = new Date(day * 86400 * 1000);
  const year = date.getUTCFullYear();
  const month = `${date.getUTCMonth() + 1}`.padStart(2, '0');
  const dayOfMonth = `${date.getUTCDate()}`.padStart(2, '0');
  return `${year}/${month}/${dayOfMonth}`;
}


export function AssignmentsPage({cidNumber,orgType,accountRef,onBack}:{cidNumber:string;orgType:number;accountRef:InstitutionRef;onBack:()=>void}){
  useTranslation();
 const {reads,height}=useDesktopReads();
 const stateKey='roles:'+cidNumber+':'+(accountRef.institutionCode??''),accessKey='access:'+cidNumber;
 const cached=reads.peek<InstitutionRolesState>(stateKey);
 const [state,setState]=useState<InstitutionRolesState|null>(cached??null),[error,setError]=useState<string|null>(null),[loading,setLoading]=useState(!cached);
 const [accessResult,setAccessResult]=useState<{key:string;records?:RoleAccess[];error?:string}>();
 const [accessRevision,setAccessRevision]=useState(0);
 const accessRead=useRef(0);
 const access=accessResult?.key===stateKey?accessResult:undefined;
 const accessReady=access?.records!==undefined&&accountRef.cidNumber===cidNumber;
 const [selected,setSelected]=useState<AssignmentRow|null>(null),[request,setRequest]=useState<RoleAccessRequest|null>(null),[busy,setBusy]=useState(false);
 const [step,setStep]=useState<'idle'|'qr'|'verifying'|'done'|'error'>('idle');
 const [activationError,setActivationError]=useState<string|null>(null),[countdown,setCountdown]=useState(0);
 const pending=useRef(false);
 const epoch=useRef(0);
 const generation=epoch.current;
 const [revision,setRevision]=useState(0);
 const tabs=[
  {code:orgType===2?'DIRECTOR':'COMMITTEE_MEMBER',name:orgType===2?t("董事"):t("委员")},
  {code:'ACCOUNT_ADMINISTRATOR',name:t("账户管理员")},
  {code:'SYSTEM_ADINISTRATOR',name:t("系统管理员")},
  {code:'LR',name:t("法定代表人")},
 ];
 const [selection,setSelection]=useState({key:stateKey,index:0});
 const tab=selection.key===stateKey?selection.index:0;
 const setTab=(index:number)=>setSelection({key:stateKey,index});
 const tabId=useId();
 const isOffice=tab===0;
 const {code:roleCode,name:roleName}=tabs[tab];
 const found=state?.cidNumber===cidNumber?state.roles.find(r=>r.roleCode===roleCode):undefined;
 const role=found&&Number.isSafeInteger(found.seats)&&found.seats>0?found:undefined;
 const rows=role?assignmentRows([role]).filter(a=>isOffice||a.effective):[];
 const accounts=[...new Set(rows.flatMap(person=>person.accountId?[person.accountId]:[]))].join('|');
 const balanceKey='balances:'+cidNumber+':'+roleCode+':'+accounts;
 const [balanceResult,setBalanceResult]=useState<{key:string;values?:Record<string,string|null>;error?:string}>();
 const balances=balanceResult?.key===balanceKey?balanceResult.values??{}:reads.peek<Record<string,string|null>>(balanceKey)??{};
 const balanceError=balanceResult?.key===balanceKey?balanceResult.error:undefined;
 const isActivated=(a:AssignmentRow)=>!!role?.active&&a.effective&&access?.records?.some(x=>x.cidNumber===cidNumber&&x.personCid===a.personCid&&x.roleCode===a.roleCode&&x.accountId===a.accountId);
 useEffect(()=>{
  ++epoch.current; pending.current=false; setRequest(null); setSelected(null); setBusy(false); setStep('idle'); setActivationError(null);
  return()=>{++epoch.current;pending.current=false;};
 },[stateKey,orgType,reads]);
 useEffect(()=>{
  let active=true;
  if(height===-2)return;
  const previous=reads.peek<InstitutionRolesState>(stateKey);
  setError(null);setLoading(!previous);
  if(!previous)setState(null);
  if(accountRef.cidNumber!==cidNumber){setError('机构目标不一致');setLoading(false);return;}
  void reads.read(stateKey,height,()=>rolesApi.getInstitutionRoles(accountRef)).then(s=>{
   if(!active)return;
   if(s&&s.cidNumber!==cidNumber)throw new Error('机构响应目标不一致');
   setState(s);
  }).catch(e=>{if(active){reads.invalidate(stateKey);setError(sanitizeError(e));}})
    .finally(()=>{if(active)setLoading(false);});
  return()=>{active=false;};
 },[cidNumber,orgType,accountRef.cidNumber,accountRef.institutionCode,revision,reads,height]);
 // 本机激活记录只控制委员／董事的激活按钮，名单独立使用链上岗位。
 useEffect(()=>{
  if(height===-2||accountRef.cidNumber!==cidNumber)return;
  const read=++accessRead.current;
  void reads.read(accessKey,height,()=>rolesApi.getRoleAccess(cidNumber,accountRef))
   .then(records=>{if(read===accessRead.current)setAccessResult({key:stateKey,records});})
   .catch(e=>{if(read===accessRead.current)setAccessResult({key:stateKey,error:sanitizeError(e)});});
  return()=>{if(read===accessRead.current)++accessRead.current;};
 },[cidNumber,accountRef.cidNumber,accountRef.institutionCode,accessKey,stateKey,accessRevision,reads,height]);
 useEffect(()=>{
  if(!accounts||height===-2)return;
  let active=true;
  void reads.read(balanceKey,height,()=>rolesApi.getAccountBalances(accounts.split('|')))
   .then(values=>{if(active)setBalanceResult({key:balanceKey,values});})
   .catch(e=>{if(active)setBalanceResult({key:balanceKey,error:sanitizeError(e)});});
  return()=>{active=false;};
 },[accounts,balanceKey,reads,height,revision]);
 // 由签名请求的实际到期时间驱动倒计时，不另设与原生合同不一致的有效期。 / The countdown is driven by the actual expiration time of the signature request, and there is no separate validity period that is inconsistent with the original contract.
 useEffect(()=>{
  if(step==='done'){const timer=setTimeout(()=>{setStep('idle');setRequest(null);setSelected(null);},2000);return()=>clearTimeout(timer);}
  if(step!=='qr'||!request)return;
  const expiresAt=JSON.parse(request.requestJson).e as number;
  const tick=()=>{if(generation!==epoch.current)return;const seconds=Math.max(0,Math.ceil(expiresAt-Date.now()/1000));setCountdown(seconds);if(seconds===0){++epoch.current;setActivationError('签名请求已过期，请重新激活');setStep('error');}};
  tick();const timer=setInterval(tick,1000);return()=>clearInterval(timer);
 },[step,request]);
 const start=async(a:AssignmentRow)=>{if(!accessReady||!a.effective||!a.accountId||pending.current||step!=='idle'||!state?.roles.some(r=>r.roleCode===a.roleCode&&r.active))return;const id=++epoch.current;pending.current=true;setBusy(true);setError(null);setActivationError(null);setSelected(a);
  try{const value=await rolesApi.buildRoleAccessRequest(a.accountId,cidNumber,a.personCid,a.roleCode,accountRef);if(id!==epoch.current)return;const expiresAt=JSON.parse(value.requestJson).e;if(!Number.isSafeInteger(expiresAt)||expiresAt<=Date.now()/1000)throw new Error('激活签名请求无效或已过期，请重新激活');setCountdown(Math.ceil(expiresAt-Date.now()/1000));setRequest(value);setStep('qr');}catch(e){if(id===epoch.current){setSelected(null);setError(sanitizeError(e));}}finally{if(id===epoch.current){pending.current=false;setBusy(false);}}};
 const verify=async(response:string)=>{if(generation!==epoch.current||!request||!selected?.accountId||pending.current||step!=='qr')return;if(JSON.parse(request.requestJson).e<=Date.now()/1000){++epoch.current;setActivationError('签名请求已过期，请重新激活');setStep('error');return;}const id=++epoch.current;pending.current=true;setBusy(true);setStep('verifying');
  try{
   const a=await rolesApi.verifyRoleAccess(request.requestId,selected.accountId,request.expectedPayloadHash,request.payloadHex,response);
   if(id!==epoch.current)return;
   ++accessRead.current;
   reads.invalidate(accessKey);
   setAccessResult(previous=>{
    const records=previous?.key===stateKey?previous.records??[]:[];
    return {key:stateKey,records:[...records.filter(x=>x.personCid!==a.personCid||x.roleCode!==a.roleCode),a]};
   });
   setStep('done');
  }catch(e){if(id===epoch.current){setActivationError(sanitizeError(e));setStep('error');}}finally{if(id===epoch.current){pending.current=false;setBusy(false);}}};
 const cancel=()=>{if(pending.current)return;++epoch.current;setRequest(null);setSelected(null);setBusy(false);setStep('idle');setActivationError(null);};
 return <div className="governance-section institution-roster">
  <div className="institution-roster-toolbar">
   <InstitutionBackButton onBack={onBack}/>
   <div className="institution-roster-tabs" role="tablist" aria-label={t("岗位任职")}>
    {tabs.map(({code,name},index)=><button key={code} type="button" role="tab" id={tabId+index}
     aria-selected={tab===index} aria-controls={tabId+'panel'} tabIndex={tab===index?0:-1}
     disabled={busy||step!=='idle'} onClick={()=>setTab(index)} onKeyDown={event=>{
      const next=event.key==='Home'?0:event.key==='End'?tabs.length-1
       :event.key==='ArrowLeft'?(index+tabs.length-1)%tabs.length:event.key==='ArrowRight'?(index+1)%tabs.length:null;
      if(next===null)return;
      event.preventDefault();
      setTab(next);
      event.currentTarget.ownerDocument.getElementById(tabId+next)?.focus();
     }}>{name}</button>)}
   </div>
  </div>
  <div role="tabpanel" id={tabId+'panel'} aria-labelledby={tabId+tab}>
  <div className="admin-list-header"><h2>{roleName}{t("列表")}</h2>{role&&<span className="admin-list-summary">{t("共 ")}{role.seats} {t("席")}</span>}</div>
  {loading&&<p>{t("读取中…")}</p>}{error&&<WindowNotice>{t(error ?? '')}<button onClick={()=>setRevision(r=>r+1)}>{t("重读")}</button></WindowNotice>}
  {!loading&&!error&&!role&&height!==-2&&<WindowNotice>{t("{{v0}}席位数据不可用",{v0:roleName})}<button onClick={()=>{reads.invalidate(stateKey);setRevision(r=>r+1);}}>{t("重读")}</button></WindowNotice>}
  {isOffice&&access?.error&&<WindowNotice>{t(access.error)}<button onClick={()=>{reads.invalidate(accessKey);setAccessResult(undefined);setAccessRevision(r=>r+1);}}>{t("重读")}</button></WindowNotice>}
  {balanceError&&<WindowNotice>{t("余额读取失败：")}{t(balanceError ?? '')}<button onClick={()=>setRevision(r=>r+1)}>{t("重读余额")}</button></WindowNotice>}
  <div className="institution-admin-list-grid">{(isOffice?Array.from({length:role?.seats??0},(_,index)=>rows[index]??null):rows).map((a,index)=>{
   if(!a)return <div key={`seat-${index}`} className="metric-card institution-assignment-card">
    <div className="institution-assignment-top"><span className="admin-card-index">{index+1}</span><div className="institution-assignment-person"><span className="institution-assignment-role">{roleName}</span><span className="institution-assignment-dot" aria-hidden="true"/><span className="institution-assignment-name">{t("暂无任职")}</span></div></div>
    <div className="institution-assignment-account">
     <div className="institution-assignment-list-row"><div className="institution-assignment-field"><span className="institution-assignment-label">{t("来源:")}</span><span className="institution-assignment-value">{t("暂无")}</span></div><div className="institution-assignment-field"><span className="institution-assignment-label">{t("任期:")}</span><span className="institution-assignment-value">{t("暂无")}</span></div></div>
     {[t("账户余额:"),t("身份CID号:"),t("绑定主账户:")].map(label=><div className="institution-assignment-field" key={t(label)}><span className="institution-assignment-label">{t(label)}</span><span className="institution-assignment-value">{t("暂无")}</span></div>)}
    </div>
   </div>;
   const activated=isOffice&&isActivated(a);
   const startDay=formatDay(a.termStart),endDay=formatDay(a.termEnd);
   const term=a.termRequired?(startDay||endDay?`${startDay||'—'}-${endDay||'—'}`:'待写入'):'无固定任期';
   const balance=a.accountId?balances[a.accountId]:null;
   return <div key={a.personCid} className={`metric-card institution-assignment-card ${activated?'admin-card-activated':''}`}>
    <div className="institution-assignment-top">
     <span className="admin-card-index">{index+1}</span>
     <div className="institution-assignment-person"><span className="institution-assignment-role">{roleName}</span><span className="institution-assignment-dot" aria-hidden="true"/><span className="institution-assignment-name">{`${a.familyName}${a.givenName}`.trim()||t("未填写")}</span></div>
     {isOffice&&<div className="institution-assignment-top-action">{activated?<span className="activated-tag">{t("已激活")}</span>:<button className="activate-button" disabled={!accessReady||busy||step!=='idle'||!role?.active||!a.effective||!a.accountId} onClick={()=>void start(a)}>{t("激活")}</button>}</div>}
    </div>
    <div className="institution-assignment-account">
     <div className="institution-assignment-list-row">
      <div className="institution-assignment-field"><span className="institution-assignment-label">{t("来源:")}</span><span className="institution-assignment-value">{t(a.assignmentSourceLabel ?? '')}</span></div>
      <div className="institution-assignment-field"><span className="institution-assignment-label">{t("任期:")}</span><span className="institution-assignment-value">{term}</span></div>
     </div>
     <div className="institution-assignment-field"><span className="institution-assignment-label">{t("账户余额:")}</span><span className="institution-assignment-value">{balance!=null?formatBalance(balance):'—'}</span></div>
     <div className="institution-assignment-field"><span className="institution-assignment-label">{t("身份CID号:")}</span><span className="institution-assignment-value"><IdentityCidText value={a.personCid}/></span></div>
     <div className="institution-assignment-field"><span className="institution-assignment-label">{t("绑定主账户:")}</span><span className="institution-assignment-value">{a.accountId?accountIdToCc58(a.accountId):t("无有效绑定")}</span></div>
    </div>
   </div>;
  })}</div>
  </div>
  {request&&selected&&<CitizenSignatureModal open title={t("激活 · {{v0}}", {v0: selected.roleName})} qrValue={request.requestJson} countdownSeconds={countdown} status={step==='verifying'?'submitting':step==='done'?'success':step==='error'?'error':'ready'} statusTitle={step==='verifying'?t("正在验证激活签名"):step==='done'?t("激活成功"):step==='error'?t("激活失败"):undefined} error={activationError} onScan={response=>void verify(response)} onScanError={e=>{if(generation===epoch.current&&!pending.current&&step==='qr'){++epoch.current;setActivationError(e);setStep('error');}}} onCancel={cancel}/>}
 </div>;
}
