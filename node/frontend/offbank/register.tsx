import { useEffect, useRef, useState } from 'react';
import { cc58AccountId } from '../client/cc58';
import { parseAddressQr } from '../client/address';
import { signatureSecondsRemaining } from '../client/qr';
import { formatAmount, formatBalance } from '../client/format';
import { IdentityCidText } from '../client/cid';
import { sanitizeError } from '../client/tauri';
import { AddressScanModal } from '../desktop/scanner';
import { CitizenSignatureModal } from '../desktop/signing';
import { ScanIcon } from '../onchain/transfer';
import { offbankApi, OffbankFailure, registrationError, waitEndpointUpdate, waitOffbank } from './api';
import type { HttpsStatus, Registration, RegistrationCandidate, RegistrationSeat, SignedRegistration } from './api';
import { validOffbankPort } from './node';
import type { VoteSignRequestResult } from '../client/signing';

type Props = {
  onClose: () => void;
  onRegistered: (cid: string) => void;
  current?: {cidNumber:string;rpcDomain:string;rpcPort:number};
};
type Challenge = { requestJson:string; requestId:string } & (
  { seat: RegistrationSeat; wallet: string; draft: Registration } |
  { transaction: VoteSignRequestResult; draft: Registration }
);
const seatKey = (seat: Pick<RegistrationSeat,'role'|'person'>) => JSON.stringify([seat.role,seat.person]);
const roleLabel = (seat: RegistrationSeat) => seat.representative ? '法定代表人' : '系统管理员';

export function registrationSeats(candidate: RegistrationCandidate, allAdmins: boolean) {
  return candidate.seats.filter(seat=>!allAdmins || !seat.representative);
}

// 两种模式共用链上联署验签，界面还须满足用户当前选定的模式。
export function matchesRegistrationMode(seats: RegistrationSeat[], allAdmins:boolean, draft: Registration): boolean {
  const signed=new Set(draft.receipts.map(seatKey));
  if(!seats.length)return false;
  if(allAdmins)return seats.every(seat=>signed.has(seatKey(seat)));
  const count=seats.filter(seat=>signed.has(seatKey(seat))).length;
  return count>seats.length/2 && seats.some(seat=>seat.representative&&signed.has(seatKey(seat)));
}

type PendingRegistration={hash:string;cursor:number;cid:string;peer:string};
const pendingKey='gmb-offbank-pending-registration';

export function pendingRegistration(): PendingRegistration | null {
  const raw=sessionStorage.getItem(pendingKey);
  if(!raw)return null;
  try {
    const request=JSON.parse(raw) as PendingRegistration;
    return typeof request.hash==='string'&&Number.isSafeInteger(request.cursor)&&request.cursor>=0
      && typeof request.cid==='string'&&typeof request.peer==='string' ? request : null;
  } catch {return null;}
}

function savePendingRegistration(request:PendingRegistration) {
  sessionStorage.setItem(pendingKey,JSON.stringify(request));
}

export function clearPendingRegistration(hash:string) {
  if(pendingRegistration()?.hash===hash)sessionStorage.removeItem(pendingKey);
}

export function OffbankAddPage({ onClose, onRegistered, current }: Props) {
  const update=!!current;
  const currentCid=current?.cidNumber;
  const dialog = useRef<HTMLDialogElement>(null);
  const operation = useRef(false);
  const preview = useRef(false);
  const certificateInput = useRef<HTMLInputElement>(null);
  const privateKeyInput = useRef<HTMLInputElement>(null);
  const [wallet,setWallet] = useState('');
  const [candidates,setCandidates] = useState<RegistrationCandidate[]>([]);
  const [cid,setCid] = useState('');
  const [lookup,setLookup] = useState<'idle'|'loading'|'done'|'error'>('idle');
  const [scanner,setScanner] = useState(false);
  const [peer,setPeer] = useState('');
  const [domain,setDomain] = useState(current?.rpcDomain??'offbanks.crcfrcn.com');
  const [port,setPort] = useState(String(current?.rpcPort??443));
  const [capital,setCapital] = useState(update?'':'1000000');
  const [fee,setFee] = useState('');
  const [feeError,setFeeError] = useState('');
  const [allAdmins,setAllAdmins] = useState(false);
  const [draft,setDraft] = useState<Registration|null>(null);
  const [quorum,setQuorum] = useState(false);
  const [scanSeat,setScanSeat] = useState<RegistrationSeat|null>(null);
  const [scanVersion,setScanVersion] = useState(0);
  const [challenge,setChallenge] = useState<Challenge|null>(null);
  const [seconds,setSeconds] = useState(0);
  const [waiting,setWaiting] = useState(false);
  const [applying,setApplying]=useState(false);
  const [certificate,setCertificate] = useState<File>();
  const [privateKey,setPrivateKey] = useState<File>();
  const [https,setHttps] = useState<{cid:string; status:HttpsStatus}>();
  const probeRevision = useRef(0);
  const endpointEdited = useRef(false);
  const httpsStatus = https?.cid===cid ? https.status : undefined;
  const [connectivity,setConnectivity] = useState<'untested'|'passed'|'failed'>('untested');
  const passed = connectivity==='passed';
  const [busy,setBusy] = useState(false);
  const [error,setError] = useState('');
  const candidate = candidates.find(item=>item.cidNumber===cid);
  const seats = candidate ? registrationSeats(candidate,allAdmins) : [];
  const actor = seats.find(seat=>seat.mine && seat.representative) ?? seats.find(seat=>seat.mine);
  const amount = update?'0':/^[0-9]{1,36}(\.[0-9]{1,2})?$/.test(capital)
    ? (BigInt(capital.split('.')[0])*100n+BigInt((capital.split('.')[1]??'').padEnd(2,'0'))).toString() : '';
  const valid = update || (amount!=='' && BigInt(amount)>=100000000n);
  const target: [string,string, string, string,string,number] | null =
    candidate && actor ? [candidate.walletKey,cid,actor.role,peer,domain.trim(),Number(port)] : null;
  const signatureExpired = !!draft && draft.expiresAt<=Math.floor(Date.now()/1000);

  useEffect(()=>{
    dialog.current?.showModal();
    let active=true;
    offbankApi.queryLocalPeerId().then(value=>{if(active)setPeer(value)}).catch(e=>{if(active)setError(sanitizeError(e));});
    return ()=>{active=false;};
  },[]);
  useEffect(()=>{
    let active=true;
    const revision=probeRevision.current;
    offbankApi.httpsStatus(cid).then(status=>{
      if(!active||revision!==probeRevision.current)return;
      setHttps({cid,status});
      // 已配置本机端点可回填，异步回执不能覆盖用户正在修改的地址。
      if(!update&&cid&&status.domain&&!endpointEdited.current){
        setDomain(status.domain);
        setPort(String(status.port));
      }
    }).catch(e=>{if(active&&revision===probeRevision.current)setError(sanitizeError(e));});
    return ()=>{active=false;};
  },[cid,update]);
  useEffect(()=>{
    if(!wallet.trim())return;
    let active=true;
    const timer=setTimeout(async()=>{
      try {
        const list=await offbankApi.findRegistrationCandidates(cc58AccountId(wallet),currentCid);
        if (!active)return;
        setCandidates(list);setCid(list.length===1?list[0].cidNumber:'');setLookup('done');
      } catch(e){if(active){setLookup('error');setError(sanitizeError(e));}}
    },250);
    return ()=>{active=false;clearTimeout(timer)};
  },[wallet,currentCid]);
  useEffect(()=>{
    if(!amount)return;
    let active=true;
    offbankApi.quoteRegistration(amount).then(value=>{if(active)setFee(formatBalance(value));})
      .catch(e=>{if(active)setFeeError(sanitizeError(e));});
    return ()=>{active=false};
  },[amount]);
  useEffect(()=>{
    if(!challenge && !draft)return;
    const tick=()=>{
      const remaining=challenge?signatureSecondsRemaining(challenge.requestJson):
        Math.max(0,(draft?.expiresAt??0)-Math.floor(Date.now()/1000));
      setSeconds(remaining);
      if(!remaining && !operation.current){
        setChallenge(null);setScanSeat(null);
        setDraft(null);setQuorum(false);setError('签名已过期，请重新签署');
      }
    };
    tick();
    const timer=setInterval(tick,1000);
    return ()=>clearInterval(timer);
  },[challenge,draft]);

  // 钱包、机构、资金或接入参数变化后，旧回执不再属于当前登记。
  function invalidate() {
    setDraft(null);setQuorum(false);setChallenge(null);setScanSeat(null);setError('');
  }
  function changeWallet(value:string) {
    if(value===wallet){setScanner(false);return;}
    invalidate();setConnectivity('untested');setCandidates([]);setCid('');
    setWallet(value);setLookup(value.trim()?'loading':'idle');
  }
  async function run(work:()=>Promise<void>) {
    if(operation.current)return;
    operation.current=true;setBusy(true);setError('');
    try {await work();}
    catch(e){setError(registrationError(e));}
    finally{operation.current=false;setBusy(false);}
  }
  async function finishPreview() {
    if(!preview.current||!currentCid)return;
    await offbankApi.configureHttps({action:'restore',cid:currentCid,domain:domain.trim(),
      port:Number(port),listen:'127.0.0.1:8443',enabled:true});
    preview.current=false;
  }
  function close() {
    if(!preview.current){onClose();return;}
    void run(async()=>{await finishPreview();onClose();});
  }
  async function probe() {
    if(operation.current)return;
    setConnectivity('untested');invalidate();
    await run(async()=>{
      try {
        if(!peer||!cid||!domain.trim()||!validOffbankPort(Number(port)))throw Error('请核对节点和 HTTPS 设置');
        // 文件仅在自测时读入本机 IPC。原生端验证整对身份后才切换监听。
        probeRevision.current++;
        const status=await offbankApi.configureHttps({
          action:update?'preview':'register',cid,domain:domain.trim(),port:Number(port),listen:'127.0.0.1:8443',enabled:true,
          certificate:certificate ? await certificate.text() : undefined,
          privateKey:privateKey ? await privateKey.text() : undefined,
        });
        preview.current=update;
        if(!status.running)throw Error('HTTPS 未启动');
        setHttps({cid,status});setCertificate(undefined);setPrivateKey(undefined);
        const report=await offbankApi.testOffbankEndpointConnectivity(domain.trim(),Number(port),peer,cid);
        if(!report.allOk)throw Error(report.checks.filter(check=>!check.ok).map(check=>check.detail||check.label).join('；')||'连通性自测失败');
        setConnectivity('passed');
      } catch (error) {
        setConnectivity('failed');
        await finishPreview();
        throw error;
      }
    });
  }
  function selectCredential(file:File|undefined, isPrivate:boolean) {
    if(!file)return;
    if(!file.size||file.size>(isPrivate?131072:262144)){setError('凭据文件为空或过长');return;}
    invalidate();setConnectivity('untested');
    if(isPrivate)setPrivateKey(file);
    else setCertificate(file);
  }
  function requestSignature(seat:RegistrationSeat) {
    if(!target||!valid||!passed||!seat.bound||(!draft&&actor&&seatKey(actor)!==seatKey(seat)))return;
    setError('');
    setScanSeat(seat);
  }
  async function scanWallet(raw:string) {
    if(!scanSeat||!target)return;
    const seat=scanSeat;
    await run(async()=>{
      // 用户出示账户码；节点按人员 CID 核验该账户后才签发定向挑战。
      setScanVersion(value=>value+1);
      const wallet=cc58AccountId(parseAddressQr(raw).cc58Address);
      const approval=await offbankApi.offbankApproval(...target,amount,draft,seat.role,seat.person,false,wallet,update);
      if(!approval.qr)throw Error('未取得签名挑战');
      setChallenge({...approval.qr,seat,wallet,draft:approval.draft});
      setScanSeat(null);
    });
  }
  async function confirm() {
    if(!target||!draft||!quorum||!passed||!valid||signatureExpired)return;
    if(!update&&pendingRegistration()){setError('上一笔交易尚未取得最终结果');return;}
    await run(async()=>{
      const transaction=await offbankApi.buildRegisterOffbankRequest(...target,draft);
      setChallenge({...transaction,transaction,draft});
    });
  }
  async function scanResponse(responseJson:string) {
    if(!challenge||!target)return;
    await run(async()=>{
      setScanVersion(value=>value+1);
      if('seat' in challenge){
        const receipt={role:challenge.seat.role,person:challenge.seat.person,requestId:challenge.requestId,wallet:challenge.wallet,response:responseJson};
        const next={...challenge.draft,receipts:[...challenge.draft.receipts,receipt]};
        const checked=await offbankApi.offbankApproval(...target,amount,next,null,null,false,undefined,update);
        setDraft(checked.draft);
        setQuorum(checked.ready&&matchesRegistrationMode(seats,allAdmins,checked.draft));setChallenge(null);
      } else {
        const [expectedPublicKey,actorCidNumber,actorRoleCode,peerId,rpcDomain,rpcPort]=target;
        const tx=challenge.transaction;
        const signed={requestId:tx.requestId,expectedPublicKey,expectedPayloadHash:tx.expectedPayloadHash,
          actorCidNumber,actorRoleCode,peerId,rpcDomain,rpcPort,registration:challenge.draft,
          signNonce:tx.signNonce,signBlockNumber:tx.signBlockNumber,responseJson};
        const hash=await offbankApi.verifyRegistrationSignature(signed);
        const cursor=update?0:(await offbankApi.result(null,0)).cursor;
        setChallenge(null);
        // 添加继续记录原交易。修改由原生端在广播前保存待接管记录。
        if(!update)savePendingRegistration({hash,cursor,cid:actorCidNumber,peer:peerId});
        try {
          const sent=await offbankApi.submitRegisterOffbank(signed.requestId,signed.expectedPublicKey,signed.expectedPayloadHash,
            signed.actorCidNumber,signed.actorRoleCode,signed.peerId,signed.rpcDomain,signed.rpcPort,signed.registration,
            signed.signNonce,signed.signBlockNumber,signed.responseJson);
          if(sent.txHash!==hash)throw Error('提交结果待核对');
        } catch(e) {
          const reason=sanitizeError(e instanceof Error ? e.message : e);
          if(reason.startsWith('登记已拒绝：')||(!update&&reason.includes('Inability to pay some fees'))) {
            if(update){await finishPreview();setConnectivity('untested');invalidate();}
            else clearPendingRegistration(hash);
            if(reason.includes('序号')||reason.includes('outdated')||reason.includes('已过期'))invalidate();
            throw Error(registrationError(e));
          }
          // 应答未明时继续核对原交易，不重新发起。
        }
        if(update)preview.current=false;
        setWaiting(true);
        try {
          if(update)await waitEndpointUpdate(actorCidNumber,hash,setApplying);
          else {
            await waitOffbank(hash,cursor,['registered']);
            clearPendingRegistration(hash);
          }
          onRegistered(actorCidNumber);
        } catch(e) {
          if(e instanceof OffbankFailure){
            if(!update)clearPendingRegistration(hash);
            invalidate();setConnectivity('untested');
          }
          throw e;
        } finally {
          setWaiting(false);
          setApplying(false);
        }
      }
    });
  }
  const locked=busy;
  const signedSeats=new Set(draft?.receipts.map(seatKey));
  const signatureOpen=!!scanSeat||!!challenge;
  const canConfirm=!busy&&!signatureOpen&&!scanner&&!!draft&&quorum&&passed&&valid&&!signatureExpired;
  return <dialog ref={dialog} className="wallet-manager-modal offbank-registration-dialog" aria-labelledby="offbank-registration-title"
      onCancel={event=>{
        // 文件选择器的取消事件会冒泡，只处理弹窗自身的关闭请求。
        if(event.target!==event.currentTarget)return;
        event.preventDefault();
        if(!locked&&!scanner&&!signatureOpen)close();
      }}>
    <header className="wallet-manager-header offbank-registration-header">
      <button type="button" className="offbank-registration-cancel" disabled={locked||signatureOpen||scanner} onClick={close}>取消</button>
      <h3 id="offbank-registration-title">{update?'修改清算行':'添加清算行'}</h3>
      <button type="button" className="primary-button" disabled={!canConfirm} onClick={confirm}>确认</button>
    </header>
    <div className="wallet-manager-body offbank-registration-body">
      <main className="offbank-registration-content">
      <fieldset disabled={locked||signatureOpen||scanner}>
        <section className="offbank-registration-card offbank-registration-initiator">
          <label className="offbank-registration-wallet-label" htmlFor="offbank-registration-wallet">发起人账户</label>
          <div className="address-input-row">
            <input id="offbank-registration-wallet" value={wallet} onChange={e=>changeWallet(e.target.value)} autoFocus
              placeholder="请输入发起人账户"/>
            <button type="button" className="scan-icon-btn" aria-label="扫码填入" onClick={()=>setScanner(true)}><ScanIcon/></button>
          </div>
          {lookup==='loading'&&<p role="status">正在查询机构…</p>}
          {lookup==='done'&&!candidates.length&&<p role="status">{update?'该钱包无本行发起资格':'没有可添加的机构'}</p>}
          {candidates.map(item=><label className="offbank-registration-candidate" key={item.cidNumber}>
            <input type="radio" name="offbank-institution" checked={cid===item.cidNumber}
              onChange={()=>{invalidate();setConnectivity('untested');setCid(item.cidNumber)}}/>
            <strong>{item.fullName}</strong><IdentityCidText value={item.cidNumber}/>
          </label>)}
        </section>
        <section className="offbank-registration-card offbank-registration-network">
          <h3 className="offbank-registration-wallet-label">节点配置</h3>
          <div className="offbank-registration-grid offbank-registration-endpoint">
            <label><span>域名</span><input value={domain} onChange={e=>{endpointEdited.current=true;invalidate();setConnectivity('untested');setDomain(e.target.value)}}/></label>
            <label><span>端口</span><input value={port} inputMode="numeric" onChange={e=>{endpointEdited.current=true;invalidate();setConnectivity('untested');setPort(e.target.value)}}/></label>
          </div>
          <div className="offbank-registration-credentials">
            <div>
              <button type="button" onClick={()=>certificateInput.current?.click()}>上传证书</button>
              <input ref={certificateInput} hidden type="file" accept=".pem,.crt"
                onChange={e=>{selectCredential(e.target.files?.[0],false);e.target.value='';}}/>
              <span>{certificate||httpsStatus?.certificatePresent?'已上传':'未上传'}</span>
            </div>
            <div>
              <button type="button" onClick={()=>privateKeyInput.current?.click()}>上传私钥</button>
              <input ref={privateKeyInput} hidden type="file" accept=".pem,.key"
                onChange={e=>{selectCredential(e.target.files?.[0],true);e.target.value='';}}/>
              <span>{privateKey||httpsStatus?.privateKeyPresent?'已上传':'未上传'}</span>
            </div>
            <div>
              <span role="status">{connectivity==='passed'?'已通过':connectivity==='failed'?'未连通':'未测试'}</span>
              <button type="button" disabled={!cid||!peer} onClick={probe}>连通测试</button>
            </div>
          </div>
        </section>
        <section className="offbank-registration-capital offbank-registration-card">
          <div className="offbank-registration-grid">
            <label><span>注册资本（元）</span><input inputMode="decimal" value={formatAmount(capital) ?? ""} readOnly={update} placeholder={update?'本次无需注资':undefined} onChange={e=>{const next=e.target.value.replace(/,/g,'');if(next!==capital){invalidate();setFee('');setFeeError('');setCapital(next);}}}/></label>
            <label><span>签名模式</span><select value={allAdmins?'admins':'representative'}
              onChange={e=>{invalidate();setAllAdmins(e.target.value==='admins');}}>
              <option value="representative">法定代表人参与</option><option value="admins">全体系统管理员</option>
            </select></label>
          </div>
          <div className="offbank-registration-capital-note">{update?'链上交易费由发起人承担':'最低注册资本 100 万元 · 注册资本和链上交易费由发起人承担'}</div>
          <div className="offbank-registration-fee" aria-live="polite">链上交易费 <strong>{fee||'—'}</strong></div>
          {feeError&&<div role="alert">{feeError}</div>}
        </section>
        {candidate&&<section className="offbank-registration-card" aria-label="签名">
          {!actor&&<p role="status">当前钱包无法以此模式发起交易</p>}
          <div className="offbank-registration-seats">
            {seats.map(seat=>{
              const signed=signedSeats.has(seatKey(seat));
              return <div className="offbank-registration-seat" key={seatKey(seat)}>
                <IdentityCidText value={seat.person}/>
                <div className="offbank-registration-seat-role">
                  <span>{roleLabel(seat)}</span>
                  {signed?<span className="offbank-registration-ok">已签名</span>:
                    <button type="button" disabled={!valid||!passed||!actor||!seat.bound||
                      (!draft&&seatKey(seat)!==seatKey(actor))} onClick={()=>requestSignature(seat)}>签名</button>}
                </div>
              </div>;
            })}
          </div>
        </section>}
      </fieldset>
      {waiting&&<p role="status">{applying?'待接管':'等待链上最终性'}</p>}
      {error&&<p role="alert">{error}</p>}
      </main>
    </div>
    {scanner&&<AddressScanModal onClose={()=>setScanner(false)} onResult={result=>{setScanner(false);changeWallet(result.cc58Address);}}/>}
    {signatureOpen&&<CitizenSignatureModal open title={'扫码签名 · '+(scanSeat?roleLabel(scanSeat):challenge&&'seat' in challenge?roleLabel(challenge.seat):'最终交易')}
      qrValue={challenge?.requestJson} scanVersion={scanVersion} countdownSeconds={challenge?seconds:undefined}
      status={busy?'submitting':'ready'} statusTitle={busy&&scanSeat?'正在核验钱包':undefined} error={error}
      onScan={challenge?scanResponse:scanWallet} onScanError={setError}
      onCancel={()=>{if(!operation.current){setChallenge(null);setScanSeat(null);setError('');}}}/>}
  </dialog>;
}
