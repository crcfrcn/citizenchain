import { formatAmount } from "../client/format";
import { moduleView } from './http';
import React from 'react';
import type { AdminAuth } from './auth';
import { passkeySubmitHeaders } from './auth';
import type { PrepareInstitutionChainOutput, InstitutionAccount, MultisigChainStatus } from './orgs';
import { adminRequest, ApiError } from './http';
import { Button, Table, Tag, Form, Input, Typography, Alert, Card, Descriptions, Select, Space, Spin } from 'antd';
import type { TableColumnsType } from 'antd';
import { IdentityCidText } from '../client/cid';
import { tryEncodeCc58 } from './codes';
import { useEffect, useState, Fragment, useRef, useContext } from 'react';
import { submitChainSign, useChainSign, WalletAddressInput } from './signing';
import { notice, CID_MODAL_Z_INDEX, AmountInput, DirectOperationDialogs, OperationModal, useWorkbenchLayout, type PanelFrame } from './controls';
import type { ReactNode } from 'react';
import { BankOutlined, PlusOutlined, SwapOutlined } from '@ant-design/icons';
import { getGovernanceState, getOwnInstitution } from './orgs';

// 查询机构账户并请求新增或关闭账户的链上提案准备。 / Query the institutional account and request the on-chain proposal preparation to add or close the account.


export type { InstitutionAccount, MultisigChainStatus } from './orgs';

export async function createAccount(
  auth: AdminAuth,
  cidNumber: string,
  accountName: string,
  requestId?: string,
): Promise<PrepareInstitutionChainOutput> {
  return adminRequest<PrepareInstitutionChainOutput>(
    `/api/node/institutions/${encodeURIComponent(cidNumber)}/account/create`,
    auth,
    {
      method: 'POST',
      headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
      body: JSON.stringify({ accountName, requestId }),
    },
  );
}

export async function listAccounts(
  auth: AdminAuth,
  cidNumber: string,
): Promise<InstitutionAccount[]> {
  return adminRequest<InstitutionAccount[]>(
    `/api/node/institutions/${encodeURIComponent(cidNumber)}/accounts`,
    auth,
  );
}

export async function deleteAccount(
  auth: AdminAuth,
  cidNumber: string,
  accountName: string,
  requestId?: string,
): Promise<PrepareInstitutionChainOutput> {
  return adminRequest<PrepareInstitutionChainOutput>(
    `/api/node/institutions/${encodeURIComponent(cidNumber)}/account/${encodeURIComponent(accountName)}`,
    auth,
    {
      method: 'DELETE',
      headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
      body: JSON.stringify({ requestId }),
    },
  );
}

type AccountOperation = { id: string; kind: 'open' | 'close'; names: string[]; signed: number; required: number; executed: boolean; canSign: boolean };
type AccountOperationPage = { items: AccountOperation[]; nextCursor?: string };
function getAccountOperations(auth: AdminAuth, cid: string, cursor?: string) {
  const query = cursor ? '?' + new URLSearchParams({ cursor }) : '';
  return adminRequest<AccountOperationPage>(`/api/node/institutions/${encodeURIComponent(cid)}/account-operations${query}`, auth);
}

export type FundsKind = 'transfer' | 'fund' | 'close' | 'withdrawal';
export type FundsInput = { kind: FundsKind; sourceAccountId: string; beneficiaryAccountId?: string; amountFen: string; remark: string };
export type FundsState = {
  cidNumber: string; accounts: InstitutionAccount[]; canTransfer: boolean; canSafety: boolean;
  minimumBalanceFen: string; blockHash: string;
};
export type FundsQuote = {
  executionFeeFen: string; operationFeeFen: string; sourceBalanceFen: string; minimumBalanceFen: string;
  beneficiaryAccountId: string; blockHash: string;
};
export type FundsSign = { proposalId: string };
export type FundsProposal = {
  proposalId: string; kind: string; status: number; endBlock: number;
  sourceAccountId: string; beneficiaryAccountId: string; amountFen: string; remark: string;
  signed: number; required: number; canSign: boolean;
};
export type FundsPage = { items: FundsProposal[]; nextCursor: string | null; blockHash: string };
export const getFunds = (auth: AdminAuth, cid: string) => adminRequest<FundsState>(`/api/node/institutions/${encodeURIComponent(cid)}/funds`, auth);
export const quoteFunds = (auth: AdminAuth, cid: string, input: FundsInput) => adminRequest<FundsQuote>(`/api/node/institutions/${encodeURIComponent(cid)}/funds/quote`, auth,
  { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(input) });
export async function prepareFunds(auth: AdminAuth, cid: string, input: FundsInput, signal?: AbortSignal): Promise<PrepareInstitutionChainOutput> {
  const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }); signal?.throwIfAborted();
  return adminRequest(`/api/node/institutions/${encodeURIComponent(cid)}/funds/prepare`, auth,
    { method: 'POST', headers, signal, body: JSON.stringify(input) });
}
export function listFundsProposals(auth: AdminAuth, cid: string, cursor?: string | null, at?: string) {
  const query = new URLSearchParams(); if (cursor) query.set('cursor', cursor); if (at) query.set('at', at);
  return adminRequest<FundsPage>(`/api/node/institutions/${encodeURIComponent(cid)}/funds/proposals${query.size ? '?' + query : ''}`, auth);
}
export async function prepareFundsSign(auth: AdminAuth, cid: string, input: FundsSign, signal?: AbortSignal): Promise<PrepareInstitutionChainOutput> {
  const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }); signal?.throwIfAborted();
  return adminRequest(`/api/node/institutions/${encodeURIComponent(cid)}/funds/sign/prepare`, auth,
    { method: 'POST', headers, signal, body: JSON.stringify(input) });
}

// 展示机构链上账户列表，并按权限提供关闭自定义账户的提案入口。 / Display the list of institutional on-chain accounts, and provide the proposal entrance to close custom accounts according to permissions.


function formatBalance(fen?: string | null): string {
  if (fen == null) return '';
  try {
    const value = BigInt(fen);
    const negative = value < 0n;
    const abs = negative ? -value : value;
    const yuan = abs / 100n;
    const cents = abs % 100n;
    const yuanText = yuan.toString().replace(/\B(?=(\d{3})+(?!\d))/g, ',');
    return `${negative ? '-' : ''}${yuanText}.${cents.toString().padStart(2, '0')} 元`;
  } catch { return ''; }
}

interface Props {
  title?: string;
  accounts: InstitutionAccount[];
  loading: boolean;
  /** 是否允许在本视图发起自定义账户关闭提案；注册局详情页为只读。 / Whether to initiate a custom account closure proposal in this view; the registry details page is read-only. */
  canDelete: boolean;
  /** 仅可管理视图注入;canDelete=false 的只读视图不需要。 / Only view injection can be managed; the read-only view of canDelete=false is not required. */
  onDelete?: (accountName: string) => void;
  onCreate?: () => void;
  createDisabled?: boolean;
  beforeList?: ReactNode;
  afterList?: ReactNode;
  frame?: PanelFrame;
}

const STATUS_LABEL: Record<MultisigChainStatus, string> = {
  NOT_ON_CHAIN: '未上链',
  PENDING_ON_CHAIN: '上链中',
  ACTIVE_ON_CHAIN: '已上链',
  REVOKED_ON_CHAIN: '已注销',
};

const STATUS_COLOR: Record<MultisigChainStatus, string> = {
  NOT_ON_CHAIN: 'default',
  PENDING_ON_CHAIN: 'orange',
  ACTIVE_ON_CHAIN: 'green',
  REVOKED_ON_CHAIN: 'purple',
};

export const AccountList: React.FC<Props> = ({
  title, accounts,
  loading,
  canDelete,
  onDelete,
  onCreate,
  createDisabled,
  beforeList,
  afterList,
  frame: customFrame,
}) => {
  const [closing, setClosing] = useState<InstitutionAccount>();
  const [closingBusy, setClosingBusy] = useState(false);
  const [search, setSearch] = useState('');
  const [keyword, setKeyword] = useState('');
  const { Frame: hostFrame, Search, Pager, listStyle, tableClass, usePageSize, usePageCursor } = useWorkbenchLayout();
  const Frame = customFrame ?? hostFrame;
  const { frame, size } = usePageSize();
  const pager = usePageCursor<number>(JSON.stringify([accounts[0]?.cidNumber, keyword, size]));
  const offset = pager.cursor ?? 0;
  const term = keyword.toLowerCase();
  const matches = accounts.filter(row => !term || row.accountName.toLowerCase().includes(term)
    || (row.accountId ?? '').toLowerCase().includes(term) || tryEncodeCc58(row.accountId).toLowerCase().includes(term));

  const columns: TableColumnsType<InstitutionAccount> = [
    {
      title: '序号',
      width: 70,
      align: 'center',
      render: (_v, _row, index) => offset + index + 1,
    },
    { title: '账户名称', dataIndex: 'accountName', width: 250, align: 'center' },
    {
      title: '账户地址',
      dataIndex: 'accountId',
      width: 350,
      align: 'center',
      // 保留完整 CC58 地址。窄屏在表内横向滚动。 / Keep the full CC58 address on one line.
      render: (v: string | null) => {
        if (!v) return '-';
        return (
          <span style={{ fontSize: 11, fontFamily: 'monospace', whiteSpace: 'nowrap' }}>
            {tryEncodeCc58(v) || v}
          </span>
        );
      },
    },
    {
      title: '账户余额',
      dataIndex: 'balanceFen',
      width: 250,
      align: 'right',
      onHeaderCell: () => ({ style: { textAlign: 'center' } }),
      render: (value: string | null | undefined) => formatBalance(value) || '-',
    },
    {
      title: '链上状态',
      dataIndex: 'chainStatus',
      width: 120,
      onHeaderCell: () => ({ style: { textAlign: 'center' } }),
      render: (v: MultisigChainStatus) => (
        <Tag color={STATUS_COLOR[v] || 'default'}>{STATUS_LABEL[v] || v}</Tag>
      ),
    },
    {
      title: '创建时间',
      dataIndex: 'createdAt',
      width: 170,
      onHeaderCell: () => ({ style: { textAlign: 'center' } }),
      // 账户读侧为链上真源,链上无创建时间戳:空值显示 '-',不再回退成 1970。 / The reading side of the account is the true source on the chain, and there is no creation timestamp on the chain: the empty value shows '-', and it is no longer returned to 1970.
      render: (v: string | null) => (v ? new Date(v).toLocaleString('zh-CN') : '-'),
    },
  ];
  // 只读机构详情及仅有协议账户的列表没有可执行操作，不保留空列。 / There are no executable operations in the list of read-only institutions and the list of only agreement accounts, and no empty columns are kept.
  if (canDelete && onDelete && accounts.some(account => account.canDelete)) {
    columns.push({
      title: '操作', width: 160, align: 'center',
      render: (_value, row) => row.canDelete && row.balanceFen && row.balanceFen !== '0' ? (
        <Typography.Text type="secondary">先在机构资金转出账户余额</Typography.Text>
      ) : row.canDelete ? (
        <Button size="small" danger type="link" onClick={() => setClosing(row)}>发起注销联署</Button>
      ) : <span style={{ color: '#999', fontSize: 12 }}>-</span>,
    });
  }
  const tools = <Search label="查询账户" placeholder="请输入账户名称或地址查询"
    value={search} onChange={setSearch} onSearch={value => { setKeyword(value); pager.first(); }}
    onCreate={title ? undefined : onCreate} createDisabled={createDisabled} />;
  return <Frame title={title ?? `账户列表(${accounts.length})`} actions={title && onCreate ? <Space wrap>
    {tools}
    <Button type="primary" autoInsertSpace={false} icon={<PlusOutlined />} disabled={createDisabled} onClick={onCreate}>增加</Button>
  </Space> : tools}>
    {beforeList}
    <div ref={frame} style={listStyle}>
    <Table<InstitutionAccount> className={tableClass} tableLayout="fixed"
      scroll={{ x: Math.max(1220, columns.reduce((total, column) => total + Number(column.width), 0)) }} rowKey={row => `${row.cidNumber}|${row.accountName}`}
      loading={loading} dataSource={matches.slice(offset, offset + size)} pagination={false} columns={columns} />
    {afterList}
    {closing && <OperationModal title="发起注销账户" open dismissible confirmLoading={closingBusy}
      onCancel={() => setClosing(undefined)} okText="发起提案" okButtonProps={{ danger: true }}
      onOk={async () => {
        setClosingBusy(true);
        try { await onDelete?.(closing.accountName); setClosing(undefined); }
        catch (error) { notice.error(error, '发起注销联署失败'); }
        finally { setClosingBusy(false); }
      }}>
      <p>{closing.accountName}</p>
      <p>零余额账户须经本机构账户管理员严格过半签署后注销</p>
    </OperationModal>}
    <Pager page={pager.page} busy={loading} first={pager.first} previous={pager.previous}
      next={offset + size < matches.length ? () => pager.next(offset + size) : undefined} />
    </div>
  </Frame>;
};

// 采集自定义账户名称并发起机构账户创建提案。 / Collect custom account names and initiate institutional account creation proposals.


interface CreateAccountModalProps {
  auth: AdminAuth;
  cidNumber: string;
  fullName: string;
  /** 当前已有的账户列表(用于前端唯一性预校验) / List of existing accounts (used for front-end uniqueness pre-check) */
  existingAccounts: InstitutionAccount[];
  proposerRoles: { value: string; label: string }[];
  open: boolean;
  onCancel: () => void;
  onCreated: () => void;
}

interface FormValues {
  accountName: string;
  proposerRoleCode: string;
}

export const CreateAccountModal: React.FC<CreateAccountModalProps> = ({
  auth,
  cidNumber,
  fullName,
  existingAccounts,
  proposerRoles,
  open,
  onCancel,
  onCreated,
}) => {
  const [form] = Form.useForm<FormValues>();
  const { signChain, chainSignModal } = useChainSign('新增账户提案签名');
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (open) {
      form.resetFields();
    }
  }, [open]);

  const onSubmit = async (values: FormValues) => {
    const name = values.accountName.trim();
    const roleCode = proposerRoles.length === 1 ? proposerRoles[0].value : values.proposerRoleCode;
    if (!proposerRoles.some(role => role.value === roleCode)) return;
    if (!name) {
      notice.error('账户名称不能为空');
      return;
    }
    if (name.length > 30) {
      notice.error('账户名称最多 30 字');
      return;
    }
    // 前端预校验:同 cid 下不能重名(含协议账户) / Front-end pre-check: the name cannot be repeated under the same cid (including the agreement account)
    if (existingAccounts.some((a) => a.accountName === name)) {
      notice.error(`账户名称"${name}"在本机构下已存在`);
      return;
    }
    setSubmitting(true);
    try {
      const prepared = await createAccount(auth, cidNumber, name);
      const signed = await signChain(prepared.requestId, prepared.signRequest);
      await submitChainSign(auth, prepared.requestId, signed.accountId, signed.signature);
      notice.success('开户签名已提交，超过半数后生效');
      onCreated();
    } catch (err) {
      notice.error(err, '发起新增账户提案失败');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <>
      <OperationModal title="新建账户" open={open} onCancel={onCancel}
        confirmLoading={submitting} okText="发起提案" onOk={() => form.submit()}
        destroyOnHidden
      >
        <div style={{ marginBottom: 12 }}>
          <Typography.Text type="secondary">机构:{fullName}</Typography.Text>
          <br />
          <Typography.Text type="secondary" code style={{ fontSize: 11 }}>
            <IdentityCidText value={cidNumber} />
          </Typography.Text>
        </div>
        <Form form={form} layout="vertical" onFinish={onSubmit}>
          <Form.Item
            label="账户名称"
            name="accountName"
            rules={[
              { required: true, message: '请输入账户名称' },
              { max: 30, message: '最多 30 个字' },
            ]}
            extra={'开户须由本机构账户管理员严格过半签署。'}
          >
            <Input placeholder="如:办案账户、工资账户、采购账户..." maxLength={30} />
          </Form.Item>
          {proposerRoles.length === 1 && <Typography.Text>办理岗位：{proposerRoles[0].label}</Typography.Text>}
          {proposerRoles.length > 1 && <Form.Item
            label="办理岗位"
            name="proposerRoleCode"
            rules={[{ required: true, message: '请选择办理岗位' }]}
          >
            <Select options={proposerRoles} />
          </Form.Item>}
        </Form>
      </OperationModal>
      {chainSignModal}
    </>
  );
};

// 组合本机构账户查询及自定义账户新增和关闭提案界面。 / Combine the agency's account inquiry and custom account to add and close the proposal interface.


export type AccountManageSectionProps = {
  auth: AdminAuth;
  title?: string;
  frame?: PanelFrame;
};

export function InstitutionCitizenPay({ auth, cidNumber = auth.institutionCidNumber, accounts = [], frame: Frame, transfer = false, openTransfer = false, onTransferClose }: {
  auth: AdminAuth;
  cidNumber?: string;
  accounts?: InstitutionAccount[];
  frame?: PanelFrame;
  transfer?: boolean;
  openTransfer?: boolean;
  onTransferClose?: () => void;
}) {
  if (transfer && (cidNumber !== auth.institutionCidNumber || !auth.roleCodes?.includes('ACCOUNT_ADMINISTRATOR'))) {
    return openTransfer ? <Alert type="error" message="须由本机构账户管理员办理" /> : null;
  }
  const key = `${auth.accessToken}:${auth.roleCodes.join()}:${cidNumber}`;
  let Panel: React.ComponentType<{ accessToken: string; institutionAuth: AdminAuth; frame?: PanelFrame; transfer?: boolean; openTransfer?: boolean; onTransferClose?: () => void }> | undefined;
  if (cidNumber && auth.institutionCidNumber === cidNumber) {
    try {
      Panel = moduleView('citizenpay', 'CitizenPayPanel');
    } catch {
      // 业务模块不可用时仍展示详情中已读取的账户。 / Use the accounts already available in the institution detail.
    }
  }
  const account = accounts.find(row => row.cidNumber === cidNumber && row.accountKind === 'pay');
  if (Panel) return <Panel key={key} accessToken={auth.accessToken} institutionAuth={auth} frame={Frame} transfer={transfer} openTransfer={openTransfer} onTransferClose={onTransferClose} />;
  if (transfer) return openTransfer ? <Alert type="error" message="公民付模块暂不可用" /> : null;
  const details = <Descriptions bordered column={1} items={[
    { key: 'pay', label: '机构公民付账户', children: tryEncodeCc58(account?.accountId) },
  ]} />;
  return Frame ? <Frame title="公民付">{details}</Frame> : details;
}

function useAccountProposerState(auth: AdminAuth, cidNumber: string) {
  const [roles, setRoles] = useState<{ auth: AdminAuth; cid: string; choices: { value: string; label: string }[]; error?: boolean }>();
  useEffect(() => {
    if (!cidNumber || auth.institutionCidNumber !== cidNumber) return;
    let current = true;
    void getGovernanceState(auth, cidNumber).then(state => {
      if (!current) return;
      if (state.cidNumber !== cidNumber) { setRoles({ auth, cid: cidNumber, choices: [], error: true }); return; }
      const choices = state.roles.filter(role => role.active && role.roleCode === 'ACCOUNT_ADMINISTRATOR'
        && auth.roleCodes.includes(role.roleCode)
        && role.assignments.some(assignment => assignment.effective && assignment.personCid === auth.personCid)
        && new Set(role.assignments.filter(assignment => assignment.effective).map(assignment => assignment.personCid)).size >= 3)
        .map(role => ({ value: role.roleCode, label: role.roleName }));
      setRoles({ auth, cid: cidNumber, choices });
    }).catch(() => {
      if (current) setRoles({ auth, cid: cidNumber, choices: [], error: true });
    });
    return () => { current = false; };
  }, [auth, cidNumber]);
  return roles?.auth === auth && roles.cid === cidNumber ? roles : undefined;
}

function useAccountProposers(auth: AdminAuth, cidNumber: string) {
  return useAccountProposerState(auth, cidNumber)?.choices ?? [];
}

export function InstitutionAccounts({ auth, cidNumber, fullName, accounts, loading, onReload }: {
  auth: AdminAuth;
  cidNumber: string;
  fullName: string;
  accounts: InstitutionAccount[];
  loading: boolean;
  onReload: () => void;
}) {
  const [createFor, setCreateFor] = useState<string>();
  const proposerRoles = useAccountProposers(auth, cidNumber);
  return <>
    <AccountList key={cidNumber} title="账户管理" accounts={accounts} loading={loading} canDelete={false}
      onCreate={() => setCreateFor(cidNumber)} createDisabled={proposerRoles.length === 0} />
    <CreateAccountModal auth={auth} cidNumber={cidNumber} fullName={fullName} existingAccounts={accounts}
      proposerRoles={proposerRoles} open={createFor === cidNumber && proposerRoles.length > 0} onCancel={() => setCreateFor(undefined)}
      onCreated={() => { setCreateFor(undefined); onReload(); }} />
  </>;
}

/** 公开账户页验明本机构签名人后，沿用既有开户联署表单。 */
export function InstitutionAccountCreate({ auth, cid, name, onClose, onCreated }: {
  auth: AdminAuth; cid: string; name: string; onClose: () => void; onCreated: () => void;
}) {
  const roles = useAccountProposerState(auth, cid);
  const [accounts, setAccounts] = useState<InstitutionAccount[]>();
  const [error, setError] = useState('');
  useEffect(() => {
    let live = true;
    if (auth.institutionCidNumber === cid && auth.roleCodes.includes('ACCOUNT_ADMINISTRATOR')) {
      void listAccounts(auth, cid).then(value => { if (live) setAccounts(value); })
        .catch(reason => { if (live) setError(reason instanceof Error ? reason.message : String(reason)); });
    }
    return () => { live = false; };
  }, [auth, cid]);
  if (auth.institutionCidNumber !== cid || !auth.roleCodes.includes('ACCOUNT_ADMINISTRATOR')) {
    return <Alert type="error" message="须由本机构账户管理员办理" />;
  }
  if (error) return <Alert type="error" message={error} />;
  if (roles?.error) return <Alert type="error" message="无法读取本机构账户管理员" />;
  if (!accounts || !roles) return <Spin />;
  if (!roles.choices.length) return <Alert type="error" message="须由本机构至少三名有效账户管理员办理" />;
  return <CreateAccountModal auth={auth} cidNumber={cid} fullName={name} existingAccounts={accounts}
    proposerRoles={roles.choices} open onCancel={onClose} onCreated={() => { onCreated(); onClose(); }} />;
}

export function AccountManageSection({ auth, frame, title }: AccountManageSectionProps) {
  const [cidNumber, setCidNumber] = useState('');
  const [fullName, setFullName] = useState('');
  const [accounts, setAccounts] = useState<InstitutionAccount[]>([]);
  const [loading, setLoading] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const proposerRoles = useAccountProposers(auth, cidNumber);
  const [operations, setOperations] = useState<AccountOperation[]>([]);
  const [operationCursor, setOperationCursor] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [refreshKey, setRefreshKey] = useState(0);
  const { signChain, chainSignModal } = useChainSign('账户操作签名');

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    getOwnInstitution(auth)
      .then(async (detail) => {
        if (cancelled) return;
        const cid = detail.institution.cidNumber;
        setCidNumber(cid);
        setFullName(detail.institution.fullName ?? '');
        // 账户明细一律从链上真源读取(/accounts 后端已改链读)。 / All account details are read from the real source on the chain (/accounts back-end has been changed to chain reading).
        const [list, pending] = await Promise.all([listAccounts(auth, cid), getAccountOperations(auth, cid)]);
        if (!cancelled) {
          setAccounts(list);
          setOperations(pending.items);
          setOperationCursor(pending.nextCursor);
        }
      })
      .catch((err) => {
        if (!cancelled) notice.error(err, '加载本机构账户失败');
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [auth.accessToken, refreshKey]);

  const reload = () => setRefreshKey((v) => v + 1);

  const signOperation = async (kind: 'open' | 'close', name: string, requestId?: string) => {
    if (busy || proposerRoles.length === 0) return;
    setBusy(true);
    try {
      const prepared = kind === 'open'
        ? await createAccount(auth, cidNumber, name, requestId)
        : await deleteAccount(auth, cidNumber, name, requestId);
      const signed = await signChain(prepared.requestId, prepared.signRequest);
      await submitChainSign(auth, prepared.requestId, signed.accountId, signed.signature);
      notice.success('账户操作签名已提交');
      reload();
    } catch (err) {
      notice.error(err, '账户操作签署失败');
    } finally {
      setBusy(false);
    }
  };

  async function loadMoreOperations() {
    if (!operationCursor || busy) return;
    setBusy(true);
    try {
      const next = await getAccountOperations(auth, cidNumber, operationCursor);
      setOperations(rows => [...rows, ...next.items]);
      setOperationCursor(next.nextCursor);
    } catch (err) {
      notice.error(err, '读取账户联署失败');
    } finally {
      setBusy(false);
    }
  }

  const operationList = <>
      {operations.length > 0 && <Table aria-label="账户操作联署" rowKey="id" pagination={false}
        dataSource={operations} columns={[
          { title: '操作', render: (_, row) => row.kind === 'open' ? '开户' : '注销' },
          { title: '账户', render: (_, row) => row.names.join('、') },
          { title: '签名', render: (_, row) => row.executed ? '已执行' : `${row.signed}/${row.required}` },
          { title: '办理', render: (_, row) => row.canSign &&
            <Button disabled={busy} onClick={() => void signOperation(row.kind, row.names[0], row.id)}>签署</Button> },
        ]} />}
      {operationCursor && <Button style={frame ? { alignSelf: 'flex-end' } : undefined}
        disabled={busy} onClick={() => void loadMoreOperations()}>更多账户联署</Button>}
    </>;
  return (
    <>
      <AccountList title={title} accounts={accounts} loading={loading} canDelete={proposerRoles.length > 0}
        onDelete={name => signOperation('close', name)}
        onCreate={() => setCreateOpen(true)} createDisabled={proposerRoles.length === 0 || busy}
        frame={frame} afterList={frame ? operationList : undefined} />
      {!frame && operationList}
      <CreateAccountModal
        auth={auth}
        cidNumber={cidNumber}
        fullName={fullName}
        existingAccounts={accounts}
        proposerRoles={proposerRoles}
        open={createOpen && proposerRoles.length > 0}
        onCancel={() => setCreateOpen(false)}
        onCreated={() => {
          setCreateOpen(false);
          reload();
        }}
      />
      {chainSignModal}
    </>
  );
}

function fundsMoney(value?: string | null) {
  if (value == null) return '—';
  const amount = BigInt(value);
  return `${amount / 100n}.${String(amount % 100n).padStart(2, '0')} 元`;
}
function fundsAmount(value: string) {
  const match = /^(0|[1-9][0-9]*)(?:\.([0-9]{1,2}))?$/.exec(value.trim());
  if (!match) throw new Error('请输入最多两位小数的金额');
  return (BigInt(match[1]) * 100n + BigInt((match[2] ?? '').padEnd(2, '0'))).toString();
}
const fundKinds = new Set(['safety_fund', 'he', 'federal_citizen_security_fund']);
type FundsPanelProps = {
  auth: AdminAuth;
  cidNumber: string;
  canWrite?: boolean;
  active?: boolean;
  layout?: 'governance';
  frame?: PanelFrame;
  workbenchActions?: ReactNode;
  children?: ReactNode;
};
type FundsDialog = { kind: FundsKind; source: string; title: string };
type PendingFunds = { requestId: string; accountId: string; signature: string };

export function InstitutionFundsPanel(props: FundsPanelProps) {
  return <FundsPanel key={`${props.auth.accessToken}|${props.auth.personCid}|${props.auth.walletEpoch}|${props.auth.accountId}|${props.auth.institutionCidNumber}|${props.auth.roleCodes.join()}|${props.cidNumber}`} {...props}/>;
}
function FundsPanel({ auth, cidNumber, canWrite = true, active = true, layout, frame: Frame, workbenchActions, children }: FundsPanelProps) {
  const directDialogs = useContext(DirectOperationDialogs);
  const { inset, listStyle, surfaceClass } = useWorkbenchLayout();
  const isGovernance = layout === 'governance';
  const [operationsOpen, setOperationsOpen] = useState(false);
  const [expandedProposalIds, setExpandedProposalIds] = useState<string[]>([]);
  const [model, setModel] = useState<FundsState | null>(null), [error, setError] = useState('');
  const [proposals, setProposals] = useState<FundsProposal[]>([]), [pageError, setPageError] = useState('');
  const [cursor, setCursor] = useState<string | null>(null), [pageAt, setPageAt] = useState('');
  const [pageBusy, setPageBusy] = useState(false), [revision, setRevision] = useState(0);
  const [dialog, setDialog] = useState<FundsDialog | null>(null), [source, setSource] = useState('');
  const [target, setTarget] = useState(''), [amount, setAmount] = useState(''), [remark, setRemark] = useState('');
  const [quote, setQuote] = useState<{ key: string; value: FundsQuote } | null>(null), [quoting, setQuoting] = useState(false);
  const [busy, setBusy] = useState(false), [pending, setPending] = useState<PendingFunds | null>(null), [receipt, setReceipt] = useState('');
  const alive = useRef(true), quoteGeneration = useRef(0), operation = useRef<AbortController | null>(null);
  const { signChain, chainSignModal } = useChainSign('机构付款签名');
  useEffect(() => { alive.current = true; return () => { alive.current = false; quoteGeneration.current++; operation.current?.abort(); }; }, []);
  useEffect(() => {
    let cancelled = false;
    setModel(null); setError(''); setProposals([]); setCursor(null); setPageError(''); setPageBusy(true);
    getFunds(auth, cidNumber).then(value => { if (!cancelled) setModel(value); })
      .catch(failure => { if (!cancelled) setError(failure instanceof Error ? failure.message : '资金状态读取失败'); });
    listFundsProposals(auth, cidNumber).then(value => { if (!cancelled) { setProposals(value.items); setCursor(value.nextCursor); setPageAt(value.blockHash); } })
      .catch(failure => { if (!cancelled) setPageError(failure instanceof Error ? failure.message : '付款请求读取失败'); })
      .finally(() => { if (!cancelled) setPageBusy(false); });
    return () => { cancelled = true; };
  }, [revision, auth.accessToken, cidNumber]);
  let input: FundsInput | null = null;
  try { if (dialog) input = { kind: dialog.kind, sourceAccountId: source, beneficiaryAccountId: target.trim(), amountFen: dialog.kind === 'close' ? model?.accounts.find(account => account.accountId === source)?.balanceFen ?? '0' : fundsAmount(amount), remark }; } catch { /* 输入未完整时不发请求。 */ }
  const inputKey = input ? JSON.stringify(input) : '';
  const currentInput = useRef(inputKey); currentInput.current = inputKey;
  const quoted = input && quote?.key === inputKey ? quote.value : null;
  const locked = busy || !!pending;
  const own = canWrite && auth.institutionCidNumber === cidNumber;
  const reload = () => setRevision(value => value + 1);
  const open = (value: FundsDialog) => {
    quoteGeneration.current++; setQuote(null); setDialog(value); setSource(value.source); setTarget(''); setAmount(''); setRemark('');
  };
  const estimate = async () => {
    if (!input || locked) return;
    const request = input, key = inputKey, sequence = ++quoteGeneration.current;
    setQuoting(true); setQuote(null);
    try {
      const value = await quoteFunds(auth, cidNumber, request);
      if (alive.current && sequence === quoteGeneration.current && currentInput.current === key) setQuote({ key, value });
    } catch (failure) { if (alive.current && sequence === quoteGeneration.current) notice.error(failure, '资金估算失败'); }
    finally { if (alive.current && sequence === quoteGeneration.current) setQuoting(false); }
  };
  const signedOperation = async (prepare: (signal: AbortSignal) => ReturnType<typeof prepareFunds>) => {
    if (operation.current || pending) return;
    const controller = new AbortController(); operation.current = controller; setBusy(true);
    const check = () => { controller.signal.throwIfAborted(); if (!alive.current) throw new DOMException('closed', 'AbortError'); };
    try {
      const prepared = await prepare(controller.signal); check();
      const signed = await signChain(prepared.requestId, prepared.signRequest, {signal:controller.signal}); check();
      const original = { requestId: prepared.requestId, accountId: signed.accountId, signature: signed.signature };
      setPending(original);
      const result = await submitChainSign(auth, original.requestId, original.accountId, original.signature); check();
      setPending(null); setDialog(null); setReceipt(`交易已最终确认：${result.txHash}。以链上签署和执行结果为准。`); reload();
    } catch (failure) { if (!controller.signal.aborted && alive.current) {
      if (failure instanceof ApiError && (failure.status === 404 || failure.status === 410 || failure.code === 2005)) setPending(null);
      notice.error(failure, '资金交易未完成；结果不确定时请恢复原交易');
    } }
    finally { if (operation.current === controller) operation.current = null; if (alive.current) setBusy(false); }
  };
  const submit = () => {
    if (!input || !quoted) return;
    const request = input;
    void signedOperation(async signal => {
      const fresh = await quoteFunds(auth, cidNumber, request);
      if (fresh.executionFeeFen !== quoted.executionFeeFen || fresh.operationFeeFen !== quoted.operationFeeFen
          || fresh.minimumBalanceFen !== quoted.minimumBalanceFen) {
        throw new Error('费用或最低保留余额已变化，请重新估算后确认');
      }
      if (!alive.current || operation.current?.signal.aborted) throw new DOMException('closed', 'AbortError');
      return prepareFunds(auth, cidNumber, request, signal);
    });
  };
  const resume = async () => {
    if (!pending || operation.current) return;
    const original = pending, controller = new AbortController(); operation.current = controller; setBusy(true);
    try {
      const result = await submitChainSign(auth, original.requestId, original.accountId, original.signature);
      if (!controller.signal.aborted && alive.current) { setPending(null); setDialog(null); setReceipt(`原交易已恢复确认：${result.txHash}`); reload(); }
    } catch (failure) { if (!controller.signal.aborted && alive.current) {
      if (failure instanceof ApiError && (failure.status === 404 || failure.status === 410 || failure.code === 2005)) setPending(null);
      notice.error(failure, '原交易未完成；结果不确定时请保留当前会话继续恢复');
    } }
    finally { if (operation.current === controller) operation.current = null; if (alive.current) setBusy(false); }
  };
  const more = async () => {
    if (!cursor || pageBusy) return;
    setPageBusy(true); setPageError('');
    try {
      const page = await listFundsProposals(auth, cidNumber, cursor, pageAt);
      if (!alive.current) return;
      setProposals(old => [...new Map([...old, ...page.items].map(value => [value.proposalId, value])).values()]
        .sort((left, right) => BigInt(left.proposalId) === BigInt(right.proposalId) ? 0 : BigInt(left.proposalId) > BigInt(right.proposalId) ? -1 : 1));
      setCursor(page.nextCursor);
    } catch (failure) { if (alive.current) setPageError(failure instanceof Error ? failure.message : '读取失败'); }
    finally { if (alive.current) setPageBusy(false); }
  };
  const ordinary = model?.accounts.filter(account => account.accountKind !== 'pay' && !fundKinds.has(account.accountKind)) ?? [];
  const clearing=ordinary.find(account=>account.accountKind==='clearing');
  const first = ordinary.find(account => account.accountKind === 'main' || account.accountKind === 'named');
  const funds = model?.accounts.filter(account => fundKinds.has(account.accountKind)) ?? [];
  const stateLabel = (status: number) => ({ 0: '待签名', 2: '已过期', 3: '已执行' }[status] ?? `状态 ${status}`);
  const actionButton = (label: string, icon: ReactNode, disabled: boolean, onClick: () => void, loading = false) => (
    <Button
      disabled={disabled}
      loading={loading}
      onClick={onClick}
      style={isGovernance ? {
        width: 88, height: 88, borderRadius: 12, padding: 6, whiteSpace: 'normal',
        flexDirection: 'column', lineHeight: 1.25, overflowWrap: 'anywhere',
      } : undefined}
    >
      {isGovernance && <span aria-hidden="true" style={{ fontSize: 22 }}>{icon}</span>}
      <span>{label}</span>
    </Button>
  );
  const actions = (
    <Space wrap size={isGovernance ? 12 : undefined} style={isGovernance || Frame ? undefined : { marginBottom: 16, marginTop: error ? 12 : 0 }}>
      {workbenchActions}
      {actionButton('转账', <SwapOutlined/>, locked || !own || !model?.canTransfer || !first?.accountId,
        () => open({ kind: 'transfer', source: first?.accountId ?? '', title: '转账' }))}
      {clearing?.accountId && actionButton('清算行提款', <BankOutlined/>, locked || !own || !model?.canTransfer,
        () => open({kind:'withdrawal',source:clearing.accountId ?? '',title:'清算行经营提款'}))}
      {actionButton('转出账户全部余额', <BankOutlined/>, locked || !own || !model?.canTransfer
        || !model.accounts.some(account => account.accountKind === 'named' && account.canClose),
        () => open({ kind: 'close', source: model?.accounts.find(account => account.accountKind === 'named' && account.canClose)?.accountId ?? '', title: '转出账户全部余额' }))}
      {funds.map(account => <Fragment key={account.accountId ?? account.accountName}>
        {actionButton(`${account.accountName}转账`, <BankOutlined/>,
          locked || !own || !(account.accountKind === 'safety_fund' ? model?.canSafety : model?.canTransfer),
          () => open({ kind: 'fund', source: account.accountId ?? '', title: `${account.accountName}转账` }))}
      </Fragment>)}
    </Space>
  );
  const toggleProposalDetails = (proposalId: string) => {
    setExpandedProposalIds(ids => ids.includes(proposalId)
      ? ids.filter(id => id !== proposalId) : [...ids, proposalId]);
  };

  const refresh = <Button disabled={busy} onClick={reload}>刷新资金状态</Button>;
  const content = <>
    {children}
    {error && <Alert type="error" message="机构资金状态读取失败" description={error} action={<Button onClick={reload}>重试</Button>}/>}
    {Frame && operationsOpen && <Space wrap>{actions}{refresh}</Space>}
    {!Frame && !isGovernance && actions}
    {receipt && <Typography.Paragraph role="status">{receipt}</Typography.Paragraph>}
    {pending && <Alert type="warning" message="原交易结果尚未确认" description="继续恢复原请求，不重新认证或签名。" action={<Button loading={busy} onClick={() => void resume()}>恢复原交易</Button>}/>}
    {pageError && <Alert type="error" message="付款请求读取失败" description={pageError} action={<Button onClick={reload}>重试</Button>}/>}
    <Table<FundsProposal> className={surfaceClass} rowKey="proposalId" loading={pageBusy} pagination={false} dataSource={proposals} expandable={{
      ...(isGovernance ? { showExpandColumn: false, expandedRowKeys: expandedProposalIds } : {}),
      expandedRowRender: row => <Descriptions size="small" column={1} bordered items={[
      {key:'source',label:'付款账户',children:tryEncodeCc58(row.sourceAccountId)},
      {key:'target',label:'收款账户',children:tryEncodeCc58(row.beneficiaryAccountId)},
      {key:'end',label:'签名截止区块',children:row.endBlock},
      {key:'remark',label:'备注',children:row.remark || '无'},
    ]}/>}} scroll={{ x: 860 }} columns={[
      { title: '付款编号', dataIndex: 'proposalId' },
      { title: '类型', render: (_, row) => row.kind==='withdrawal' ? '清算行经营提款' : fundKinds.has(model?.accounts.find(account => account.accountId === row.sourceAccountId)?.accountKind ?? '') || row.kind === 'fund' ? '基金转账' : row.kind === 'close' ? '转出账户全部余额' : '转账' },
      { title: '金额', render: (_, row) => fundsMoney(row.amountFen) },
      { title: '状态', render: (_, row) => stateLabel(row.status) },
      { title: '签署进度', render: (_, row) => `已签 ${row.signed}／所需 ${row.required}` },
      { title: '操作', render: (_, row) => <Space wrap>
        {isGovernance && <Button size="small" aria-expanded={expandedProposalIds.includes(row.proposalId)}
          onClick={() => toggleProposalDetails(row.proposalId)}>详情</Button>}
        {row.canSign && <Button disabled={locked || !own} onClick={() => void signedOperation(
          signal => prepareFundsSign(auth, cidNumber, { proposalId: row.proposalId }, signal)
        )}>签署付款</Button>}
      </Space> },
    ]}/>
    {cursor && <div style={{ alignSelf: 'flex-end', marginTop: Frame ? 'auto' : 0, paddingTop: inset }}>
      <Button loading={pageBusy} onClick={() => void more()}>加载更多付款请求</Button>
    </div>}
    <OperationModal title={dialog?.title} open={active && !!dialog} onCancel={() => { quoteGeneration.current++; setDialog(null); setQuoting(false); }}
      busy={locked || quoting} zIndex={CID_MODAL_Z_INDEX.business}
      action={pending ? <Button type="primary" loading={busy} onClick={() => void resume()}>恢复原交易</Button>
        : quoted ? <Button type="primary" disabled={!own || locked} loading={busy} onClick={submit}>签名发起付款</Button>
        : <Button type="primary" disabled={!input || locked} loading={quoting} onClick={() => void estimate()}>估算费用</Button>}>
      <Space direction="vertical" size={12} style={{ width: '100%' }}>
        <label>付款账户</label>
        {dialog?.kind === 'transfer' || dialog?.kind === 'close' ? <Select aria-label="付款账户" value={source} disabled={locked} style={{ width: '100%' }} onChange={setSource}
          options={ordinary.filter(account => dialog.kind !== 'close' || account.accountKind === 'named' && account.canClose).map(account => ({ value: account.accountId ?? '', disabled: !['main', 'named'].includes(account.accountKind), label: `${account.accountName}${account.accountKind === 'stake' || account.accountKind === 'clearing' ? '（禁止普通转出）' : ''}` }))}/>
          : <Input aria-label="付款账户" value={model?.accounts.find(account => account.accountId === source)?.accountName ?? ''} readOnly/>}
        <Input aria-label="付款账户地址" value={source ? tryEncodeCc58(source) : ''} readOnly/>
        <label>收款账户</label>
        {directDialogs ? <WalletAddressInput label="收款账户" value={target} disabled={locked} onChange={setTarget}/>
          : <Input aria-label="收款账户" value={target} disabled={locked} onChange={event => setTarget(event.target.value)}/>}
        <label>金额（元）</label>{directDialogs && dialog?.kind !== 'close' ? <AmountInput aria-label="资金金额" value={amount} onChange={setAmount} disabled={locked}/> : <Input aria-label="资金金额" inputMode="decimal" value={dialog?.kind === 'close' ? fundsMoney(input?.amountFen) : (formatAmount(amount) ?? "")} disabled={locked || dialog?.kind === 'close'} onChange={event => setAmount(event.target.value.replace(/,/g, ""))}/>}
        <label>备注</label><Input aria-label="资金备注" value={remark} disabled={locked || dialog?.kind === 'close'} onChange={event => setRemark(event.target.value)}/>
        {quoted && <Descriptions column={1} size="small" bordered>
          <Descriptions.Item label="执行手续费">{fundsMoney(quoted.executionFeeFen)}</Descriptions.Item>
          <Descriptions.Item label="转出账户余额">{fundsMoney(quoted.sourceBalanceFen)}</Descriptions.Item>
          <Descriptions.Item label="签名操作费">{fundsMoney(quoted.operationFeeFen)}</Descriptions.Item>
          <Descriptions.Item label="最低保留余额">{fundsMoney(quoted.minimumBalanceFen)}</Descriptions.Item>
        </Descriptions>}
      </Space>
    </OperationModal>{active && chainSignModal}
  </>;
  if (Frame) return <Frame title="工作台" actions={<Button autoInsertSpace={false} aria-expanded={operationsOpen}
    onClick={() => setOperationsOpen(open => !open)}>操作</Button>}>{content}</Frame>;
  return <Card title={isGovernance ? actions : '机构资金治理'} extra={isGovernance ? undefined : refresh}
    style={{ ...listStyle, minHeight: isGovernance ? '100%' : 0 }}
    styles={{ body: { ...listStyle, padding: inset },
      ...(isGovernance ? { header: { paddingBlock: 16 }, title: { whiteSpace: 'normal', overflow: 'visible' } } : {}) }}>
    {content}
  </Card>;
}
