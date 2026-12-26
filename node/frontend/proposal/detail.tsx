import {WindowNotice} from '../desktop/help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示提案详情、阶段和计票，提供当前用户可用的投票入口。 / Display the details, stages and vote count of the proposal, and provide the voting entrance available to current users.

import { proposalApi } from './api';
import { sanitizeError } from "../client/tauri";
import { accountIdToCc58 } from "../client/cc58";
import { formatBalance } from '../client/format';
import { IdentityCidText } from '../client/cid';
import { rolesApi } from '../institution/roles';
import type { InstitutionRolesState } from '../institution/assignments';
import { MultisigTransferProposalDetailSection } from "../multisig/detail";
import { isAnnouncementExpired, type ProposalFullInfo, type FrozenVoteBinding } from "./types";
import { useDesktopReads, type RoleSigner } from "../institution/council";
import { VoteSigningFlow, readPendingFrozenVote, clearPendingFrozenVote } from "./signing";
// 提案详情页：提案元数据 + 业务详情模块挂载 + 投票进度 + 冻结人员投票状态列表。 / Proposal details page: proposal metadata + business details module mounting + voting progress + frozen personnel voting status list.
// 投票资格来自原提案；现任人员不继承旧票。 / The voting qualification comes from the original proposal; the current personnel will not inherit the old votes.
import { useEffect, useState, useCallback, useRef } from 'react';
import '../institution/styles.css';

type Props = {
  proposalId: string;
  roleSigners: RoleSigner[];
  cidNumber?: string;
  onBack: () => void;
};

// 不从当前任职目录重算历史投票人。 / Do not recount historical voters from the current service directory.
export function ProposalDetailPage({ proposalId, roleSigners: externalSigners, cidNumber: externalCidNumber, onBack }: Props) {
  useTranslation();
  const {height} = useDesktopReads();
  const [info, setInfo] = useState<ProposalFullInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [votingTicket, setVotingTicket] = useState<FrozenVoteBinding | null>(null);
  const [displayMeta, setDisplayMeta] = useState<import('./types').ProposalDisplayMeta | null>(null);
  const epoch = useRef(0);
  const requestNumber = useRef(0);
  const latestResponse = useRef(0);
  const previousChain = useRef<string | null>(null);
  const signersKey = JSON.stringify(externalSigners.map(s => [s.personCid, s.roleCode, s.accountId]).sort());
  const displayCid = externalCidNumber ?? info?.meta.actorCidNumber ?? info?.meta.subjectCidNumbers[0];
  const displayRoles = info?.frozenVoteView?.roles.filter(role => role.cidNumber === displayCid) ?? [];
  const displayKey = JSON.stringify([proposalId, displayCid, info?.frozenVoteView?.genesisHash,
    displayRoles.map(role => [role.roleCode, role.historicalWallets, role.voters.map(voter => [voter.personCid, voter.accountId])])]);
  const [cardData, setCardData] = useState<{key:string; roles:InstitutionRolesState|null; balances:Record<string,string|null>; error:string|null}>({key:'', roles:null, balances:{}, error:null});
  // 现行任职只补齐同一人员的卡片资料；卡片数量、投票资格和状态仍只取原票据。 / The current position only completes the card information of the same person; the number of cards, voting qualifications and status are still only taken from the original ticket.
  useEffect(() => {
    let active = true;
    const currentRoles = displayRoles.filter(role => !role.historicalWallets);
    if (!displayCid || !currentRoles.some(role => role.voters.length)) return () => { active = false; };
    const accounts = [...new Set(currentRoles.flatMap(role => role.voters.flatMap(voter => voter.accountId ? [voter.accountId] : [])))];
    void Promise.allSettled([
      rolesApi.getInstitutionRoles({cidNumber:displayCid}),
      accounts.length ? rolesApi.getAccountBalances(accounts) : Promise.resolve({}),
    ]).then(([roles, balances]) => {
      if (!active) return;
      const validRoles = roles.status === 'fulfilled' && roles.value?.cidNumber === displayCid ? roles.value : null;
      const errors = [roles.status === 'rejected' ? '人员资料读取失败' : roles.value && !validRoles ? '人员资料机构不一致' : null,
        balances.status === 'rejected' ? '账户余额读取失败' : null].filter(Boolean);
      setCardData({key:displayKey, roles:validRoles, balances:balances.status==='fulfilled'?balances.value:{}, error:errors.join('；')||null});
    });
    return () => { active = false; };
  }, [displayKey]);
  const refreshData = useCallback(async () => {
    const token = epoch.current;
    const request = ++requestNumber.current;
    const isCurrent = () => token === epoch.current && request >= latestResponse.current;
    try {
      const data = await proposalApi.getProposalDetail(proposalId);
      if (!isCurrent()) return;
      latestResponse.current = request;
      const chain = data.frozenVoteView?.genesisHash ?? null;
      if (previousChain.current !== chain) setVotingTicket(null);
      previousChain.current = chain;
      setInfo(data); setError(null);
      // 只在原票据明确记录同一选择时清理待确认签名。 / Only clear the signature to be confirmed when the original bill clearly records the same choice.
      for (const role of data.frozenVoteView?.roles ?? []) for (const voter of role.voters) {
        if (!voter.personCid || !voter.accountId || voter.voteError || voter.vote == null) continue;
        const binding = { genesisHash: data.frozenVoteView!.genesisHash, proposalId,
          cidNumber: role.cidNumber, roleCode: role.roleCode, accountId: voter.accountId, personCid:voter.personCid! };
        const pending = readPendingFrozenVote(binding);
        if (pending?.approve === voter.vote) clearPendingFrozenVote(binding);
      }
    } catch (e) {
      if (isCurrent()) {
        latestResponse.current = request;
        const message = sanitizeError(e);
        if (message === '提案公告期已结束' || /^提案 \d+ 不存在$/.test(message)) {
          setInfo(null);
          setVotingTicket(null);
          setDisplayMeta(null);
        }
        setError(message);
      }
    }
    finally { if (isCurrent()) setLoading(false); }
  }, [proposalId]);
  useEffect(() => {
    const token = ++epoch.current;
    setLoading(true); setInfo(null); setError(null); setVotingTicket(null); setDisplayMeta(null);
    void refreshData();
    void proposalApi.getProposalDisplay(proposalId).then(d => {
      if (token === epoch.current) setDisplayMeta(d);
    }).catch(() => {});
    const timer = setInterval(() => { void refreshData(); }, 5000);
    return () => { ++epoch.current; clearInterval(timer); };
  }, [proposalId, externalCidNumber, signersKey, refreshData]);
  const handleVoteSuccess = useCallback(() => { setVotingTicket(null); void refreshData(); }, [refreshData]);
  if (loading) {
    return <div className="governance-section"><p>{t("加载提案详情…")}</p></div>;
  }
  const expired = isAnnouncementExpired(info?.announcementEnd, height);
  if (expired || (error && !info)) {
    return (
      <div className="governance-section">
        <button className="back-button" onClick={onBack}>{t("← 返回")}</button>
        <WindowNotice>{t(expired ? "提案公告期已结束" : error ?? '')}</WindowNotice>
      </div>
    );
  }
  if (!info) return null;

  const { meta } = info;
  const displayId = formatProposalId(meta.proposalId, displayMeta);

  // 分类、展示号和机构名称共用同一标题，随业务详情进入卡片。 / The classification, display number and institution name share the same title, and enter the card with the business details.
  const heading = (
    <div className="proposal-detail-heading">
      <h3>
        <span>{t(kindLabel(meta.kind) ?? '')}</span>
        <span className="proposal-detail-number">{displayId}</span>
      </h3>
      {info.fullName && (
        <p className="proposal-institution-name">{info.fullName}</p>
      )}
      {info.announcementEnd != null && <p>{t("公告截止区块")} {info.announcementEnd}</p>}
    </div>
  );

  return (
    <div className="governance-section proposal-detail-page">
      <header className="proposal-detail-toolbar">
        <button className="back-button" onClick={onBack}>{t("← 返回")}</button>
        <span className="proposal-detail-status" data-status={meta.status}>
          {t(statusLabel(meta.status))}
        </span>
      </header>

      {error && <WindowNotice>{t("读取失败：")}{t(error ?? '')}</WindowNotice>}
      {votingTicket && (
        <VoteSigningFlow key={JSON.stringify(votingTicket)}
          proposalId={meta.proposalId} proposalKind={meta.kind}
          roleSigners={[{...votingTicket,roleName:votingTicket.roleCode,permissions:[]}]}
          frozenTicket={votingTicket} cidNumber={votingTicket.cidNumber}
          onClose={() => setVotingTicket(null)} onSuccess={handleVoteSuccess}
        />
      )}

      <MultisigTransferProposalDetailSection info={info} heading={heading} />
      {!info.transferDetail && !info.safetyFundDetail && !info.runtimeUpgradeDetail && (
        <div className="institution-info-section">{heading}</div>
      )}

      {/* 协议升级提案详情 / Details of the agreement escalation proposal */}
      {info.runtimeUpgradeDetail && (
        <div className="institution-info-section">
          {heading}
          <div className="proposal-detail-table">
            <div className="detail-row">
              <span className="detail-label">{t("原因")}</span>
              <span className="detail-value">{info.runtimeUpgradeDetail.reason}</span>
            </div>
            <div className="detail-row">
              <span className="detail-label">{t("代码哈希")}</span>
              <code className="detail-value">0x{info.runtimeUpgradeDetail.codeHashHex}</code>
            </div>
            <div className="detail-row">
              <span className="detail-label">{t("提案人")}</span>
              <code className="detail-value">{accountIdToCc58(info.runtimeUpgradeDetail.proposerAccountId)}</code>
            </div>
          </div>
        </div>
      )}

      {/* 投票进度 / Voting progress */}
      <div className="institution-info-section">
        <div className="proposal-detail-tally-heading">
          <h3>{t("投票进度")}</h3>
          {meta.kind === 1 && <span>{t("当前阶段：")}{t(stageLabel(meta.stage))}</span>}
        </div>
        {info.internalTally && (
          <VoteTallyBar title={t("内部投票")} yes={info.internalTally.yes} no={info.internalTally.no} />
        )}
        {info.jointTally && (
          <VoteTallyBar title={t("联合投票")} yes={info.jointTally.yes} no={info.jointTally.no} threshold={105} />
        )}
        {info.referendumTally && (
          <VoteTallyBar title={t("公民投票")} yes={info.referendumTally.yes} no={info.referendumTally.no} />
        )}
        {!info.internalTally && !info.jointTally && !info.referendumTally && (
          <p className="no-data">{t("暂无投票数据")}</p>
        )}
      </div>

      {/* 同钱包跨岗位分别显示，状态只取原票据。 / The same wallet is displayed separately across posts, and the status only takes the original bill. */}
      {info.frozenVoteView && (() => {
        const view = info.frozenVoteView;
        const cid = externalCidNumber ?? meta.actorCidNumber ?? meta.subjectCidNumbers[0];
        const roles = view.roles.filter(role => role.cidNumber === cid);
        const memberCount = new Set(roles.flatMap(role => role.voters.map(voter => voter.personCid ?? voter.accountId).filter(Boolean))).size;
        return <div className="institution-info-section">
          <h3>{t("管理员投票状态（")}{memberCount} {t("人）")}</h3>
          {view.scopeError && <WindowNotice>{t(view.scopeError ?? '')}</WindowNotice>}
          {cardData.key === displayKey && cardData.error && <WindowNotice>{t(cardData.error)}</WindowNotice>}
          {roles.filter(role => role.error && !role.voters.length).map(role => <WindowNotice key={role.roleCode}>{t(role.error ?? '')}</WindowNotice>)}
          {!roles.length && <WindowNotice>{t("原提案中没有该机构的冻结票据")}</WindowNotice>}
          <div className="institution-row-grid proposal-detail-vote-grid">
            {roles.flatMap((role,roleIndex) => role.voters.map((voter,voterIndex) => {
                const binding: FrozenVoteBinding | null = !voter.personCid||!voter.accountId ? null : {
                  genesisHash: view.genesisHash, proposalId, cidNumber: role.cidNumber,
                  roleCode: role.roleCode, accountId: voter.accountId, personCid:voter.personCid!,
                };
                let pending: ReturnType<typeof readPendingFrozenVote> = null;
                let pendingError = '';
                try { pending = binding ? readPendingFrozenVote(binding) : null; } catch (e) { pendingError = sanitizeError(e); }
                const canVote = !pendingError && !error && !view.scopeError && !role.error && !voter.voteError && binding && voter.vote == null &&
                  view.status === 0 && ((view.kind === 0 && view.stage === 0) || (view.kind === 1 && view.stage === 1)) &&
                  BigInt(view.blockNumber) <= BigInt(view.endBlock);
                const profileRole = !role.historicalWallets && cardData.key === displayKey ? cardData.roles?.roles.find(item => item.roleCode === role.roleCode) : null;
                const person = voter.personCid ? profileRole?.assignments.find(item => item.personCid === voter.personCid && item.accountId === voter.accountId) : null;
                const name = person ? `${person.familyName}${person.givenName}`.trim() || '未填写' : role.historicalWallets ? t('历史钱包') : '未填写';
                const roleName = profileRole?.roleName ?? (role.roleCode === 'COMMITTEE_MEMBER' ? '委员' : role.roleCode === 'DIRECTOR' ? '董事' : '岗位未记录');
                const day = (value:number) => {
                  if (!value) return '';
                  const date = new Date(value*86400000);
                  return `${date.getUTCFullYear()}/${String(date.getUTCMonth()+1).padStart(2,'0')}/${String(date.getUTCDate()).padStart(2,'0')}`;
                };
                const term = !person ? '—' : !profileRole?.termRequired ? '无固定任期' : person.termStart || person.termEnd ? `${day(person.termStart)||'—'}-${day(person.termEnd)||'—'}` : '待写入';
                const balance = !role.historicalWallets && cardData.key === displayKey && voter.accountId ? cardData.balances[voter.accountId] : null;
                const index = roles.slice(0,roleIndex).reduce((count,item)=>count+item.voters.length,0)+voterIndex+1;
                return <div className={`metric-card institution-assignment-card institution-assignment-compact-vote ${voter.vote===true?'admin-card-voted-yes':voter.vote===false?'admin-card-voted-no':''}`} key={`${role.cidNumber}:${role.roleCode}:${voter.personCid??voter.accountId??voterIndex}`}>
                  <div className="institution-assignment-top">
                    <span className="admin-card-index">{index}</span>
                    <div className="institution-assignment-person"><span className="institution-assignment-role">{roleName}</span><span className="institution-assignment-dot" aria-hidden="true"/><span className="institution-assignment-name">{name}</span></div>
                    <div className="institution-assignment-top-action">
                  {voter.voteError ? <WindowNotice>{t("投票状态未知：")}{t(voter.voteError ?? '')}</WindowNotice> :
                    voter.vote === true ? <span className="vote-result-tag vote-yes-tag">{t("赞成")}</span> :
                    voter.vote === false ? <span className="vote-result-tag vote-no-tag">{t("反对")}</span> :
                    <span className="vote-result-tag">{pending ? t("已签名，等待链上确认") : t("未投票")}</span>}
                  {binding && pending ? <button className="vote-button-inline" onClick={() => setVotingTicket(binding)}>{t("恢复原签名")}</button> :
                    canVote ? <button className="vote-button-inline" onClick={() => setVotingTicket(binding)}>{t("投票")}</button> : null}
                    </div>
                  </div>
                  <div className="institution-assignment-account">
                    <div className="institution-assignment-list-row">
                      <div className="institution-assignment-field"><span className="institution-assignment-label">{t("来源:")}</span><span className="institution-assignment-value">{person?.assignmentSourceLabel||'—'}</span></div>
                      <div className="institution-assignment-field"><span className="institution-assignment-label">{t("任期:")}</span><span className="institution-assignment-value">{term}</span></div>
                    </div>
                    <div className="institution-assignment-field"><span className="institution-assignment-label">{t("账户余额:")}</span><span className="institution-assignment-value">{balance!=null?formatBalance(balance):'—'}</span></div>
                    <div className="institution-assignment-field"><span className="institution-assignment-label">{t("身份CID号:")}</span><span className="institution-assignment-value"><IdentityCidText value={voter.personCid??'—'}/></span></div>
                    <div className="institution-assignment-field"><span className="institution-assignment-label">{t(role.historicalWallets ? "历史账户" : "绑定账户:")}</span><span className="institution-assignment-value">{voter.accountId?accountIdToCc58(voter.accountId):t("无有效当前绑定")}</span></div>
                  </div>
                  {role.error && <WindowNotice>{t(role.error ?? '')}</WindowNotice>}
                  {pendingError && <WindowNotice>{t(pendingError)}</WindowNotice>}
                </div>;
              }))}
          </div>
        </div>;
      })()}

    </div>
  );
}

function VoteTallyBar({ title, yes, no, threshold }: {
  title: string; yes: number; no: number; threshold?: number;
}) {
  useTranslation();
  const total = yes + no;
  const yesPercent = total > 0 ? Math.round((yes / total) * 100) : 0;
  return (
    <div className="vote-tally">
      <div className="vote-tally-header">
        <span className="vote-tally-title">{t(title)}</span>
        <span className="vote-tally-counts">
          {t("赞成 ")}{yes} {t("票 / 反对 ")}{no} {t("票")}{threshold != null && <span className="vote-threshold">{t("（通过线 ")}{threshold}）</span>}
        </span>
      </div>
      <div className="vote-tally-bar">
        <div className="vote-tally-bar-yes" style={{ width: total > 0 ? `${yesPercent}%` : '0%' }} />
      </div>
    </div>
  );
}

/// 提案展示号格式化(双层 ID v1):`2026000123` 风格(年份 + 6 位补零序号)。 / Proposal display number formatting (double-layer ID v1): `2026000123` style (year + 6-digit zero serial number).
/// 主键 `proposalId` 与展示号解耦,展示号由 `getProposalDisplay` 反查得到。 / The primary key `proposalId` is decoupled from the display number, and the display number is reversely checked by `getProposalDisplay`.
/// `meta=null` 时(链上未写入)fallback 到 `#<id>` 形式。 / When `meta=null` (not written on the chain) fallback to `#<id>` form.
export function formatProposalId(
  id: string,
  meta?: import('./types').ProposalDisplayMeta | null,
): string {
  if (meta == null) return `#${id}`;
  const seq = String(meta.seqInYear).padStart(6, '0');
  return `${meta.year}${seq}`;
}
function kindLabel(kind: number): string {
  return kind === 0 ? '内部投票' : kind === 1 ? '联合投票' : '未知';
}
function stageLabel(stage: number): string {
  switch (stage) { case 0: return '内部阶段'; case 1: return '联合阶段'; case 2: return '公民阶段'; default: return '未知'; }
}
function statusLabel(status: number): string {
  switch (status) { case 0: return '投票中'; case 1: return '已通过'; case 2: return '已否决'; case 3: return '已执行'; case 4: return '执行失败'; default: return '未知'; }
}
