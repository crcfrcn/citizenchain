// 跨链与兑换共享已有扫码组件和后端签名验证，不接触私钥。 / Transfer and swap review reuses existing scanner components and backend signature verification without private keys.
import {useEffect,useRef,useState} from 'react';
import {CitizenSignaturePanel} from '../desktop/signing';
import {signatureSecondsRemaining} from '../client/citizenQr';
import {sanitizeError} from '../client/tauri';
import type {Wallet} from '../onchain/types';
import {exchangeApi} from './api';
import {display,type ChainState,type Prepared,type ColdSession,type Submission} from './types';
export function SigningFlow({request,wallet,chain,onClose,onSubmitted}:{request:Prepared;wallet:Wallet;chain:ChainState;onClose:()=>void;onSubmitted:(r:Submission)=>void}){
  const [password,setPassword]=useState(''),[error,setError]=useState(''),[session,setSession]=useState<ColdSession|null>(null),[busy,setBusy]=useState(false),[remaining,setRemaining]=useState(0);
  const flight=useRef(false),alive=useRef(true);
  const native=chain.assets[0],review=request.review,isSwap=review.action==='swap';
  const input=isSwap?chain.assets.find(a=>a.id===review.input):chain.assets.find(a=>a.origin===review.assetOrigin);
  const output=isSwap?chain.assets.find(a=>a.id===review.output):undefined;
  const destination=review.action==='transferForeign'?chain.country:chain.peers.find(p=>p.genesis===review.destination)?.country;
  const valid=request.genesis===chain.genesis&&request.account===wallet.accountId&&!!input&&(!isSwap||!!output);
  const quantity=(value:unknown,asset:typeof native)=>display(String(value),asset.decimals)+' '+asset.symbol;
  useEffect(()=>{alive.current=true;return()=>{alive.current=false;};},[]);
  useEffect(()=>{if(!session)return;const tick=()=>setRemaining(signatureSecondsRemaining(session.requestJson));tick();const id=setInterval(tick,1000);return()=>clearInterval(id);},[session]);
  const run=async(response?:string)=>{if(flight.current||!valid)return;flight.current=true;setBusy(true);setError('');try{
    let result:Submission|undefined;
    if(wallet.signMode==='hot'){result=await exchangeApi.hot(request,password);setPassword('');}
    else if(response&&session){result=await exchangeApi.submitCold(request,session,response);}
    else {const s=await exchangeApi.cold(request);if(alive.current)setSession(s);}
    if(result&&alive.current)onSubmitted(result);
  }catch(e){if(alive.current)setError(sanitizeError(e));}finally{flight.current=false;if(alive.current){setPassword('');setBusy(false);}}};
  return <section className="exchange-review" aria-label="交易核对"><h2>交易核对</h2>
    <p>发送国家链：{chain.country}</p><p>发送钱包：{wallet.name} · {request.account}</p>
    {valid&&input&&<dl>{isSwap&&output?<>
      <div><dt>{review.exactOutput?'最多支付':'支付数量'}</dt><dd>{quantity(review.exactOutput?review.limit:review.amount,input)}</dd></div>
      <div><dt>{review.exactOutput?'精确获得':'最少获得'}</dt><dd>{quantity(review.exactOutput?review.amount:review.limit,output)}</dd></div>
      <div><dt>LP费率</dt><dd>{Number(review.lpFeeParts)/10_000}% · 已计入资金池报价</dd></div><div><dt>接收钱包</dt><dd>同一签名账户</dd></div>
    </>:<><div><dt>转出数量</dt><dd>{quantity(review.amount,input)}</dd></div><div><dt>接收国家链</dt><dd>{destination}</dd></div><div><dt>接收账户</dt><dd>{String(review.recipient)}</dd></div></>}</dl>}
    {!valid&&<p role="alert">链、钱包或资产资料已变化，请重新制备。</p>}
    <details><summary>核对链与交易身份</summary><p>执行链创世身份：{request.genesis}</p><p>账户序号：{request.nonce}</p></details>
    <p>{isSwap?'额外本币交易费':'转账手续费'}：{display(request.fee,native.decimals)} {native.symbol}</p>
    {wallet.signMode==='hot'&&<label>设备开机密码<input type="password" autoComplete="current-password" value={password} disabled={busy} onChange={e=>setPassword(e.target.value)}/></label>}
    {!session&&<button type="button" disabled={!valid||busy||(wallet.signMode==='hot'&&!password.trim())} onClick={()=>void run()}>{busy?'正在处理…':wallet.signMode==='hot'?'确认并提交':'生成冷签请求'}</button>}
    {session&&<><p>请使用支持28／29号逐项审阅的钱包。核对签入的链身份、账户、金额及兑换数量限制；离线绿色不代表链上状态、实际费用或到账已验证。</p><CitizenSignaturePanel qrValue={session.requestJson} countdownSeconds={remaining} onScan={r=>{if(remaining<=0){setError('签名请求已过期，请重新制备');return;}void run(r);}} onScanError={setError}/></>}
    <button type="button" disabled={busy} onClick={onClose}>取消</button>{error&&<p role="alert">{error}</p>}
  </section>;
}
