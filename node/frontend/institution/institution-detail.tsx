import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示清算行机构详情和对应账户操作入口。 / Display the details of the clearing bank and the corresponding account operation entrance.

import { IdentityCidText } from '../client/identityCid';
import { accountIdToCc58 } from "../client/cc58";
import { formatBalance } from "../client/format";
import { sanitizeError } from "../client/tauri";
import { offchainApi } from "../offchain/api";
import type { ClearingBankNodeOnChainInfo } from "../offchain/types";
import { institutionReadApi } from "./api";
import type { InstitutionDetail, InstitutionProposalItem } from "./types";

// 清算行机构详情页(链上 PublicEntity/PrivateEntity::Institutions[cid_number] 已存在时展示)。 / Clearing bank institution details page (on-chain PublicEntity/PrivateEntity::Institutions[cid_number] is displayed when it already exists).
//
// 风格参考 governance/InstitutionDetailPage 的卡片栅格 + 折叠子页入口, / Style reference card grid of governance/InstitutionDetailPage + folding subpage entrance,
// 数据源全部走链上 PublicEntity/PrivateEntity,通过 institutionReadApi.fetchInstitutionDetail 获取。 / All data sources go to PublicEntity/PrivateEntity on the chain and obtain them through institutionReadApi.fetchInstitutionDetail.
//
// 顶部按钮根据本机是否已声明清算行节点切换: / The top button switches according to whether the machine has declared the clearing line node:
//   - 未声明 → "声明本机为清算行节点" → declare-node / - Undeclared → "Declare this machine as a clearing line node" → declare-node
//   - 已声明 → 内联展示节点对外端点信息 / - Declared → Inline display node external endpoint information

import { useEffect, useState } from 'react';

type Props = {
  cidNumber: string;
  onBack: () => void;
  onOpenOtherAccounts: (detail: InstitutionDetail) => void;
  onOpenAssignments: (detail: InstitutionDetail) => void;
  onDeclareNode: (cidNumber: string, fullName: string) => void;
};

const PROPOSAL_PAGE_SIZE = 10;

export function ClearingBankInstitutionDetailPage({
  cidNumber,
  onBack,
  onOpenOtherAccounts,
  onOpenAssignments,
  onDeclareNode,
}: Props) {
  useTranslation();
  const [detail, setDetail] = useState<InstitutionDetail | null>(null);
  const [nodeInfo, setNodeInfo] = useState<ClearingBankNodeOnChainInfo | null>(null);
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
      offchainApi.queryClearingBankNodeInfo(cidNumber).catch(() => null),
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
        <div className="error">{t(error ?? '')}</div>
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
          <h3>{t("清算行节点(本机已声明)")}</h3>
          <dl>
            <dt>PeerId</dt>
            <dd><code>{nodeInfo.peerId}</code></dd>
            <dt>{t("RPC 端点")}</dt>
            <dd>{nodeInfo.rpcDomain}:{nodeInfo.rpcPort}</dd>
            <dt>{t("注册区块")}</dt>
            <dd>#{nodeInfo.registeredAt}</dd>
            <dt>{t("声明账户")}</dt>
            <dd><code>{accountIdToCc58(nodeInfo.registrarAccountId)}</code></dd>
          </dl>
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

        <div className="metric-card">
          <div className="metric-label">
            {t("费用账户 ")}<code className="metric-label-id">{accountIdToCc58(detail.feeAccountInfo.accountId)}</code>
          </div>
          <div className="metric-value">{formatBalance(detail.feeAccountInfo.balanceFen)}</div>
        </div>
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

      {/* 这里只保留已接入业务；岗位任职变更必须由对应业务模块生成结果。 / Only the accessed business is retained here; job changes must be generated by the corresponding business module. */}
      <div className="institution-info-section">
        <h3>{t("发起提案")}</h3>
        <div className="proposal-type-grid">
          <button className="proposal-type-button" disabled title={t("即将上线")}>{t("转账")}</button>
          <button className="proposal-type-button" disabled title={t("即将上线")}>{t("关闭多签")}</button>
          <button className="proposal-type-button" disabled title={t("即将上线")}>{t("手续费划转")}</button>
        </div>
        <p className="no-data">{t("转账、关闭多签、手续费划转后续接入。")}</p>
      </div>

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
