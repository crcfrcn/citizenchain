import React from 'react';
import type { LegProposalState } from './proposals';
import { request } from '@citizenchain/onstate-platform/http';
import { useEffect, useRef, useState } from 'react';
import { Alert, Empty, Spin } from 'antd';
import { glassCardStyle, glassCardHeadStyle } from '@citizenchain/onstate-platform/controls/cardStyles';
import { ProposalTallyPanel } from './proposals';

// 定义与后端一致的立法大屏席位、提案和看板类型。 / Define legislative large-screen seats, proposals and billboard types consistent with the back-end.


/** 单个席位(议员)对当前提案的投票态(true 赞成 / false 反对 / null 未投)。 / The voting status of a single seat (lawmaker) on the current proposal (true in favor / false against / null not voted). */
export interface SeatView {
  accountId: string|null;
  personCid:string;
  ticketId: string;
  roleCode: string;
  name: string;
  title: string;
  vote: boolean | null;
}

/** 单个活跃提案的看板视图(进度投影 + 席位板 + 聚合计数)。 / Kanban view of a single active proposal (progress projection + seat board + aggregate count). */
export interface ActiveProposalView {
  state: LegProposalState;
  seats: SeatView[];
  approvedCount: number;
  rejectedCount: number;
  pendingCount: number;
}

/** 大屏看板顶层快照(本节点机构 + 名册规模 + 活跃提案列表)。 / Top-level snapshot of the large-screen board (node organization + roster scale + active proposal list). */
export interface DisplayBoard {
  institutionCode: string;
  shortName?: string | null;
  scopeLabel: string;
  rosterTotal: number;
  activeProposals: ActiveProposalView[];
}

// 读取无需登录且由后端节点绑定确定的立法看板快照。 / Read the snapshot of the legislative board that does not require login and is bound and determined by the back-end node.


/** 拉取本节点大屏看板快照(名册 × 活跃立法提案 × 逐席投票)。 / Pull the snapshot of the large-screen board of this node (roster × active legislative proposal × vote by seat). */
export function getDisplayBoard(): Promise<DisplayBoard> {
  return request<DisplayBoard>('/api/onstate/legislation/display/board');
}

// 以席位色块和图例呈现代表的赞成、反对及未投票状态。 / The approval, opposition and non-voting status of the representative are presented with seat color blocks and legends.


interface Props {
  seats: SeatView[];
  approvedCount: number;
  rejectedCount: number;
  pendingCount: number;
}

/** 投票态 → 席位色板(边框 + 底色 + 文案)。语义色单源自此。 / Voting state → seat color plate (border + background color + copywriting). The semantic color list comes from here. */
const VOTE_STYLE = {
  approved: { border: '#16a34a', bg: 'rgba(22,163,74,0.10)', dot: '#16a34a', label: '赞成' },
  rejected: { border: '#dc2626', bg: 'rgba(220,38,38,0.10)', dot: '#dc2626', label: '反对' },
  pending: { border: '#cbd5e1', bg: 'rgba(148,163,184,0.08)', dot: '#94a3b8', label: '未投' },
} as const;

type VoteKey = keyof typeof VOTE_STYLE;

function voteKey(vote: boolean | null): VoteKey {
  if (vote === true) return 'approved';
  if (vote === false) return 'rejected';
  return 'pending';
}

function LegendDot({ variant, count }: { variant: VoteKey; count: number }) {
  const s = VOTE_STYLE[variant];
  return (
    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8, fontSize: 18 }}>
      <span
        style={{
          width: 14,
          height: 14,
          borderRadius: '50%',
          background: s.dot,
          display: 'inline-block',
        }}
      />
      <span style={{ color: '#334155' }}>
        {s.label} <strong style={{ color: '#0f172a' }}>{count}</strong>
      </span>
    </span>
  );
}

export function SeatsBoard({ seats, approvedCount, rejectedCount, pendingCount }: Props) {
  if (seats.length === 0) {
    return <div style={{ color: '#64748b', fontSize: 18 }}>本机构暂无在册议员。</div>;
  }
  return (
    <div>
      <div style={{ display: 'flex', gap: 28, marginBottom: 16 }}>
        <LegendDot variant="approved" count={approvedCount} />
        <LegendDot variant="rejected" count={rejectedCount} />
        <LegendDot variant="pending" count={pendingCount} />
      </div>
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fill, minmax(180px, 1fr))',
          gap: 14,
        }}
      >
        {seats.map((seat) => {
          const s = VOTE_STYLE[voteKey(seat.vote)];
          return (
            <div
              key={seat.ticketId}
              style={{
                border: `1px solid ${s.border}`,
                borderLeft: `5px solid ${s.border}`,
                background: s.bg,
                borderRadius: 12,
                padding: '14px 16px',
                minHeight: 76,
              }}
            >
              <div style={{ fontSize: 22, fontWeight: 700, color: '#0f172a' }}>
                {seat.name || seat.personCid}
              </div>
              <div
                style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  marginTop: 6,
                }}
              >
                <span style={{ fontSize: 15, color: '#475569' }}>{seat.title || '委员'}</span>
                <span style={{ fontSize: 15, fontWeight: 600, color: s.dot }}>{s.label}</span>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

// 轮询并展示节点绑定机构的只读立法大屏及逐席投票。 / Poll and display the read-only legislative big screen and seat-by-seat voting of the node binding institution.


/** 大屏轮询间隔(毫秒)。链上表决为治理级低频事件,12s 足够实时且不压节点。 / Large-screen polling interval (milliseconds). The on-chain voting is a governance-level low-frequency event, and 12s is real-time enough and does not press the node. */
const REFRESH_MS = 12000;

const screenStyle: React.CSSProperties = {
  minHeight: '100vh',
  padding: '48px clamp(24px, 5vw, 96px)',
  background:
    'radial-gradient(1200px 600px at 20% -10%, rgba(13,148,136,0.14), transparent 60%),' +
    'radial-gradient(900px 500px at 100% 0%, rgba(37,99,235,0.10), transparent 55%),' +
    'linear-gradient(180deg, #f8fafc 0%, #eef2f7 100%)',
};

/** 顶栏统计块(名册规模 / 活跃提案数 / 刷新时间)。 / Top column statistics block (roster size / number of active proposals / refresh time). */
function Stat({ label, value }: { label: string; value: string | number }) {
  return (
    <div style={{ textAlign: 'right' }}>
      <div style={{ fontSize: 15, color: '#64748b' }}>{label}</div>
      <div style={{ fontSize: 28, fontWeight: 700, color: '#0f172a' }}>{value}</div>
    </div>
  );
}

export function DisplayScreen() {
  const [board, setBoard] = useState<DisplayBoard | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [updatedAt, setUpdatedAt] = useState<string>('');
  const cancelled = useRef(false);

  useEffect(() => {
    cancelled.current = false;

    const load = async () => {
      try {
        const next = await getDisplayBoard();
        if (cancelled.current) return;
        setBoard(next);
        setError(null);
        setUpdatedAt(new Date().toLocaleTimeString('zh-CN', { hour12: false }));
      } catch (e: unknown) {
        if (cancelled.current) return;
        // 保留上一份好数据,仅角标提示瞬时失败。 / Keep the last good data, and only the corner mark prompts instantaneous failure.
        setError(e instanceof Error ? e.message : '看板刷新失败');
      }
    };

    void load();
    const timer = window.setInterval(() => void load(), REFRESH_MS);
    return () => {
      cancelled.current = true;
      window.clearInterval(timer);
    };
  }, []);

  if (!board && !error) {
    return (
      <div style={{ ...screenStyle, display: 'grid', placeItems: 'center' }}>
        <div style={{ textAlign: 'center' }}>
          <Spin size="large" />
          <div style={{ marginTop: 16, color: '#475569', fontSize: 18 }}>接入链上看板…</div>
        </div>
      </div>
    );
  }

  if (!board && error) {
    return (
      <div style={{ ...screenStyle, display: 'grid', placeItems: 'center' }}>
        <Alert type="error" showIcon message="无法加载大屏看板" description={error} />
      </div>
    );
  }

  const view = board as DisplayBoard;

  return (
    <div style={screenStyle}>
      <header
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'flex-end',
          gap: 24,
          flexWrap: 'wrap',
          marginBottom: 32,
        }}
      >
        <div>
          <h1
            style={{
              fontSize: 'clamp(32px, 4vw, 56px)',
              fontWeight: 800,
              color: '#0f172a',
              margin: 0,
            }}
          >
            {view.shortName || view.institutionCode}
          </h1>
          <div style={{ fontSize: 20, color: '#475569', marginTop: 6 }}>
            立法与表决 · {view.scopeLabel} · 机构码 {view.institutionCode}
          </div>
        </div>
        <div style={{ display: 'flex', gap: 40, alignItems: 'flex-end' }}>
          <Stat label="在册议员" value={view.rosterTotal} />
          <Stat label="活跃提案" value={view.activeProposals.length} />
          <Stat label="刷新于" value={updatedAt || '—'} />
        </div>
      </header>

      {error && (
        <Alert
          style={{ marginBottom: 24 }}
          type="warning"
          showIcon
          message={`看板刷新暂时失败,显示上次数据(${error})`}
        />
      )}

      {view.activeProposals.length === 0 ? (
        <div style={{ ...glassCardStyle, padding: 64 }}>
          <Empty description={<span style={{ fontSize: 20 }}>当前无活跃立法提案</span>} />
        </div>
      ) : (
        <main style={{ display: 'flex', flexDirection: 'column', gap: 28 }}>
          {view.activeProposals.map((item) => (
            <section
              key={item.state.proposalId}
              aria-label={`提案 #${item.state.proposalId}`}
              style={{ ...glassCardStyle, padding: 0 }}
            >
              <h2 style={{ ...glassCardHeadStyle, padding: '18px 24px', fontSize: 24, margin: 0 }}>
                提案 #{item.state.proposalId}
              </h2>
              <div
                style={{
                  padding: 24,
                  display: 'grid',
                  gridTemplateColumns: 'minmax(320px, 1fr) 2fr',
                  gap: 32,
                }}
              >
                <ProposalTallyPanel state={item.state} />
                <SeatsBoard
                  seats={item.seats}
                  approvedCount={item.approvedCount}
                  rejectedCount={item.rejectedCount}
                  pendingCount={item.pendingCount}
                />
              </div>
            </section>
          ))}
        </main>
      )}
    </div>
  );
}
