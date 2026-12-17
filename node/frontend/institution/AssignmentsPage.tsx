import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 储委会仅展示委员、储行仅展示董事；恢复原任职卡片，保留当前绑定钱包的激活流程。 / The Reserve Committee only shows the members, and the Reserve Bank only shows the directors; restore the original card and keep the activation process of the current binding wallet.
import {useState,useEffect,useRef} from 'react';
import {rolesApi,type DesktopSystemChange,type ReserveReview,type ReserveSigner,type ReserveTransaction} from './roles';
import {assignmentRows,type RoleAccess,type RoleAccessRequest,type InstitutionRef,type InstitutionRolesState,type AssignmentRow} from './assignments';
import {accountIdToCc58} from '../client/cc58';
import {formatBalance} from '../client/format';
import {IdentityCidText} from '../client/identityCid';
import {CitizenSignatureModal} from '../desktop/signing';
import {sanitizeError} from '../client/tauri';
import './styles.css';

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
 const [state,setState]=useState<InstitutionRolesState|null>(null),[access,setAccess]=useState<RoleAccess[]>([]),[error,setError]=useState<string|null>(null),[loading,setLoading]=useState(true);
 const [selected,setSelected]=useState<AssignmentRow|null>(null),[request,setRequest]=useState<RoleAccessRequest|null>(null),[busy,setBusy]=useState(false);
 const [step,setStep]=useState<'idle'|'qr'|'verifying'|'done'|'error'>('idle');
 const [activationError,setActivationError]=useState<string|null>(null),[countdown,setCountdown]=useState(0);
 const pending=useRef(false);
 const epoch=useRef(0);
 const generation=epoch.current;
 const [revision,setRevision]=useState(0);
 const [submitted,setSubmitted]=useState<{cid:string;hash:string}|null>(null);
 const [balances,setBalances]=useState<Record<string,string|null>>({}),[balanceError,setBalanceError]=useState<string|null>(null);
 const officeName=orgType===2?'董事':'委员';
 const roleCode=orgType===2?'DIRECTOR':'COMMITTEE_MEMBER';
 const role=state?.roles.find(r=>r.roleCode===roleCode);
 const rows=role?assignmentRows([role]):[];
 const isActivated=(a:AssignmentRow)=>!!role?.active&&a.effective&&access.some(x=>x.cidNumber===cidNumber&&x.personCid===a.personCid&&x.roleCode===a.roleCode&&x.accountId===a.accountId);
 useEffect(()=>{let active=true;++epoch.current;pending.current=false;setState(null);setAccess([]);setError(null);setLoading(true);setRequest(null);setSelected(null);setBusy(false);setStep('idle');setActivationError(null);setBalances({});setBalanceError(null);
  if(accountRef.cidNumber!==cidNumber){setError('机构目标不一致');setLoading(false);return()=>{active=false;++epoch.current;};}
  Promise.all([rolesApi.getInstitutionRoles(accountRef),rolesApi.getRoleAccess(cidNumber,accountRef)]).then(([s,a])=>{if(active){if(s&&s.cidNumber!==cidNumber)throw new Error('机构响应目标不一致');const office=s?.roles.find(r=>r.roleCode===roleCode);if(!office||!Number.isSafeInteger(office.seats)||office.seats<=0)throw new Error(t("{{v0}}席位数据不可用", {v0: officeName}));setState(s);setAccess(a);
   const accounts=[...new Set(office.assignments.flatMap(person=>person.accountId?[person.accountId]:[]))];
   if(accounts.length)void rolesApi.getAccountBalances(accounts).then(value=>{if(active)setBalances(value);}).catch(e=>{if(active)setBalanceError(sanitizeError(e));});
  }}).catch(e=>{if(active)setError(sanitizeError(e));}).finally(()=>{if(active)setLoading(false);});
  return()=>{active=false;++epoch.current;pending.current=false;};
 },[cidNumber,orgType,accountRef.cidNumber,accountRef.institutionCode,revision]);
 // 由签名请求的实际到期时间驱动倒计时，不另设与原生合同不一致的有效期。 / The countdown is driven by the actual expiration time of the signature request, and there is no separate validity period that is inconsistent with the original contract.
 useEffect(()=>{
  if(step==='done'){const timer=setTimeout(()=>{setStep('idle');setRequest(null);setSelected(null);},2000);return()=>clearTimeout(timer);}
  if(step!=='qr'||!request)return;
  const expiresAt=JSON.parse(request.requestJson).e as number;
  const tick=()=>{if(generation!==epoch.current)return;const seconds=Math.max(0,Math.ceil(expiresAt-Date.now()/1000));setCountdown(seconds);if(seconds===0){++epoch.current;setActivationError('签名请求已过期，请重新激活');setStep('error');}};
  tick();const timer=setInterval(tick,1000);return()=>clearInterval(timer);
 },[step,request]);
 const start=async(a:AssignmentRow)=>{if(!a.effective||!a.accountId||pending.current||step!=='idle'||!state?.roles.some(r=>r.roleCode===a.roleCode&&r.active))return;const id=++epoch.current;pending.current=true;setBusy(true);setError(null);setActivationError(null);setSelected(a);
  try{const value=await rolesApi.buildRoleAccessRequest(a.accountId,cidNumber,a.personCid,a.roleCode,accountRef);if(id!==epoch.current)return;const expiresAt=JSON.parse(value.requestJson).e;if(!Number.isSafeInteger(expiresAt)||expiresAt<=Date.now()/1000)throw new Error('激活签名请求无效或已过期，请重新激活');setCountdown(Math.ceil(expiresAt-Date.now()/1000));setRequest(value);setStep('qr');}catch(e){if(id===epoch.current){setSelected(null);setError(sanitizeError(e));}}finally{if(id===epoch.current){pending.current=false;setBusy(false);}}};
 const verify=async(response:string)=>{if(generation!==epoch.current||!request||!selected?.accountId||pending.current||step!=='qr')return;if(JSON.parse(request.requestJson).e<=Date.now()/1000){++epoch.current;setActivationError('签名请求已过期，请重新激活');setStep('error');return;}const id=++epoch.current;pending.current=true;setBusy(true);setStep('verifying');
  try{const a=await rolesApi.verifyRoleAccess(request.requestId,selected.accountId,request.expectedPayloadHash,request.payloadHex,response);if(id!==epoch.current)return;setAccess(old=>[...old.filter(x=>!(x.personCid===a.personCid&&x.roleCode===a.roleCode)),a]);setStep('done');}catch(e){if(id===epoch.current){setActivationError(sanitizeError(e));setStep('error');}}finally{if(id===epoch.current){pending.current=false;setBusy(false);}}};
 const cancel=()=>{if(pending.current)return;++epoch.current;setRequest(null);setSelected(null);setBusy(false);setStep('idle');setActivationError(null);};
 return <div className="governance-section institution-roster">
  <button className="back-button" onClick={onBack}>{t("← 返回机构详情")}</button>
  <div className="admin-list-header"><h2>{officeName}{t("列表")}</h2>{role&&<span className="admin-list-summary">{t("共 ")}{role.seats} {t("席")}</span>}</div>
  {loading&&<p>{t("读取中…")}</p>}{error&&<div role="alert" className="error">{t(error ?? '')}<button onClick={()=>setRevision(r=>r+1)}>{t("重读")}</button></div>}
  {balanceError&&<div role="alert" className="error">{t("余额读取失败：")}{t(balanceError ?? '')}<button onClick={()=>setRevision(r=>r+1)}>{t("重读余额")}</button></div>}
  {submitted?.cid===cidNumber&&<p role="status">{t("已提交任免交易")} {submitted.hash}</p>}
  {state&&role&&role.minimumAssignments!==undefined&&!loading&&<ReserveRosterEditor key={cidNumber} state={state} roleCode={roleCode} minimum={role.minimumAssignments} seats={role.seats} onSubmitted={hash=>{setSubmitted({cid:cidNumber,hash});setRevision(value=>value+1);}}/>}
  {state&&!loading&&<ReserveRosterEditor key={`${cidNumber}:system`} state={state} roleCode={roleCode} minimum={0} seats={0} system onSubmitted={hash=>{setSubmitted({cid:cidNumber,hash});setRevision(value=>value+1);}}/>}
  <div className="institution-admin-list-grid">{Array.from({length:role?.seats??0},(_,index)=>rows[index]??null).map((a,index)=>{
   if(!a)return <div key={`seat-${index}`} className="metric-card institution-assignment-card">
    <div className="institution-assignment-top"><span className="admin-card-index">{index+1}</span><div className="institution-assignment-person"><span className="institution-assignment-role">{officeName}</span><span className="institution-assignment-dot" aria-hidden="true"/><span className="institution-assignment-name">{t("暂无任职")}</span></div></div>
    <div className="institution-assignment-account">
     <div className="institution-assignment-list-row"><div className="institution-assignment-field"><span className="institution-assignment-label">{t("来源:")}</span><span className="institution-assignment-value">{t("暂无")}</span></div><div className="institution-assignment-field"><span className="institution-assignment-label">{t("任期:")}</span><span className="institution-assignment-value">{t("暂无")}</span></div></div>
     {[t("账户余额:"),t("身份CID号:"),t("绑定账户:")].map(label=><div className="institution-assignment-field" key={t(label)}><span className="institution-assignment-label">{t(label)}</span><span className="institution-assignment-value">{t("暂无")}</span></div>)}
    </div>
   </div>;
   const activated=isActivated(a);
   const startDay=formatDay(a.termStart),endDay=formatDay(a.termEnd);
   const term=a.termRequired?(startDay||endDay?`${startDay||'—'}-${endDay||'—'}`:'待写入'):'无固定任期';
   const balance=a.accountId?balances[a.accountId]:null;
   return <div key={a.personCid} className={`metric-card institution-assignment-card ${activated?'admin-card-activated':''}`}>
    <div className="institution-assignment-top">
     <span className="admin-card-index">{index+1}</span>
     <div className="institution-assignment-person"><span className="institution-assignment-role">{officeName}</span><span className="institution-assignment-dot" aria-hidden="true"/><span className="institution-assignment-name">{`${a.familyName}${a.givenName}`.trim()||t("未填写")}</span></div>
     <div className="institution-assignment-top-action">{activated?<span className="activated-tag">{t("已激活")}</span>:<button className="activate-button" disabled={busy||step!=='idle'||!role?.active||!a.effective||!a.accountId} onClick={()=>void start(a)}>{t("激活")}</button>}</div>
    </div>
    <div className="institution-assignment-account">
     <div className="institution-assignment-list-row">
      <div className="institution-assignment-field"><span className="institution-assignment-label">{t("来源:")}</span><span className="institution-assignment-value">{t(a.assignmentSourceLabel ?? '')}</span></div>
      <div className="institution-assignment-field"><span className="institution-assignment-label">{t("任期:")}</span><span className="institution-assignment-value">{term}</span></div>
     </div>
     <div className="institution-assignment-field"><span className="institution-assignment-label">{t("账户余额:")}</span><span className="institution-assignment-value">{balance!=null?formatBalance(balance):'—'}</span></div>
     <div className="institution-assignment-field"><span className="institution-assignment-label">{t("身份CID号:")}</span><span className="institution-assignment-value"><IdentityCidText value={a.personCid}/></span></div>
     <div className="institution-assignment-field"><span className="institution-assignment-label">{t("绑定账户:")}</span><span className="institution-assignment-value">{a.accountId?accountIdToCc58(a.accountId):t("无有效绑定")}</span></div>
    </div>
   </div>;
  })}</div>
  {request&&selected&&<CitizenSignatureModal open title={t("激活 · {{v0}}", {v0: selected.roleName})} qrValue={request.requestJson} countdownSeconds={countdown} status={step==='verifying'?'submitting':step==='done'?'success':step==='error'?'error':'ready'} statusTitle={step==='verifying'?t("正在验证激活签名"):step==='done'?t("激活成功"):step==='error'?t("激活失败"):undefined} error={activationError} onScan={response=>void verify(response)} onScanError={e=>{if(generation===epoch.current&&!pending.current&&step==='qr'){++epoch.current;setActivationError(e);setStep('error');}}} onCancel={cancel}/>}
 </div>;
}

type ReserveScan = {qr:string; signer:ReserveSigner; transaction?:ReserveTransaction};
function ReserveRosterEditor({state,roleCode,minimum,seats,system=false,onSubmitted}:{state:InstitutionRolesState;roleCode:string;minimum:number;seats:number;system?:boolean;onSubmitted:(hash:string)=>void}) {
 const {t}=useTranslation();
 const [editing,setEditing]=useState(false),[members,setMembers]=useState(''),[submitterKey,setSubmitterKey]=useState('');
 const [draft,setDraft]=useState<ReserveReview|null>(null),[proofs,setProofs]=useState<Record<string,string>>({});
 const [scan,setScan]=useState<ReserveScan|null>(null),[busy,setBusy]=useState(false);
 const [systemRole,setSystemRole]=useState<DesktopSystemChange['kind']>('representative');
 const [mode,setMode]=useState<0|1>(0);
 const [previous,setPrevious]=useState(''),[family,setFamily]=useState(''),[given,setGiven]=useState('');
 const [error,setError]=useState('');
 const lock=useRef(false);
 const key=(signer:ReserveSigner)=>signer.role+':'+signer.person;
 const actors=state.roles.filter(role=>role.active&&['LR','SYSTEM_ADINISTRATOR'].includes(role.roleCode))
  .flatMap(role=>role.assignments.flatMap(row=>row.effective&&row.accountId?[{role:role.roleCode,person:row.personCid,account:row.accountId}]:[]));
 const submitters=system&&mode===1?actors.filter(signer=>signer.role==='SYSTEM_ADINISTRATOR'):actors;
 const submitter=submitters.find(signer=>key(signer)===submitterKey)??submitters[0];
 const people=members.split(/[,，\s]+/u).filter(Boolean);
 const approved=draft?.signers.filter(signer=>proofs[key(signer)]!==undefined)??[];
 const admins=draft?.signers.filter(signer=>signer.role==='SYSTEM_ADINISTRATOR')??[];
 const adminAll=admins.every(signer=>proofs[key(signer)]!==undefined);
 const lrMajority=approved.some(signer=>signer.role==='LR')&&approved.length*2>(draft?.signers.length??0);
 const enough=!!draft&&admins.length>=4&&(system?(mode===0?lrMajority:adminAll):(adminAll||lrMajority));
 const validPeople=!system ? people.length>=minimum&&people.length<=seats&&new Set(people).size===people.length
   : systemRole==='accountAdministrators' ? people.length>=3&&new Set(people).size===people.length
     : people.length<=1&&(systemRole==='administrator'?(!!previous||people.length===1)
       :people.length===0?(!family.trim()&&!given.trim()):!!family.trim()&&!!given.trim());
 const run=async(work:()=>Promise<void>)=>{
  if(lock.current)return;
  lock.current=true;setBusy(true);setError('');
  try{await work();}catch(e){setError(sanitizeError(e));}finally{lock.current=false;setBusy(false);}
 };
 const reset=()=>{setDraft(null);setProofs({});setScan(null);setError('');};
 const review=()=>run(async()=>{
  if(!submitter)return;
  const change:DesktopSystemChange=systemRole==='representative'
   ?{kind:systemRole,person:people[0],familyName:family.trim(),givenName:given.trim()}
   :systemRole==='administrator'?{kind:systemRole,previous:previous||undefined,person:people[0]}
   :{kind:systemRole,people};
  const reviewed=system?await rolesApi.systemAppointment<ReserveReview>(state.cidNumber,submitter,mode,{phase:'review',change})
   :await rolesApi.reviewReserve(state.cidNumber,submitter.role,submitter.account,people);
  setDraft(reviewed);setProofs({});
 });
 const start= (signer:ReserveSigner)=>run(async()=>{
  if(!draft)return;
  const qr=system?await rolesApi.systemAppointment<string>(state.cidNumber,signer,mode,{phase:'approval',requestHex:draft.requestHex})
   :await rolesApi.reserveApprovalQr(state.cidNumber,signer,draft.requestHex);
  setScan({signer,qr});
 });
 const prepare=()=>run(async()=>{
  if(!draft||!submitter||!enough||!proofs[key(submitter)])return;
  const tx=system?await rolesApi.systemAppointment<ReserveTransaction>(state.cidNumber,submitter,mode,{phase:'prepare',requestHex:draft.requestHex,proofs:Object.values(proofs)})
   :await rolesApi.prepareReserve(state.cidNumber,submitter,draft.requestHex,Object.values(proofs));
  setScan({signer:submitter,qr:tx.requestJson,transaction:tx});
 });
 const verify=(response:string)=>run(async()=>{
  if(!draft||!scan)return;
  if(scan.transaction){
   const {requestId,expectedPayloadHash,signNonce}=scan.transaction;
   const result=system?await rolesApi.systemAppointment<{txHash:string}>(state.cidNumber,scan.signer,mode,{phase:'submit',requestHex:draft.requestHex,proofs:Object.values(proofs),requestId,expectedPayloadHash,signNonce,responseJson:response})
    :await rolesApi.submitReserve(state.cidNumber,scan.signer,draft.requestHex,Object.values(proofs),scan.transaction,response);
   reset();setEditing(false);onSubmitted(result.txHash);
  }else{
   const proof=system?await rolesApi.systemAppointment<string>(state.cidNumber,scan.signer,mode,{phase:'verify',requestHex:draft.requestHex,qrJson:scan.qr,responseJson:response})
    :await rolesApi.verifyReserveApproval(state.cidNumber,scan.signer,draft.requestHex,scan.qr,response);
   setProofs(previous=>({...previous,[key(scan.signer)]:proof}));setScan(null);
  }
 });
 if(!editing)return <section>
  <button disabled={actors.length===0} onClick={()=>{
   reset();setMembers(system?'':(state.roles.find(role=>role.roleCode===roleCode)?.assignments??[]).map(row=>row.personCid).join('\n'));
   setSubmitterKey(actors.length?key(actors[0]):'');setEditing(true);
  }}>{t(system?"系统岗位任免":"调整任职名册")}</button>
 </section>;
 return <section aria-label={t("任职联署")}>
  <h3>{t("任职联署")}</h3>
  {system&&<>
   <label>{t("系统联署方式")}<select value={mode} disabled={!!draft||busy} onChange={event=>setMode(event.target.value==='0'?0:1)}>
    <option value={0}>{t("法代参与的严格多数")}</option><option value={1}>{t("全体系统管理员签署")}</option>
   </select></label>
   <label>{t("系统岗位")}<select value={systemRole} disabled={!!draft||busy} onChange={event=>{
    const value=event.target.value as DesktopSystemChange['kind'];setSystemRole(value);setPrevious('');setFamily('');setGiven('');
    setMembers(value==='accountAdministrators'?(state.roles.find(role=>role.roleCode==='ACCOUNT_ADMINISTRATOR')?.assignments??[]).map(row=>row.personCid).join('\n'):'');
   }}><option value="representative">{t("法定代表人")}</option><option value="administrator">{t("系统管理员")}</option><option value="accountAdministrators">{t("账户管理员")}</option></select></label>
   {systemRole==='representative'&&<>
    <label>{t("姓")}<input value={family} disabled={!!draft||busy} onChange={event=>setFamily(event.target.value)}/></label>
    <label>{t("名")}<input value={given} disabled={!!draft||busy} onChange={event=>setGiven(event.target.value)}/></label>
   </>}
   {systemRole==='administrator'&&<label>{t("解除或替换的现任")}
    <select value={previous} disabled={!!draft||busy} onChange={event=>setPrevious(event.target.value)}>
     <option value="">{t("新增任职")}</option>
     {(state.roles.find(role=>role.roleCode==='SYSTEM_ADINISTRATOR')?.assignments??[]).map(row=><option key={row.personCid} value={row.personCid}>{row.personCid}</option>)}
    </select>
   </label>}
  </>}
  <label>{t("提交人")}
   <select value={submitter?key(submitter):''} disabled={!!draft||busy} onChange={event=>setSubmitterKey(event.target.value)}>
    {submitters.map(signer=><option key={key(signer)} value={key(signer)}>{t(signer.role==='LR'?"法定代表人":"系统管理员")} {signer.person}</option>)}
   </select>
  </label>
  <label>{system&&systemRole!=='accountAdministrators'?t("拟任人员 CID"):t("目标名册")}{!system&&`（${minimum}–${seats}）`}
   <textarea value={members} rows={system?(systemRole==='accountAdministrators'?5:1):Math.min(seats,9)} disabled={!!draft||busy} onChange={event=>setMembers(event.target.value)} />
  </label>
  {!draft&&<button disabled={busy||!submitter||!validPeople} onClick={()=>void review()}>{t("审阅名册")}</button>}
  {draft&&<>
   <p>{t("已签署")} {approved.length}/{draft.signers.length}</p>
   {draft.signers.map(signer=><button key={key(signer)} disabled={busy||!!scan||!!proofs[key(signer)]} onClick={()=>void start(signer)}>
    {t(signer.role==='LR'?"法定代表人":"系统管理员")} {signer.person} {t(proofs[key(signer)]?"已签署":"收签")}
   </button>)}
   <button disabled={busy||!!scan||!enough||!submitter||!proofs[key(submitter)]} onClick={()=>void prepare()}>{t("签名并提交")}</button>
   <button disabled={busy||!!scan} onClick={reset}>{t("重新审阅")}</button>
  </>}
  <button disabled={busy||!!scan} onClick={()=>{reset();setEditing(false);}}>{t("取消")}</button>
  {error&&<p role="alert">{error}</p>}
  {scan&&<CitizenSignatureModal open title={t("签署机构任免")} qrValue={scan.qr}
    status={busy?'submitting':'ready'} error={error||null}
    onScan={response=>void verify(response)} onScanError={setError} onCancel={()=>{if(!lock.current)setScan(null);}}/>}
 </section>;
}
