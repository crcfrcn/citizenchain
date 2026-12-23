import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 跨链入口仅负责转账和兑换，交易状态统一在交易记录页查看。 / The exchange page handles transfers and swaps; transaction status belongs to History.
import {useEffect,useRef,useState} from 'react';
import {transactionApi} from '../onchain/api';
import type {Wallet} from '../onchain/types';
import {sanitizeError} from '../client/tauri';
import {countryChainLabel} from '../client/format';
import {exchangeApi} from './api';
import {TransferForm,ExchangePicker} from './TransferForm';
import {SwapForm} from './SwapForm';
import {SigningFlow} from './SigningFlow';
import type {ChainState,Prepared} from './types';

export function ExchangeSection({ready,countryCode}:{ready:boolean;countryCode:string|null}){
  useTranslation();
  const [wallets,setWallets]=useState<Wallet[]>([]),[account,setAccount]=useState(''),[chain,setChain]=useState<ChainState|null>(null),[request,setRequest]=useState<Prepared|null>(null),[error,setError]=useState('');
  const revision=useRef(0);
  useEffect(()=>{let live=true;revision.current++;setChain(null);setRequest(null);setWallets([]);setAccount('');setError('');if(!ready||!countryCode)return;void transactionApi.getWallets().then(store=>{if(live){setWallets(store.wallets);setAccount(store.activeAccountId??store.wallets[0]?.accountId??'');}}).catch(e=>{if(live)setError(sanitizeError(e));});return()=>{live=false;};},[ready,countryCode]);
  useEffect(()=>{let live=true,busy=false;const id=++revision.current;setChain(null);setRequest(null);setError('');if(!ready||!countryCode||!account)return;const refresh=async()=>{if(busy)return;busy=true;try{const next=await exchangeApi.state(account);if(live&&revision.current===id){if(next.country!==countryCode)throw Error('本机链身份已经变化，请等待国家身份刷新');setChain(next);setError('');}}catch(e){if(live&&revision.current===id){setChain(null);setRequest(null);setError(sanitizeError(e));}}finally{busy=false;}};void refresh();const timer=setInterval(()=>void refresh(),10_000);return()=>{live=false;clearInterval(timer);};},[ready,countryCode,account]);
  const wallet=wallets.find(w=>w.accountId===account);
  const activeChain=ready&&wallet&&chain?.country===countryCode?chain:null;
  const waitingUpgrade=error==='本链尚未启用跨链模块';
  return <div className="exchange-page"><div className="exchange-heading"><p>{t('当前链：')}{countryChainLabel(countryCode)}</p>
    <div className="exchange-wallet"><span>{t('交易钱包')}</span><ExchangePicker key={countryCode} label={t('交易钱包')} value={account} options={wallets.map(wallet=>({value:wallet.accountId,label:wallet.name}))} placeholder={t('暂无钱包')} disabled={!ready||!wallets.length} onChange={setAccount}/></div></div>
    {!ready||!countryCode?<WindowNotice tone="warning">{t('请先启动节点并等待实际国家链身份就绪。')}</WindowNotice>
      :wallet&&!activeChain&&!error?<p role="status" className="exchange-notice">{t('正在读取当前链资产及登记…')}</p>:null}
    {ready&&!wallet&&<p>{t('请先在首页钱包管理中添加或选择钱包。')}</p>}
    <div className="exchange-forms">
      <TransferForm key={`transfer:${countryCode}:${account}`} chain={activeChain} account={account} busy={!ready||!wallet||!!request} onPrepared={setRequest}/>
      <SwapForm key={`swap:${countryCode}:${account}`} chain={activeChain} account={account} busy={!ready||!wallet||!!request} onPrepared={setRequest}/>
    </div>
    {wallet&&activeChain&&request&&<SigningFlow key={request.payloadHex} request={request} wallet={wallet} chain={activeChain} onClose={()=>setRequest(null)} onSubmitted={()=>setRequest(null)}/>}
    {error&&!waitingUpgrade&&<WindowNotice>{t(error)}</WindowNotice>}
  </div>;
}
