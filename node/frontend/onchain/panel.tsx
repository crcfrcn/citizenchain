import {WindowNotice} from '../desktop/help';
import i18n, {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 组织钱包选择、余额及链上转账界面。 / Organize the wallet selection, balance and on-chain transfer interface.
import { sanitizeError } from "../client/tauri";
import {useDesktopReads} from '../institution/council';
import { InstitutionArrow } from '../institution';
import { transactionApi as api } from "./api";
import type { TransferDraft, Wallet, WalletStore, WalletBalanceState, TransferSubmitResult, TransactionCursor, TransactionRecord } from "./types";
import { WalletManagerModal } from "./wallets";
import { TransferForm } from "./transfer";
import { TransferSigningFlow } from "./signing";
import { accountIdToCc58 } from '../client/cc58';
import { formatFen, quoteTransfers } from './fee';
import { MetricHelp } from "../desktop/help";
import { useState, useEffect, useRef, useCallback } from 'react';
export function TransactionPanel({ nodeReady }: {
    nodeReady: boolean;
}) {
  useTranslation();
    const preparingRef = useRef(false);
    const [preparing, setPreparing] = useState(false);
    const [policy, setPolicy] = useState<{ executionFee: boolean; batchEnabled: boolean; error: string | null }>({ executionFee: false, batchEnabled: false, error: null });
  const [wallets, setWallets] = useState<Wallet[]>([]);
  const [activeAccountId, setActiveAccountId] = useState<string | null>(null);
  const [balanceResult, setBalanceResult] = useState<{
        accountId: string;
        state: WalletBalanceState;
  } | null>(null);
  const [balanceRetry, setBalanceRetry] = useState(0);
  const [showWalletModal, setShowWalletModal] = useState(false);
    const [signingFlow, setSigningFlow] = useState<(TransferDraft & {
        wallet: Wallet;
        executionFee: boolean;
    }) | null>(null);
  const [notice, setNotice] = useState<{key:string; values?:Record<string,number>} | null>(null);
  const [resetVersion, setResetVersion] = useState(0);
    const [pending, setPending] = useState<{
        hash: string;
        cursor: number;
        draft: TransferDraft;
    }[]>([]);
  const [error, setError] = useState<string | null>(null);
  const showNotice = useCallback((key:string, values?:Record<string,number>) => {
    setNotice({key,values});
  },[]);
  const activeWallet = wallets.find((wallet) => wallet.accountId === activeAccountId) ?? null;
  const balanceState = nodeReady && balanceResult?.accountId === activeWallet?.accountId
    ? balanceResult?.state : undefined;
  // 加载钱包列表 / Load the wallet list
  useEffect(() => {
    api.getWallets().then((store) => {
      setWallets(store.wallets);
      setActiveAccountId(store.activeAccountId);
    }).catch((e) => setError(sanitizeError(e)));
  }, []);
  // RPC 就绪后立即查询当前钱包余额，随后每 5 秒刷新。 / Check the current wallet balance immediately after RPC is ready, and then refresh it every 5 seconds.
  useEffect(() => {
        if (!nodeReady || !activeWallet) {
            setBalanceResult(null);
            return;
        }
    const accountId = activeWallet.accountId;
    let cancelled = false;
    let inFlight = false;
    setBalanceResult({ accountId, state: { status: 'loading' } });
    const fetch = async () => {
            if (inFlight)
                return;
      inFlight = true;
      try {
        const balance = await api.getWalletBalance(accountId);
                if (!cancelled)
                    setBalanceResult({ accountId, state: { status: 'ready', balance: balance ?? '0' } });
            }
            catch (e) {
                if (!cancelled)
                    setBalanceResult({ accountId, state: { status: 'error', message: sanitizeError(e) } });
            }
            finally {
        inFlight = false;
      }
    };
    fetch();
    const interval = setInterval(fetch, 5000);
    return () => { cancelled = true; clearInterval(interval); };
  }, [activeWallet?.accountId, balanceRetry, nodeReady]);
  const handleWalletUpdate = useCallback((store: WalletStore) => {
    if (store.wallets.map(w=>w.accountId).join() !== wallets.map(w=>w.accountId).join())
      window.dispatchEvent(new Event('wallet-directory-changed'));
    setWallets(store.wallets);
    setActiveAccountId(store.activeAccountId);
  }, [wallets]);
  // 弹窗中选中钱包后，立即更新余额 / After selecting the wallet in the pop-up window, update the balance immediately.
  const handleWalletSelect = useCallback((wallet: Wallet, state: WalletBalanceState) => {
    setBalanceResult({ accountId: wallet.accountId, state });
  }, []);
    useEffect(() => {
        let cancelled = false, inFlight = false;
        const read = async () => { if (!nodeReady || inFlight)
            return; inFlight = true; try {
            const value = await api.getTransferPolicy();
            if (!cancelled)
                setPolicy({ ...value, error: null });
        }
        catch (e) {
            if (!cancelled) {
                setPolicy({ executionFee: false, batchEnabled: false, error: sanitizeError(e) });
            }
        }
        finally {
            inFlight = false;
        } };
        void read();
        const timer = setInterval(() => void read(), 5000);
        return () => { cancelled = true; clearInterval(timer); };
    }, [nodeReady]);
    const handleTransferSubmit = useCallback(async (draft: TransferDraft) => {
        if (!activeWallet || preparingRef.current)
            return;
        const wallet = { ...activeWallet }, executionFee = policy.executionFee;
        preparingRef.current = true;
        setPreparing(true);
        setError(null);
        try {
            const prepared = await api.prepareTransfer(wallet.accountId, draft.mode, draft.transfers);
            if (quoteTransfers(prepared.transfers).fee.toString() !== prepared.feeFen)
                throw Error('手续费报价不一致');
            setSigningFlow({ mode: draft.mode, transfers: prepared.transfers, wallet, executionFee });
        }
        catch (e) {
            setError(sanitizeError(e));
        }
        finally {
            preparingRef.current = false;
            setPreparing(false);
        }
    }, [activeWallet, policy.executionFee]);
    const handleTransferSuccess = useCallback((result: TransferSubmitResult) => {
        if (!signingFlow)
            return;
        setPending(prev => [...prev, { hash: result.txHash, cursor: result.scanFrom, draft: { mode: signingFlow.mode, transfers: signingFlow.transfers } }]);
        setResetVersion(value => value + 1);
        if (signingFlow.mode !== 'transfer')
            setSigningFlow(null);
        if(signingFlow.mode==='transfer')showNotice('转账已提交');
    }, [signingFlow,showNotice]);
    // 每次分页只读取最终块，读取失败保留游标和待确认状态，不重新付款。 / Each page reads only finalized blocks; on a read failure, retain the cursor and pending-confirmation state without paying again.
    useEffect(() => {
        if(!pending.length||!nodeReady)return;
        let cancelled = false, inFlight = false;
        const tick = async () => {
            if (inFlight || !nodeReady)
                return;
            inFlight = true;
            try {
                for (const tx of pending) {
                    try {
                        const result = await api.getTransferResult(tx.hash, tx.cursor);
                        if(cancelled)return;
                        if(result.state==='pending'){
                            setPending(previous=>previous.map(item=>item.hash===tx.hash?{...item,cursor:result.cursor}:item));
                        }else{
                            if(!result.items||result.items.length!==tx.draft.transfers.length||result.items.some(item=>!['success','failed','rolled_back','not_executed'].includes(item.state)))throw Error('结果子项不完整');
                            const success=result.items.filter(item=>item.state==='success').length;
                            showNotice(tx.draft.mode==='transfer'?(success===1?'转账成功':'转账失败'):"批量转账{{v0}}笔，成功{{v1}}笔，失败{{v2}}笔。", {v0: result.items.length, v1: success, v2: result.items.length-success});
                            setPending(previous=>previous.filter(item=>item.hash!==tx.hash));
                        }
                        setError(previous=>previous?.startsWith('结果待确认：')?null:previous);
                    }
                    catch (e) {
                        if (!cancelled)
                            setError(`结果待确认：${sanitizeError(e)}`);
                    }
                }
            }
            finally {
                inFlight = false;
            }
        };
        const timer = setInterval(() => void tick(), 3000);
        return () => { cancelled = true; clearInterval(timer); };
    }, [pending, nodeReady,showNotice]);
    return (<div className="transaction-panel">
      <div className="transaction-panel-header">
        <div className="transaction-panel-heading">
          <h2>{t("转账")}</h2>
          <MetricHelp title={t("链上转账说明")} items={[
            t("链上转账交易是指将交易发送到完全去中心化的公民区块链网络进行的转账交易。"),
            t("链上转账交易支持公民链和以太坊，可在收款地址栏输入公民链账户或以太坊账户。"),
            t("转账支持矿工热钱包或冷钱包，可在钱包管理中添加更多冷钱包，冷钱包使用扫码签名。"),
            t("签名交易完成后，等待权威节点完成最终性确认，最终性确认后，转账交易将永久固化。"),
            t("权威节点由1个国家储委会节点+43个省储委会节点组成，达30个节点验证即可形成最终性。"),
          ]} />
        </div>
        <div className="transaction-panel-actions">
          <button className="wallet-manage-btn" onClick={() => setShowWalletModal(true)}>{t("钱包管理")}</button>
        </div>
      </div>

      {notice && <WindowNotice className="transfer-notice" tone={notice.key==="转账失败"?"error":"success"}>{t(notice.key,notice.values ?? {})}</WindowNotice>}

      <TransferForm activeWallet={activeWallet} batchEnabled={policy.batchEnabled} nodeReady={nodeReady} balance={balanceState?.status === 'ready' ? balanceState.balance : null} balanceError={balanceState?.status === 'error' ? balanceState.message : null} onRetryBalance={() => setBalanceRetry((value) => value + 1)} onSubmit={handleTransferSubmit} disabled={signingFlow != null || preparing} policyError={policy.error && t(policy.error)} submitError={error?.startsWith('结果待确认：') ? t('结果待确认：{{v0}}',{v0:error.slice('结果待确认：'.length)}) : t(error ?? '')} resetVersion={resetVersion}/>

      <div className="transfer-principle-note">
        {/* 按指定断句固定分三行，保留原有居中样式。 / Divide it into three lines according to the specified broken sentence, and keep the original center style. */}
        <p>
          {t("先有人类后有国家，是公民建立国家，国家是公民的国家，是公民治理国家，而不")}<br />
          {t("是国家统治公民，公民没有爱国的义务。遵守公民宪法，加入公民链网络、使用")}<br />
          {t("公民币，做自由公民。我们共同努力共建一个公开、公平、公正的公民社会。")}</p>
      </div>

      {signingFlow && (<TransferSigningFlow wallet={signingFlow.wallet} executionFee={signingFlow.executionFee} mode={signingFlow.mode} transfers={signingFlow.transfers} onClose={() => setSigningFlow(null)} onSuccess={handleTransferSuccess}/>)}

      {showWalletModal && (<WalletManagerModal wallets={wallets} activeAccountId={activeAccountId} onClose={() => setShowWalletModal(false)} onUpdate={handleWalletUpdate} onSelect={handleWalletSelect}/>)}
    </div>);
}


// 按钱包逐笔列出真实收支；已读取记录在本地分页，读取更多才继续请求较早最终块。 / List the real income and expenditure by wallet; the read record is in the local paging, and read more before continuing to request the earlier final block.
type HistoryView = {
  wallets: Wallet[];
  records: TransactionRecord[];
  cursor: TransactionCursor | null;
  height: number;
  page: number;
  size: number;
};

export function TransactionHistorySection(){
  useTranslation();
  const {reads,height}=useDesktopReads();
  const saved=reads.peek<HistoryView>('history');
  const [wallets,setWallets]=useState<Wallet[]>(saved?.wallets??[]);
  const [records,setRecords]=useState<TransactionRecord[]>(saved?.records??[]);
  const [cursor,setCursor]=useState<TransactionCursor|null>(saved?.cursor??null);
  const [loading,setLoading]=useState(!saved),[error,setError]=useState<string|null>(null);
  const [pageIndex,setPageIndex]=useState(saved?.page??0),[pageSize,setPageSize]=useState(saved?.size??10);
  const body=useRef<HTMLDivElement>(null);
  const epoch=useRef(0),inFlight=useRef(false);
  const latest=useRef(height);
  latest.current=height;
  useEffect(()=>{
    const current=reads.peek<HistoryView>('history');
    if(current){current.page=pageIndex;current.size=pageSize;}
  },[pageIndex,pageSize,records,reads]);
  const load=async(start:TransactionCursor|null,append:boolean,manual=true)=>{
    const old=reads.peek<HistoryView>('history');
    if(inFlight.current || (!manual && height===-2))return;
    if(!manual && old && old.height===height)return;
    const id=++epoch.current;inFlight.current=true;
    setLoading(!old||manual);setError(null);
    try{
      const list=manual&&!append?(await api.getWallets()).wallets:
        old?.wallets??(await reads.read('history-wallets',0,api.getWallets)).wallets;
      if(id!==epoch.current)return;
      const delta=!append && old && old.height>=0 && height>=old.height
        && list.map(w=>w.accountId).join()===old.wallets.map(w=>w.accountId).join();
      const after=delta?old.height:undefined;
      let position=append?start:height>=0?{blockNumber:height,eventIndex:null}:null;
      const incoming:TransactionRecord[]=[];
      let next:TransactionCursor|null=null;
      // 增量窗口必须读完，包含同一区块分成多页的情形。老记录的翻页游标独立保留。
      while(!delta || height!==after){
        const at=position;
        const result=await reads.read('history-page:'+JSON.stringify([at,after]),height,
          ()=>api.getTransactionHistory(at,after));
        if(id!==epoch.current)return;
        reads.invalidate('history-page:'+JSON.stringify([at,after]));
        next=result.cursor;
        if(next&&position&&(next.blockNumber>position.blockNumber||next.blockNumber===position.blockNumber&&(next.eventIndex??Infinity)>=(position.eventIndex??Infinity)))throw Error('交易记录游标未前进');
        incoming.push(...result.records);
        if(!next || (!delta && incoming.length) || (after!==undefined && next.blockNumber<=after)) break;
        position=next;
      }
      const merged=append?[...(old?.records??[]),...incoming]:delta?[...incoming,...old.records]:incoming;
      const page=append?Math.floor((old?.records.length??0)/pageSize):manual?0:(old?.page??0);
      const view={wallets:list,records:merged,cursor:delta?old.cursor:next,height:append&&old?old.height:height,page,size:pageSize};
      reads.save('history',view.height,view);
      setWallets(list);setRecords(merged);setCursor(view.cursor);setPageIndex(page);
    }catch(e){if(id===epoch.current)setError(sanitizeError(e));}
    finally{if(id===epoch.current){inFlight.current=false;setLoading(false);}}
  };
  useEffect(()=>()=>{++epoch.current;inFlight.current=false;},[reads]);
  useEffect(()=>{void load(null,false,false);},[height,reads]);
  useEffect(()=>{
    if(!error && !loading && latest.current>=0 && reads.peek<HistoryView>('history')?.height!==latest.current)
      void load(null,false,false);
  },[records,loading,error,height,reads]);
  useEffect(()=>{
    const element=body.current;
    if(!element||typeof ResizeObserver==='undefined')return;
    // 表头40px并预留折叠边框1px，避免刚好整页时裁掉末行边线。 / The header is 40px and the folding border is reserved 1px to avoid cutting the last line edge when it happens to be the whole page.
    const measure=()=>{const height=element.clientHeight;if(height>41)setPageSize(Math.max(1,Math.floor((height-41)/40)));};
    const observer=new ResizeObserver(measure);observer.observe(element);measure();return()=>observer.disconnect();
  },[]);
  const names=new Map(wallets.map(wallet=>[wallet.accountId,wallet.name]));
  const stateLabel:Record<string,string>={success:'成功',partial:'部分成功',failed:'失败',rolled_back:'已回滚'};
  const pageCount=Math.ceil(records.length/pageSize),currentPage=Math.min(pageIndex,Math.max(0,pageCount-1));
  const visible=records.slice(currentPage*pageSize,(currentPage+1)*pageSize);
  return <section className="transaction-history-section" aria-labelledby="transaction-history-title">
    <header className="transaction-history-header"><h2 id="transaction-history-title">{t("交易记录")}</h2><div className="transaction-history-actions">
      <button className="wallet-manage-btn transaction-history-more" disabled={loading||cursor===null} onClick={()=>void load(cursor,true)}>{t("加载更多")}</button>
      <button className="wallet-manage-btn" disabled={loading} onClick={()=>void load(null,false)}>{t("刷新")}</button>
    </div></header>
    {error&&<WindowNotice>{t(error ?? '')}</WindowNotice>}
    <div className="transaction-history-body" ref={body}>
      {visible.length>0&&<table className="transaction-history-table"><thead><tr><th>{t("时间")}</th><th>{t("钱包")}</th><th>{t("类型")}</th><th>{t("金额")}</th><th>{t("手续费")}</th><th>{t("状态")}</th></tr></thead><tbody>{visible.map(record=>{
        const date=new Date(record.timestamp),income=record.direction==='received';
        return <tr key={`${record.blockNumber}:${record.eventIndex}:${record.accountId}:${record.direction}`}>
          <td>{Number.isNaN(date.getTime())?'—':date.toLocaleString(i18n.language)}</td><td>{names.get(record.accountId)??accountIdToCc58(record.accountId)}</td>
          <td>{income?t("收入"):t("支出")}</td><td>{income?'+':'-'}{formatFen(record.amountFen)} {t("元")}</td>
          <td>{formatFen(record.feeFen)} {t("元")}</td><td>{t(stateLabel[record.state]??"未知")}</td>
        </tr>;
      })}</tbody></table>}
      {loading&&<p role="status">{t("读取中…")}</p>}
      {!loading&&!error&&records.length===0&&cursor===null&&<p className="no-data">{t("暂无交易记录")}</p>}
    </div>
    <nav className="transaction-history-pagination" aria-label={t("交易记录分页")}>
      <button className="wallet-manage-btn" disabled={loading||currentPage===0} onClick={()=>setPageIndex(0)}><InstitutionArrow direction="left"/>{t("首页")}</button>
      <button className="wallet-manage-btn" disabled={loading||currentPage===0} onClick={()=>setPageIndex(currentPage-1)}><InstitutionArrow direction="left"/>{t("上一页")}</button>
      <button className="wallet-manage-btn" disabled={loading||currentPage+1>=pageCount} onClick={()=>setPageIndex(currentPage+1)}>{t("下一页")}<InstitutionArrow direction="right"/></button>
      <span>{t("第")}{pageCount?currentPage+1:0}{t("页 / 全部")}{pageCount}{t("页")}</span>
    </nav>
  </section>;
}
