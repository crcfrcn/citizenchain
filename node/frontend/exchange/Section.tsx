// 一个跨链入口负责转账、兑换及真实链上进度，跨Tab保持已提交状态。 / One exchange entry owns transfers, swaps, and real on-chain progress across tabs.
import {useEffect,useRef,useState} from 'react';
import {transactionApi} from '../onchain/api';
import type {Wallet} from '../onchain/types';
import {sanitizeError} from '../client/tauri';
import {exchangeApi} from './api';
import {TransferForm} from './TransferForm';
import {SwapForm} from './SwapForm';
import {SigningFlow} from './SigningFlow';
import type {ChainState,Prepared,Submission,Result} from './types';
export function ExchangeSection({ready,countryCode}:{ready:boolean;countryCode:string|null}){
  const [wallets,setWallets]=useState<Wallet[]>([]),[account,setAccount]=useState(''),[chain,setChain]=useState<ChainState|null>(null),[request,setRequest]=useState<Prepared|null>(null),[error,setError]=useState(''),[submitted,setSubmitted]=useState<(Submission&{genesis:string})|null>(null),[result,setResult]=useState<Result|null>(null),[urls,setUrls]=useState(''),[receipt,setReceipt]=useState<Record<string,unknown>|null>(null);
  const revision=useRef(0);
  useEffect(()=>{let live=true;revision.current++;setChain(null);setRequest(null);setSubmitted(null);setResult(null);setReceipt(null);setWallets([]);setAccount('');setError('');if(!ready||!countryCode)return;void transactionApi.getWallets().then(store=>{if(live){setWallets(store.wallets);setAccount(store.activeAccountId??store.wallets[0]?.accountId??'');}}).catch(e=>{if(live)setError(sanitizeError(e));});return()=>{live=false;};},[ready,countryCode]);
  useEffect(()=>{let live=true,busy=false;const id=++revision.current;setChain(null);setRequest(null);setError('');if(!ready||!countryCode||!account)return;const refresh=async()=>{if(busy)return;busy=true;try{const next=await exchangeApi.state(account);if(live&&revision.current===id){if(next.country!==countryCode)throw Error('本机链身份已经变化，请等待国家身份刷新');setChain(next);setError('');}}catch(e){if(live&&revision.current===id){setChain(null);setRequest(null);setError(sanitizeError(e));}}finally{busy=false;}};void refresh();const timer=setInterval(()=>void refresh(),10_000);return()=>{live=false;clearInterval(timer);};},[ready,countryCode,account]);
  useEffect(()=>{if(!submitted||!ready||!chain||chain.country!==countryCode||submitted.genesis!==chain.genesis)return;let live=true,busy=false;const refresh=async()=>{if(busy)return;busy=true;try{const next=await exchangeApi.result(submitted.txHash);if(live){setResult(next);if(next.state!=='pending')clearInterval(timer);}}catch(e){if(live)setError(sanitizeError(e));}finally{busy=false;}};const timer=setInterval(()=>void refresh(),4000);void refresh();return()=>{live=false;clearInterval(timer);};},[submitted,ready,chain?.genesis,countryCode]);
  const wallet=wallets.find(w=>w.accountId===account);
  const onSubmitted=(value:Submission)=>{if(!chain)return;setSubmitted({...value,genesis:chain.genesis});setResult({state:'pending'});setReceipt(null);setRequest(null);};
  const track=async()=>{if(!result?.packet)return;setError('');try{const endpoints=urls.split(/\s+/).filter(Boolean);if(!endpoints.length||endpoints.some(u=>!u.startsWith('https://')))throw Error('请输入相关国家链的HTTPS RPC地址，每行一个');setReceipt(await exchangeApi.status(endpoints,result.packet.source,result.packet.nonce));}catch(e){setError(sanitizeError(e));}};
  return <div className="exchange-page"><h1>跨链</h1>
    {!ready||!countryCode?<p role="status">请先启动节点并等待实际国家链身份就绪。</p>:<>
      <label>发送钱包<select value={account} onChange={e=>{setAccount(e.target.value);setSubmitted(null);setResult(null);setReceipt(null);}}>{wallets.map(w=><option key={w.accountId} value={w.accountId}>{w.name}</option>)}</select></label>
      {!wallet&&<p>请先在首页钱包管理中添加或选择钱包。</p>}
      {wallet&&chain&&chain.country===countryCode&&<><p>当前国家链：{chain.country} · {chain.genesis}</p><div className="exchange-forms"><TransferForm key={`${chain.genesis}:${account}`} chain={chain} account={account} busy={!!request} onPrepared={setRequest}/><SwapForm key={`swap:${chain.genesis}:${account}`} chain={chain} account={account} busy={!!request} onPrepared={setRequest}/></div>{request&&<SigningFlow key={request.payloadHex} request={request} wallet={wallet} chain={chain} onClose={()=>setRequest(null)} onSubmitted={onSubmitted}/>}</>}
      {wallet&&(!chain||chain.country!==countryCode)&&!error&&<p role="status">正在读取当前链资产及登记…</p>}
    </>}
    {error&&<p role="alert">{error}</p>}
    {submitted&&chain&&chain.country===countryCode&&submitted.genesis===chain.genesis&&<section className="exchange-card" aria-label="交易进度"><h2>交易进度</h2><p>交易哈希：{submitted.txHash}</p><p role="status">{result?.state==='finalized'?'发送或兑换执行已最终确认':result?.state==='failed'?'链上执行失败':'已提交，等待最终确认'}</p>{result?.error&&<p role="alert">{result.error}</p>}{result?.packet&&<><p>跨链到账与结算继续以接收回执为准。中继使用部署时配置的端点运行。</p><label>相关国家链HTTPS RPC地址<textarea value={urls} onChange={e=>setUrls(e.target.value)}/></label><button type="button" onClick={()=>void track()}>查询跨链回执</button>{receipt&&<pre>{JSON.stringify(receipt,null,2)}</pre>}</>}</section>}
  </div>;
}
