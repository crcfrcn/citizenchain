import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示清算行机构详情和对应账户操作入口。

import { IdentityCidText } from '../client/identityCid';
import { accountIdToCc58 } from "../client/cc58";
import { formatBalance } from "../client/format";
import { sanitizeError } from "../client/tauri";
import { offbankApi, waitOffbank, OffbankFailure, type Result, type ExitSnapshot } from "../offbank/api";
import type { OffbankNodeOnChainInfo } from "../offbank/types";
import { onAppApi } from "../control/api";
import { institutionReadApi } from "./api";
import type { InstitutionDetail, InstitutionProposalItem } from "./types";

// 清算行机构详情页(链上 PublicEntity/PrivateEntity::Institutions[cid_number] 已存在时展示)。
//
// 风格参考 governance/InstitutionDetailPage 的卡片栅格 + 折叠子页入口, / Style reference card grid of governance/InstitutionDetailPage + folding subpage entrance,
// 数据源全部走链上 PublicEntity/PrivateEntity,通过 institutionReadApi.fetchInstitutionDetail 获取。 / All data sources go to PublicEntity/PrivateEntity on the chain and obtain them through institutionReadApi.fetchInstitutionDetail.
//
// 顶部按钮根据本机是否已声明清算行节点切换:
//   - 未声明 → "声明本机为清算行节点" → declare-node
//   - 已声明 → 内联展示节点对外端点信息 / - Declared → Inline display node external endpoint information

import { useEffect, useState } from 'react';
import { OffbankDeclareNodePage, OffbankHttps, validOffbankPort } from '../offbank/node-register';
import { rolesApi } from './roles';
import {roleSigners, canPropose, type RoleSigner} from './assignments';
import type {VoteSignRequestResult} from '../client/signing';
import {CitizenSignatureModal} from '../desktop/signing';
import {signatureSecondsRemaining} from '../client/citizenQr';

type Props = {
  cidNumber: string;
  onBack: () => void;
  onOpenOtherAccounts: (detail: InstitutionDetail) => void;
  onOpenAssignments: (detail: InstitutionDetail) => void;
  onDeclareNode: (cidNumber: string, fullName: string) => void;
};

const PROPOSAL_PAGE_SIZE = 10;

export function OffbankInstitutionDetailPage({
  cidNumber,
  onBack,
  onOpenOtherAccounts,
  onOpenAssignments,
  onDeclareNode,
}: Props) {
  useTranslation();
  const [detail, setDetail] = useState<InstitutionDetail | null>(null);
  const [nodeInfo, setNodeInfo] = useState<OffbankNodeOnChainInfo | null>(null);
  const [proposals, setProposals] = useState<InstitutionProposalItem[]>([]);
  const [proposalHasMore, setProposalHasMore] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    Promise.all([
      institutionReadApi.fetchInstitutionDetail(cidNumber),
      offbankApi.queryOffbankNodeInfo(cidNumber),
      institutionReadApi
        .fetchInstitutionProposals(cidNumber, '0', PROPOSAL_PAGE_SIZE)
        .catch(() => ({ items: [], hasMore: false })),
    ])
      .then(([d, n, page]) => {
        if (cancelled) return;
        setDetail(d);
        setNodeInfo(n);
        setProposals(page.items);
        setProposalHasMore(page.hasMore);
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
    <>
      <button className="back-button" onClick={onBack}>{t("← 返回")}</button>

      <div className="institution-title-row">
        <h2>{detail.fullName}</h2>
        {!nodeInfo && (
          <button
            className="primary-button"
            style={{ marginLeft: 'auto' }}
            onClick={() => onDeclareNode(cidNumber, detail.fullName)}
          >
            {t("声明本机为清算行节点 →")}</button>
        )}
      </div>

      {/* 已声明节点的对外端点信息(只读展示) / External endpoint information of the declared node (read-only display) */}
      {nodeInfo && (
        <div className="node-info-panel metric-card">
          <h3>{t("已登记清算行节点")}</h3>
          <dl>
            <dt>PeerId</dt>
            <dd><code>{nodeInfo.peerId}</code></dd>
            <dt>{t("RPC 端点")}</dt>
            <dd>https://{nodeInfo.rpcDomain}{nodeInfo.rpcPort === 443 ? "" : `:${nodeInfo.rpcPort}`}</dd>
            <dt>{t("注册区块")}</dt>
            <dd>#{nodeInfo.registeredAt}</dd>
            <dt>{t("声明账户")}</dt>
            <dd><code>{accountIdToCc58(nodeInfo.registrarAccountId)}</code></dd>
          </dl>
          <OffbankHttps key={cidNumber} cid={cidNumber} domain={nodeInfo.rpcDomain} port={nodeInfo.rpcPort}/>
        </div>
      )}

      {/* 机构信息卡片栅格 / Institutional information card grid */}
      <div className="institution-detail-grid">
        <div className="metric-card">
          <div className="metric-label">
            {t("身份CID号 ")}<code className="metric-label-id"><IdentityCidText value={detail.cidNumber} /></code>
          </div>
          <div className="metric-value"><IdentityCidText value={detail.cidNumber} /></div>
        </div>

        <div className="metric-card">
          <div className="metric-label">
            {t("主账户 ")}<code className="metric-label-id">{accountIdToCc58(detail.mainAccountInfo.accountId)}</code>
          </div>
          <div className="metric-value">{formatBalance(detail.mainAccountInfo.balanceFen)}</div>
        </div>

        <div className="metric-card">
          <div className="metric-label">{t("内部投票阈值")}</div>
          <div className="metric-value">
            {detail.threshold} {t("票")}</div>
        </div>

        {detail.payAccountInfo && <div className="metric-card">
          <div className="metric-label">
            {t("公民付账户 ")}<code className="metric-label-id">{accountIdToCc58(detail.payAccountInfo.accountId)}</code>
          </div>
          <div className="metric-value">{formatBalance(detail.payAccountInfo.balanceFen)}</div>
        </div>}
      </div>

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

      {/* 岗位任职(折叠卡片入口) / Position (folding card entrance) */}
      <div className="institution-info-section">
        <div
          className="metric-card institution-entry-card"
          role="button"
          tabIndex={0}
          onClick={() => onOpenAssignments(detail)}
          onKeyDown={(e) => e.key === 'Enter' && onOpenAssignments(detail)}
        >
          <div className="institution-entry-left">
            <div className="institution-entry-title">
              {t("岗位任职（")}{detail.roles.length} {t("岗）")}</div>
          </div>
          <span className="institution-entry-arrow">→</span>
        </div>
      </div>

      {nodeInfo && <OffbankManagement detail={detail} node={nodeInfo} onBack={onBack}/>}
      {/* 提案列表(分页占位,full scan 留 follow-up) / List of proposals (paging, full scan follow-up) */}
      <div className="institution-info-section">
        <h3>
          {t("提案列表")}{proposals.length > 0 ? `（${proposals.length}${proposalHasMore ? '+' : ''}）` : ''}
        </h3>
        {proposals.length === 0 ? (
          <p className="no-data">{t("暂无提案")}</p>
        ) : (
          <div className="proposal-list">
            {proposals.map((item) => (
              <div key={item.proposalId} className="proposal-card">
                <div className="proposal-card-header">
                  <span className="proposal-id">#{item.proposalId}</span>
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
      </div>
    </>
  );
}

// 桌面只管理登记和端点。注销前读取本行快照，经营操作统一在浏览器工作台执行。
function OffbankManagement({detail,node,onBack}:{detail:InstitutionDetail;node:OffbankNodeOnChainInfo;onBack:()=>void}){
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
  if(exit)return <OffbankDeclareNodePage cidNumber={cid} fullName={detail.fullName} exit={exit}
    onBack={()=>setExit(null)} onSuccess={onBack}/>;
  return <section className="institution-info-section">
    <h3>清算行管理</h3>
    {error&&<WindowNotice>{error}</WindowNotice>}
    {result&&<WindowNotice tone="info">{result}</WindowNotice>}
    {tracking&&!busy&&<button onClick={()=>run(()=>confirm(tracking))}>查询原交易</button>}
    <fieldset disabled={locked}>
      <button onClick={()=>run(()=>onAppApi.open("offbank"))}>打开经营工作台</button>
      {updater&&<>
        <h3>更新节点</h3>
        <select value={operator} onChange={e=>setOperator(e.target.value)}>{operators.map(m=>
          <option key={m.accountId+m.roleCode} value={m.accountId+':'+m.roleCode}>{m.roleName} {accountIdToCc58(m.accountId)}</option>)}</select>
        <input aria-label="域名" value={domain} onChange={e=>setDomain(e.target.value)}/>
        <input aria-label="端口" type="number" min={443} max={65535} value={port} onChange={e=>setPort(e.target.value)}/>
        <button onClick={()=>run(update)}>自测并签署更新</button>
      </>}
      {managers.length>0&&<button onClick={()=>run(beginExit)}>注销清算行</button>}
      </fieldset>
    <CitizenSignatureModal open={!!pending} title="更新节点" qrValue={pending?.qr.requestJson??''}
      countdownSeconds={seconds} onScan={v=>run(()=>submit(v))} onScanError={e=>{setError(sanitizeError(e));setPending(null);}} onCancel={()=>setPending(null)}/>
  </section>;
}
