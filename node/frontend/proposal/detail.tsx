import {WindowNotice} from '../desktop/help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 公开展示提案内容、阶段和链上计票。

import { proposalApi } from './api';
import { sanitizeError } from "../client/tauri";
import { accountIdToCc58 } from "../client/cc58";
import { formatBalance } from '../client/format';
import { IdentityCidText } from '../client/cid';
import { MultisigTransferProposalDetailSection } from "./transfer-detail";
import { isAnnouncementExpired, type ProposalFullInfo } from "./types";
import { useDesktopReads } from "../institution/council";
// 提案详情页：提案元数据 + 业务详情模块挂载 + 投票进度。 / Proposal details page: proposal metadata + business details module mounting + voting progress.
import { useEffect, useState, useCallback, useRef } from 'react';
import '../institution/styles.css';

type Props = {
  proposalId: string;
  cidNumber?: string;
  onBack: () => void;
};

export function ProposalDetailPage({ proposalId, cidNumber: externalCidNumber, onBack }: Props) {
  useTranslation();
  const {height} = useDesktopReads();
  const [info, setInfo] = useState<ProposalFullInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [displayMeta, setDisplayMeta] = useState<import('./types').ProposalDisplayMeta | null>(null);
  const epoch = useRef(0);
  const requestNumber = useRef(0);
  const latestResponse = useRef(0);
  const refreshData = useCallback(async () => {
    const token = epoch.current;
    const request = ++requestNumber.current;
    const isCurrent = () => token === epoch.current && request >= latestResponse.current;
    try {
      const data = await proposalApi.getProposalDetail(proposalId);
      if (!isCurrent()) return;
      latestResponse.current = request;
      setInfo(data); setError(null);
    } catch (e) {
      if (isCurrent()) {
        latestResponse.current = request;
        const message = sanitizeError(e);
        if (message === '提案公告期已结束' || /^提案 \d+ 不存在$/.test(message)) {
          setInfo(null);
          setDisplayMeta(null);
        }
        setError(message);
      }
    }
    finally { if (isCurrent()) setLoading(false); }
  }, [proposalId]);
  useEffect(() => {
    const token = ++epoch.current;
    setLoading(true); setInfo(null); setError(null); setDisplayMeta(null);
    void refreshData();
    void proposalApi.getProposalDisplay(proposalId).then(d => {
      if (token === epoch.current) setDisplayMeta(d);
    }).catch(() => {});
    const timer = setInterval(() => { void refreshData(); }, 5000);
    return () => { ++epoch.current; clearInterval(timer); };
  }, [proposalId, externalCidNumber, refreshData]);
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
      <MultisigTransferProposalDetailSection info={info} heading={heading} />
      {!info.transferDetail && !info.safetyFundDetail && !info.runtimeUpgradeDetail && !info.resolutionDestroyDetail && !info.resolutionIssuanceDetail && !info.feeRateDetail && (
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

      {info.resolutionDestroyDetail && (
        <section className="institution-info-section">
          {heading}
          <dl className="proposal-detail-table">
            <div className="detail-row"><dt className="detail-label">{t("决议销毁")}</dt><dd className="detail-value">{formatBalance(info.resolutionDestroyDetail.amountFen)}</dd></div>
            <div className="detail-row"><dt className="detail-label">{t("账户地址")}</dt><dd className="detail-value"><code>{accountIdToCc58(info.resolutionDestroyDetail.institutionAccountId)}</code></dd></div>
          </dl>
        </section>
      )}
      {info.resolutionIssuanceDetail && (
        <section className="institution-info-section">
          {heading}
          <dl className="proposal-detail-table">
            <div className="detail-row"><dt className="detail-label">{t("决议发行")}</dt><dd className="detail-value">{formatBalance(info.resolutionIssuanceDetail.totalAmountFen)}</dd></div>
            <div className="detail-row"><dt className="detail-label">{t("原因")}</dt><dd className="detail-value">{info.resolutionIssuanceDetail.reason}</dd></div>
            <div className="detail-row"><dt className="detail-label">{t("提案人")}</dt><dd className="detail-value"><code>{accountIdToCc58(info.resolutionIssuanceDetail.proposerAccountId)}</code></dd></div>
          </dl>
          <ul className="proposal-detail-table">
            {info.resolutionIssuanceDetail.allocations.map(allocation => (
              <li className="detail-row" key={allocation.recipientAccountId}>
                <code className="detail-value">{accountIdToCc58(allocation.recipientAccountId)}</code>
                <span className="detail-value">{formatBalance(allocation.amountFen)}</span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {info.feeRateDetail && (
        <section className="institution-info-section">
          {heading}
          <dl className="proposal-detail-table">
            <div className="detail-row"><dt className="detail-label">{t("账户地址")}</dt><dd className="detail-value"><code>{accountIdToCc58(info.feeRateDetail.institutionAccountId)}</code></dd></div>
            <div className="detail-row"><dt className="detail-label">{t("费率")}</dt><dd className="detail-value">{info.feeRateDetail.newRateBp / 100}%</dd></div>
          </dl>
        </section>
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
