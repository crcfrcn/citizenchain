import {WindowNotice} from '../desktop/help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示机构账户和治理详情，提供多签资金操作入口。 / Display the details of institutional accounts and governance, and provide the entrance to multi-sign fund operation.

import { IdentityCidText } from '../client/cid';
import { councilApi, useDesktopReads } from './council';
import './styles.css';
import { proposalApi } from '../proposal/api';
import { sanitizeError } from "../client/tauri";
import { formatBalance } from "../client/format";
import { accountIdToCc58 } from "../client/cc58";
import { MetricHelp } from '../desktop/help';
import { rolesApi } from "./roles";
import { CreateMultisigTransferPage } from "../multisig/create";
import { SafetyFundProposalPage } from "../multisig/safety";
import { GrandpaKeyChangePage } from "../grandpa/keys";
import { ProtocolUpgradeProposalPage } from "../upgrade/index";
import type { RoleAccess, RoleSigner, InstitutionBalanceUpdate, InstitutionDetail } from "./council";
import { FIRST_PROPOSAL_CURSOR, isAnnouncementExpired, nextProposalStart, requireCompleteProposalPage, type ProposalListItem } from "../proposal/types";
import {roleSigners as selectedRoleSigners} from './assignments';
// 机构详情页：机构信息 → 委员／董事入口 → 发起提案 → 提案列表（分页）。 / Organization Details Page: Organization Information → Member/Director Entrance → Initiate Proposal → Proposal List (Paging).
// 委员／董事列表与激活在独立的AssignmentsPage，点击入口卡片右箭头进入。 / The list of members/directors and activation are in the independent AssignmentsPage. Click the right arrow of the entrance card to enter.
import { useEffect, useState, useCallback, useRef, type MouseEvent } from 'react';
import { createPortal } from 'react-dom';

type Props = {
  cidNumber: string;
  onBack: () => void;
  onOpenAssignments?: (cidNumber: string, orgType: number) => void;
  onSelectProposal?: (proposalId: string, roleSigners: RoleSigner[], cidNumber: string) => void;
  /** 隐藏返回按钮（用于直接作为 Tab 内容显示时）。 / Hide the back button (used when displayed directly as Tab content). */
  hideBackButton?: boolean;
};

type TransferKind = 'transfer' | 'he' | 'safety';
type ActiveProposal =
  | { kind: TransferKind; accountId: string; signers: RoleSigner[] }
  | { kind: 'grandpa-key' | 'protocol-upgrade'; signers: RoleSigner[] };

const PROPOSAL_PAGE_SIZE = 10;

const INSTITUTION_ACCOUNT_HELP = [
  '所有机构均有1个主账户和1个公民付账户，主账户和公民付账户不可注销，所有机构特指链上注册的机构。',
  '机构可注册更多账户，机构账户由账户名称+身份CID号经哈希运算后产生，故一个身份CID号+不同账户名称可产生无限多的机构账户。',
  '机构账户转账由本机构账户管理员逐笔签名，在任至少三人，签名严格过半后执行。',
];
const NRC_ACCOUNT_HELP = [
  '国家储委会拥有安全基金专用账户，安全基金用于公民链的技术安全，赔付因公民链技术原因造成的用户资金损失。',
  '国家储委会拥有两和基金专用账户，两和基金用于历史和解与和平建国，修复因内战、运动、迫害等历史问题造成的民族创伤。',
];
const PRB_ACCOUNT_HELP = '省储行拥有永久质押账户，永久质押账户用于永久质押省储行创立发行的公民币，永久质押账户只能收款，不能支出。';

function VotingHelpDialog({ onClose }: { onClose: () => void }) {
  useTranslation();
  const panelRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    panelRef.current?.focus();
  }, []);

  return createPortal(
    <div
      className="institution-vote-help-overlay"
      onClick={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        ref={panelRef}
        className="institution-vote-help-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="institution-vote-help-title"
        tabIndex={-1}
        onKeyDown={(event) => {
          if (event.key === 'Escape') {
            event.preventDefault();
            onClose();
          } else if (event.key === 'Tab') {
            // 说明弹窗没有其他可聚焦元素，保持焦点在正文区域。 / It means that there are no other focusable elements in the pop-up window, and the focus is kept in the body area.
            event.preventDefault();
          }
        }}
      >
        <h2 id="institution-vote-help-title">{t("投票说明")}</h2>
        <p className="institution-vote-help-intro">{t("公民链「投票引擎」由内部投票、联合投票、立法投票和公民投票共4个模块组成，「投票引擎」负责链上投票。")}</p>
        <section>
          <h3>{t("一、内部投票")}</h3>
          <ol>
            <li>{t("投票引擎的内部投票模块组织本机构岗位人员投票，投票资格以提案快照为准。")}</li>
            <li>{t("省储委会和省储行每机构规则岗位共 9 席，赞成票达到 6 票即通过。")}</li>
            <li>{t("国家储委会规则岗位共 19 席，赞成票达到 13 票即通过。")}</li>
            <li>{t("即使剩余选民全部赞成也达不到阈值，或满 30 天仍未通过，提案即否决。")}</li>
          </ol>
        </section>
        <section>
          <h3>{t("二、联合投票")}</h3>
          <ol>
            <li>{t("投票引擎的联合投票模块由内部投票阶段和联合公投阶段组成。")}</li>
            <li>{t("联合投票模块仅适用于全体治理机构，各治理机构在同一联合投票提案内形成结果。")}</li>
            <li>{t("治理机构包括 1 个国家储委会、43 个省储委会和 43 个省储行。")}</li>
            <li>{t("国家储委会的票权为 19 票，每个省储委会和省储行各 1 票，共 105 票。")}</li>
            <li>{t("所有机构内部投票均通过，累计 105 票赞成，联合投票立即通过。")}</li>
            <li>{t("任一机构否决，或 30 天期满仍未全票通过，则转入联合公投。")}</li>
          </ol>
        </section>
        <section>
          <h3>{t("三、联合公投")}</h3>
          <ol>
            <li>{t("投票引擎的联合公投流程由提案人口快照中的合资格链上公民投票。")}</li>
            <li>{t("赞成票")}<strong>{t("严格超过提案人口快照中全体合资格选民的 50%")}</strong>{t("，提案即通过。")}</li>
            <li>{t("反对票")}<strong>{t("达到提案人口快照中全体合资格选民的 50%")}</strong>{t("，提案即否决。")}</li>
            <li>{t("从进入联合公投阶段起重新计 30 天，期满仍未达到赞成票门槛，提案即否决。")}</li>
          </ol>
        </section>
      </div>
    </div>,
    document.body,
  );
}

export function InstitutionDetailPage({ cidNumber, onBack, onOpenAssignments, onSelectProposal, hideBackButton }: Props) {
  useTranslation();
  const {reads, height} = useDesktopReads();
  const detailKey = 'detail:' + cidNumber, accessKey = 'access:' + cidNumber, proposalKey = 'proposals:' + cidNumber;
  const initialPage = reads.peek<Awaited<ReturnType<typeof proposalApi.getInstitutionProposalPage>>>(proposalKey);
  const [detail, setDetail] = useState<InstitutionDetail | null>(() => reads.peek(detailKey) ?? null);
  const [proposals, setProposals] = useState<ProposalListItem[]>(initialPage?.items ?? []);
  const [proposalHasMore, setProposalHasMore] = useState(initialPage?.hasMore ?? false);
  const [proposalNextStartId, setProposalNextStartId] = useState<string | null>(() => initialPage ? nextProposalStart(initialPage) : null);
  const [loadingMoreProposals, setLoadingMoreProposals] = useState(false);
  const [proposalRefreshError, setProposalRefreshError] = useState<string | null>(null);
  const [firstPageFailures, setFirstPageFailures] = useState(0);
  const proposalPageGeneration = useRef(0);
  const [roleAccess, setRoleAccess] = useState<RoleAccess[]>(() => reads.peek(accessKey) ?? []);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(!detail);
  const [showVotingHelp, setShowVotingHelp] = useState(false);
  const votingHelpButtonRef = useRef<HTMLButtonElement>(null);
  const [activeProposal, setActiveProposal] = useState<ActiveProposal | null>(null);
  const proposalButtonRef = useRef<HTMLButtonElement | null>(null);

  const roleSigners=selectedRoleSigners(detail?.roles??[],roleAccess);
  const accountSigners = roleSigners.filter(signer => signer.roleCode === 'ACCOUNT_ADMINISTRATOR');
  const upgradeRoleSigners = roleSigners.filter(signer => signer.permissions.some(permission => permission.moduleTag === 'rt-upg' && permission.operation === 0));
  const grandpaRoleSigners=roleSigners.filter(s=>s.roleCode==='LR'||s.roleCode==='SYSTEM_ADINISTRATOR');

  const refreshProposals = useCallback(async (force = true) => {
    if (force) reads.invalidate(proposalKey);
    const generation = ++proposalPageGeneration.current;
    setLoadingMoreProposals(true);
    setProposalRefreshError(null);
    try {
      const page = await reads.read(proposalKey, height, () => proposalApi.getInstitutionProposalPage(cidNumber, FIRST_PROPOSAL_CURSOR, PROPOSAL_PAGE_SIZE)
        .then(requireCompleteProposalPage));
      if (generation !== proposalPageGeneration.current) return;
      setFirstPageFailures(0);
      setProposals(page.items);
      const next = nextProposalStart(page);
      setProposalHasMore(page.hasMore && next !== null);
      setProposalNextStartId(next);
    } catch (e) {
      if (generation === proposalPageGeneration.current) {
        setProposalRefreshError(sanitizeError(e));
        setFirstPageFailures(failures => failures + 1);
      }
    } finally {
      if (generation === proposalPageGeneration.current) setLoadingMoreProposals(false);
    }
  }, [cidNumber, reads, height, proposalKey]);

  useEffect(() => {
    let cancelled = false;
    if (height === -2) return;
    const cached = reads.peek<InstitutionDetail>(detailKey);
    if (!cached) {setDetail(null); setLoading(true);}
    setError(null);
    const current = reads.read(detailKey, height, () => councilApi.getInstitutionDetail(cidNumber));
    const access = reads.read(accessKey, height, () => rolesApi.getRoleAccess(cidNumber, {cidNumber}));
    void access.then(value => {if (!cancelled) setRoleAccess(value);})
      .catch(() => {if (!cancelled) setRoleAccess([]);});
    void current.then(value => {
      if (cancelled) return;
      if (value?.warning) reads.invalidate(detailKey);
      setDetail(value);
    }).catch(e => {if (!cancelled) setError(sanitizeError(e));})
      .finally(() => {if (!cancelled) setLoading(false);});
    void refreshProposals(false);
    return () => {cancelled = true; proposalPageGeneration.current++;};
  }, [cidNumber, reads, height, detailKey, accessKey, refreshProposals]);

  useEffect(() => {
    if (firstPageFailures === 0 || height === -2) return;
    const timer = setTimeout(() => { void refreshProposals(false); }, 5000);
    return () => clearTimeout(timer);
  }, [height, firstPageFailures, refreshProposals]);

  // 只刷新链上金额和告警，不改现有页面结构。 / Only refresh the amount and alarm on the chain, and do not change the existing page structure.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    (async () => {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        unlisten = await listen<InstitutionBalanceUpdate>(
          'governance-balance-updated',
          (event) => {
            if (cancelled || event.payload.cidNumber !== cidNumber) return;
            setDetail((prev) => (prev ? { ...prev, ...event.payload } : prev));
          },
        );
        if (cancelled) {unlisten(); return;}
        await councilApi.startGovernanceBalanceWatch(cidNumber);
      } catch {
        // 监听不可用时静默降级为详情页初次加载结果。 / Silently downgrade to the initial loading result of the details page when listening is not available.
      }
    })();

    return () => {
      cancelled = true;
      unlisten?.();
      councilApi.stopGovernanceBalanceWatch(cidNumber).catch(() => undefined);
    };
  }, [cidNumber]);

  // 加载更多提案 / Load more proposals
  const loadMoreProposals = useCallback(() => {
    if (loadingMoreProposals || proposalNextStartId == null || !proposalHasMore) return;
    const generation = proposalPageGeneration.current;
    setLoadingMoreProposals(true);
    if (firstPageFailures === 0) setProposalRefreshError(null);
    proposalApi.getInstitutionProposalPage(cidNumber, proposalNextStartId, PROPOSAL_PAGE_SIZE)
      .then(requireCompleteProposalPage)
      .then((page) => {
        if (generation !== proposalPageGeneration.current) return;
        setProposals(prev => [...prev, ...page.items]);
        const next = nextProposalStart(page);
        setProposalHasMore(page.hasMore && next !== null);
        setProposalNextStartId(next);
      })
      .catch(e => { if (generation === proposalPageGeneration.current) setProposalRefreshError(sanitizeError(e)); })
      .finally(() => { if (generation === proposalPageGeneration.current) setLoadingMoreProposals(false); });
  }, [cidNumber, loadingMoreProposals, proposalNextStartId, proposalHasMore, firstPageFailures]);

  if (loading) {
    return <div className="governance-section"><p>{t("加载中…")}</p></div>;
  }

  if (error && !detail) {
    return (
      <div className="governance-section">
        <button className="back-button" onClick={onBack}>{hideBackButton ? t("← 返回") : t("← 返回机构列表")}</button>
        <WindowNotice>{t(error ?? '')}</WindowNotice>
      </div>
    );
  }

  if (!detail) return null;

  const officeName = detail.orgType === 2 ? '董事' : '委员';
  const office = detail.roles.find(role => role.roleCode === (detail.orgType === 2 ? 'DIRECTOR' : 'COMMITTEE_MEMBER'));
  const seats = office && Number.isSafeInteger(office.seats) && office.seats > 0 ? office.seats : null;
  const activatedCount = roleSigners.filter(signer => signer.roleCode === office?.roleCode).length;

  const openProposal = (event: MouseEvent<HTMLButtonElement>, proposal: ActiveProposal) => {
    if (proposal.signers.length === 0) return;
    proposalButtonRef.current = event.currentTarget;
    setActiveProposal(proposal);
  };
  const openTransfer = (
    event: MouseEvent<HTMLButtonElement>, kind: TransferKind,
    accountId: string | null,
  ) => {
    if (accountId) openProposal(event, { kind, accountId, signers: accountSigners });
  };
  const closeProposal = () => {
    const trigger = proposalButtonRef.current;
    setActiveProposal(null);
    requestAnimationFrame(() => trigger?.focus({ preventScroll: true }));
  };
  const completeProposal = () => {
    closeProposal();
    void refreshProposals();
  };

  const proposalActions = (
    <div className="proposal-type-grid">
      <button
        type="button"
        className="proposal-type-button"
        disabled={accountSigners.length === 0}
        aria-haspopup="dialog"
        onClick={(event) => openTransfer(event, 'transfer', detail.mainAccountId)}
      >{t("转账")}</button>
      <button className="proposal-type-button" disabled title={t("即将上线")}>{t("决议销毁")}</button>
      {detail.orgType === 0 && (
        <>
          <button
            type="button"
            className="proposal-type-button"
            disabled={accountSigners.length === 0 || !detail.fundAccountId}
            aria-haspopup="dialog"
            onClick={(event) => openTransfer(event, 'safety', detail.fundAccountId)}
          >{t("安全基金转账")}</button>
          <button
            type="button"
            className="proposal-type-button"
            disabled={accountSigners.length === 0 || !detail.heAccountId}
            aria-haspopup="dialog"
            onClick={(event) => openTransfer(event, 'he', detail.heAccountId)}
          >{t("两和基金转账")}</button>
        </>
      )}
      {(detail.orgType === 0 || detail.orgType === 1) && (
        <>
          <button className="proposal-type-button" disabled title={t("即将上线")}>{t("决议发行")}</button>
          <button
            type="button"
            className="proposal-type-button"
            disabled={grandpaRoleSigners.length === 0}
            aria-haspopup="dialog"
            onClick={(event) => openProposal(event, { kind: 'grandpa-key', signers: grandpaRoleSigners })}
          >{t("验证密钥")}</button>
          <button
            type="button"
            className="proposal-type-button"
            disabled={upgradeRoleSigners.length === 0}
            aria-haspopup="dialog"
            onClick={(event) => openProposal(event, { kind: 'protocol-upgrade', signers: upgradeRoleSigners })}
          >{t("协议升级")}</button>
        </>
      )}
    </div>
  );
  const visibleProposals = proposals.filter(proposal => !isAnnouncementExpired(proposal.announcementEnd, height));
  const proposalTitle = <h3>{t("提案列表")}{visibleProposals.length > 0 ? `（${visibleProposals.length}${proposalHasMore ? '+' : ''}）` : ''}</h3>;
  const proposalList = (
    <>
      {visibleProposals.length === 0 ? (
        <p className="no-data">{t("暂无提案")}</p>
      ) : (
        <div className="proposal-list">
          {visibleProposals.map((item) => (
            <div
              key={item.proposalId}
              className="proposal-card clickable"
              onClick={() => {
                onSelectProposal?.(item.proposalId, roleSigners, cidNumber);
              }}
            >
              <div className="proposal-card-header">
                <div className="proposal-card-identity">
                  <span className="proposal-card-vote-kind">{t(item.kindLabel)}</span>
                  <span className="proposal-id">{item.displayId}</span>
                </div>
                <span className={`proposal-status status-${item.status}`}>
                  {t(item.statusLabel)}
                </span>
              </div>
              <div className="proposal-card-body">
                <div className="proposal-card-action">
                  <span>{item.card?.actionLabel ?? t("未知提案")}</span>
                  {item.card?.amountFen != null && (
                    <span className="proposal-card-amount">{formatBalance(item.card.amountFen)}</span>
                  )}
                </div>
                {item.card?.remark && (
                  <div className="proposal-summary proposal-card-remark">{item.card.remark}</div>
                )}
              </div>
            </div>
          ))}
        </div>
      )}
      {proposalHasMore && (
        <button
          className="load-more-button"
          onClick={loadMoreProposals}
          disabled={loadingMoreProposals}
        >
          {loadingMoreProposals ? t("加载中…") : t("加载更多")}
        </button>
      )}
    </>
  );

  const accounts: { name: string; accountId: string | null; balanceFen: string | null }[] = [
    { name: '主账户', accountId: detail.mainAccountId, balanceFen: detail.balanceFen },
  ];
  if (detail.orgType === 0) {
    accounts.push(
      { name: '公民付账户', accountId: detail.nrcAccountId, balanceFen: detail.nrcPayFen },
      { name: '安全基金账户', accountId: detail.fundAccountId, balanceFen: detail.fundBalanceFen },
      { name: '两和基金账户', accountId: detail.heAccountId, balanceFen: detail.heBalanceFen },
    );
  } else if (detail.orgType === 1) {
    accounts.push({ name: '公民付账户', accountId: detail.cbAccountId, balanceFen: detail.cbPayFen });
  } else if (detail.orgType === 2) {
    accounts.push(
      { name: '公民付账户', accountId: detail.payAccountId, balanceFen: detail.payBalanceFen },
      { name: '永久质押账户', accountId: detail.stakeAccountId, balanceFen: detail.stakingBalanceFen },
    );
  }

  return (
    <div className="governance-section institution-overview">
      {!hideBackButton && (
        <button type="button" className="back-button" onClick={onBack}>{t("← 返回机构列表")}</button>
      )}
      <header className="institution-overview-header">
        <div className="institution-overview-heading">
          <h2>
            {detail.fullName}
            <span className="institution-overview-voting-rules">
              {t("（ 内部投票阈值 ")}<strong>{detail.internalThreshold}{t("票")}</strong>
              {t(" ｜ 联合投票权重 ")}<strong>{detail.jointVoteWeight}{t("票")}</strong> ）
            </span>
          </h2>
          <button
            type="button"
            className="institution-overview-role-button"
            disabled={seats === null}
            onClick={() => onOpenAssignments?.(cidNumber, detail.orgType)}
          >
            {officeName}（{seats ?? '—'}{t("席）")}<span aria-hidden="true">›</span>
          </button>
        </div>
        <p className="institution-overview-cid">
          {t("身份CID号 ")}<code><IdentityCidText value={detail.cidNumber} /></code>
          {activatedCount > 0 && <span className="role-access-badge">{t("已激活 ")}{activatedCount} {t("席")}</span>}
        </p>
      </header>

      {seats === null && <WindowNotice>{officeName}{t("席位数据不可用，请重新读取机构资料")}</WindowNotice>}

      {error && <WindowNotice>{error}</WindowNotice>}
      {detail.warning && <WindowNotice tone="warning">{t(detail.warning ?? '')}</WindowNotice>}

      <section className="institution-overview-accounts" aria-labelledby="institution-overview-accounts-title">
        <div className="institution-overview-account-heading">
          <h3 id="institution-overview-accounts-title">{t("账户列表")}</h3>
          <MetricHelp title={t("机构账户说明")} dialogClassName="institution-account-help-dialog" items={[
            ...INSTITUTION_ACCOUNT_HELP,
            ...(detail.orgType === 0 ? NRC_ACCOUNT_HELP : detail.orgType === 2 ? [PRB_ACCOUNT_HELP] : []),
          ]} />
        </div>
        <table className="institution-overview-account-table">
          <thead>
            <tr>
              <th scope="col">{t("账户名称")}</th>
              <th scope="col">{t("账户地址")}</th>
              <th scope="col">{t("链上余额（元）")}</th>
            </tr>
          </thead>
          <tbody>
            {accounts.map(({ name, accountId, balanceFen }) => (
              <tr key={name}>
                <th scope="row">{name}</th>
                <td><code>{accountId ? accountIdToCc58(accountId) : '—'}</code></td>
                <td>{balanceFen == null ? '—' : formatBalance(balanceFen).replace(/ 元$/, '')}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>

      <section className="institution-overview-proposals">
        <div className="institution-overview-proposal-toolbar">
          <div className="institution-overview-proposal-heading">
            {proposalTitle}
            <button
              ref={votingHelpButtonRef}
              type="button"
              className="institution-overview-vote-help-button"
              aria-haspopup="dialog"
              onClick={() => setShowVotingHelp(true)}
            >
              {t("投票说明")}</button>
          </div>
          {proposalActions}
        </div>
        {proposalRefreshError && <WindowNotice>{t("提案列表刷新失败：")}{t(proposalRefreshError ?? '')}</WindowNotice>}
        {proposalList}
      </section>
      {activeProposal?.kind === 'safety' && (
        <SafetyFundProposalPage actorCidNumber={cidNumber} fullName={detail.fullName}

          institutionAccountId={activeProposal.accountId} roleSigners={activeProposal.signers}
          onBack={closeProposal} onSuccess={completeProposal} />
      )}
      {(activeProposal?.kind === 'transfer' || activeProposal?.kind === 'he') && (
        <CreateMultisigTransferPage cidNumber={cidNumber} fullName={detail.fullName}

          title={activeProposal.kind === 'he' ? t("两和基金转账提案") : t("发起转账提案")}
          sourceAccountLabel={activeProposal.kind === 'he' ? t("两和基金账户") : t("主账户")}
          institutionAccountId={activeProposal.accountId} roleSigners={activeProposal.signers}
          onBack={closeProposal} onSuccess={completeProposal} />
      )}
      {activeProposal?.kind === 'grandpa-key' && (
        <GrandpaKeyChangePage actorCidNumber={cidNumber} institutionName={detail.fullName}
          roleSigners={activeProposal.signers} onBack={closeProposal} onSuccess={completeProposal} />
      )}
      {activeProposal?.kind === 'protocol-upgrade' && (
        <ProtocolUpgradeProposalPage actorCidNumber={cidNumber} institutionName={detail.fullName}
          roleSigners={activeProposal.signers} onBack={closeProposal} onSuccess={completeProposal} />
      )}
      {showVotingHelp && (
        <VotingHelpDialog onClose={() => {
          setShowVotingHelp(false);
          votingHelpButtonRef.current?.focus();
        }} />
      )}
    </div>
  );
}
