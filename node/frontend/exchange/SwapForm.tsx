// 换币直接采用上游含LP费报价，收款固定为当前钱包。 / Swaps use upstream LP-inclusive quotes with the current wallet as recipient.
import {useState,useEffect,useRef} from 'react';
import {exchangeApi} from './api';
import {units,display,type ChainState,type Prepared,type Quote} from './types';
import {sanitizeError} from '../client/tauri';
type Props={chain:ChainState;account:string;busy:boolean;onPrepared:(request:Prepared)=>void};
export function SwapForm({chain,account,busy,onPrepared}:Props){
  const alive=useRef(true);useEffect(()=>{alive.current=true;return()=>{alive.current=false;};},[]);
  const [input,setInput]=useState(chain.assets[0].origin),[output,setOutput]=useState(''),[amount,setAmount]=useState(''),[limit,setLimit]=useState(''),[quote,setQuote]=useState<Quote|null>(null),[error,setError]=useState(''),[pending,setPending]=useState(false);
  const a=chain.assets.find(x=>x.origin===input)??chain.assets[0],b=chain.assets.find(x=>x.origin===output);
  const reset=()=>{setQuote(null);setLimit('');setError('');};
  const getQuote=async()=>{if(!b||pending)return;setPending(true);setError('');try{const q=await exchangeApi.quote(a.id,b.id,units(amount,a.decimals));if(!alive.current)return;setQuote(q);setLimit(display(q.amountOut,b.decimals));}catch(e){if(alive.current){setQuote(null);setError(sanitizeError(e));}}finally{if(alive.current)setPending(false);}};
  const prepare=async()=>{if(!b||pending)return;setPending(true);setError('');try{const request=await exchangeApi.prepare(account,{kind:'swap',input:a.id,output:b.id,amount:units(amount,a.decimals),limit:units(limit,b.decimals),exactOutput:false});if(alive.current)onPrepared(request);}catch(e){if(alive.current)setError(sanitizeError(e));}finally{if(alive.current)setPending(false);}};
  const rate=quote?quote.lpFeeParts/10_000:null;
  return <section className="exchange-card" aria-label="跨链资产兑换"><h2>跨链资产兑换</h2>
    <p>在当前资产持有链换币，所得回到同一钱包。外链资产需先跨链到账。</p>
    <label>支付资产<select value={a.origin} disabled={busy||pending} onChange={e=>{setInput(e.target.value);setOutput('');reset();}}>{chain.assets.map(x=><option key={x.origin} value={x.origin}>{x.symbol} · {x.country}</option>)}</select></label>
    <label>接收资产<select value={output} disabled={busy||pending} onChange={e=>{setOutput(e.target.value);reset();}}><option value="">请选择资产</option>{chain.assets.filter(x=>x.origin!==a.origin&&(a.id===null||x.id===null)).map(x=><option key={x.origin} value={x.origin}>{x.symbol} · {x.country}</option>)}</select></label>
    <label>支付数量<input value={amount} inputMode="decimal" disabled={busy||pending} onChange={e=>{setAmount(e.target.value);reset();}}/></label>
    <button type="button" disabled={busy||pending||!b||!amount} onClick={()=>void getQuote()}>{pending?'正在查询…':'获取链上报价'}</button>
    {quote&&b&&<><p>预计获得 {display(quote.amountOut,b.decimals)} {b.symbol}；LP费率 {rate}%，已包含在报价内。</p><label>最少到账数量<input value={limit} inputMode="decimal" disabled={busy||pending} onChange={e=>setLimit(e.target.value)}/></label><p>低于最少到账数量则整笔失败。无额外转账费，仍需满足现有非零本币余额和最低余额要求。</p><button type="button" disabled={busy||pending||!limit} onClick={()=>void prepare()}>核对兑换</button></>}
    {error&&<p role="alert">{error}</p>}
  </section>;
}
