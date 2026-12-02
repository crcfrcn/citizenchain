// 跨链转账只制备请求，金额及费用由发送链验证。 / Cross-chain transfer forms prepare requests while the sending chain validates amounts and fees.
import {useState,useEffect,useRef} from 'react';
import {exchangeApi} from './api';
import {units,display,type ChainState,type Prepared} from './types';
import {sanitizeError} from '../client/tauri';

type Props={chain:ChainState;account:string;busy:boolean;onPrepared:(request:Prepared)=>void};
export function TransferForm({chain,account,busy,onPrepared}:Props){
  const alive=useRef(true);useEffect(()=>{alive.current=true;return()=>{alive.current=false;};},[]);
  const [issuer,setIssuer]=useState(chain.genesis),[destination,setDestination]=useState(''),[recipient,setRecipient]=useState(''),[amount,setAmount]=useState(''),[error,setError]=useState(''),[pending,setPending]=useState(false);
  const asset=chain.assets.find(a=>a.origin===issuer)??chain.assets[0];
  const prepare=async()=>{if(pending)return;setPending(true);setError('');try{
    const receiver=recipient.trim();
    const request=await exchangeApi.prepare(account,{kind:'transfer',issuer:asset.origin,destination,recipient:receiver,amount:units(amount,asset.decimals),expiresAt:chain.timestamp+3_600_000});if(alive.current)onPrepared(request);
  }catch(e){if(alive.current)setError(sanitizeError(e));}finally{if(alive.current)setPending(false);}};
  return <section className="exchange-card" aria-label="跨链转账"><h2>跨链转账</h2>
    <label>转出资产<select value={asset.origin} disabled={busy||pending} onChange={e=>{setIssuer(e.target.value);setAmount('');}}>{chain.assets.map(a=><option key={a.origin} value={a.origin}>{a.symbol} · {a.country}</option>)}</select></label>
    <p>余额：{display(asset.balance,asset.decimals)} {asset.symbol}</p>
    <label>接收国家链<select value={destination} disabled={busy||pending} onChange={e=>setDestination(e.target.value)}><option value="">请选择已验收的国家链</option>{asset.id!==null&&<option value={chain.genesis}>{chain.country}（本链转账）</option>}{chain.peers.map(p=><option key={p.genesis} value={p.genesis}>{p.country}</option>)}</select></label>
    <label>接收钱包<input value={recipient} autoComplete="off" placeholder="公民链地址或32字节账户" disabled={busy||pending} onChange={e=>setRecipient(e.target.value)}/></label>
    <label>转出金额<input value={amount} inputMode="decimal" disabled={busy||pending} onChange={e=>setAmount(e.target.value)}/></label>
    <p>本金全额到账。手续费仅扣发送链 {chain.assets[0].symbol}，下一步显示链上报价。</p>
    <button type="button" disabled={busy||pending||!destination||!recipient||!amount} onClick={()=>void prepare()}>{pending?'正在制备…':'查看并核对转账'}</button>
    {error&&<p role="alert">{error}</p>}
  </section>;
}
