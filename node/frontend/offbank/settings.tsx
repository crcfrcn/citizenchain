// 仅管理本节点登记清算行的 HTTPS 和唯一清算签名钱包。
import { useEffect, useRef, useState } from 'react';
import { accountIdToCc58 } from '../client/cc58';
import { signatureSecondsRemaining } from '../client/citizenQr';
import { IdentityCidText } from '../client/identityCid';
import { sanitizeError } from '../client/tauri';
import { QrScanner } from '../desktop/scanner';
import { CitizenSignatureModal } from '../desktop/signing';
import { ScanIcon } from '../onchain/TransferForm';
import { rolesApi } from '../institution/roles';
import { offbankApi } from './api';
import type { OffbankKeyRequest, OffbankKeyStatus } from './api';
import { OffbankHttps } from './node-register';
import type { OffbankNodeOnChainInfo } from './types';

export function OffbankSettings({cid,onBack}:{cid:string;onBack:()=>void}) {
  const [node,setNode]=useState<OffbankNodeOnChainInfo|null>(null);
  const [status,setStatus]=useState<OffbankKeyStatus|null>(null);
  const [names,setNames]=useState<Record<string,string>>({});
  const [operation,setOperation]=useState<string|null>(null);
  const [author,setAuthor]=useState('');
  const [qr,setQr]=useState<OffbankKeyRequest|null>(null);
  const [seconds,setSeconds]=useState(0);
  const [scanning,setScanning]=useState(false);
  const [error,setError]=useState('');
  const [busy,setBusy]=useState(false);
  const working=useRef(false);
  const secret=useRef<HTMLInputElement>(null);
  const password=useRef<HTMLInputElement>(null);
  useEffect(()=>{
    let live=true;
    Promise.all([offbankApi.queryOffbankNodeInfo(cid),offbankApi.keyStatus(cid)])
      .then(([info,keys])=>{if(live){setNode(info);setStatus(keys);}})
      .catch(e=>{if(live)setError(sanitizeError(e));});
    rolesApi.getInstitutionRoles({cidNumber:cid}).then(info=>{
      if(live&&info?.cidNumber===cid) {
        const assignments=info.roles.filter(r=>r.roleCode==='SYSTEM_ADINISTRATOR').flatMap(r=>r.assignments);
        setNames(Object.fromEntries(assignments.map(a=>[a.personCid,[a.familyName,a.givenName].filter(Boolean).join('')])));
      }
    }).catch(()=>{});
    return ()=>{live=false;};
  },[cid]);
  useEffect(()=>{
    if(!qr)return;
    const timer=setInterval(()=>setSeconds(signatureSecondsRemaining(qr.requestJson)),1000);
    return ()=>{clearInterval(timer);void offbankApi.cancelKeyChange(qr.requestId).catch(()=>{});};
  },[qr]);
  const switching=!!status?.pending||!!status?.retiring;
  useEffect(()=>{
    if(!switching)return;
    let live=true;
    const timer=setInterval(()=>{
      offbankApi.keyStatus(cid).then(keys=>{if(live)setStatus(keys);})
        .catch(e=>{if(live)setError(sanitizeError(e));});
    },1500);
    return ()=>{live=false;clearInterval(timer);};
  },[cid,switching]);
  const authorizers=status?.cards.flatMap(card=>card.wallets.filter(wallet=>wallet!==status.current)
    .map(wallet=>({wallet,person:card.person})))??[];
  function clear() {
    if(secret.current)secret.current.value='';
    if(password.current)password.current.value='';
    setScanning(false);
  }
  function open(person:string) {
    clear();
    setError('');
    setAuthor(authorizers[0]?.wallet??'');
    setOperation(person);
  }
  async function run(work:()=>Promise<void>) {
    if(working.current)return;
    working.current=true;setBusy(true);setError('');
    try{await work();}catch(e){setError(sanitizeError(e));}
    finally{working.current=false;setBusy(false);}
  }
  async function submit() {
    if(!operation||!status)return;
    const privateKey=secret.current?.value.trim();
    const pass=password.current?.value;
    if(!privateKey||!pass){setError('请输入钱包私钥和保护口令');return;}
    clear();
    await run(async()=>{
      if(!status.current) {
        if(!privateKey||!pass)throw Error('缺少钱包私钥');
        setStatus(await offbankApi.activateKey(cid,operation,privateKey,pass));
        setOperation(null);
      }else{
        if(!author||author===status.current)throw Error('请选择其他有效管理员钱包授权');
        const request=await offbankApi.prepareKeyChange(cid,author,operation,privateKey,pass);
        setSeconds(signatureSecondsRemaining(request.requestJson));setQr(request);
      }
    });
  }
  async function approve(response:string) {
    if(!qr)return;
    await run(async()=>{
      setStatus(await offbankApi.confirmKeyChange(qr.requestId,response));
      setQr(null);setOperation(null);
    });
  }
  return <>
    <button type="button" className="back-button" disabled={busy||!!qr||scanning} onClick={onBack}>← 返回</button>
    <h2>清算行设置</h2>
    <p><IdentityCidText value={cid}/></p>
    {node&&<OffbankHttps cid={cid} domain={node.rpcDomain} port={node.rpcPort}/>}
    <h2>系统管理员</h2>
    {status?.current&&!status.cards.some(card=>card.wallets.includes(status.current!))&&
      <p>当前签名钱包已失去有效任职或钱包绑定，请选择有效管理员更换。</p>}
    {status?.pending&&<p role="status">等待新钱包接管</p>}
    {status?.retiring&&<p role="status">新钱包已接管，正在回收旧凭据</p>}
    {status?.failure&&<p role="alert">{status.failure}{status.current?"，原签名凭据已保留。":""}</p>}
    <div className="institution-row-grid">
      {status?.cards.map(card=>{
        const active=!!status.current&&card.wallets.includes(status.current);
        const editing=operation===card.person;
        return <section key={card.person} className="metric-card institution-assignment-card">
          <div className="institution-assignment-top">
            <div><strong>{names[card.person]||'系统管理员'}</strong><p><IdentityCidText value={card.person}/></p></div>
            <div className="institution-assignment-top-action">
              {active?<><span className="activated-tag">已激活</span>
                <button type="button" disabled={busy||!!qr||switching} onClick={()=>open(card.person)}>更换</button>
              </>:<button type="button" className="activate-button"
                disabled={busy||!!qr||switching||!card.wallets.length} onClick={()=>open(card.person)}>{status?.current?"更换":"激活"}</button>}
            </div>
          </div>
          {active&&status.current&&<code>{accountIdToCc58(status.current)}</code>}
          {editing&&<fieldset disabled={busy||!!qr||scanning}>
              <label htmlFor="offbank-admin-secret">钱包私钥</label>
              <div className="address-input-row">
                <input id="offbank-admin-secret" ref={secret} type="password" autoComplete="off" spellCheck={false}/>
                <button type="button" className="scan-icon-btn" aria-label="扫码填入私钥"
                  onClick={()=>setScanning(true)}><ScanIcon/></button>
              </div>
              <label>保护口令<input ref={password} type="password" autoComplete="new-password"/></label>
            {status.current&&<label>授权钱包<select value={author} onChange={e=>setAuthor(e.target.value)}>
              <option value="">选择其他有效管理员钱包</option>
              {authorizers.map(a=><option key={a.wallet} value={a.wallet}>{accountIdToCc58(a.wallet)}</option>)}
            </select></label>}
            <button type="button" onClick={()=>{clear();setOperation(null);}}>取消</button>
            <button type="button" className="primary-button" onClick={submit}>确认</button>
          </fieldset>}
        </section>;
      })}
    </div>
    {error&&<p role="alert">{error}</p>}
    {scanning&&<div className="address-scan-modal-mask" onClick={()=>setScanning(false)}>
      <div className="address-scan-modal" role="dialog" aria-label="扫描钱包私钥" onClick={e=>e.stopPropagation()}>
        <QrScanner onScan={raw=>{
          const value=raw.trim();
          if(!/^(?:0x)?[a-fA-F0-9]{64}$/.test(value)){setError('钱包私钥二维码格式无效');return;}
          if(secret.current)secret.current.value=value;
          setScanning(false);
        }} onError={()=>setError('私钥扫码失败')}/>
        <button type="button" onClick={()=>setScanning(false)}>取消</button>
      </div>
    </div>}
    {qr&&<CitizenSignatureModal open title="更换清算签名钱包"
      qrValue={qr.requestJson} countdownSeconds={seconds} onScan={approve}
      onScanError={()=>setError('签名回执读取失败')} onCancel={()=>{if(!busy)setQr(null);}}/>}
  </>;
}
