import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 跨链入口仅负责转账和兑换，交易状态统一在交易记录页查看。 / The exchange page handles transfers and swaps; transaction status belongs to History.
import {useEffect,useId,useRef,useState} from 'react';
import {transactionApi} from '../onchain/api';
import type {Wallet} from '../onchain/types';
import {sanitizeError} from '../client/tauri';
import {countryChainLabel} from '../client/format';
import {exchangeApi} from './api';
import {TransferForm} from './TransferForm';
import {SwapForm} from './SwapForm';
import {SigningFlow} from './SigningFlow';
import type {ChainState,Prepared} from './types';

// 钱包菜单复用语言菜单的样式及键盘交互方式。 / Reuse the language menu styling and keyboard pattern for wallet selection.
function WalletPicker({wallets,account,disabled,onChange}:{wallets:Wallet[];account:string;disabled:boolean;onChange:(account:string)=>void}){
  const [open,setOpen]=useState(false),ref=useRef<HTMLDivElement>(null),id=useId();
  const current=wallets.find(wallet=>wallet.accountId===account);
  useEffect(()=>{if(open)(ref.current?.querySelector<HTMLButtonElement>('[aria-checked="true"]')??ref.current?.querySelector<HTMLButtonElement>('[role="menuitemradio"]'))?.focus();},[open]);
  useEffect(()=>{
    if(disabled){setOpen(false);return;}
    const dismiss=(event:PointerEvent)=>{if(!ref.current?.contains(event.target as Node))setOpen(false);};
    document.addEventListener('pointerdown',dismiss);
    return()=>document.removeEventListener('pointerdown',dismiss);
  },[disabled]);
  const close=()=>{setOpen(false);ref.current?.querySelector<HTMLButtonElement>('.exchange-wallet-button')?.focus();};
  return <div ref={ref} className="exchange-wallet-picker" onKeyDown={event=>{if(event.key==='Escape'){event.stopPropagation();close();}}}>
    <button type="button" className="wallet-manage-btn exchange-wallet-button" aria-label={t('交易钱包')} aria-haspopup="menu" aria-expanded={open&&!disabled} aria-controls={id} disabled={disabled}
      onClick={()=>setOpen(value=>!value)} onKeyDown={event=>{if(event.key==='ArrowDown'||event.key==='ArrowUp'){event.preventDefault();setOpen(true);}}}>
      <span title={current?.name}>{current?.name??t('暂无钱包')}</span><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false"><path d="m6 9 6 6 6-6"/></svg>
    </button>
    {open&&!disabled&&<div id={id} className="language-menu exchange-wallet-menu" role="menu" aria-label={t('交易钱包')} onKeyDown={event=>{
      if(event.key==='Tab'){setOpen(false);return;}
      if(!['ArrowDown','ArrowUp','Home','End'].includes(event.key))return;
      event.preventDefault();event.stopPropagation();
      const items=Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('[role="menuitemradio"]')),index=items.indexOf(document.activeElement as HTMLButtonElement);
      const next=event.key==='Home'?0:event.key==='End'?items.length-1:(index+(event.key==='ArrowDown'?1:-1)+items.length)%items.length;
      items[next]?.focus();
    }}>{wallets.map(wallet=><button key={wallet.accountId} type="button" role="menuitemradio" aria-checked={wallet.accountId===account} title={wallet.name} onClick={()=>{onChange(wallet.accountId);close();}}><span>{wallet.name}</span><span aria-hidden="true">{wallet.accountId===account?'✓':''}</span></button>)}</div>}
  </div>;
}
export function ExchangeSection({ready,countryCode}:{ready:boolean;countryCode:string|null}){
  useTranslation();
  const [wallets,setWallets]=useState<Wallet[]>([]),[account,setAccount]=useState(''),[chain,setChain]=useState<ChainState|null>(null),[request,setRequest]=useState<Prepared|null>(null),[error,setError]=useState('');
  const revision=useRef(0);
  useEffect(()=>{let live=true;revision.current++;setChain(null);setRequest(null);setWallets([]);setAccount('');setError('');if(!ready||!countryCode)return;void transactionApi.getWallets().then(store=>{if(live){setWallets(store.wallets);setAccount(store.activeAccountId??store.wallets[0]?.accountId??'');}}).catch(e=>{if(live)setError(sanitizeError(e));});return()=>{live=false;};},[ready,countryCode]);
  useEffect(()=>{let live=true,busy=false;const id=++revision.current;setChain(null);setRequest(null);setError('');if(!ready||!countryCode||!account)return;const refresh=async()=>{if(busy)return;busy=true;try{const next=await exchangeApi.state(account);if(live&&revision.current===id){if(next.country!==countryCode)throw Error('本机链身份已经变化，请等待国家身份刷新');setChain(next);setError('');}}catch(e){if(live&&revision.current===id){setChain(null);setRequest(null);setError(sanitizeError(e));}}finally{busy=false;}};void refresh();const timer=setInterval(()=>void refresh(),10_000);return()=>{live=false;clearInterval(timer);};},[ready,countryCode,account]);
  const wallet=wallets.find(w=>w.accountId===account);
  const activeChain=ready&&wallet&&chain?.country===countryCode?chain:null;
  const waitingUpgrade=error==='本链尚未启用跨链模块';
  return <div className="exchange-page"><div className="exchange-heading"><p>{t('当前公民链：')}{countryChainLabel(countryCode)}</p>
    <div className="exchange-wallet"><span>{t('交易钱包')}</span><WalletPicker key={countryCode} wallets={wallets} account={account} disabled={!ready||!wallets.length} onChange={setAccount}/></div></div>
    {!ready||!countryCode?<p role="status" className="exchange-notice">{t('请先启动节点并等待实际国家链身份就绪。')}</p>
      :wallet&&!activeChain&&!error?<p role="status" className="exchange-notice">{t('正在读取当前链资产及登记…')}</p>:null}
    {ready&&!wallet&&<p>{t('请先在首页钱包管理中添加或选择钱包。')}</p>}
    <div className="exchange-forms">
      <TransferForm key={`transfer:${countryCode}:${account}`} chain={activeChain} account={account} busy={!ready||!wallet||!!request} onPrepared={setRequest}/>
      <SwapForm key={`swap:${countryCode}:${account}`} chain={activeChain} account={account} busy={!ready||!wallet||!!request} onPrepared={setRequest}/>
    </div>
    {wallet&&activeChain&&request&&<SigningFlow key={request.payloadHex} request={request} wallet={wallet} chain={activeChain} onClose={()=>setRequest(null)} onSubmitted={()=>setRequest(null)}/>}
    {error&&!waitingUpgrade&&<p role="alert">{t(error)}</p>}
  </div>;
}
