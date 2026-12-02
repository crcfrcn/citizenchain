import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 表单始终显示；真实链资料就绪才制备请求，失效上下文的异步结果不得进入签名。 / Keep the form visible; prepare only with real chain data and reject stale asynchronous results.
import {useState,useEffect,useRef} from 'react';
import {exchangeApi} from './api';
import {units,display,type ChainState,type Prepared} from './types';
import {sanitizeError} from '../client/tauri';
import {ADDRESS_INPUT_PLACEHOLDER} from '../client/cc58';
import {AddressScanModal} from '../desktop/scanner';

type Props={chain:ChainState|null;account:string;busy:boolean;onPrepared:(request:Prepared)=>void};
export function TransferForm({chain,account,busy,onPrepared}:Props){
  useTranslation();
  const alive=useRef(true),revision=useRef(0),previous=useRef('');
  const scope=chain?`${chain.genesis}:${account}`:'',current=useRef(scope);current.current=scope;
  useEffect(()=>{alive.current=true;return()=>{alive.current=false;};},[]);
  const [issuer,setIssuer]=useState(chain?.genesis??''),[destination,setDestination]=useState(''),[recipient,setRecipient]=useState(''),[amount,setAmount]=useState(''),[error,setError]=useState(''),[pending,setPending]=useState(false);
  const [scanOpen,setScanOpen]=useState(false);
  useEffect(()=>{
    revision.current++;setPending(false);setError('');setScanOpen(false);
    if(scope){if(previous.current&&previous.current!==scope){setIssuer('');setDestination('');setRecipient('');setAmount('');}previous.current=scope;}
  },[scope]);
  const assets=chain?.assets??[],asset=issuer?assets.find(a=>a.origin===issuer):assets[0];
  const prepare=async()=>{
    if(!chain||!asset||busy||pending||!destination||!recipient.trim()||!amount)return;
    const token=++revision.current,expected=scope;setPending(true);setError('');
    try{
      const request=await exchangeApi.prepare(account,{kind:'transfer',issuer:asset.origin,destination,recipient:recipient.trim(),amount:units(amount,asset.decimals),expiresAt:chain.timestamp+3_600_000});
      if(alive.current&&current.current===expected&&revision.current===token)onPrepared(request);
    }catch(e){if(alive.current&&current.current===expected&&revision.current===token)setError(sanitizeError(e));}
    finally{if(alive.current&&revision.current===token)setPending(false);}
  };
  return <section className="exchange-card" aria-label={t('跨链转账')}><h2>{t('跨链转账')}</h2>
    <label>{t('转出货币')}<select className="wallet-manage-btn" value={asset?.origin??''} disabled={busy||pending||!assets.length} onChange={e=>{setIssuer(e.target.value);setAmount('');}}>{!asset&&<option value="">{t(assets.length?'请选择资产':'待链上资产资料就绪')}</option>}{assets.map(a=><option key={a.origin} value={a.origin}>{a.symbol} · {a.country}</option>)}</select></label>
    <p>{t('余额：')}{asset?`${display(asset.balance,asset.decimals)} ${asset.symbol}`:'—'}</p>
    <label>{t('接收链')}<select className="wallet-manage-btn" value={destination} disabled={busy||pending||!asset} onChange={e=>setDestination(e.target.value)}><option value="">{t('请选择已验收的国家链')}</option>{chain&&asset&&asset.id!==null&&<option value={chain.genesis}>{chain.country}{t('（本链转账）')}</option>}{chain?.peers.map(p=><option key={p.genesis} value={p.genesis}>{p.country}</option>)}</select></label>
    <div className="exchange-recipient"><label htmlFor="exchange-recipient">{t('收款地址')}</label><div className="address-input-row"><input id="exchange-recipient" value={recipient} autoComplete="off" placeholder={t(ADDRESS_INPUT_PLACEHOLDER)} disabled={busy||pending} onChange={e=>setRecipient(e.target.value)}/><button type="button" className="scan-icon-btn" title={t('扫码填入')} aria-label={t('扫码填入')} disabled={busy||pending} onClick={()=>setScanOpen(true)}><span className="transfer-scan-icon" aria-hidden="true"/></button></div></div>
    <label>{t('转出金额')}<input value={amount} inputMode="decimal" placeholder="0.00" disabled={busy||pending} onChange={e=>setAmount(e.target.value)}/></label>
    <p className="exchange-fee-row"><span>{t('转账手续费')}</span><span>{t('待报价')}</span></p>
    <button type="button" disabled={busy||pending||!asset||!destination||!recipient||!amount} onClick={()=>void prepare()}>{pending?t('正在制备…'):t('查看并核对转账')}</button>
    {error&&<p role="alert">{t(error)}</p>}
    {scanOpen&&!busy&&!pending&&<AddressScanModal onResult={value=>{setRecipient(value.cc58Address);setScanOpen(false);}} onClose={()=>setScanOpen(false)}/>}
  </section>;
}
