// 链上中国宿主工作台，装配机构页面、本节点岗位和治理界面。
import React from 'react';
import { useEffect, useId, useMemo, useState, useRef } from 'react';
import { BankOutlined, IdcardOutlined, FolderOpenOutlined, HistoryOutlined, HomeOutlined, TeamOutlined, WalletOutlined, QrcodeOutlined } from '@ant-design/icons';
import type { FormEvent, ReactNode } from 'react';
import { Segmented, Typography, Empty, Alert, Button, Card, Checkbox, Form, Input, Modal, Select, Layout, Space, Spin, Table } from 'antd';
import { AssignmentsView, RepresentativeView, OwnInstitutionInfoPanel, InstitutionGovernancePolicyContext, RolesView as SharedRolesView, configurationCanSubmit, getOwnInstitution, type InstitutionGovernancePolicy, type RolesViewProps } from '../../../node/frontend/on/orgs';
import type { AdminAuth, AdminIdentifyResult, CapabilitySet } from '../../../node/frontend/on/auth';
import { AccountManageSection, InstitutionCitizenPay, InstitutionFundsPanel } from '../../../node/frontend/on/accounts';
import { moduleEntries, moduleView, resolveModuleLanding, moduleLoadFailure, workspaceView, initializeModules, isPublicGovernanceModule, publicGovernanceView } from './modules';
import { useAuth, usePasskeyRegistration, AuthProvider, writeStoredAuth, clearStoredAuth, adminLogout, passkeySubmitHeaders, checkAdminAuth, confirmNodeBinding, registerPasskey, useAdminLoginSession } from '../../../node/frontend/on/auth';
import { DirectoryCard, directoryActionStyle, directoryStyles, WORKSPACE_INSET, workspaceLayout } from './cards';
import { notice, WorkbenchLayout, type PanelFrame } from '../../../node/frontend/on/controls';
import { IdentityCidText } from '../../../node/frontend/client/cid';
import { tryEncodeCc58 } from '../../../node/frontend/on/codes';
import { adminHeaders, adminRequest, request } from '../../../node/frontend/on/http';
import { submitChainSign, useChainSign, type ChainSignPrepare } from '../../../node/frontend/on/signing';
import { assertPasskey, PASSKEY_ASSERTION_HEADER } from '../../../node/frontend/on/auth';
import type { ProposalFullInfo, ProposalPageResult } from '../../../node/frontend/proposal/types';
import { LoginPage, LoginView, type HistoricalBallotInput } from '../../../node/frontend/on/login';

import type { WorkspaceKind, WorkspaceModule, WorkspaceSectionKind, WorkspaceAction, WorkspaceActionItem, WorkspaceSection, InstitutionWorkspace } from '../../../node/frontend/on/auth';
export type { WorkspaceKind, WorkspaceModule, WorkspaceSectionKind, WorkspaceAction, WorkspaceActionItem, WorkspaceSection, InstitutionWorkspace } from '../../../node/frontend/on/auth';

// 提供机构详情页共享侧边导航和内容布局。 / Provide the agency details page to share side navigation and content layout.


export interface InstitutionDetailNavItem {
  key: string;
  label: string;
  content: React.ReactNode;
  badge?: React.ReactNode;
  icon?: React.ReactNode;
}

interface Props {
  items: InstitutionDetailNavItem[];
  backAction?: {
    label: string;
    onClick: () => void;
  };
  title?: React.ReactNode;
  subtitle?: React.ReactNode;
  status?: React.ReactNode;
  headerExtra?: React.ReactNode;
  /** 首屏默认选中的 section（须在 items 内,否则回退首项）。 / The section selected by default on the first screen (must be in items, otherwise the first item will be returned). */
  initialActiveKey?: string;
}

function defaultIcon(key: string) {
  switch (key) {
    case 'info':
      return <HomeOutlined />;
    case 'roles':
      return <BankOutlined />;
    case 'assignments':
      return <TeamOutlined />;
    case 'representative':
      return <IdcardOutlined />;
    case 'accounts':
    case 'citizenpay':
      return <WalletOutlined />;
    case 'documents':
      return <FolderOpenOutlined />;
    case 'operations':
      return <HistoryOutlined />;
    default:
      return <BankOutlined />;
  }
}

export const InstitutionDetailNavLayout: React.FC<Props> = ({
  items,
  backAction,
  title,
  subtitle,
  status,
  headerExtra,
  initialActiveKey,
}) => {
  const availableItems = useMemo(
    () => items.filter((item) => item.content !== null && item.content !== undefined),
    [items],
  );
  const [activeKey, setActiveKey] = useState(() => {
    if (initialActiveKey && availableItems.some((item) => item.key === initialActiveKey)) {
      return initialActiveKey;
    }
    return availableItems[0]?.key ?? '';
  });

  useEffect(() => {
    if (!availableItems.some((item) => item.key === activeKey)) {
      setActiveKey(availableItems[0]?.key ?? '');
    }
  }, [activeKey, availableItems]);

  const activeItem = availableItems.find((item) => item.key === activeKey) ?? availableItems[0];

  if (!activeItem) return null;

  const navItemBase: React.CSSProperties = {
    width: '100%',
    minHeight: 48,
    padding: '0 14px 0 12px',
    border: '1px solid transparent',
    background: 'transparent',
    color: '#475569',
    fontSize: 14,
    fontWeight: 500,
    textAlign: 'left',
    cursor: 'pointer',
    transition: 'background 0.16s ease, color 0.16s ease, box-shadow 0.16s ease',
    borderRadius: 8,
    display: 'flex',
    alignItems: 'center',
    gap: 10,
  };

  return (
    <div
      style={{
        width: '100%',
        minHeight: '100%',
        display: 'flex',
        flexDirection: 'column',
        padding: '14px var(--detail-inset, 14px) var(--detail-inset, 14px)',
        boxSizing: 'border-box',
        flex: 1,
        borderRadius: 18,
        background: 'linear-gradient(180deg, rgba(240,253,250,0.96), rgba(248,250,252,0.96))',
        border: '1px solid rgba(204,251,241,0.8)',
        boxShadow: '0 16px 36px rgba(15,118,110,0.10)',
      }}
    >
      {(title || subtitle || status || headerExtra) && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 16,
            padding: '8px 10px 18px',
          }}
        >
          <div style={{ minWidth: 0 }}>
            {title && (
              <TypographyTitle>
                {title}
              </TypographyTitle>
            )}
            {subtitle && (
              <div
                style={{
                  marginTop: 6,
                  color: '#64748b',
                  fontSize: 13,
                  wordBreak: 'break-all',
                }}
              >
                {subtitle}
              </div>
            )}
          </div>
          {(status || headerExtra) && (
            <div
              style={{
                flex: '0 0 auto',
                display: 'flex',
                alignItems: 'center',
                gap: 10,
              }}
            >
              {status}
              {headerExtra}
            </div>
          )}
        </div>
      )}

      <div
        style={{
          display: 'grid',
          flex: 1,
          gridTemplateColumns: '196px minmax(0, 1fr)',
          alignItems: 'stretch',
          width: '100%',
          overflowX: 'auto',
        }}
      >
        <aside
          style={{
            minWidth: 196,
            padding: '10px 0 10px 10px',
            background: 'rgba(226,232,240,0.42)',
            border: '1px solid #d7ede8',
            borderRight: 0,
            borderRadius: '14px 0 0 14px',
          }}
        >
          {backAction && (
            <button
              type="button"
              onClick={backAction.onClick}
              style={{
                ...navItemBase,
                marginBottom: 10,
                color: '#0f766e',
                background: 'rgba(13,148,136,0.10)',
              }}
            >
              <span style={{ width: 18, display: 'inline-flex', justifyContent: 'center' }}>
                ↩
              </span>
              <span>{backAction.label}</span>
            </button>
          )}
          {availableItems.map((item) => {
            const active = item.key === activeItem.key;
            return (
              <button
                key={item.key}
                type="button"
                onClick={() => setActiveKey(item.key)}
                style={{
                  ...navItemBase,
                  position: 'relative',
                  marginTop: 6,
                  marginRight: active ? -1 : 10,
                  background: active ? '#ffffff' : 'transparent',
                  borderColor: active ? '#d7ede8' : 'transparent',
                  borderRightColor: active ? '#ffffff' : 'transparent',
                  color: active ? '#0f766e' : '#475569',
                  borderRadius: active ? '10px 0 0 10px' : 10,
                  boxShadow: active ? '-3px 6px 18px rgba(15,118,110,0.10)' : 'none',
                }}
              >
                {active && (
                  <span
                    style={{
                      position: 'absolute',
                      left: 0,
                      top: 10,
                      bottom: 10,
                      width: 3,
                      borderRadius: 3,
                      background: '#0d9488',
                    }}
                  />
                )}
                <span
                  style={{
                    width: 22,
                    height: 22,
                    display: 'inline-flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    borderRadius: 6,
                    background: active ? 'rgba(13,148,136,0.12)' : 'rgba(100,116,139,0.10)',
                    color: active ? '#0f766e' : '#64748b',
                  }}
                >
                  {item.icon ?? defaultIcon(item.key)}
                </span>
                <span style={{ flex: '1 1 auto', minWidth: 0 }}>{item.label}</span>
                {item.badge && (
                  <span
                    style={{
                      flex: '0 0 auto',
                      minWidth: 24,
                      padding: '2px 7px',
                      borderRadius: 999,
                      background: active ? '#ccfbf1' : '#e2e8f0',
                      color: active ? '#0f766e' : '#64748b',
                      fontSize: 12,
                      textAlign: 'center',
                    }}
                  >
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}
        </aside>
        <section
          style={{
            display: 'flex',
            flexDirection: 'column',
            minWidth: 0,
            padding: '18px var(--detail-inset, 18px) var(--detail-inset, 18px)',
            border: '1px solid #d7ede8',
            background: '#ffffff',
            borderRadius: '0 14px 14px 0',
            boxShadow: '0 12px 28px rgba(15,23,42,0.06)',
          }}
        >
          {activeItem.content}
        </section>
      </div>
    </div>
  );
};

const TypographyTitle: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <div
    style={{
      color: '#0f172a',
      fontSize: 22,
      fontWeight: 700,
      lineHeight: 1.25,
      wordBreak: 'break-word',
    }}
  >
    {children}
  </div>
);

// 个人和机构共用顶层横向导航。 / Share the top-level tab bar between personal and institution workspaces.
export function WorkspaceTabs<Key extends string>({ label, tabs, active, onChange, children }: {
  label: string;
  tabs: readonly { key: Key; title: string }[];
  active: Key;
  onChange: (key: Key) => void;
  children: (key: Key) => ReactNode;
}) {
  const id = useId();
  return (
    <div style={{ height: '100%', display: 'flex', flexDirection: 'column', minHeight: 0 }}>
      <div role="tablist" aria-label={label} style={{
        display: 'flex', gap: 6, marginBottom: 20, padding: '8px 12px',
        background: 'rgba(255,255,255,0.08)', backdropFilter: 'blur(12px)',
        borderRadius: 14, border: '1px solid rgba(255,255,255,0.1)',
        width: 'fit-content', flexWrap: 'wrap', flexShrink: 0,
      }}>
        {tabs.map((tab, index) => {
          const selected = active === tab.key;
          return <button
            key={tab.key}
            id={id + '-' + tab.key}
            type="button"
            role="tab"
            aria-selected={selected}
            aria-controls={id + '-panel-' + tab.key}
            tabIndex={selected ? 0 : -1}
            onClick={() => onChange(tab.key)}
            onKeyDown={event => {
              let next: number;
              switch (event.key) {
                case 'ArrowLeft': next = (index + tabs.length - 1) % tabs.length; break;
                case 'ArrowRight': next = (index + 1) % tabs.length; break;
                case 'Home': next = 0; break;
                case 'End': next = tabs.length - 1; break;
                default: return;
              }
              event.preventDefault();
              const target = tabs[next];
              event.currentTarget.ownerDocument.getElementById(id + '-' + target.key)?.focus();
              onChange(target.key);
            }}
            style={{
              padding: '8px 20px', borderRadius: 10, border: 'none', cursor: 'pointer',
              fontSize: 14, fontWeight: 500, transition: 'all 0.2s ease',
              background: selected ? 'linear-gradient(135deg, #0d9488, #0f766e)' : 'transparent',
              color: selected ? '#fff' : 'rgba(255,255,255,0.7)',
              boxShadow: selected ? '0 2px 8px rgba(13,148,136,0.35)' : undefined,
            }}
          >{tab.title}</button>;
        })}
      </div>
      {tabs.map(tab => <div key={tab.key} id={id + '-panel-' + tab.key} role="tabpanel"
        data-workspace-panel style={{ flex: 1, minHeight: 0, minWidth: 0, overflow: 'auto' }}
        aria-labelledby={id + '-' + tab.key} aria-hidden={tab.key !== active} hidden={tab.key !== active}>
        {children(tab.key)}
      </div>)}
    </div>
  );
}

// 治理工作台共用导航合同；各独立模块负责装配自己的页签和业务操作。
export const institutionGovernanceTabs = [
  { key: 'workbench', title: '工作台' },
  { key: 'citizenpay', title: '公民付' },
  { key: 'accounts', title: '账户管理' },
  { key: 'assignments', title: '任职管理' },
  { key: 'roles', title: '岗位管理' },
  { key: 'information', title: '机构信息' },
] as const;

type Item = { proposalId: string; displayId: string; summary: string; statusLabel: string };
type Payment = { proposalId: string; kind: string; amountFen: string; sourceAccountId: string;
  beneficiaryAccountId: string; remark: string; status: number; signed: number; required: number; canSign: boolean; signDisabledReason?: string };
type Page = { proposals: { items: Item[]; nextStartId: string | null; warning?: string };
  payments: { items: Payment[]; nextCursor: string | null } };
type NextGovernancePage = { list: keyof Page; cursor: string };
type Detail = ProposalFullInfo;
type Pending = { requestId: string; accountId: string; signature: string };
type ReceiptStatus = 'unknown' | 'awaiting_submission' | 'pending' | 'finalized' | 'finalized_failed' | 'not_broadcast' | 'pool_rejected';
type Receipt = { status: ReceiptStatus; txHash?: string };

function readPending(storage: Storage, key: string): Pending | null {
  try { return JSON.parse(storage.getItem(key) ?? 'null') as Pending | null; }
  catch (error) {
    if (error instanceof SyntaxError) return null;
    throw error;
  }
}

export function pendingGovernanceRecords(storage: Storage, scope: string, account: string): Pending[] {
  // 兼容旧版单条存储。收到原请求终态后只移除对应的签名。
  const keys = [scope];
  for (let i = 0; i < storage.length; i++) {
    const key = storage.key(i);
    if (key?.startsWith(scope + ':')) keys.push(key);
  }
  const records = new Map<string, Pending>();
  for (const key of keys) {
    const record = readPending(storage, key);
    if (record?.accountId === account && typeof record.requestId === 'string' && typeof record.signature === 'string') {
      records.set(record.requestId, record);
    }
  }
  return [...records.values()];
}

export function removeGovernanceRecord(storage: Storage, scope: string, requestId: string) {
  storage.removeItem(scope + ':' + requestId);
  const previous = readPending(storage, scope);
  if (previous?.requestId === requestId) storage.removeItem(scope);
}

const terminalReceipt = (status: ReceiptStatus) =>
  status === 'finalized' || status === 'finalized_failed' || status === 'not_broadcast' || status === 'pool_rejected';

async function governanceHttp<T>(path: string, auth: AdminAuth, init: RequestInit = {}, passkey = false) {
  const headers = new Headers(adminHeaders(auth));
  if (init.body) headers.set('content-type', 'application/json');
  if (passkey) headers.set(PASSKEY_ASSERTION_HEADER, await assertPasskey(auth));
  return request<T>(path, { ...init, headers });
}

/** 只处理节点签名交互、查询和回执；操作清单及表单由各模块装配。 */
export function useGovernanceFlow(
  auth: AdminAuth, base: string, historicalBallot?: HistoricalBallotInput, onTerminal?: () => void,
) {
  const institutionKey = `onstate-governance:${JSON.stringify([auth.institutionCidNumber, auth.personCid, auth.accountId, auth.walletEpoch])}`;
  const storageKey = historicalBallot
    ? `onstate-ballot:${JSON.stringify([institutionKey, historicalBallot.proposalId, historicalBallot.role])}`
    : institutionKey;
  const [page, setPage] = useState<Page>();
  const [selectedProposal, setSelectedProposal] = useState<{ detail: Detail; summary?: string }>();
  const [pending, setPending] = useState<Pending[]>([]);
  const [busy, setBusy] = useState(false);
  const inFlight = useRef(false);
  const [error, setError] = useState('');
  const [receipt, setReceipt] = useState('');
  const [ballotPrepared, setBallotPrepared] = useState(false);
  const { signChain, chainSignModal } = useChainSign('治理冷签');

  function load(signal?: AbortSignal, next?: NextGovernancePage) {
    const query = new URLSearchParams();
    if (next) query.set(next.list === 'proposals' ? 'start' : 'payment_cursor', next.cursor);
    return governanceHttp<Page>(`${base}/proposals?${query}`, auth, { signal }).then(result => {
      if (signal?.aborted) return;
      // 后端每次返回两张表。分页时保留未翻页的表及其游标。
      setPage(previous => next && previous ? { ...previous, [next.list]: result[next.list] } : result);
    });
  }
  useEffect(() => {
    const abort = new AbortController();
    const refreshPending = () => {
      try { setPending(pendingGovernanceRecords(localStorage, storageKey, auth.accountId)); }
      catch { setError('本机签名回执无法读取，请核对原记录'); }
    };
    refreshPending();
    window.addEventListener('storage', refreshPending);
    if (!historicalBallot) void load(abort.signal).catch(reason => {
      if (!abort.signal.aborted) setError(reason instanceof Error ? reason.message : '读取治理数据失败');
    });
    return () => { abort.abort(); window.removeEventListener('storage', refreshPending); };
  }, [auth.accessToken, storageKey, base, historicalBallot]);

  async function act(work: () => Promise<unknown>) {
    if (inFlight.current) return;
    inFlight.current = true;
    setBusy(true);
    setError('');
    try { await work(); }
    catch (reason) { setError(reason instanceof Error ? reason.message : '治理操作失败'); }
    finally { inFlight.current = false; setBusy(false); }
  }

  function keep(record: Pending) {
    localStorage.setItem(storageKey + ':' + record.requestId, JSON.stringify(record));
    setPending(pendingGovernanceRecords(localStorage, storageKey, auth.accountId));
  }

  function finish(record: Pending, result: Receipt) {
    if (terminalReceipt(result.status)) {
      removeGovernanceRecord(localStorage, storageKey, record.requestId);
      setPending(pendingGovernanceRecords(localStorage, storageKey, auth.accountId));
      onTerminal?.();
    }
    const text: Record<ReceiptStatus, string> = {
      unknown: '结果未知，原记录保留待核对',
      awaiting_submission: '尚无链上提交回执，请恢复原交易',
      pending: '已保留原交易，等待链上确认',
      finalized: '链上已确认',
      finalized_failed: '链上执行失败，原回执已归档',
      not_broadcast: '原会话已失效且未广播，可重新发起',
      pool_rejected: '原交易被节点拒绝，可重新核对并发起',
    };
    setReceipt([text[result.status], result.txHash].filter(Boolean).join(' '));
  }

  async function lookup(record: Pending) {
    const query = new URLSearchParams({ requestId: record.requestId, accountId: record.accountId });
    const result = await governanceHttp<Receipt>(`${base}/receipt?${query}`, auth);
    finish(record, result);
    return result;
  }

  async function submit(record: Pending) {
    keep(record);
    try {
      const result = await submitChainSign(auth, record.requestId, record.accountId, record.signature);
      finish(record, { status: 'finalized', txHash: result.txHash });
    } catch (error) {
      // 网络失败可能出现在交易入池后。只凭已核验的终态释放原请求。
      await lookup(record).catch(() => undefined);
      throw error;
    }
    if (!historicalBallot) await load();
  }
  async function prepare(kind: string, role: string, input: unknown) {
    if (pendingGovernanceRecords(localStorage, storageKey, auth.accountId).length) {
      throw new Error('请先核对已签名的原交易');
    }
    const prepared = await governanceHttp<ChainSignPrepare>(`${base}/prepare`, auth, {
      method: 'POST', body: JSON.stringify({ kind, role, input }),
    }, true);
    if (historicalBallot) setBallotPrepared(true);
    const expiry = (JSON.parse(prepared.signRequest) as { e?: number }).e;
    const signed = await signChain(prepared.requestId, prepared.signRequest, { expectedAccountId: auth.accountId, expiresAt: expiry });
    await submit({ requestId: prepared.requestId, ...signed });
  }
  async function selectProposal(id: string) {
    const info = await governanceHttp<Detail>(`${base}/proposals?id=${encodeURIComponent(id)}`, auth);
    const summary = page?.proposals.items.find(item => item.proposalId === id)?.summary;
    setSelectedProposal(previous => ({
      detail: info,
      summary: summary ?? (previous?.detail.meta.proposalId === id ? previous.summary : undefined),
    }));
  }
  async function oldVote(file: File) {
    if (pendingGovernanceRecords(localStorage, storageKey, auth.accountId).length) {
      throw new Error('请先核对本机未确认交易');
    }
    if (file.size > 128 * 1024) throw new Error('原投票文件过大');
    const recovered = await governanceHttp<{ status: string; txHash?: string; tx_hash?: string; requestId?: string; signature?: string }>(
      `${base}/recover`, auth, { method: 'POST', body: await file.text() }, true);
    if (recovered.status === 'recorded' || recovered.status === 'finalized') {
      setReceipt(`链上已记录这张票 ${recovered.txHash ?? ''}`.trim());
    } else if (recovered.status === 'pending') {
      setReceipt(`正在核对原交易的最终结果 ${recovered.tx_hash ?? recovered.txHash ?? ''}`);
    } else if (recovered.status === 'failed') {
      setReceipt(`原交易已最终确认，链上执行失败 ${recovered.txHash ?? ''}`);
    } else if (recovered.status === 'pool_rejected') {
      setReceipt(`原交易被节点交易池拒绝 ${recovered.txHash ?? ''}`);
    } else if (recovered.status === 'unverified') {
      setReceipt(`原记录缺少可验证的提交锚点，结果待核查 ${recovered.tx_hash ?? ''}`);
    } else if (recovered.requestId && recovered.signature) {
      await submit({requestId: recovered.requestId, accountId: auth.accountId, signature: recovered.signature});
    }
  }

  const pendingRecords = pending.map(record => <div key={record.requestId}>
    <code>{record.requestId}</code>
    <button type="button" disabled={busy} onClick={() => void act(() => lookup(record))}>查询结果</button>
    <button type="button" disabled={busy} onClick={() => void act(async () => {
      const result = await lookup(record);
      if (result.status === 'awaiting_submission' || result.status === 'pending') await submit(record);
    })}>恢复原交易</button>
  </div>);
  const feedback = <>{error && <p role="alert">{error}</p>}{receipt && <p role="status">{receipt}</p>}</>;

  const read = <T,>(path: string) => governanceHttp<T>(base + path, auth);
  const post = <T,>(path: string, body: unknown, passkey = false) =>
    governanceHttp<T>(base + path, auth, { method: 'POST', body: JSON.stringify(body) }, passkey);

  return { page, proposal: selectedProposal?.detail, proposalSummary: selectedProposal?.summary, busy, pending, blocked: busy || pending.length > 0, feedback, pendingRecords,
    act, prepare, read, post, load, selectProposal, oldVote, ballotPrepared, hasReceipt: !!receipt, signChain, chainSignModal };
}

export type GovernanceFlow = ReturnType<typeof useGovernanceFlow>;

function ProposalVote({ auth, base, ballot, onRecorded }: {
  auth: AdminAuth; base: string; ballot: HistoricalBallotInput; onRecorded: () => void;
}) {
  const flow = useGovernanceFlow(auth, base, ballot, onRecorded);
  return <section aria-label="原提案表决确认">
    {flow.feedback}{flow.pendingRecords}
    <Button type="primary" disabled={flow.blocked || flow.ballotPrepared}
      onClick={() => void flow.act(() => flow.prepare('vote', ballot.role, { id: ballot.proposalId, approve: ballot.approve }))}>
      {ballot.approve ? '签名并投赞成票' : '签名并投反对票'}
    </Button>
    <label>导入原投票记录<input type="file" accept=".json,application/json" disabled={flow.blocked || flow.ballotPrepared}
      onChange={event => {
        const file = event.currentTarget.files?.[0];
        event.currentTarget.value = '';
        if (file) void flow.act(() => flow.oldVote(file));
      }} /></label>
    {flow.ballotPrepared && !flow.hasReceipt && !flow.pending.length && <p>如已取消签名，请关闭窗口后重新扫码。</p>}
    {flow.chainSignModal}
  </section>;
}

type GovernanceTab = typeof institutionGovernanceTabs[number]['key'];
type PublicInstitution = { cid: string; province: string | null };
type PublicInstitutionDetail = {
  representative: { familyName: string; givenName: string } | null;
  accounts: { accountName: string; accountId: string | null; balanceFen: string | null }[];
  roles: { roleName: string; roleCode: string; seats: number; assignments: { personCid: string; effective: boolean }[] }[];
};
type PublicProposal = Pick<ProposalFullInfo, 'meta' | 'fullName' | 'runtimeUpgradeDetail' | 'resolutionDestroyDetail'
  | 'internalTally' | 'jointTally' | 'referendumTally'> & { voteRoles: string[]; resolutionIssuanceTotal: string | null };
type GovernanceOperation = { key: string; title: string; ballot?: HistoricalBallotInput };

function GovernanceOperationDialog({ base, module, cid, operation, onClose, onRecorded, render }: {
  base: string; module: string; cid: string; operation: GovernanceOperation; onClose: () => void;
  onRecorded: () => void; render: (key: string, auth: AdminAuth) => ReactNode;
}) {
  const [auth, setAuth] = useState<AdminAuth>();
  const [error, setError] = useState('');
  const [settingUp, setSettingUp] = useState(false);
  const [passkeyNeeded, setPasskeyNeeded] = useState(false);
  const [enrollingForVote, setEnrollingForVote] = useState(false);
  const ballot = enrollingForVote ? undefined : operation.ballot;
  const live = useRef(true);
  const session = useRef<AdminAuth | undefined>(undefined);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
      if (session.current && !session.current.accessToken.startsWith('ballot.')) void adminLogout(session.current);
    };
  }, []);

  function accept(receipt: AdminIdentifyResult & { accessToken: string }) {
    if (!live.current || receipt.institutionCidNumber !== cid
        || receipt.accessToken.startsWith('ballot.') !== Boolean(ballot)) {
      if (live.current) setError('本次操作需要当前机构对应的身份或原提案票据');
      if (!receipt.accessToken.startsWith('ballot.')) void adminLogout(receipt).catch(() => undefined);
      return;
    }
    setError('');
    if (enrollingForVote && !receipt.setupRequired) {
      void adminLogout(receipt);
      setEnrollingForVote(false);
      return;
    }
    session.current = receipt;
    setAuth(receipt);
  }

  async function setup() {
    if (!auth || settingUp) return;
    setSettingUp(true);
    setError('');
    try {
      await registerPasskey(auth);
      const checked = await checkAdminAuth(auth);
      if (!live.current || checked.institutionCidNumber !== cid) return;
      if (enrollingForVote && !checked.setupRequired) {
        void adminLogout(auth);
        session.current = undefined;
        setAuth(undefined);
        setEnrollingForVote(false);
      } else setAuth({ ...auth, ...checked });
    } catch (error) {
      if (live.current) setError(error instanceof Error ? error.message : 'Passkey 设置失败');
    } finally {
      if (live.current) setSettingUp(false);
    }
  }

  return <Modal open title={operation.title} width="min(960px, 96vw)" onCancel={onClose} footer={null}>
    {error && <Alert type="error" showIcon message={error} />}
    {!auth && passkeyNeeded && ballot && <Button onClick={() => {
      setPasskeyNeeded(false);
      setEnrollingForVote(true);
    }}>先设置本人 Passkey</Button>}
    {!auth ? <LoginView<AdminIdentifyResult> key={String(enrollingForVote)} requestedModule={module} request={request} requiredInstitutionCid={cid}
      historicalBallot={ballot} confirmBinding={ballot ? undefined : binding => {
        if (binding.candidateId !== cid) return Promise.reject(new Error('节点绑定机构与当前操作不符'));
        return confirmNodeBinding(binding);
      }}
      onAdminLogin={accept} report={{
        ...notice,
        error: (error, fallback) => {
          if (ballot && String(error).includes('Passkey')) setPasskeyNeeded(true);
          return notice.error(error, fallback);
        },
      }} renderCandidateCid={value => <IdentityCidText value={value} />} />
      : auth.setupRequired ? <Button loading={settingUp} onClick={() => void setup()}>设置 Passkey 后继续</Button>
      : operation.ballot ? <ProposalVote auth={auth} base={base} ballot={operation.ballot} onRecorded={onRecorded} />
      : render(operation.key, auth)}
  </Modal>;
}

export function PublicGovernanceWorkbench({ module, title, actions, render }: {
  module: string; title: string; actions: readonly { key: string; title: string }[];
  render: (key: string, auth: AdminAuth) => ReactNode;
}) {
  const base = `/api/onstate/${module}/governance`;
  const [institutions, setInstitutions] = useState<PublicInstitution[]>([]);
  const [requestedCid, setRequestedCid] = useState(() => new URLSearchParams(window.location.search).get('cid') ?? '');
  const [error, setError] = useState('');
  useEffect(() => {
    const controller = new AbortController();
    void request<PublicInstitution[]>(base + '/public?view=institutions', { signal: controller.signal })
      .then(items => { if (!controller.signal.aborted) setInstitutions(items); })
      .catch(reason => { if (!controller.signal.aborted) setError(String(reason)); });
    return () => controller.abort();
  }, [base]);
  const cid = institutions.some(item => item.cid === requestedCid) ? requestedCid : institutions[0]?.cid;
  return <section aria-label={title}>
    <h2>{title}</h2>
    {institutions.length > 1 && <Select aria-label="选择省级机构" value={cid} onChange={setRequestedCid}
      options={institutions.map(item => ({ value: item.cid, label: item.province || item.cid }))} />}
    {error && <Alert type="error" showIcon message={error} />}
    {cid && <PublicGovernanceInstitution key={cid} {...{ base, module, cid, title, actions, render }} />}
  </section>;
}

function PublicGovernanceInstitution({ base, module, cid, title, actions, render }: {
  base: string; module: string; cid: string; title: string; actions: readonly { key: string; title: string }[];
  render: (key: string, auth: AdminAuth) => ReactNode;
}) {
  const [tab, setTab] = useState<GovernanceTab>('workbench');
  const [page, setPage] = useState<ProposalPageResult>();
  const [selection, setSelection] = useState<{ id: string; summary?: string }>();
  const [proposal, setProposal] = useState<PublicProposal>();
  const [institution, setInstitution] = useState<PublicInstitutionDetail>();
  const [cursor, setCursor] = useState<string>();
  const [refresh, setRefresh] = useState(0);
  const [error, setError] = useState('');
  const [operation, setOperation] = useState<GovernanceOperation>();
  const selectedId = selection?.id;
  useEffect(() => {
    const controller = new AbortController();
    const query = new URLSearchParams({ cid });
    function load<T>(view: string, accept: (result: T) => void) {
      query.set('view', view);
      void request<T>(base + '/public?' + query, { signal: controller.signal })
        .then(result => { if (!controller.signal.aborted) accept(result); })
        .catch(reason => { if (!controller.signal.aborted) setError(String(reason)); });
    }
    setError('');
    if (tab === 'workbench') {
      if (cursor) query.set('start', cursor);
      load<ProposalPageResult>('proposals', setPage);
      query.delete('start');
      if (selectedId) {
        query.set('id', selectedId);
        load<PublicProposal>('proposal', setProposal);
      }
    } else if (tab !== 'citizenpay') load<PublicInstitutionDetail>('institution', setInstitution);
    return () => controller.abort();
  }, [base, cid, tab, selectedId, cursor, refresh]);

  const authorized = (key: string, title: string) => <Button onClick={() => setOperation({ key, title })}>{title}</Button>;
  const workbench = <DirectoryCard title="提案列表" actions={<div role="group" aria-label="工作台操作按钮" style={directoryActionStyle}>
    {actions.map(action => <Button key={action.key} autoInsertSpace={false} onClick={() => setOperation(action)}>{action.title}</Button>)}
  </div>}>
    {page?.warning && <p role="status">{page.warning}</p>}
    <Button onClick={() => setRefresh(value => value + 1)}>刷新</Button>
    {authorized('payments', '查看及签署付款')}
    <ul>{page?.items.map(item => <li key={item.proposalId}>
      <button type="button" onClick={() => {
        if (item.proposalId !== selectedId) setProposal(undefined);
        setSelection({ id: item.proposalId, summary: item.summary });
      }}>{item.displayId}</button> {item.summary} {item.statusLabel}
    </li>)}</ul>
    {page?.nextStartId && <Button onClick={() => setCursor(page.nextStartId ?? undefined)}>下一页提案</Button>}
    {cursor && <Button onClick={() => setCursor(undefined)}>返回首页提案</Button>}
    {proposal && proposal.meta.proposalId === selectedId && <section aria-label="提案详情">
      <h3>提案 {proposal.meta.proposalId}</h3>
      <p>{selection?.summary || proposal.fullName}</p>
      {proposal.resolutionDestroyDetail && <p>销毁 {proposal.resolutionDestroyDetail.amountFen} 分</p>}
      {proposal.resolutionIssuanceTotal && <p>发行 {proposal.resolutionIssuanceTotal} 分</p>}
      {proposal.runtimeUpgradeDetail && <p>{proposal.runtimeUpgradeDetail.reason}　WASM 哈希 <code>{proposal.runtimeUpgradeDetail.codeHashHex}</code></p>}
      {([['内部表决', proposal.internalTally], ['机构联合表决', proposal.jointTally], ['公投', proposal.referendumTally]] as const)
        .map(([label, tally]) => tally && <p key={label}>{label}　赞成 {tally.yes}　反对 {tally.no}</p>)}
      {proposal.voteRoles.map(role => <div key={role}>
        {proposal.voteRoles.length > 1 && <span>{role}</span>}
        {[true, false].map(approve => <Button key={String(approve)} autoInsertSpace={false} onClick={() => setOperation({
          key: 'vote', title: approve ? '确认赞成票' : '确认反对票',
          ballot: { institutionCid: cid, proposalId: proposal.meta.proposalId, role, approve },
        })}>{approve ? '赞成' : '反对'}</Button>)}
      </div>)}
    </section>}
  </DirectoryCard>;
  const panels: Record<GovernanceTab, ReactNode> = {
    workbench,
    citizenpay: authorized('citizenpay', '办理公民付'),
    accounts: <>{authorized('accounts', '办理账户操作')}<ul>{institution?.accounts.map(account =>
      <li key={account.accountId ?? account.accountName}>{account.accountName}　{account.accountId}　{account.balanceFen ?? '—'} 分</li>)}</ul></>,
    assignments: <>{authorized('assignments', '办理任职操作')}<ul>{institution?.roles.flatMap(role => role.assignments
      .filter(item => item.effective).map(item => <li key={role.roleCode + ':' + item.personCid}>{role.roleName}　{item.personCid}</li>))}</ul></>,
    roles: <>{authorized('roles', '办理岗位操作')}<ul>{institution?.roles.map(role =>
      <li key={role.roleCode}>{role.roleName}　{role.seats} 席</li>)}</ul></>,
    information: <><p>{title}　机构 CID <IdentityCidText value={cid} /></p>
      {institution?.representative && <p>法定代表人　{institution.representative.familyName}{institution.representative.givenName}</p>}</>,
  };
  return <>
    {error && <Alert type="error" showIcon message={error} />}
    <WorkspaceTabs label={title} tabs={institutionGovernanceTabs} active={tab} onChange={setTab}>
      {key => key === tab ? panels[key] : null}
    </WorkspaceTabs>
    {operation && <GovernanceOperationDialog {...{ base, module, cid, operation, render }}
      onClose={() => setOperation(undefined)} onRecorded={() => setRefresh(value => value + 1)} />}
  </>;
}

export function GovernanceWorkbench({ auth, flow, actions, children }: {
  auth: AdminAuth; flow: GovernanceFlow; actions: ReactNode; children?: ReactNode;
}) {
  const { page, proposal, proposalSummary, busy, pending, act, prepare, selectProposal, oldVote, load, chainSignModal } = flow;
  const freeze = proposal?.frozenVoteView;
  const mayVote = freeze?.status === 0 && !freeze.scopeError && BigInt(freeze.blockNumber) <= BigInt(freeze.endBlock)
    && ((freeze.kind === 0 && freeze.stage === 0) || (freeze.kind === 1 && freeze.stage === 1));
  const votes = mayVote && freeze ? freeze.roles.filter(role => role.cidNumber === auth.institutionCidNumber && !role.error
    && role.voters.some(voter => voter.personCid === auth.personCid && voter.accountId === auth.accountId && voter.vote === null && !voter.voteError)) : [];

  let proposalPanel: ReactNode;
  if (proposal) {
    proposalPanel = <section aria-label="提案详情">
      <h3>提案 {proposal.meta.proposalId}</h3>
      {proposalSummary && <p>{proposalSummary}</p>}
      {proposal.resolutionDestroyDetail && <p>销毁 {proposal.resolutionDestroyDetail.amountFen} 分　账户 {proposal.resolutionDestroyDetail.institutionAccountId}</p>}
      {proposal.resolutionIssuanceDetail && <><p>发行 {proposal.resolutionIssuanceDetail.totalAmountFen} 分　{proposal.resolutionIssuanceDetail.reason}</p>
        <ul>{proposal.resolutionIssuanceDetail.allocations.map(row => <li key={row.recipientAccountId}>{row.recipientAccountId}　{row.amountFen} 分</li>)}</ul></>}
      {proposal.runtimeUpgradeDetail && <p>{proposal.runtimeUpgradeDetail.reason}　WASM 哈希 <code>{proposal.runtimeUpgradeDetail.codeHashHex}</code></p>}
      {([['内部表决', proposal.internalTally], ['机构联合表决', proposal.jointTally], ['公投', proposal.referendumTally]] as const)
        .map(([title, tally]) => tally && <p key={title}>{title}　赞成 {tally.yes}　反对 {tally.no}</p>)}
      {votes.map(({ roleCode }) => <div key={roleCode}>
        <span>{roleCode}</span>{[true, false].map(approve => <button key={String(approve)} type="button" disabled={busy || pending.length > 0}
          onClick={() => void act(async () => { await prepare('vote', roleCode, {id: proposal.meta.proposalId, approve}); await selectProposal(proposal.meta.proposalId); })}>
          {approve ? '赞成' : '反对'}
        </button>)}
      </div>)}
    </section>;
  }

  return <DirectoryCard title="治理操作" actions={
    <div role="group" aria-label="工作台操作按钮"
      style={directoryActionStyle}>{actions}</div>
  }>
    {flow.feedback}{flow.pendingRecords}{children}
    <section aria-label="治理提案列表">
      <h3>提案列表</h3>
      <button type="button" disabled={busy} onClick={() => void act(() => load())}>刷新</button>
      <label>导入原投票文件<input type="file" accept="application/json,.json" disabled={busy} onChange={event => {
        const file = event.target.files?.[0];
        if (file) void act(() => oldVote(file));
        event.target.value = '';
      }} /></label>
      {page?.proposals.warning && <p role="status">{page.proposals.warning}</p>}
      <ul>{page?.proposals.items.map(item => <li key={item.proposalId}>
        <button type="button" disabled={busy} onClick={() => void act(() => selectProposal(item.proposalId))}>{item.displayId}</button>
        {' '}{item.summary} {item.statusLabel}
      </li>)}</ul>
      {page?.proposals.nextStartId && <button type="button" disabled={busy} onClick={() => void act(() => load(undefined, { list: 'proposals', cursor: page.proposals.nextStartId! }))}>下一页提案</button>}
      {proposalPanel}
    </section>
    <section aria-label="付款列表"><h3>付款列表</h3>
      <ul>{page?.payments.items.map(payment => <li key={payment.proposalId}>
        <p>{payment.proposalId}　{payment.amountFen} 分　{payment.signed}/{payment.required}
          {' '}{payment.status === 3 ? '已执行' : payment.status === 2 ? '已过期' : '待签署'}</p>
        <p>{payment.sourceAccountId} → {payment.beneficiaryAccountId} {payment.remark}</p>
        {payment.signDisabledReason && <p>{payment.signDisabledReason}</p>}
        {payment.canSign && <button type="button" disabled={busy || pending.length > 0}
          onClick={() => void act(() => prepare('payment_sign', 'ACCOUNT_ADMINISTRATOR', { id: payment.proposalId }))}>确认付款</button>}
      </li>)}</ul>
      {page?.payments.nextCursor && <button type="button" disabled={busy} onClick={() => void act(() => load(undefined, { list: 'payments', cursor: page.payments.nextCursor! }))}>下一页付款</button>}
    </section>
    {chainSignModal}
  </DirectoryCard>;
}

/** 公民付可用时交给独立模块；不可用时只读本机构的既有账户。 */
export function GovernanceCitizenPay({ auth }: { auth: AdminAuth }) {
  try {
    moduleView('citizenpay', 'CitizenPayPanel');
  } catch {
    return <CitizenPayUnavailable key={auth.institutionCidNumber + ':' + auth.accessToken} auth={auth} />;
  }
  return <InstitutionCitizenPay auth={auth} frame={DirectoryCard} />;
}

function CitizenPayUnavailable({ auth }: { auth: AdminAuth }) {
  const [account, setAccount] = useState<string | null>();
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let active = true;
    void getOwnInstitution(auth).then(detail => {
      if (!active) return;
      if (detail.institution.cidNumber !== auth.institutionCidNumber) {
        setFailed(true);
        return;
      }
      const record = detail.accounts.find(row => row.cidNumber === auth.institutionCidNumber && row.accountKind === 'pay');
      setAccount(record?.accountId ?? null);
    }).catch(() => {
      if (active) setFailed(true);
    });
    return () => { active = false; };
  }, [auth]);

  return <DirectoryCard title="公民付">
    <Alert type="warning" showIcon message="公民付模块暂不可用" />
    {failed ? <p role="alert">读取本机构公民付账户失败</p>
      : account === undefined ? <p role="status">正在读取本机构公民付账户</p>
        : account === null ? <p>本机构无公民付账户</p>
          : <p>机构公民付账户 <code>{tryEncodeCc58(account)}</code></p>}
  </DirectoryCard>;
}

export function GovernanceOperationForm({ title, roles, disabled, submitLabel = '核对并签名', onSubmit, children }: {
  title: string; roles: readonly string[]; disabled: boolean; submitLabel?: string;
  onSubmit: (form: FormData, role: string) => void; children: ReactNode;
}) {
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const role = governanceField(form, 'role');
    if (!disabled && roles.includes(role)) onSubmit(form, role);
  }
  return <form onSubmit={submit} aria-label={title}>
    <h3>{title}</h3>
    <Space wrap>
      <label>办理岗位<select name="role" required>
        {roles.map(role => <option key={role}>{role}</option>)}
      </select></label>
      {children}
      <Button htmlType="submit" type="primary" disabled={disabled}>{submitLabel}</Button>
    </Space>
  </form>;
}

export function governanceField(form: FormData, name: string) {
  return String(form.get(name) ?? '').trim();
}

export async function governanceWasm(form: FormData) {
  const file = form.get('wasm');
  if (!(file instanceof File) || file.size === 0 || file.size > 5 * 1024 * 1024) {
    throw new Error('请选择不超过 5 MB 的 WASM 文件');
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  let data = '';
  for (let start = 0; start < bytes.length; start += 16384) {
    data += String.fromCharCode(...bytes.subarray(start, start + 16384));
  }
  return btoa(data);
}

export type GovernanceOptions = { recipients?: string[]; pow?: Record<string, number> };

type GrandpaSigner = { role: string; person: string; account: string };
type GrandpaDraft = { draftId: string; role: string; oldPublicKey: string; newPublicKey: string; signers: GrandpaSigner[] };
type GrandpaStatus = { pending: boolean; newPublicKey?: string; txHash?: string;
  draft?: (GrandpaDraft & { approved: string[]; ready: boolean }) | null };
type GrandpaBegin = { role: string; password: string; emergency: boolean; all_administrators: boolean };

/** 两个储委会共享联署续办与回扫，发起表单和入口由模块提供。 */
export function useGrandpaApprovals(flow: GovernanceFlow) {
  const [status, setStatus] = useState<GrandpaStatus>();
  const [draft, setDraft] = useState<GrandpaDraft>();
  const [approved, setApproved] = useState<string[]>([]);
  const [ready, setReady] = useState(false);

  async function refresh() {
    setStatus(undefined);
    setDraft(undefined);
    const current = await flow.post<GrandpaStatus>('/grandpa', { action: 'status' });
    setStatus(current);
    setDraft(current.txHash ? undefined : current.draft ?? undefined);
    setApproved(current.draft?.approved ?? []);
    setReady(current.draft?.ready ?? false);
  }

  async function begin(input: GrandpaBegin) {
    const change = await flow.post<Omit<GrandpaDraft, 'role'>>('/grandpa', { action: 'begin', ...input }, true);
    setDraft({ ...change, role: input.role });
    setApproved([]);
    setReady(false);
  }

  async function collect(active: GrandpaDraft, signer: GrandpaSigner) {
    const approval = await flow.post<{requestId: string; requestJson: string}>('/grandpa', {
      action: 'approval', draft: active.draftId, role: signer.role, person: signer.person,
    });
    const signed = await flow.signChain(approval.requestId, approval.requestJson, {
      expectedAccountId: signer.account, captureResponse: true,
    });
    const result = await flow.post<{ready: boolean}>('/grandpa', {
      action: 'collect', draft: active.draftId, approval: approval.requestId, response: signed.response,
    });
    setApproved(old => [...old, signer.role + ':' + signer.person]);
    setReady(result.ready);
  }

  const controls = draft && <section aria-label="验证密钥联署">
    <p>现用公钥 <code>{draft.oldPublicKey}</code>　候选公钥 <code>{draft.newPublicKey}</code></p>
    <Space wrap>
      {draft.signers.map(signer => {
        const id = signer.role + ':' + signer.person;
        return <Button key={id} disabled={flow.blocked || approved.includes(id)}
          onClick={() => void flow.act(() => collect(draft, signer))}>
          {signer.role} {signer.person} {approved.includes(id) ? '已联署' : '联署'}
        </Button>;
      })}
      <Button disabled={flow.blocked || !ready} onClick={() => void flow.act(async () => {
        await flow.prepare('grandpa', draft.role, { draft: draft.draftId });
        setDraft(undefined);
      })}>签名提交换钥</Button>
    </Space>
  </section>;
  return { status, hasDraft: !!draft, refresh, begin, controls };
}

// 通用机构工作台壳:只负责三段式导航和区块挂载,业务内容由各机构工作台注入。 / General institutional workbench shell: only responsible for three-segment navigation and block mounting, and the business content is injected by the workbench of each institution.


export type WorkspaceShellProps = {
  workspace: InstitutionWorkspace;
  operations: ReactNode;
  display: ReactNode;
  records: ReactNode;
};

const sectionNodes: Record<WorkspaceSectionKind, keyof Pick<WorkspaceShellProps, 'operations' | 'display' | 'records'>> = {
  operations: 'operations',
  display: 'display',
  records: 'records',
};

export function WorkspaceShell({ workspace, operations, display, records }: WorkspaceShellProps) {
  const sections = useMemo(() => {
    return workspace.workspace_sections.length > 0
      ? workspace.workspace_sections
      : [
          { workspace_section: 'operations' as const, workspace_section_title: '操作', workspace_actions: [] },
          { workspace_section: 'display' as const, workspace_section_title: '显示', workspace_actions: [] },
          { workspace_section: 'records' as const, workspace_section_title: '记录', workspace_actions: [] },
        ];
  }, [workspace.workspace_sections]);
  const [activeSection, setActiveSection] = useState<WorkspaceSectionKind>(sections[0].workspace_section);

  useEffect(() => {
    setActiveSection(sections[0].workspace_section);
  }, [sections]);

  const bodyBySection = { operations, display, records };
  const activeNodeKey = sectionNodes[activeSection] ?? 'display';

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 16,
          flexWrap: 'wrap',
        }}
      >
        <Typography.Title level={3} style={{ margin: 0, color: '#ffffff' }}>
          {workspace.workspace_title}
        </Typography.Title>
        <Segmented
          value={activeSection}
          onChange={(value) => setActiveSection(value as WorkspaceSectionKind)}
          options={sections.map((section) => ({
            label: section.workspace_section_title,
            value: section.workspace_section,
          }))}
        />
      </div>
      <div>{bodyBySection[activeNodeKey]}</div>
    </div>
  );
}

// 按后端清单展示通用机构操作、资料和记录。 / Display the operations, data and records of general institutions according to the back-end list.


// 通用机构工作台。未落专属 UI 的机构先使用三段式通用壳。 / General institutional workbench. Institutions that have not dropped the exclusive UI should use the three-stage universal shell first.


export type GenericWorkspaceProps = {
  auth: AdminAuth;
  requestedModule?: string | null;
};

function GenericOperations({ auth, requestedModule }: GenericWorkspaceProps) {
  // 通用账户及岗位入口保留；内嵌业务页由实际模块声明提供，不编入模块名单。 / General accounts and post entrances are retained; the embedded business page is provided by the actual module declaration and is not included in the module list.
  const pages = moduleEntries(auth).filter(asset => !asset.workspace
    && resolveModuleLanding(auth, asset.id) === 'embedded').map(asset => {
    const View = moduleView<{ auth: AdminAuth }>(asset.id, asset.exports[0]);
    return { key: `module:${asset.id}`, label: asset.id, content: <View auth={auth} /> };
  });
  return <InstitutionDetailNavLayout initialActiveKey={requestedModule ? `module:${requestedModule}` : 'accounts'} items={[
    {key:'accounts',label:'账户管理',content:<AccountManageSection auth={auth}/>},
    {key:'citizenpay',label:'公民付',content:<InstitutionCitizenPay auth={auth}/>},
    {key:'governance',label:'机构治理',content:<InstitutionFundsPanel auth={auth} cidNumber={auth.institutionCidNumber} layout="governance"/>},
    {key:'roles',label:'岗位管理',content:<RolesView auth={auth} cidNumber={auth.institutionCidNumber}/>},
    {key:'assignments',label:'任职管理',content:<AssignmentsView auth={auth} cidNumber={auth.institutionCidNumber}/>},
    {key:'representative',label:'法定代表人',content:<RepresentativeView auth={auth} cidNumber={auth.institutionCidNumber}/>},
    ...pages,
  ]}/>;
}

function GenericDisplay({ auth }: GenericWorkspaceProps) {
  return <OwnInstitutionInfoPanel auth={auth} />;
}

function GenericRecords() {
  return <Empty description="暂无记录" />;
}

export function GenericWorkspace({ auth, requestedModule }: GenericWorkspaceProps) {
  const workspace = auth.workspace;
  if (!workspace) return null;
  return (
    <WorkspaceShell
      workspace={workspace}
      operations={<GenericOperations auth={auth} requestedModule={requestedModule} />}
      display={<GenericDisplay auth={auth} />}
      records={<GenericRecords />}
    />
  );
}

// 机构工作台路由。工作台类型由后端按准确机构 CID 下发，前端不得自行猜测权限。 / Organizational workbench routing. The workbench type is issued by the back-end according to the accurate organization CID, and the front-end is not allowed to guess the authority by itself.


export type WorkspaceRouterProps = {
  auth: AdminAuth;
  requestedModule?: string | null;
  capabilities: CapabilitySet;
};

export function WorkspaceRouter({
  auth,
  requestedModule,
  capabilities,
}: WorkspaceRouterProps) {
  const [selectedModule, setSelectedModule] = useState(requestedModule ?? null);
  useEffect(() => {
    setSelectedModule(requestedModule ?? null);
  }, [requestedModule, auth.accessToken, auth.institutionCidNumber]);
  if (!auth.workspace) {
    return <Alert type="error" showIcon message="后端未返回机构工作台，已拒绝加载页面" />;
  }
  // 未完成首次设置只显示原密钥设置入口，不能渲染业务页面。 / If the first setting is not completed, only the original key setting entrance will be displayed, and the business page cannot be rendered.
  if (auth.setupRequired) return <PasskeySetup />;
  if (auth.roleCodes.length && auth.roleCodes.every(role => role.startsWith('LOCAL_'))) {
    if (auth.localPermissions === undefined) return <Spin />;
    return <Space direction="vertical" style={{width:'100%'}}>
      {auth.localPermissions.includes('VIEW_INSTITUTION_PROFILE') && <OwnInstitutionInfoPanel auth={auth}/>}
      {auth.localPermissions.includes('VIEW_LOCAL_ROLES') && <LocalRolesPanel auth={auth} editable={false}/>}
    </Space>;
  }
  const entries = moduleEntries(auth);
  // 切换机构、岗位或模块时销毁旧页面状态，不能沿用上一业务页的未提交内容。 / Destroy the old page status when switching institutions, positions or modules, and cannot follow the unsubmitted content of the previous business page.
  const workspaceKey = `${auth.institutionCidNumber}:${auth.personCid}:${auth.roleCodes.join()}:${auth.walletEpoch}:${selectedModule ?? ''}`;
  const selector = entries.length > 1 ? <Select
    aria-label="业务模块"
    value={selectedModule ?? ''}
    style={{ minWidth: 180, marginBottom: 16 }}
    options={[{ value: '', label: '默认工作台' }, ...entries.map(entry => ({ value: entry.id, label: entry.id }))]}
    onChange={value => setSelectedModule(value || null)}
  /> : null;
  if (selectedModule != null) {
    switch (resolveModuleLanding(auth, selectedModule)) {
      case 'unavailable':
        return <>{selector}<Alert type="error" showIcon message="所选模块未加载或已不可用"
          description={moduleLoadFailure(selectedModule)}
          action={<Button onClick={() => window.location.reload()}>重试加载</Button>} /></>;
      case 'forbidden':
        return <>{selector}<Alert type="error" showIcon message="当前登录身份无权访问所选模块" /></>;
      case 'embedded':
        return <>{selector}<GenericWorkspace key={workspaceKey} auth={auth} requestedModule={selectedModule} /></>;
      case 'workspace':
        break;
    }
  }

  const authWithWorkspace = auth;
  const RegisteredWorkspace = workspaceView<WorkspaceRouterProps>(authWithWorkspace, selectedModule ?? undefined);
  if (RegisteredWorkspace) {
    return (
      <>{selector}<RegisteredWorkspace
        key={workspaceKey}
        auth={authWithWorkspace}
        capabilities={capabilities}
      /></>
    );
  }
  // 原专属工作台缺失时继续拒绝加载，不能静默改为别的机构页面。 / If the original exclusive workbench is missing, it will continue to refuse to load, and it cannot be silently changed to another institutional page.
  if (['registry', 'judicial', 'private'].includes(auth.workspace.workspace_kind)) {
    throw new Error('所需模块未装载');
  }
  return <>{selector}<GenericWorkspace key={workspaceKey} auth={authWithWorkspace} /></>;
}

function PasskeySetup() {
  const { auth } = useAuth();
  const { busy, register, refresh } = usePasskeyRegistration();
  return <Card variant="borderless" title="请先设置 Passkey 密钥">
    <p>{auth?.shortName || '当前机构'} · {`${auth?.familyName ?? ''}${auth?.givenName ?? ''}` || '管理员'}</p>
    <p>首次登录必须完成密钥设置，设置成功后进入工作台。</p>
    <Button type="primary" loading={busy} onClick={() => void register()}>设置密钥</Button>
    <Button disabled={busy} onClick={() => void refresh().catch(error => notice.error(error, '密钥状态确认失败，请重试'))}>刷新状态</Button>
  </Card>;
}

// 装配管理员认证、页面布局和当前机构工作台。 / Assembly administrator certification, page layout and current institutional workbench.


const { Header, Content } = Layout;

type SessionHeader = {
  token: string;
  familyName: string;
  givenName: string;
  shortName?: string | null;
};

function AppInner() {
  const { auth, setAuth, capabilities } = useAuth();
  const acceptLogin = useAdminLoginSession();
  const sessionRef = useRef({ auth });
  sessionRef.current = { auth };
  const token = auth?.accessToken;
  const [header, setHeader] = useState<SessionHeader | null>(null);
  const requestedModule = new URLSearchParams(window.location.search).get('module');
  const [bootstrapping, setBootstrapping] = useState(true);

  useEffect(() => {
  }, [auth?.accountId, auth?.institutionCode]);

  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    const bootstrap = async () => {
      // 复用原启动等待状态；资源失败由原错误边界处理，不改变登录凭证。 / Reuse the original startup waiting state; resource failure is handled by the original error boundary, and the login credentials are not changed.
      await initializeModules().catch(() => undefined);
      if (signal.aborted) return;
      if (sessionRef.current.auth !== auth) {
        setBootstrapping(false);
        return;
      }
      if (!auth) {
        if (!signal.aborted) setBootstrapping(false);
        return;
      }
      try {
        const checked = await checkAdminAuth(auth, signal);
        // 启动核验期间退出或换会话，迟到结果不得恢复旧登录态。 / If you exit or change the session during the activation verification, you will not be allowed to return to the old login state if you are late.
        if (signal.aborted || sessionRef.current.auth !== auth) return;
        const { familyName, givenName, shortName } = checked;
        setHeader({ token: auth.accessToken, familyName, givenName, shortName });
        const refreshedAuth: AdminAuth = {
          ...auth,
          walletEpoch: checked.walletEpoch,
          personCid: checked.personCid,
          roleCodes: checked.roleCodes,
          occupyRoles: checked.occupyRoles,
          localPermissions: checked.localPermissions,
          scopeProvinceNames: checked.scopeProvinceNames,
          setupRequired: checked.setupRequired,
          accountId: checked.accountId,
          institutionCidNumber: checked.institutionCidNumber,
          institutionCode: checked.institutionCode,
          adminLevel: checked.adminLevel ?? null,
          capabilities: checked.capabilities,
          workspace: checked.workspace ?? auth.workspace,
          scopeProvinceName: checked.scopeProvinceName ?? null,
          scopeCityName: checked.scopeCityName ?? null,
          scopeTownName: checked.scopeTownName ?? null,
          shortName: checked.shortName ?? null,
        };
        setAuth(refreshedAuth);
        writeStoredAuth(refreshedAuth);
      } catch {
        if (!signal.aborted && sessionRef.current.auth === auth) {
          clearStoredAuth();
          setAuth(null);
        }
      } finally {
        if (!signal.aborted) setBootstrapping(false);
      }
    };
    void bootstrap();
    return () => controller.abort();
  }, []);

  const headerToken = header?.token;
  useEffect(() => {
    if (!token) {
      setHeader(null);
      return;
    }
    if (bootstrapping || headerToken === token) return;
    const controller = new AbortController();
    const { auth: admin } = sessionRef.current;
    const checked = admin ? checkAdminAuth(admin, controller.signal) : null;
    void checked?.then(result => {
      const current = sessionRef.current.auth;
      if (controller.signal.aborted || current?.accessToken !== token) return;
      const { familyName, givenName } = result;
      if (sessionRef.current.auth && 'occupyRoles' in result) {
        setAuth({ ...sessionRef.current.auth, roleCodes: result.roleCodes, occupyRoles: result.occupyRoles, localPermissions: result.localPermissions });
      }
      setHeader({
        token, familyName, givenName,
        shortName: 'shortName' in result ? result.shortName : undefined,
      });
    }).catch(() => {});
    return () => controller.abort();
  }, [bootstrapping, headerToken, token, setAuth]);

  const currentHeader = header && header.token === token ? header : null;
  const headerShortName = currentHeader?.shortName?.trim() ?? '';
  const familyName = currentHeader?.familyName?.trim();
  const givenName = currentHeader?.givenName?.trim();
  const headerName = familyName && givenName ? familyName + givenName : '匿名用户';

  const onLogout = () => {
    // best-effort 通知后端销毁 session,不阻塞前端退出。 / Best-effort notifies the back-end to destroy the session without blocking the front-end exit.
    if (auth) void adminLogout(auth).catch(() => {});
    setAuth(null);
    clearStoredAuth();
    setHeader(null);
    notice.success('已退出登录');
  };

  // 同源标签可复用其他机构会话。目标不符时重新扫码，不把旧身份带入目标工作台。
  const wrongModule = !!auth && !!requestedModule && !bootstrapping
    && resolveModuleLanding(auth, requestedModule) === 'forbidden';
  const institutionLogin = <LoginView<AdminIdentifyResult> requestedModule={requestedModule} request={request}
    onAdminLogin={acceptLogin} confirmBinding={confirmNodeBinding}
    report={notice} renderCandidateCid={cid => <IdentityCidText value={cid} />} />;
  const commands = <>
        {auth && (
          <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
            <Typography.Text
              style={{
                color: '#ffffff',
                fontSize: 14,
                fontWeight: 500,
                background: 'rgba(255,255,255,0.12)',
                padding: '6px 16px',
                borderRadius: 8,
                border: '1px solid rgba(255,255,255,0.15)',
                display: 'inline-flex',
                alignItems: 'center',
                gap: 8,
              }}
            >
              {headerShortName && (
                <>
                  <span>{headerShortName}</span>
                  <span style={{ display: 'inline-flex', alignItems: 'center', justifyContent: 'center', lineHeight: 1 }}>
                    ·
                  </span>
                </>
              )}
              <span>
                {headerName}
              </span>
            </Typography.Text>
            <Button
              size="small"
              danger
              onClick={onLogout}
              style={{
                background: 'rgba(255,255,255,0.1)',
                borderColor: 'rgba(255,255,255,0.25)',
                color: '#fca5a5',
                fontWeight: 500,
                borderRadius: 8,
              }}
            >
              退出
            </Button>
          </div>
        )}
  </>;
  return <AppFrame fullHeight={!!auth} header={commands}>
      {bootstrapping ? (
        <Content
          style={{
            position: 'relative',
            zIndex: 1,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 24,
          }}
        >
          <Card bordered={false} style={{ width: 520, maxWidth: '92vw' }} loading />
        </Content>
      ) : !auth || wrongModule ? (
        <LoginPage>{institutionLogin}</LoginPage>
      ) : (
        <Content style={{ position: 'relative', zIndex: 1, padding: `16px ${WORKSPACE_INSET}px ${WORKSPACE_INSET}px`, minHeight: 0, overflow: 'auto' }}>
          <WorkbenchLayout.Provider value={workspaceLayout}>
            <WorkspaceRouter requestedModule={requestedModule} auth={auth} capabilities={capabilities} />
          </WorkbenchLayout.Provider>
        </Content>
      )}
  </AppFrame>;
}

function AppFrame({ fullHeight, header, children }: { fullHeight?: boolean; header?: ReactNode; children: ReactNode }) {
  return (
    <Layout
      style={{
        minHeight: '100vh',
        height: fullHeight ? '100dvh' : undefined,
        overflow: fullHeight ? 'hidden' : undefined,
        background: 'linear-gradient(145deg, #0f172a 0%, #134e4a 42%, #0f766e 100%)',
        backgroundAttachment: 'fixed',
        position: 'relative',
      }}
    >
      <style>{directoryStyles}</style>
      <Header
        style={{
          position: 'relative',
          zIndex: 1,
          background: 'linear-gradient(135deg, rgba(13,148,136,0.7) 0%, rgba(15,118,110,0.8) 100%)',
          backdropFilter: 'blur(12px)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          paddingInline: 32,
          height: 72,
          flexShrink: 0,
          borderBottom: '1px solid rgba(255,255,255,0.15)',
          boxShadow: '0 2px 16px rgba(0,0,0,0.12)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 16 }}>
          <div
            style={{
              width: 44,
              height: 44,
              borderRadius: 10,
              background: 'rgba(255,255,255,0.18)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              fontSize: 22,
              border: '1px solid rgba(255,255,255,0.25)',
            }}
          >
            <QrcodeOutlined style={{ color: '#fff' }} />
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', lineHeight: 1.2 }}>
            <Typography.Text style={{ color: '#ffffff', fontSize: 20, fontWeight: 700, letterSpacing: 2 }}>
              中华民族联邦共和国
            </Typography.Text>
            <Typography.Text
              style={{
                color: 'rgba(255,255,255,0.8)',
                fontSize: 13,
                fontWeight: 500,
                letterSpacing: 4,
                marginTop: 2,
              }}
            >
              链上中国平台
            </Typography.Text>
          </div>
        </div>
        {header}
      </Header>
      {children}
    </Layout>
  );
}

function PublicGovernanceLanding({ module }: { module: string }) {
  const [ready, setReady] = useState(false);
  useEffect(() => {
    const controller = new AbortController();
    void initializeModules().catch(() => undefined).finally(() => {
      if (!controller.signal.aborted) setReady(true);
    });
    return () => controller.abort();
  }, []);
  const PublicWorkspace = ready ? publicGovernanceView(module) : null;
  return <AppFrame fullHeight>
    <Content style={{ position: 'relative', zIndex: 1, padding: `16px ${WORKSPACE_INSET}px`, overflow: 'auto' }}>
      <WorkbenchLayout.Provider value={workspaceLayout}>
        {PublicWorkspace ? <PublicWorkspace /> : ready
          ? <Alert type="error" showIcon message="公开工作台模块未加载或需要更新"
            description={moduleLoadFailure(module)} action={<Button onClick={() => window.location.reload()}>重试加载</Button>} />
          : <Spin />}
      </WorkbenchLayout.Provider>
    </Content>
  </AppFrame>;
}

export default function App() {
  const module = new URLSearchParams(window.location.search).get('module');
  if (module && isPublicGovernanceModule(module)) {
    return <OnstateGovernance><PublicGovernanceLanding module={module} /></OnstateGovernance>;
  }
  return <AuthProvider><OnstateGovernance><AppInner /></OnstateGovernance></AuthProvider>;
}

// 本节点岗位的展示和编辑。
const endpoint = '/api/onstate/host/local-roles';
const permissions = [
  { value: 'VIEW_LOCAL_ROLES', label: '查看本节点岗位和人员' },
  { value: 'VIEW_INSTITUTION_PROFILE', label: '查看本机构信息' },
];

type LocalRole = { code: string; name: string; people: string[]; permissions: string[] };
type Change = { kind: 'save'; create: boolean; role: LocalRole } | { kind: 'delete'; code: string };
type Signer = { roleCode: string; personCid: string };
type Proof = Signer & { accountId: string; signature: string };
type Review = { draft: unknown; signers: Signer[]; minimumAdministrators: number };

function post<T>(auth: AdminAuth, path: string, body: unknown, headers: HeadersInit = {'Content-Type': 'application/json'}) {
  return adminRequest<T>(endpoint + path, auth, { method: 'POST', headers, body: JSON.stringify(body) });
}

export function LocalRolesPanel({ auth, editable = true, createOnOpen = false, frame: Frame, actions }: {
  auth: AdminAuth; editable?: boolean; createOnOpen?: boolean; frame?: PanelFrame; actions?: React.ReactNode;
}) {
  const [roles, setRoles] = useState<LocalRole[]>([]);
  const [error, setError] = useState<unknown>();
  const [reload, setReload] = useState(0);
  const [editor, setEditor] = useState<LocalRole>();
  const [people, setPeople] = useState('');
  const [change, setChange] = useState<Change>();
  const [review, setReview] = useState<Review>();
  const [proofs, setProofs] = useState<Proof[]>([]);
  const [busy, setBusy] = useState(false);
  const [selectedWallet, setSelectedWallet] = useState('');
  const [selectedRole, setSelectedRole] = useState<string>();
  const { signChain, chainSignModal } = useChainSign('签署本节点岗位配置');
  const canEdit = editable && auth.roleCodes.some(role => role === 'LR' || role === 'SYSTEM_ADINISTRATOR');
  useEffect(() => {
    const request = new AbortController();
    setError(undefined);
    adminRequest<LocalRole[]>(endpoint, auth, { signal: request.signal })
      .then(value => { if (!request.signal.aborted) setRoles(value); })
      .catch(failure => { if (!request.signal.aborted) setError(failure); });
    return () => request.abort();
  }, [auth, reload]);

  const begin = (role?: LocalRole) => {
    setEditor(role ?? { code: '', name: '', permissions: [], people: [] });
    setPeople(role?.people.join('\n') ?? '');
  };

  useEffect(() => {
    if (createOnOpen && canEdit) begin();
  }, [createOnOpen, canEdit]);

  async function prepare(next: Change) {
    if (busy) return;
    setBusy(true);
    try {
      const value = await post<Review>(auth, '/review', next);
      setReview(value);
      setChange(next);
      setProofs([]);
      setSelectedWallet('');
      setSelectedRole(value.signers.find(signer => signer.personCid === auth.personCid && auth.roleCodes.includes(signer.roleCode))?.roleCode);
      setEditor(undefined);
    } catch (failure) {
      notice.error(failure, '岗位审阅失败');
    } finally { setBusy(false); }
  }

  async function approve(signer: Signer) {
    if (!review || busy) return;
    setBusy(true);
    try {
      const own = signer.personCid === auth.personCid;
      const wallet = own ? auth.accountId : selectedWallet.trim() || undefined;
      const pending = await post<{ requestId: string; signRequest: string }>(
        auth, '/sign', { draft: review.draft, ...signer, accountId: wallet },
      );
      const signed = await signChain(pending.requestId, pending.signRequest);
      setProofs(previous => [...previous.filter(p => p.personCid !== signer.personCid || p.roleCode !== signer.roleCode),
        { ...signer, accountId: signed.accountId, signature: signed.signature }]);
    } catch (failure) {
      notice.error(failure, '岗位签署失败');
    } finally { setBusy(false); }
  }

  const own = review?.signers.filter(signer => signer.personCid === auth.personCid && auth.roleCodes.includes(signer.roleCode)) ?? [];
  const submitter = own.find(signer => signer.roleCode === selectedRole);
  const ready = !!review && configurationCanSubmit(review.signers, proofs, submitter, review.minimumAdministrators)
    && proofs.some(proof => proof.roleCode === selectedRole && proof.accountId === auth.accountId);

  async function apply() {
    if (!review || !ready || busy) return;
    setBusy(true);
    try {
      const headers = await passkeySubmitHeaders(auth, { 'Content-Type': 'application/json' });
      await post(auth, '/apply', {
        draft: review.draft, roleCode: selectedRole,
        approvals: proofs.map(({ roleCode, accountId, signature }) => ({ roleCode, accountId, signature })),
      }, headers);
      setReview(undefined);
      setReload(value => value + 1);
      notice.success('本节点岗位已保存');
    } catch (failure) {
      notice.error(failure, '本节点岗位保存失败');
    } finally { setBusy(false); }
  }

  const create = canEdit && <Button onClick={() => begin()}>新增链下岗位</Button>;
  const content = <>
    {error ? <Alert type="error" message="无法读取本节点岗位" action={<Button onClick={() => setReload(value => value + 1)}>重试</Button>}/>
      : <Table rowKey="code" dataSource={roles} pagination={false} columns={[
        { title: '名称', dataIndex: 'name' },
        { title: '权限', render: (_, role) => permissions.filter(p => role.permissions.includes(p.value)).map(p => p.label).join('、') },
        { title: '人员', render: (_, role) => role.people.join('、') },
        ...(canEdit ? [{ title: '操作', render: (_: unknown, role: LocalRole) => <Space>
          <Button type="link" onClick={() => begin(role)}>编辑</Button>
          <Button type="link" danger onClick={() => void prepare({kind:'delete', code:role.code})}>删除</Button>
        </Space> }] : []),
      ]}/>}
    <Modal open={!!editor} title={editor?.code ? '编辑链下岗位' : '新增链下岗位'}
      confirmLoading={busy} onCancel={() => setEditor(undefined)} onOk={() => {
        if (!editor || !editor.name.trim() || !editor.permissions.length) {
          notice.error('请填写岗位名称并选择本地权限');
          return;
        }
        void prepare({kind:'save', create: !editor.code, role: {
          ...editor, code: editor.code || 'LOCAL_' + crypto.randomUUID().replaceAll('-', ''),
          name: editor.name.trim(), people: [...new Set(people.split(/[\s,，]+/).filter(Boolean))],
        }});
      }} okText="审阅变更">
      {editor && <Form layout="vertical">
        <Form.Item label="岗位名称"><Input value={editor.name} maxLength={128}
          onChange={event => setEditor({...editor, name:event.target.value})}/></Form.Item>
        <Form.Item label="本节点权限"><Checkbox.Group value={editor.permissions} options={permissions}
          onChange={values => setEditor({...editor, permissions:values.map(String)})}/></Form.Item>
        <Form.Item label="人员 CID"><Input.TextArea value={people} placeholder="每行一个人员 CID"
          onChange={event => setPeople(event.target.value)}/></Form.Item>
      </Form>}
    </Modal>
    <Modal open={!!review} title="本节点岗位变更联署" onCancel={() => setReview(undefined)}
      onOk={() => void apply()} okText="保存" okButtonProps={{disabled: !ready}} confirmLoading={busy}>
      <Space direction="vertical" style={{ width: '100%' }}>
        <Typography.Text>{change?.kind === 'delete'
          ? '删除 ' + (roles.find(role => role.code === change.code)?.name ?? change.code)
          : change?.role.name}</Typography.Text>
        {own.length > 1 && <Select aria-label="提交岗位" value={selectedRole} onChange={setSelectedRole}
          options={own.map(signer => ({value: signer.roleCode, label: signer.roleCode === 'LR' ? '法定代表人' : '系统管理员'}))}/>}
        <Input aria-label="其他签署人的钱包" value={selectedWallet} onChange={event => setSelectedWallet(event.target.value)}
          placeholder="其他签署人的钱包地址，留空使用其主钱包"/>
        {review?.signers.map(signer => <Space key={signer.roleCode + ':' + signer.personCid}>
          <Typography.Text>{signer.roleCode === 'LR' ? '法定代表人' : '系统管理员'} {signer.personCid}</Typography.Text>
          <Button disabled={busy || proofs.some(p => p.roleCode === signer.roleCode && p.personCid === signer.personCid)}
            onClick={() => void approve(signer)}>扫码签署</Button>
        </Space>)}
      </Space>
    </Modal>
    {chainSignModal}
  </>;
  return Frame ? <Frame title="链下岗位" actions={<Space wrap>{actions}{create}</Space>}>{content}</Frame>
    : <Card title="链下岗位" extra={create}>{content}</Card>;
}

// 链上中国宿主的机构治理适配。
export function RolesView(props: RolesViewProps) {
    return <SharedRolesView {...props} localRolesPanel={LocalRolesPanel}/>;
}

function presidentialRoles(auth: AdminAuth): string[] {
    return /-PRS[A-Z0-9]-/.test(auth.institutionCidNumber)
        ? auth.roleCodes.filter(role => role === 'LR' || role === 'PRESIDENT') : [];
}

function governmentAppointmentRoles(auth: AdminAuth): string[] {
    return [...presidentialRoles(auth), ...auth.roleCodes.filter(role =>
        ['SECRETARY', 'GOVERNOR', 'DEPARTMENT_SECRETARY', 'CHIEF_OF_GENERAL_STAFF', 'COMMANDER', 'REPRESENTATIVE'].includes(role))];
}

const presidentialQuorum = (proofs: readonly { roleCode: string }[]) =>
    proofs.length === 2 && ['LR', 'PRESIDENT'].every(role => proofs.some(proof => proof.roleCode === role));

export const onstateGovernancePolicy: InstitutionGovernancePolicy = {
    externalConfiguration: {
        path: '/api/onstate/courtyard/presidential-configuration/prepare',
        review: state => state.presidentialReview,
        hasQuorum: presidentialQuorum,
    },
    officeAppointmentRoles: governmentAppointmentRoles,
    canChooseTarget: auth => auth.roleCodes.includes('SENATOR'),
    appointmentRoles(auth, target) {
        if (auth.institutionCidNumber === target.cidNumber || !target.presidentialReview) return undefined;
        const roles = presidentialRoles(auth);
        return roles.length ? roles : undefined;
    },
    hasApprovalQuorum: (signers, proofs) =>
        signers.some(signer => signer.roleCode === 'PRESIDENT') ? presidentialQuorum(proofs) : undefined,
};

export function OnstateGovernance({ children }: { children: ReactNode }) {
    return <InstitutionGovernancePolicyContext.Provider value={onstateGovernancePolicy}>{children}</InstitutionGovernancePolicyContext.Provider>;
}
