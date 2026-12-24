import { formatAmount } from "../client/format";
import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 固定兑换布局不代表协议已启用；报价、制备及数量限制继续使用真实链资料。 / A fixed layout does not enable the protocol; quotes, preparation and limits require actual chain data.
import {useState,useEffect,useRef} from 'react';
import {exchangeApi} from './api';
import {units,display,currencySymbol,type ChainState,type Prepared,type Quote} from './types';
import {sanitizeError} from '../client/tauri';
import {ExchangePicker} from './TransferForm';
type Props={chain:ChainState|null;account:string;busy:boolean;onPrepared:(request:Prepared)=>void};
export function SwapForm({chain,account,busy,onPrepared}:Props){
  useTranslation();
  const alive=useRef(true),revision=useRef(0),previous=useRef('');
  const scope=chain?`${chain.genesis}:${account}`:'',current=useRef(scope);current.current=scope;
  useEffect(()=>{alive.current=true;return()=>{alive.current=false;};},[]);
  const [input,setInput]=useState(chain?.assets[0]?.origin??''),[output,setOutput]=useState(''),[amount,setAmount]=useState(''),[limit,setLimit]=useState(''),[quote,setQuote]=useState<Quote|null>(null),[error,setError]=useState(''),[pending,setPending]=useState(false);
  useEffect(()=>{
    revision.current++;setPending(false);setQuote(null);setLimit('');setError('');
    if(scope){if(previous.current&&previous.current!==scope){setInput('');setOutput('');setAmount('');}previous.current=scope;}
  },[scope]);
  const assets=chain?.assets??[],a=input?assets.find(x=>x.origin===input):assets[0],b=assets.find(x=>x.origin===output);
  const reset=()=>{revision.current++;setQuote(null);setLimit('');setError('');};
  const getQuote=async()=>{
    if(!chain||!a||!b||busy||pending||!amount)return;
    const token=++revision.current,expected=scope;setPending(true);setError('');
    try{const value=await exchangeApi.quote(a.id,b.id,units(amount,a.decimals));if(alive.current&&current.current===expected&&revision.current===token){setQuote(value);setLimit(display(value.amountOut,b.decimals));}}
    catch(e){if(alive.current&&current.current===expected&&revision.current===token){setQuote(null);setError(sanitizeError(e));}}
    finally{if(alive.current&&revision.current===token)setPending(false);}
  };
  const prepare=async()=>{
    if(!chain||!a||!b||!quote||!limit||busy||pending)return;
    const token=++revision.current,expected=scope;setPending(true);setError('');
    try{const request=await exchangeApi.prepare(account,{kind:'swap',input:a.id,output:b.id,amount:units(amount,a.decimals),limit:units(limit,b.decimals),exactOutput:false});if(alive.current&&current.current===expected&&revision.current===token)onPrepared(request);}
    catch(e){if(alive.current&&current.current===expected&&revision.current===token)setError(sanitizeError(e));}
    finally{if(alive.current&&revision.current===token)setPending(false);}
  };
  return <section className="exchange-card" aria-label={t('跨链兑换')}><h2>{t('跨链兑换')}</h2>
    <div className="exchange-field"><span>{t('支付货币')}</span><ExchangePicker label={t('支付货币')} value={a?.origin??''} placeholder={t(assets.length?'请选择资产':'待链上资产资料就绪')} options={assets.map(x=>({value:x.origin,label:currencySymbol(x),currency:true,title:x.symbol}))} disabled={busy||pending||!assets.length} onChange={value=>{setInput(value);setOutput('');reset();}}/></div>
    <div className="exchange-field"><span>{t('接收货币')}</span><ExchangePicker label={t('接收货币')} value={output} placeholder={t('请选择资产')} options={[{value:'',label:t('请选择资产')},...assets.filter(x=>a&&x.origin!==a.origin&&(a.id===null||x.id===null)).map(x=>({value:x.origin,label:currencySymbol(x),currency:true,title:x.symbol}))]} disabled={busy||pending||!a} onChange={value=>{setOutput(value);reset();}}/></div>
    <label>{t('支付金额')}<input value={(formatAmount(amount) ?? "")} inputMode="decimal" placeholder="0.00" disabled={busy||pending} onChange={e=>{setAmount(e.target.value.replace(/,/g, ""));reset();}}/></label>
    <button type="button" disabled={busy||pending||!a||!b||!amount} onClick={()=>void getQuote()}>{pending?t('正在查询…'):t('获取链上报价')}</button>
    <p>{t('预计获得 ')}{quote&&b?`${display(quote.amountOut,b.decimals)} ${b.symbol}`:t('待报价')}</p>
    <label>{t('最少到账金额')}<input value={(formatAmount(limit) ?? "")} inputMode="decimal" placeholder={t('获取报价后填写')} disabled={busy||pending||!quote||!b} onChange={e=>setLimit(e.target.value.replace(/,/g, ""))}/></label>
    <p>{t('LP费率')}{quote?` ${quote.lpFeeParts/10_000}% · ${t('已计入资金池报价')}`:` ${t('待报价')}`}</p>
    <button type="button" disabled={busy||pending||!quote||!limit||!a||!b} onClick={()=>void prepare()}>{t('核对兑换')}</button>
    {error&&<WindowNotice>{t(error)}</WindowNotice>}
  </section>;
}
