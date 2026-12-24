import { formatAmount } from "../client/format";
import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 表单始终显示；真实链资料就绪才制备请求，失效上下文的异步结果不得进入签名。 / Keep the form visible; prepare only with real chain data and reject stale asynchronous results.
import {useState,useEffect,useRef,useId} from 'react';
import {exchangeApi} from './api';
import {units,display,currencySymbol,type ChainState,type Prepared} from './types';
import {sanitizeError} from '../client/tauri';
import {ADDRESS_INPUT_PLACEHOLDER} from '../client/cc58';
import {AddressScanModal} from '../desktop/scanner';
import citizenCoinLogo from '../../../assets/icons/gmb.png?url';

type PickerOption={value:string;label:string;currency?:boolean;title?:string};
// 跨链页全部选择框共用钱包菜单；图片实际占位，避免原生select背景覆盖文字。 / Share the wallet menu across exchange pickers; real images reserve their own space.
export function ExchangePicker({label,value,options,placeholder,disabled,onChange}:{label:string;value:string;options:PickerOption[];placeholder:string;disabled:boolean;onChange:(value:string)=>void}){
  const [open,setOpen]=useState(false),ref=useRef<HTMLDivElement>(null),id=useId();
  const current=options.find(option=>option.value===value);
  const content=(option:PickerOption)=><span className="exchange-picker-value">{option.currency&&<img className="transfer-form-currency exchange-currency-logo" src={citizenCoinLogo} alt="" aria-hidden="true"/>}<span>{option.label}</span></span>;
  useEffect(()=>{if(open)(ref.current?.querySelector<HTMLButtonElement>('[aria-checked="true"]')??ref.current?.querySelector<HTMLButtonElement>('[role="menuitemradio"]'))?.focus();},[open]);
  useEffect(()=>{
    if(disabled){setOpen(false);return;}
    const dismiss=(event:PointerEvent)=>{if(!ref.current?.contains(event.target as Node))setOpen(false);};
    document.addEventListener('pointerdown',dismiss);
    return()=>document.removeEventListener('pointerdown',dismiss);
  },[disabled]);
  const close=()=>{setOpen(false);ref.current?.querySelector<HTMLButtonElement>('.exchange-picker-button')?.focus();};
  return <div ref={ref} className="exchange-picker" onKeyDown={event=>{if(event.key==='Escape'){event.preventDefault();event.stopPropagation();close();}}}>
    <button type="button" className="wallet-manage-btn exchange-picker-button" value={current?.value??''} aria-label={label} aria-haspopup="menu" aria-expanded={open&&!disabled} aria-controls={id} disabled={disabled}
      onClick={()=>setOpen(previous=>!previous)} onKeyDown={event=>{if(event.key==='ArrowDown'||event.key==='ArrowUp'){event.preventDefault();setOpen(true);}}}>
      {current?content(current):<span className="exchange-picker-value"><span>{placeholder}</span></span>}<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false"><path d="m6 9 6 6 6-6"/></svg>
    </button>
    {open&&!disabled&&<div id={id} className="language-menu exchange-picker-menu" role="menu" aria-label={label} onKeyDown={event=>{
      if(event.key==='Tab'){setOpen(false);return;}
      if(!['ArrowDown','ArrowUp','Home','End'].includes(event.key))return;
      event.preventDefault();event.stopPropagation();
      const items=Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('[role="menuitemradio"]')),index=items.indexOf(document.activeElement as HTMLButtonElement);
      const next=event.key==='Home'?0:event.key==='End'?items.length-1:(index+(event.key==='ArrowDown'?1:-1)+items.length)%items.length;
      items[next]?.focus();
    }}>{options.map(option=><button key={option.value} type="button" role="menuitemradio" value={option.value} aria-checked={option.value===value} title={option.title??option.label} onClick={()=>{if(option.value!==value)onChange(option.value);close();}}>{content(option)}<span aria-hidden="true">{option.value===value?'✓':''}</span></button>)}</div>}
  </div>;
}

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
    <div className="exchange-field"><span>{t('转出货币')}</span><ExchangePicker label={t('转出货币')} value={asset?.origin??''} placeholder={t(assets.length?'请选择资产':'待链上资产资料就绪')} options={assets.map(a=>({value:a.origin,label:currencySymbol(a),currency:true,title:a.symbol}))} disabled={busy||pending||!assets.length} onChange={value=>{setIssuer(value);setAmount('');}}/></div>
    <p>{t('余额：')}{asset?`${display(asset.balance,asset.decimals)} ${asset.symbol}`:'—'}</p>
    <div className="exchange-field"><span>{t('接收链')}</span><ExchangePicker label={t('接收链')} value={destination} placeholder={t('请选择接收链')} options={[{value:'',label:t('请选择接收链')},...(chain&&asset&&asset.id!==null?[{value:chain.genesis,label:chain.country+t('（本链转账）')}]:[]),...(chain?.peers.map(p=>({value:p.genesis,label:p.country}))??[])]} disabled={busy||pending||!asset} onChange={setDestination}/></div>
    <div className="exchange-recipient"><label htmlFor="exchange-recipient">{t('收款地址')}</label><div className="address-input-row"><input id="exchange-recipient" value={recipient} autoComplete="off" placeholder={t(ADDRESS_INPUT_PLACEHOLDER)} disabled={busy||pending} onChange={e=>setRecipient(e.target.value)}/><button type="button" className="scan-icon-btn" title={t('扫码填入')} aria-label={t('扫码填入')} disabled={busy||pending} onClick={()=>setScanOpen(true)}><span className="transfer-scan-icon" aria-hidden="true"/></button></div></div>
    <label>{t('转出金额')}<input value={(formatAmount(amount) ?? "")} inputMode="decimal" placeholder="0.00" disabled={busy||pending} onChange={e=>setAmount(e.target.value.replace(/,/g, ""))}/></label>
    <p className="exchange-fee-row"><span>{t('转账手续费')}</span><span>{t('待报价')}</span></p>
    <button type="button" disabled={busy||pending||!asset||!destination||!recipient||!amount} onClick={()=>void prepare()}>{pending?t('正在制备…'):t('查看并核对转账')}</button>
    {error&&<WindowNotice>{t(error)}</WindowNotice>}
    {scanOpen&&!busy&&!pending&&<AddressScanModal onResult={value=>{setRecipient(value.cc58Address);setScanOpen(false);}} onClose={()=>setScanOpen(false)}/>}
  </section>;
}
