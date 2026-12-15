import { moduleView } from './modules';
import React from 'react';
import type { AdminAuth } from './auth';
import { passkeySubmitHeaders } from './auth';
import type { PrepareInstitutionChainOutput, InstitutionAccount, MultisigChainStatus } from './orgs';
import { adminRequest, ApiError } from './http';
import { Button, Popconfirm, Table, Tag, Form, Input, Modal, Typography, Alert, Card, Descriptions, Select, Space } from 'antd';
import type { TableColumnsType } from 'antd';
import { tryEncodeCc58, IdentityCidText } from './codes';
import { useEffect, useState, Fragment, useRef } from 'react';
import { submitChainSign, useChainSign } from './qr';
import { notice, CID_MODAL_Z_INDEX, DirectoryCard, DirectoryPager, DirectorySearch, directoryListStyle, useDirectoryCursor, useDirectorySize, WORKSPACE_INSET } from './controls';
import type { ReactNode } from 'react';
import { BankOutlined, SwapOutlined } from '@ant-design/icons';
import { getGovernanceState, getOwnInstitution } from './orgs';

// 查询机构账户并请求新增或关闭账户的链上提案准备。 / Query the institutional account and request the on-chain proposal preparation to add or close the account.


export type { InstitutionAccount, MultisigChainStatus } from './orgs';

// 新增机构自定义账户 = 发起本机构「新增账户」内部投票提案(runtime call 7)。 / New institution custom account = initiate the internal voting proposal of the institution's "new account" (runtime call 7).
// 返回 sign_request,交由 useChainSign 扫码/钱包签名后提交 /api/admin/chain/submit。 / Return sign_request, submit to useChainSign to scan the code/wallet signature and submit /api/admin/chain/submit.
export async function createAccount(
  auth: AdminAuth,
  cidNumber: string,
  accountName: string,
  proposerRoleCode: string,
): Promise<PrepareInstitutionChainOutput> {
  return adminRequest<PrepareInstitutionChainOutput>(
    `/api/institutions/${encodeURIComponent(cidNumber)}/account/create`,
    auth,
    {
      method: 'POST',
      headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
      body: JSON.stringify({ accountName: accountName, proposerRoleCode: proposerRoleCode }),
    },
  );
}

export async function listAccounts(
  auth: AdminAuth,
  cidNumber: string,
): Promise<InstitutionAccount[]> {
  return adminRequest<InstitutionAccount[]>(
    `/api/institutions/${encodeURIComponent(cidNumber)}/accounts`,
    auth,
  );
}

// 关闭机构自定义账户 = 发起本机构「关闭账户」内部投票提案(runtime call 1)。 / Close the institution's custom account = initiate the institution's "close the account" internal voting proposal (runtime call 1).
// DELETE 带 Json body 传岗位码;同样返回 sign_request 走 useChainSign 冷签提交。 / DELETE with Json body to pass the post code; also return to sign_request to useChainSign cold signature submission.
export async function deleteAccount(
  auth: AdminAuth,
  cidNumber: string,
  accountName: string,
  proposerRoleCode: string,
): Promise<PrepareInstitutionChainOutput> {
  return adminRequest<PrepareInstitutionChainOutput>(
    `/api/institutions/${encodeURIComponent(cidNumber)}/account/${encodeURIComponent(accountName)}`,
    auth,
    {
      method: 'DELETE',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ proposerRoleCode: proposerRoleCode }),
    },
  );
}

export type FundsKind = 'transfer' | 'fund' | 'close';
export type FundsInput = { kind: FundsKind; sourceAccountId: string; beneficiaryAccountId?: string; amountFen: string; remark: string };
export type FundsState = {
  cidNumber: string; accounts: InstitutionAccount[]; canTransfer: boolean; canSafety: boolean;
  minimumBalanceFen: string; blockHash: string;
};
export type FundsQuote = {
  executionFeeFen: string; operationFeeFen: string; sourceBalanceFen: string; payBalanceFen: string; minimumBalanceFen: string;
  beneficiaryAccountId: string; blockHash: string;
};
export type FundsSign = { proposalId: string };
export type FundsProposal = {
  proposalId: string; kind: string; status: number; endBlock: number;
  sourceAccountId: string; beneficiaryAccountId: string; amountFen: string; remark: string;
  signed: number; required: number; canSign: boolean;
};
export type FundsPage = { items: FundsProposal[]; nextCursor: string | null; blockHash: string };
export const getFunds = (auth: AdminAuth, cid: string) => adminRequest<FundsState>(`/api/institutions/${encodeURIComponent(cid)}/funds`, auth);
export const quoteFunds = (auth: AdminAuth, cid: string, input: FundsInput) => adminRequest<FundsQuote>(`/api/institutions/${encodeURIComponent(cid)}/funds/quote`, auth,
  { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(input) });
export async function prepareFunds(auth: AdminAuth, cid: string, input: FundsInput, signal?: AbortSignal): Promise<PrepareInstitutionChainOutput> {
  const { passkeySubmitHeaders } = await import('./auth');
  const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }); signal?.throwIfAborted();
  return adminRequest(`/api/institutions/${encodeURIComponent(cid)}/funds/prepare`, auth,
    { method: 'POST', headers, signal, body: JSON.stringify(input) });
}
export function listFundsProposals(auth: AdminAuth, cid: string, cursor?: string | null, at?: string) {
  const query = new URLSearchParams(); if (cursor) query.set('cursor', cursor); if (at) query.set('at', at);
  return adminRequest<FundsPage>(`/api/institutions/${encodeURIComponent(cid)}/funds/proposals${query.size ? '?' + query : ''}`, auth);
}
export async function prepareFundsSign(auth: AdminAuth, cid: string, input: FundsSign, signal?: AbortSignal): Promise<PrepareInstitutionChainOutput> {
  const { passkeySubmitHeaders } = await import('./auth');
  const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }); signal?.throwIfAborted();
  return adminRequest(`/api/institutions/${encodeURIComponent(cid)}/funds/sign/prepare`, auth,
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
  accounts: InstitutionAccount[];
  loading: boolean;
  /** 是否允许在本视图发起自定义账户关闭提案；注册局详情页为只读。 / Whether to initiate a custom account closure proposal in this view; the registry details page is read-only. */
  canDelete: boolean;
  /** 仅可管理视图注入;canDelete=false 的只读视图不需要。 / Only view injection can be managed; the read-only view of canDelete=false is not required. */
  onDelete?: (accountName: string) => void;
  onCreate?: () => void;
  createDisabled?: boolean;
  beforeList?: ReactNode;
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
  accounts,
  loading,
  canDelete,
  onDelete,
  onCreate,
  createDisabled,
  beforeList,
}) => {
  const [search, setSearch] = useState('');
  const [keyword, setKeyword] = useState('');
  const { frame, size } = useDirectorySize();
  const pager = useDirectoryCursor<number>(JSON.stringify([accounts[0]?.cidNumber, keyword, size]));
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
    { title: '账户名称', dataIndex: 'accountName', width: 200 },
    {
      title: '账户地址',
      dataIndex: 'accountId',
      width: 350,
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
      width: 180,
      align: 'right',
      render: (value: string | null | undefined) => formatBalance(value) || '-',
    },
    {
      title: '链上状态',
      dataIndex: 'chainStatus',
      width: 120,
      render: (v: MultisigChainStatus) => (
        <Tag color={STATUS_COLOR[v] || 'default'}>{STATUS_LABEL[v] || v}</Tag>
      ),
    },
    {
      title: '创建时间',
      dataIndex: 'createdAt',
      width: 170,
      // 账户读侧为链上真源,链上无创建时间戳:空值显示 '-',不再回退成 1970。 / The reading side of the account is the true source on the chain, and there is no creation timestamp on the chain: the empty value shows '-', and it is no longer returned to 1970.
      render: (v: string | null) => (v ? new Date(v).toLocaleString('zh-CN') : '-'),
    },
  ];
  // 只读机构详情及仅有协议账户的列表没有可执行操作，不保留空列。 / There are no executable operations in the list of read-only institutions and the list of only agreement accounts, and no empty columns are kept.
  if (canDelete && onDelete && accounts.some(account => account.canDelete)) {
    columns.push({
      title: '操作', width: 160, align: 'center',
      render: (_value, row) => row.canDelete && row.balanceFen && row.balanceFen !== '0' ? (
        <Typography.Text type="secondary">在机构资金中发起销户付款</Typography.Text>
      ) : row.canDelete ? (
        <Popconfirm
          title={`确认发起关闭账户 "${row.accountName}" 提案?`}
          description="空账户通过本机构生命周期治理关闭"
          onConfirm={() => onDelete?.(row.accountName)}
          okText="发起提案" okButtonProps={{ danger: true }} cancelText="取消"
        >
          <Button size="small" danger type="link">发起关闭提案</Button>
        </Popconfirm>
      ) : <span style={{ color: '#999', fontSize: 12 }}>-</span>,
    });
  }
  return <DirectoryCard title={`账户列表(${accounts.length})`} actions={
    <DirectorySearch label="查询账户" placeholder="请输入账户名称或地址查询"
      value={search} onChange={setSearch} onSearch={value => { setKeyword(value); pager.first(); }}
      onCreate={onCreate} createDisabled={createDisabled} />
  }>
    {beforeList}
    <div ref={frame} style={directoryListStyle}>
    <Table<InstitutionAccount> className="onchina-directory-table" tableLayout="fixed"
      scroll={{ x: 1100 }} rowKey={row => `${row.cidNumber}|${row.accountName}`}
      loading={loading} dataSource={matches.slice(offset, offset + size)} pagination={false} columns={columns} />
    <DirectoryPager page={pager.page} busy={loading} first={pager.first} previous={pager.previous}
      next={offset + size < matches.length ? () => pager.next(offset + size) : undefined} />
    </div>
  </DirectoryCard>;
};

// 采集自定义账户名称并发起机构账户创建提案。 / Collect custom account names and initiate institutional account creation proposals.


// 新建账户弹窗。 / A new account pop-up window.
//
// 新增机构自定义账户 = 发起本机构「新增账户」内部投票提案: / New institutional custom account = initiate the internal voting proposal of the institution's "new account":
//   - 提交后不立即上链,而是由发起管理员使用签名钱包冷签一笔普通 extrinsic, / - It is not immediately on the chain after submission, but the initiating administrator uses the signature wallet to cold sign an ordinary extrinsic,
//     机构内部投票通过后账户才在链上生效 / The account will only take effect on the chain after the internal vote of the institution is passed.
//   - 授权由 runtime 在 origin 处以 is_institution_admin + 岗位码(proposer_role_code)校验 / - Authorization is verified by runtime at origin with is_institution_admin + job code (proposer_role_code)
//   - 链上派生公式由链端按 account_name 路由,前端不做地址预览(避免与链端公式漂移) / - The derived formula on the chain is routed by the chain end according to account_name, and the front end does not do the address preview (to avoid drifting with the chain end formula)
//
// 约束: / Constraint:
//   - 同一 cid_number 下 account_name 唯一(后端硬校验,前端做一次即时预校验) / - The account_name under the same cid_number is unique (back-end hard verification, front-end one instant pre-check)
//   - 协议保留名(主/费用/两和基金/安全基金/永久质押/清算)不能作为自定义账户名 / - Protocol-reserved names for main, fee, Reconciliation Fund, safety fund, permanent staking, and clearing cannot be used as custom account names.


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
      const prepared = await createAccount(auth, cidNumber, name, roleCode);
      const signed = await signChain(prepared.requestId, prepared.signRequest);
      await submitChainSign(auth, prepared.requestId, signed.accountId, signed.signature);
      notice.success('新增账户提案已提交,机构内部投票通过后生效');
      onCreated();
    } catch (err) {
      notice.error(err, '发起新增账户提案失败');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <>
      <Modal
        title={<div style={{ textAlign: 'center', width: '100%' }}>新建账户</div>}
        open={open}
        onCancel={onCancel}
        footer={[
          <Button key="cancel" onClick={onCancel}>
            取消
          </Button>,
          <Button key="submit" type="primary" loading={submitting} onClick={() => form.submit()}>
            {submitting ? '提交中...' : '发起提案'}
          </Button>,
        ]}
        destroyOnClose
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
            extra={'发起提案,机构内部投票通过后账户才在链上生效。'}
          >
            <Input placeholder="如:办案账户、工资账户、采购账户..." maxLength={30} />
          </Form.Item>
          {proposerRoles.length > 1 && <Form.Item
            label="办理岗位"
            name="proposerRoleCode"
            rules={[{ required: true, message: '请选择办理岗位' }]}
          >
            <Select options={proposerRoles} />
          </Form.Item>}
        </Form>
      </Modal>
      {chainSignModal}
    </>
  );
};

// 组合本机构账户查询及自定义账户新增和关闭提案界面。 / Combine the agency's account inquiry and custom account to add and close the proposal interface.


export type AccountManageSectionProps = {
  auth: AdminAuth;
};

export function InstitutionCitizenPay({ auth, cidNumber = auth.institutionCidNumber, accounts = [] }: {
  auth: AdminAuth;
  cidNumber?: string;
  accounts?: InstitutionAccount[];
}) {
  const key = `${auth.accessToken}:${auth.roleCodes.join()}:${cidNumber}`;
  let Panel: React.ComponentType<{ accessToken: string; institutionAuth: AdminAuth }> | undefined;
  if (cidNumber && auth.institutionCidNumber === cidNumber) {
    try {
      Panel = moduleView('citizenpay', 'CitizenPayPanel');
    } catch {
      // 业务模块不可用时仍展示详情中已读取的账户。 / Use the accounts already available in the institution detail.
    }
  }
  const account = accounts.find(row => row.cidNumber === cidNumber && row.accountKind === 'pay');
  if (Panel) return <Panel key={key} accessToken={auth.accessToken} institutionAuth={auth} />;
  return <Descriptions bordered column={1} items={[
    { key: 'pay', label: '机构公民付账户', children: tryEncodeCc58(account?.accountId) },
  ]} />;
}

function useAccountProposers(auth: AdminAuth, cidNumber: string) {
  const [roles, setRoles] = useState<{ auth: AdminAuth; cid: string; choices: { value: string; label: string }[] }>();
  useEffect(() => {
    if (!cidNumber || auth.institutionCidNumber !== cidNumber) return;
    let current = true;
    void getGovernanceState(auth, cidNumber).then(state => {
      if (!current || state.cidNumber !== cidNumber) return;
      // 新增账户沿用链端机构账户生命周期的发起权限。
      const choices = state.roles.filter(role => role.active && auth.roleCodes.includes(role.roleCode)
        && role.permissions.some(permission => permission.moduleTag === state.moduleTag
          && permission.actionCode === 2 && permission.operation === 'PROPOSE'))
        .map(role => ({ value: role.roleCode, label: role.roleName }));
      setRoles({ auth, cid: cidNumber, choices });
    }).catch(() => {
      if (current) setRoles(undefined);
    });
    return () => { current = false; };
  }, [auth, cidNumber]);
  return roles?.auth === auth && roles.cid === cidNumber ? roles.choices : [];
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
    <AccountList key={cidNumber} accounts={accounts} loading={loading} canDelete={false}
      onCreate={() => setCreateFor(cidNumber)} createDisabled={proposerRoles.length === 0} />
    <CreateAccountModal auth={auth} cidNumber={cidNumber} fullName={fullName} existingAccounts={accounts}
      proposerRoles={proposerRoles} open={createFor === cidNumber && proposerRoles.length > 0} onCancel={() => setCreateFor(undefined)}
      onCreated={() => { setCreateFor(undefined); onReload(); }} />
  </>;
}

export function AccountManageSection({ auth }: AccountManageSectionProps) {
  const [cidNumber, setCidNumber] = useState('');
  const [fullName, setFullName] = useState('');
  const [accounts, setAccounts] = useState<InstitutionAccount[]>([]);
  const [loading, setLoading] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const proposerRoles = useAccountProposers(auth, cidNumber);
  // 删除账户提案的发起岗位码;runtime 据此校验发起提案权限。 / Delete the initiating position code of the account proposal; runtime will verify the authority to initiate the proposal accordingly.
  const [proposerRoleCode, setProposerRoleCode] = useState('');
  // refreshKey 自增触发本机构账户重载(增删成功后调用 reload)。 / refreshKey self-increment triggers the reload of the institution's account (call reload after successful addition and deletion).
  const [refreshKey, setRefreshKey] = useState(0);
  // 增/删都是发起内部投票提案,复用统一冷签扫码 hook。 / The addition/deletion is to initiate an internal voting proposal, and reuse the unified cold sign to scan the code hook.
  const { signChain, chainSignModal } = useChainSign('账户提案签名');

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
        const list = await listAccounts(auth, cid);
        if (!cancelled) setAccounts(list);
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

  const onDeleteAccount = async (accountName: string) => {
    const roleCode = proposerRoleCode.trim();
    try {
      const prepared = await deleteAccount(auth, cidNumber, accountName, roleCode);
      const signed = await signChain(prepared.requestId, prepared.signRequest);
      await submitChainSign(auth, prepared.requestId, signed.accountId, signed.signature);
      notice.success(`账户 "${accountName}" 关闭提案已提交,机构内部投票通过后生效`);
      reload();
    } catch (err) {
      notice.error(err, '');
    }
  };

  return (
    <>
      <AccountList accounts={accounts} loading={loading} canDelete onDelete={onDeleteAccount}
        onCreate={() => setCreateOpen(true)} createDisabled={proposerRoles.length === 0}
        beforeList={<Space direction="vertical" size={12} style={{ width: '100%', marginBottom: 16 }}>
        <Alert
          type="info"
          showIcon
          message="账户增删都是发起本机构内部投票提案,不会立即生效"
          description="管理员公民钱包扫码后只签名一次并显示响应二维码;链上中国回扫响应后统一验签、预检并提交链上。机构内部投票通过后账户才在链上生效。"
        />
        <Input
          placeholder="发起岗位码"
          value={proposerRoleCode}
          onChange={(e) => setProposerRoleCode(e.target.value)}
          maxLength={64}
          style={{ maxWidth: 320 }}
        />
      </Space>} />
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
  layout?: 'governance';
  children?: ReactNode;
};
type FundsDialog = { kind: FundsKind; source: string; title: string };
type PendingFunds = { requestId: string; accountId: string; signature: string };

export function InstitutionFundsPanel(props: FundsPanelProps) {
  return <FundsPanel key={`${props.auth.accessToken}|${props.auth.personCid}|${props.auth.walletEpoch}|${props.auth.accountId}|${props.auth.institutionCidNumber}|${props.auth.roleCodes.join()}|${props.cidNumber}`} {...props}/>;
}
function FundsPanel({ auth, cidNumber, canWrite = true, layout, children }: FundsPanelProps) {
  const isGovernance = layout === 'governance';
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
    <Space wrap size={isGovernance ? 12 : undefined} style={isGovernance ? undefined : { marginBottom: 16, marginTop: error ? 12 : 0 }}>
      {actionButton('转账', <SwapOutlined/>, locked || !own || !model?.canTransfer || !first?.accountId,
        () => open({ kind: 'transfer', source: first?.accountId ?? '', title: '转账' }))}
      {actionButton('带余额销户', <BankOutlined/>, locked || !own || !model?.canTransfer
        || !model.accounts.some(account => account.accountKind === 'named' && account.canClose),
        () => open({ kind: 'close', source: model?.accounts.find(account => account.accountKind === 'named' && account.canClose)?.accountId ?? '', title: '带余额销户' }))}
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

  return <Card
    title={isGovernance ? actions : '机构资金治理'}
    extra={isGovernance ? undefined : <Button disabled={busy} onClick={reload}>刷新资金状态</Button>}
    style={{ ...directoryListStyle, minHeight: isGovernance ? '100%' : 0 }}
    styles={{ body: { ...directoryListStyle, padding: WORKSPACE_INSET },
      ...(isGovernance ? { header: { paddingBlock: 16 }, title: { whiteSpace: 'normal', overflow: 'visible' } } : {}) }}
  >
    {children}
    {error && <Alert type="error" message="机构资金状态读取失败" description={error} action={<Button onClick={reload}>重试</Button>}/>}
    {!isGovernance && actions}
    {receipt && <Typography.Paragraph role="status">{receipt}</Typography.Paragraph>}
    {pending && <Alert type="warning" message="原交易结果尚未确认" description="继续恢复原请求，不重新认证或签名。" action={<Button loading={busy} onClick={() => void resume()}>恢复原交易</Button>}/>}
    {pageError && <Alert type="error" message="付款请求读取失败" description={pageError} action={<Button onClick={reload}>重试</Button>}/>}
    <Table<FundsProposal> className="onchina-list-surface" rowKey="proposalId" loading={pageBusy} pagination={false} dataSource={proposals} expandable={{
      ...(isGovernance ? { showExpandColumn: false, expandedRowKeys: expandedProposalIds } : {}),
      expandedRowRender: row => <Descriptions size="small" column={1} bordered items={[
      {key:'source',label:'付款账户',children:tryEncodeCc58(row.sourceAccountId)},
      {key:'target',label:'收款账户',children:tryEncodeCc58(row.beneficiaryAccountId)},
      {key:'end',label:'签名截止区块',children:row.endBlock},
      {key:'remark',label:'备注',children:row.remark || '无'},
    ]}/>}} scroll={{ x: 860 }} columns={[
      { title: '付款编号', dataIndex: 'proposalId' },
      { title: '类型', render: (_, row) => fundKinds.has(model?.accounts.find(account => account.accountId === row.sourceAccountId)?.accountKind ?? '') || row.kind === 'fund' ? '基金转账' : row.kind === 'close' ? '带余额销户' : row.kind === 'citizenpay' ? '公民付出款' : '转账' },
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
    {cursor && <Button style={{ marginTop: WORKSPACE_INSET, alignSelf: 'flex-end' }} loading={pageBusy} onClick={() => void more()}>加载更多付款请求</Button>}
    <Modal title={dialog?.title} open={!!dialog} onCancel={() => { if (!locked) { quoteGeneration.current++; setDialog(null); setQuoting(false); } }} maskClosable={!locked} closable={!locked} zIndex={CID_MODAL_Z_INDEX.business}
      footer={<Space><Button disabled={locked} onClick={() => { quoteGeneration.current++; setDialog(null); setQuoting(false); }}>取消</Button><Button disabled={!input || locked} loading={quoting} onClick={() => void estimate()}>估算费用</Button>
        {pending ? <Button type="primary" loading={busy} onClick={() => void resume()}>恢复原交易</Button> : <Button type="primary" disabled={!quoted || !own} loading={busy} onClick={submit}>签名发起付款</Button>}</Space>}>
      <Space direction="vertical" size={12} style={{ width: '100%' }}>
        <label>付款账户</label>
        {dialog?.kind === 'transfer' || dialog?.kind === 'close' ? <Select aria-label="付款账户" value={source} disabled={locked} style={{ width: '100%' }} onChange={setSource}
          options={ordinary.filter(account => dialog.kind !== 'close' || account.accountKind === 'named' && account.canClose).map(account => ({ value: account.accountId ?? '', disabled: !['main', 'named'].includes(account.accountKind), label: `${account.accountName}${account.accountKind === 'stake' || account.accountKind === 'clearing' ? '（禁止普通转出）' : ''}` }))}/>
          : <Input aria-label="付款账户" value={model?.accounts.find(account => account.accountId === source)?.accountName ?? ''} readOnly/>}
        <Input aria-label="付款账户地址" value={source ? tryEncodeCc58(source) : ''} readOnly/>
        <label>收款账户</label>
        <Input aria-label="收款账户" value={target} disabled={locked} onChange={event => setTarget(event.target.value)}/>
        <label>金额（元）</label><Input aria-label="资金金额" inputMode="decimal" value={dialog?.kind === 'close' ? fundsMoney(input?.amountFen) : amount} disabled={locked || dialog?.kind === 'close'} onChange={event => setAmount(event.target.value)}/>
        <label>备注</label><Input aria-label="资金备注" value={remark} disabled={locked || dialog?.kind === 'close'} onChange={event => setRemark(event.target.value)}/>
        {quoted && <Descriptions column={1} size="small" bordered>
          <Descriptions.Item label="执行手续费">{fundsMoney(quoted.executionFeeFen)}</Descriptions.Item>
          <Descriptions.Item label="转出账户余额">{fundsMoney(quoted.sourceBalanceFen)}</Descriptions.Item>
          <Descriptions.Item label="提案操作费">{fundsMoney(quoted.operationFeeFen)}</Descriptions.Item>
          <Descriptions.Item label="公民付账户余额">{fundsMoney(quoted.payBalanceFen)}</Descriptions.Item>
          <Descriptions.Item label="最低保留余额">{fundsMoney(quoted.minimumBalanceFen)}</Descriptions.Item>
        </Descriptions>}
      </Space>
    </Modal>{chainSignModal}
  </Card>;
}
