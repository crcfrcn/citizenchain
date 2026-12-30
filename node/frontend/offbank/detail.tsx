import {WindowNotice} from '../desktop/help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示清算行机构详情和对应账户操作入口。

import { IdentityCidText } from '../client/cid';
import { accountIdToCc58 } from "../client/cc58";
import { formatBalance } from "../client/format";
import { sanitizeError } from "../client/tauri";
import { offbankApi, waitOffbank, OffbankFailure, type Result, type ExitSnapshot } from "./api";
import type { OffbankNodeOnChainInfo } from "./types";
import { onAppApi } from "../control/api";
import { institutionReadApi } from "../institution/api";
import type { InstitutionDetail } from "../institution/types";
import { useDesktopReads } from '../institution/council';
import { FIRST_PROPOSAL_CURSOR, isAnnouncementExpired, nextProposalStart, requireCompleteProposalPage, type ProposalListItem } from '../proposal/types';

// 已登记节点直接展示机构详情；节点端点配置和人员名单各有独立入口。

import { useEffect, useRef, useState } from 'react';
import { OffbankUnregisterPage, validOffbankPort } from './node';
import { rolesApi } from '../institution/roles';
import {roleSigners, canPropose, type RoleSigner} from '../institution/assignments';
import type {VoteSignRequestResult} from '../client/signing';
import {CitizenSignatureModal} from '../desktop/signing';
import {signatureSecondsRemaining} from '../client/qr';

type Props = {
  cidNumber: string;
  onBack: () => void;
  onOpenOtherAccounts: (detail: InstitutionDetail) => void;
  onOpenAssignments: (detail: InstitutionDetail) => void;
  onSettings: () => void;
};

const PROPOSAL_PAGE_SIZE = 10;

export function OffbankInstitutionDetailPage({
  cidNumber,
  onBack,
  onOpenOtherAccounts,
  onOpenAssignments,
  onSettings,
}: Props) {
  useTranslation();
  const [detail, setDetail] = useState<InstitutionDetail | null>(null);
  const [nodeInfo, setNodeInfo] = useState<OffbankNodeOnChainInfo | null>(null);
  const {height} = useDesktopReads();
  const [proposals, setProposals] = useState<{cidNumber: string; items: ProposalListItem[]; cursor: string | null} | null>(null);
  const [proposalError, setProposalError] = useState<string | null>(null);
  const [proposalLoading, setProposalLoading] = useState(false);
  const proposalGeneration = useRef(0);
  const page = proposals?.cidNumber === cidNumber ? proposals : null;
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    Promise.all([
      institutionReadApi.fetchInstitutionDetail(cidNumber),
      offbankApi.queryOffbankNodeInfo(cidNumber),
    ])
      .then(([d, n]) => {
        if (cancelled) return;
        setDetail(d);
        setNodeInfo(n);
      })
      .catch((e) => {
        if (!cancelled) setError(sanitizeError(e));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [cidNumber]);

  // 提案刷新独立于账户详情，链上暂时不可读时保留最后一页并重试。
  useEffect(() => {
    const generation = ++proposalGeneration.current;
    let retry: ReturnType<typeof setTimeout> | undefined;
    const refresh = async () => {
      setProposalLoading(true);
      try {
        const result = await institutionReadApi.fetchInstitutionProposals(
          cidNumber, FIRST_PROPOSAL_CURSOR, PROPOSAL_PAGE_SIZE,
        ).then(requireCompleteProposalPage);
        if (generation !== proposalGeneration.current) return;
        setProposals({cidNumber, items: result.items, cursor: result.hasMore ? nextProposalStart(result) : null});
        setProposalError(null);
      } catch (e) {
        if (generation !== proposalGeneration.current) return;
        setProposalError(sanitizeError(e));
        retry = setTimeout(refresh, 5000);
      } finally {
        if (generation === proposalGeneration.current) setProposalLoading(false);
      }
    };
    void refresh();
    return () => { ++proposalGeneration.current; clearTimeout(retry); };
  }, [cidNumber, height]);

  const loadMoreProposals = async () => {
    if (!page?.cursor || proposalLoading) return;
    const generation = proposalGeneration.current;
    setProposalLoading(true);
    try {
      const result = await institutionReadApi.fetchInstitutionProposals(cidNumber, page.cursor, PROPOSAL_PAGE_SIZE)
        .then(requireCompleteProposalPage);
      if (generation !== proposalGeneration.current) return;
      setProposals({cidNumber, items: [...page.items, ...result.items], cursor: result.hasMore ? nextProposalStart(result) : null});
      setProposalError(null);
    } catch (e) {
      if (generation === proposalGeneration.current) setProposalError(sanitizeError(e));
    } finally {
      if (generation === proposalGeneration.current) setProposalLoading(false);
    }
  };

  const visibleProposals = (page?.items ?? []).filter(item => !isAnnouncementExpired(item.announcementEnd, height));

  if (loading) {
    return (
      <>
        <button className="back-button" onClick={onBack}>{t("← 返回")}</button>
        <p>{t("加载中…")}</p>
      </>
    );
  }

  if (error) {
    return (
      <>
        <button className="back-button" onClick={onBack}>{t("← 返回")}</button>
        <WindowNotice>{t(error ?? '')}</WindowNotice>
      </>
    );
  }

  if (!detail) {
    return (
      <>
        <button className="back-button" onClick={onBack}>{t("← 返回")}</button>
        <p className="no-data">{t("未找到机构详情")}</p>
      </>
    );
  }

  return (
    <div className="institution-overview">
      <header className="institution-overview-header">
        <div className="institution-overview-heading">
          <h2>{detail.fullName}</h2>
          <div className="offbank-overview-actions">
            <button type="button" className="institution-overview-role-button" onClick={()=>onOpenAssignments(detail)}>管理<span aria-hidden="true">›</span></button>
            <button type="button" className="institution-overview-role-button" onClick={onSettings}>设置<span aria-hidden="true">›</span></button>
          </div>
        </div>
        <p className="institution-overview-cid">身份CID号 <IdentityCidText value={detail.cidNumber}/></p>
      </header>

      <section className="institution-overview-accounts">
        <div className="institution-overview-account-heading"><h3>账户列表</h3></div>
        <table className="institution-overview-account-table">
          <thead><tr><th scope="col">账户名称</th><th scope="col">账户地址</th><th scope="col">余额（元）</th></tr></thead>
          <tbody>
            <tr><th scope="row">主账户</th><td><code>{accountIdToCc58(detail.mainAccountInfo.accountId)}</code></td>
              <td>{formatBalance(detail.mainAccountInfo.balanceFen).replace(/ 元$/, '')}</td></tr>
            {detail.payAccountInfo&&<tr><th scope="row">公民付账户</th><td><code>{accountIdToCc58(detail.payAccountInfo.accountId)}</code></td>
              <td>{formatBalance(detail.payAccountInfo.balanceFen).replace(/ 元$/, '')}</td></tr>}
          </tbody>
        </table>
      </section>

      {/* 其他账户列表(折叠卡片入口) / List of other accounts (folding card entrance) */}
      <div className="institution-info-section">
        <div
          className="metric-card institution-entry-card"
          role="button"
          tabIndex={0}
          onClick={() => onOpenOtherAccounts(detail)}
          onKeyDown={(e) => e.key === 'Enter' && onOpenOtherAccounts(detail)}
        >
          <div className="institution-entry-left">
            <div className="institution-entry-title">
              {t("其他账户列表（")}{detail.otherAccounts.length} {t("个）")}</div>
          </div>
          <span className="institution-entry-arrow">→</span>
        </div>
      </div>

      {nodeInfo && <OffbankManagement detail={detail} node={nodeInfo} onBack={onBack}/>}
      {/* 与机构治理页面共用最终块提案查询。 */}
      <div className="institution-info-section">
        <h3>
          {t("提案列表")}{visibleProposals.length > 0 ? `（${visibleProposals.length}${page?.cursor ? '+' : ''}）` : ''}
        </h3>
        {visibleProposals.length === 0 ? (
          <p className="no-data">{t("暂无提案")}</p>
        ) : (
          <div className="proposal-list">
            {visibleProposals.map((item) => (
              <div key={item.proposalId} className="proposal-card">
                <div className="proposal-card-header">
                  <span className="proposal-id">{item.displayId}</span>
                  <span className="proposal-status">{t(item.statusLabel)}</span>
                </div>
                <div className="proposal-card-body">
                  <span className="proposal-tag">{t(item.kindLabel)}</span>
                  <div className="proposal-summary">{item.summary}</div>
                </div>
              </div>
            ))}
          </div>
        )}
        {proposalError && <WindowNotice>{t("提案列表刷新失败：")}{proposalError}</WindowNotice>}
        {page?.cursor && (
          <button className="load-more-button" disabled={proposalLoading} onClick={loadMoreProposals}>
            {t(proposalLoading ? '加载中…' : '加载更多')}
          </button>
        )}
      </div>
    </div>
  );
}

// 桌面只管理登记和端点。注销前读取本行快照，经营操作统一在浏览器工作台执行。
export function OffbankManagement({detail,node,onBack,endpointOnly=false}:{detail:InstitutionDetail;node:OffbankNodeOnChainInfo;onBack:()=>void;endpointOnly?:boolean}){
  const cid=detail.cidNumber;
  const [members,setMembers]=useState<RoleSigner[]>([]);
  const [exit,setExit]=useState<ExitSnapshot|null>(null);
  const [domain,setDomain]=useState(node.rpcDomain),[port,setPort]=useState(String(node.rpcPort));
  const [operator,setOperator]=useState('');
  const [pending,setPending]=useState<{qr:VoteSignRequestResult;actor:RoleSigner}|null>(null);
  const [seconds,setSeconds]=useState(0);
  const [busy,setBusy]=useState(false),[error,setError]=useState(''),[result,setResult]=useState('');
  const managers=members.filter(m=>m.roleCode==='LR'||m.roleCode==='SYSTEM_ADINISTRATOR');
  const operators=members.filter(m=>canPropose(m,'offbank',51));
  const updater=operators.find(m=>m.accountId+':'+m.roleCode===operator);
  type Tracking={hash:string;cursor:number;states:Result['state'][]};
  const [tracking,setTracking]=useState<Tracking|null>(null);
  const locked=busy||!!pending||!!tracking;
  useEffect(()=>{
    let live=true;
    rolesApi.getRoleAccess(cid,{cidNumber:cid}).then(access=>{
      if(!live)return;
      const list=roleSigners(detail.roles,access);
      setMembers(list);
      const first=list.find(m=>canPropose(m,'offbank',51));
      if(first)setOperator(first.accountId+':'+first.roleCode);
    }).catch(e=>{if(live)setError(sanitizeError(e));});
    return ()=>{live=false;};
  },[cid,detail]);
  useEffect(()=>{
    if(!pending)return;
    const timer=setInterval(()=>{
      const remaining=signatureSecondsRemaining(pending.qr.requestJson);
      setSeconds(remaining);
      if(remaining<=0){setPending(null);setError('签名请求已过期');}
    },1000);
    return ()=>clearInterval(timer);
  },[pending]);
  async function run(op:()=>Promise<void>){
    if(busy)return;
    setBusy(true);setError('');
    try{await op();}catch(e){setError(sanitizeError(e));}finally{setBusy(false);}
  }
  function scan(actor:RoleSigner,qr:VoteSignRequestResult){
    setSeconds(signatureSecondsRemaining(qr.requestJson));setPending({actor,qr});
  }
  async function update(){
    if(!updater)return;
    if(!validOffbankPort(Number(port)))throw Error('HTTPS 端口必须是 443 或 1024–65535');
    const check=await offbankApi.testOffbankEndpointConnectivity(domain,Number(port),node.peerId,cid);
    if(!check.allOk)throw Error('端点自测未通过');
    scan(updater,await offbankApi.buildUpdateOffbankEndpointRequest(updater.accountId,cid,updater.roleCode,domain,Number(port)));
  }
  async function submit(response:string){
    if(!pending)return;
    const {actor,qr}=pending;
    setPending(null);
    const {cursor}=await offbankApi.result(null,0);
    const reply=await offbankApi.submitUpdateOffbankEndpoint(qr.requestId,actor.accountId,qr.expectedPayloadHash,
        cid,actor.roleCode,domain,Number(port),qr.signNonce,qr.signBlockNumber,response);
    setResult('等待最终确认 '+reply.txHash);
    const request:Tracking={hash:reply.txHash,cursor,states:['updated']};
    setTracking(request);
    await confirm(request);
  }
  async function confirm(request:Tracking){
    await waitOffbank(request.hash,request.cursor,request.states).catch(e=>{
      if(e instanceof OffbankFailure){setTracking(null);setResult('');}
      throw e;
    });
    setTracking(null);
    setResult('已更新端点 '+request.hash);
  }
  async function beginExit(){
    const snapshot = await offbankApi.exitSnapshot(cid);
    if(snapshot.count!=='0'||snapshot.liability!=='0')throw Error('仍有开户或用户负债，不能注销');
    setExit(snapshot);
  }
  if(exit)return <OffbankUnregisterPage cidNumber={cid} fullName={detail.fullName} exit={exit}
    onBack={()=>setExit(null)} onSuccess={onBack}/>;
  return <section className="institution-info-section">
    {!endpointOnly&&<h3>清算行操作</h3>}
    {error&&<WindowNotice>{error}</WindowNotice>}
    {result&&<WindowNotice tone="info">{result}</WindowNotice>}
    {tracking&&!busy&&<button onClick={()=>run(()=>confirm(tracking))}>查询原交易</button>}
    <fieldset disabled={locked}>
      {!endpointOnly&&<button onClick={()=>run(()=>onAppApi.open("offbank"))}>打开经营工作台</button>}
      {endpointOnly&&updater&&<>
        <h3>更新节点</h3>
        <select value={operator} onChange={e=>setOperator(e.target.value)}>{operators.map(m=>
          <option key={m.accountId+m.roleCode} value={m.accountId+':'+m.roleCode}>{m.roleName} {accountIdToCc58(m.accountId)}</option>)}</select>
        <div className="offbank-registration-grid offbank-registration-endpoint">
          <label><span>域名</span><input value={domain} onChange={e=>setDomain(e.target.value)}/></label>
          <label><span>端口</span><input inputMode="numeric" value={port} onChange={e=>setPort(e.target.value)}/></label>
        </div>
        <button onClick={()=>run(update)}>自测并签署更新</button>
      </>}
      {!endpointOnly&&managers.length>0&&<button onClick={()=>run(beginExit)}>{t('reviewDeregisterOffbank')}</button>}
      </fieldset>
    <CitizenSignatureModal open={!!pending} title="更新节点" qrValue={pending?.qr.requestJson??''}
      countdownSeconds={seconds} onScan={v=>run(()=>submit(v))} onScanError={e=>{setError(sanitizeError(e));setPending(null);}} onCancel={()=>setPending(null)}/>
  </section>;
}
