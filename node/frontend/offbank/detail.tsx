import {WindowNotice} from '../desktop/help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示清算行机构详情和对应账户操作入口。

import { IdentityCidText } from '../client/cid';
import { accountIdToCc58 } from "../client/cc58";
import { formatBalance } from "../client/format";
import { sanitizeError } from "../client/tauri";
import { institutionReadApi } from "../institution/api";
import {InstitutionArrow,InstitutionBackButton} from '../institution';
import type { InstitutionDetail } from "../institution/types";
import { useDesktopReads } from '../institution/council';
import { FIRST_PROPOSAL_CURSOR, isAnnouncementExpired, nextProposalStart, requireCompleteProposalPage, type ProposalListItem } from '../proposal/types';

// 已登记节点直接展示机构详情；节点端点配置和人员名单各有独立入口。

import { useEffect, useRef, useState } from 'react';

type Props = {
  cidNumber: string;
  onBack: () => void;
  onOpenAssignments: (detail: InstitutionDetail) => void;
  onSettings: () => void;
};

const PROPOSAL_PAGE_SIZE = 10;

export function OffbankInstitutionDetailPage({
  cidNumber,
  onBack,
  onOpenAssignments,
  onSettings,
}: Props) {
  useTranslation();
  const [detail, setDetail] = useState<InstitutionDetail | null>(null);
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
    institutionReadApi.fetchInstitutionDetail(cidNumber)
      .then((d) => {
        if (cancelled) return;
        setDetail(d);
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
        <InstitutionBackButton inset={false} onBack={onBack}/>
        <p>{t("加载中…")}</p>
      </>
    );
  }

  const clearing = detail?.otherAccounts.find(account => account.accountName === '清算账户');
  const accountError = detail && !clearing ? '机构缺少清算账户' : null;
  if (error || accountError) {
    return (
      <>
        <InstitutionBackButton inset={false} onBack={onBack}/>
        <WindowNotice>{t(error ?? accountError ?? '')}</WindowNotice>
      </>
    );
  }

  if (!detail || !clearing) {
    return (
      <>
        <InstitutionBackButton inset={false} onBack={onBack}/>
        <p className="no-data">{t("未找到机构详情")}</p>
      </>
    );
  }

  // 三行均使用最终块账户资料，清算账户固定为第三行。
  const accounts = [
    {name:'主账户', account:detail.mainAccountInfo},
    {name:'公民付账户', account:detail.payAccountInfo},
    {name:'清算账户', account:clearing},
  ];
  return (
    <div className="governance-section institution-overview">
      <header className="institution-overview-header">
        <div className="institution-overview-heading">
          <h2>{detail.fullName}</h2>
          <div className="offbank-overview-actions">
            <button type="button" className="institution-overview-role-button offbank-personnel-button" onClick={()=>onOpenAssignments(detail)}>{t("人员管理")}<InstitutionArrow direction="right"/></button>
            <button type="button" className="institution-overview-role-button" onClick={onSettings}>设置<InstitutionArrow direction="right"/></button>
          </div>
        </div>
        <p className="institution-overview-cid">{t("身份CID号 ")}<code><IdentityCidText value={detail.cidNumber}/></code></p>
      </header>

      <section className="institution-overview-accounts">
        <div className="institution-overview-account-heading"><h3>账户列表</h3></div>
        <table className="institution-overview-account-table">
          <thead><tr><th scope="col">账户名称</th><th scope="col">账户地址</th><th scope="col">余额（元）</th></tr></thead>
          <tbody>
            {accounts.map(({name,account})=><tr key={name}>
              <th scope="row">{name}</th>
              <td><code>{accountIdToCc58(account.accountId)}</code></td>
              <td>{formatBalance(account.balanceFen).replace(/ 元$/, '')}</td>
            </tr>)}
          </tbody>
        </table>
      </section>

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
