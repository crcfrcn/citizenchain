// 组合本机构账户查询及自定义账户新增和关闭提案界面。 / Combine the agency's account inquiry and custom account to add and close the proposal interface.

import { Fragment, useEffect, useRef, useState, type ReactNode } from 'react';
import { BankOutlined, RetweetOutlined, SettingOutlined, SwapOutlined } from '@ant-design/icons';
import { Alert, Button, Card, Descriptions, Input, Modal, Select, Space, Table, Typography } from 'antd';
import type { AdminAuth } from '../authentication/types';
import { getOwnInstitution } from '../institutions/governance';
import { submitChainSign, useChainSign } from '../qr/useChainSign';
import { deleteAccount, listAccounts, type InstitutionAccount } from './api';
import { AccountList } from './AccountList';
import { CreateAccountModal } from './CreateAccountModal';
import { notice } from '../controls/notice';
import { tryEncodeCc58 } from '../codes/cc58';
import { ApiError } from '../workspace/http';
import { CID_MODAL_Z_INDEX } from '../controls/modalStack';
import { getFunds, quoteFunds, prepareFunds, listFundsProposals, prepareFundsVote,
  type FundsState, type FundsInput, type FundsKind, type FundsQuote, type FundsProposal } from './api';

export type AccountManageSectionProps = {
  auth: AdminAuth;
};

export function AccountManageSection({ auth }: AccountManageSectionProps) {
  const [cidNumber, setCidNumber] = useState('');
  const [fullName, setFullName] = useState('');
  const [accounts, setAccounts] = useState<InstitutionAccount[]>([]);
  const [loading, setLoading] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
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
    if (!roleCode) {
      notice.error('请先填写发起岗位码');
      return;
    }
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
    <Card
      title={`账户管理(${accounts.length})`}
      extra={
        <Button type="primary" disabled={!cidNumber} onClick={() => setCreateOpen(true)}>
          + 新建账户
        </Button>
      }
    >
      <Space direction="vertical" size={12} style={{ width: '100%' }}>
        <Alert
          type="info"
          showIcon
          message="账户增删都是发起本机构内部投票提案,不会立即生效"
          description="管理员公民钱包扫码后只签名一次并显示响应二维码;链上中国回扫响应后统一验签、预检并提交链上。机构内部投票通过后账户才在链上生效。"
        />
        <Input
          placeholder="发起岗位码(删除账户提案需要)"
          value={proposerRoleCode}
          onChange={(e) => setProposerRoleCode(e.target.value)}
          maxLength={64}
          style={{ maxWidth: 320 }}
        />
        <AccountList accounts={accounts} loading={loading} canDelete onDelete={onDeleteAccount} />
      </Space>
      <CreateAccountModal
        auth={auth}
        cidNumber={cidNumber}
        fullName={fullName}
        existingAccounts={accounts}
        open={createOpen}
        onCancel={() => setCreateOpen(false)}
        onCreated={() => {
          setCreateOpen(false);
          reload();
        }}
      />
      {chainSignModal}
    </Card>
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
  initialConfiguration?: { disabled: boolean; loading: boolean; onClick: () => void };
  children?: ReactNode;
};
type FundsDialog = { kind: FundsKind; source: string; title: string };
type PendingFunds = { requestId: string; accountId: string; signature: string };

export function InstitutionFundsPanel(props: FundsPanelProps) {
  return <FundsPanel key={`${props.auth.accessToken}|${props.auth.personCid}|${props.auth.bindingRevision}|${props.auth.accountId}|${props.auth.institutionCidNumber}|${props.auth.roleCode}|${props.cidNumber}`} {...props}/>;
}
function FundsPanel({ auth, cidNumber, canWrite = true, layout, initialConfiguration, children }: FundsPanelProps) {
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
  const { signChain, chainSignModal } = useChainSign('机构资金治理签名');
  useEffect(() => { alive.current = true; return () => { alive.current = false; quoteGeneration.current++; operation.current?.abort(); }; }, []);
  useEffect(() => {
    let cancelled = false;
    setModel(null); setError(''); setProposals([]); setCursor(null); setPageError(''); setPageBusy(true);
    getFunds(auth, cidNumber).then(value => { if (!cancelled) setModel(value); })
      .catch(failure => { if (!cancelled) setError(failure instanceof Error ? failure.message : '资金状态读取失败'); });
    listFundsProposals(auth, cidNumber).then(value => { if (!cancelled) { setProposals(value.items); setCursor(value.nextCursor); setPageAt(value.blockHash); } })
      .catch(failure => { if (!cancelled) setPageError(failure instanceof Error ? failure.message : '资金提案读取失败'); })
      .finally(() => { if (!cancelled) setPageBusy(false); });
    return () => { cancelled = true; };
  }, [revision, auth.accessToken, cidNumber]);
  let input: FundsInput | null = null;
  try { if (dialog) input = { kind: dialog.kind, sourceAccountId: source, beneficiaryAccountId: dialog.kind === 'sweep' ? undefined : target.trim(), amountFen: fundsAmount(amount), remark: dialog.kind === 'sweep' ? '' : remark }; } catch { /* 输入未完整时不发请求。 */ }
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
      setPending(null); setDialog(null); setReceipt(`交易已最终确认：${result.txHash}。资金以链上投票执行结果为准。`); reload();
    } catch (failure) { if (!controller.signal.aborted && alive.current) {
      if (failure instanceof ApiError && (failure.status === 404 || failure.status === 410 || failure.code === 2005)) setPending(null);
      notice.error(failure, '资金交易未完成；结果不确定时请恢复原交易');
    } }
    finally { if (operation.current === controller) operation.current = null; if (alive.current) setBusy(false); }
  };
  const submit = () => {
    if (!input || !quoted) return;
    const request = input, estimatedFee = quoted.feeFen;
    void signedOperation(async signal => {
      const fresh = await quoteFunds(auth, cidNumber, request);
      if (fresh.feeFen !== estimatedFee) throw new Error('费用已变化，请重新估算后确认');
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
  const main = model?.accounts.find(account => account.accountKind === 'main');
  const fee = model?.accounts.find(account => account.accountKind === 'fee');
  const ordinary = model?.accounts.filter(account => account.accountKind !== 'fee' && !fundKinds.has(account.accountKind)) ?? [];
  const first = ordinary.find(account => account.accountKind === 'main' || account.accountKind === 'named');
  const funds = model?.accounts.filter(account => fundKinds.has(account.accountKind)) ?? [];
  const stateLabel = (status: number) => ({ 0: '投票中', 1: '已通过', 2: '已否决', 3: '已执行', 4: '执行失败' }[status] ?? `状态 ${status}`);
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
      {actionButton('手续费划转', <RetweetOutlined/>, locked || !own || !model?.canSweep || !fee?.accountId || !main?.accountId,
        () => open({ kind: 'sweep', source: fee?.accountId ?? '', title: '手续费划转' }))}
      {initialConfiguration && actionButton('首次治理配置', <SettingOutlined/>, initialConfiguration.disabled,
        initialConfiguration.onClick, initialConfiguration.loading)}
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
    styles={isGovernance ? { header: { paddingBlock: 16 }, title: { whiteSpace: 'normal', overflow: 'visible' } } : undefined}
  >
    {children}
    {error && <Alert type="error" message="机构资金状态读取失败" description={error} action={<Button onClick={reload}>重试</Button>}/>}
    {!isGovernance && actions}
    {model && !model.sweepMaxPercent && <Typography.Paragraph type="secondary">当前Runtime尚未提供通用手续费划转能力。</Typography.Paragraph>}
    {receipt && <Typography.Paragraph role="status">{receipt}</Typography.Paragraph>}
    {pending && <Alert type="warning" message="原交易结果尚未确认" description="继续恢复原请求，不重新认证或签名。" action={<Button loading={busy} onClick={() => void resume()}>恢复原交易</Button>}/>}
    {pageError && <Alert type="error" message="资金提案读取失败" description={pageError} action={<Button onClick={reload}>重试</Button>}/>}
    <Table<FundsProposal> rowKey="proposalId" loading={pageBusy} pagination={false} dataSource={proposals} expandable={{
      ...(isGovernance ? { showExpandColumn: false, expandedRowKeys: expandedProposalIds } : {}),
      expandedRowRender: row => <Descriptions size="small" column={1} bordered items={[
      {key:'source',label:'付款账户',children:tryEncodeCc58(row.sourceAccountId)},
      {key:'target',label:'收款账户',children:tryEncodeCc58(row.beneficiaryAccountId)},
      {key:'end',label:'投票截止区块',children:row.endBlock},
      {key:'remark',label:'备注',children:row.remark || '无'},
    ]}/>}} scroll={{ x: 860 }} columns={[
      { title: '提案编号', dataIndex: 'proposalId' },
      { title: '类型', render: (_, row) => row.kind === 'sweep' ? '手续费划转' : fundKinds.has(model?.accounts.find(account => account.accountId === row.sourceAccountId)?.accountKind ?? '') || row.kind === 'fund' ? '基金转账' : '转账' },
      { title: '金额', render: (_, row) => fundsMoney(row.amountFen) },
      { title: '状态', render: (_, row) => stateLabel(row.status) },
      { title: '表决', render: (_, row) => `赞成 ${row.yes}／反对 ${row.no}；阈值 ${row.threshold ?? '—'}` },
      { title: '操作', render: (_, row) => <Space wrap>
        {isGovernance && <Button size="small" aria-expanded={expandedProposalIds.includes(row.proposalId)}
          onClick={() => toggleProposalDetails(row.proposalId)}>详情</Button>}
        {row.voteRoles.filter(role => role.canVote).map(role => <Space key={role.roleCode}>
        <Button disabled={locked || !own} onClick={() => void signedOperation(signal => prepareFundsVote(auth, cidNumber, { proposalId: row.proposalId, roleCode: role.roleCode, approve: true }, signal))}>{role.roleCode} 同意</Button>
        <Button disabled={locked || !own} onClick={() => void signedOperation(signal => prepareFundsVote(auth, cidNumber, { proposalId: row.proposalId, roleCode: role.roleCode, approve: false }, signal))}>{role.roleCode} 反对</Button>
      </Space>)}</Space> },
    ]}/>
    {cursor && <Button loading={pageBusy} onClick={() => void more()}>加载更多资金提案</Button>}
    <Modal title={dialog?.title} open={!!dialog} onCancel={() => { if (!locked) { quoteGeneration.current++; setDialog(null); setQuoting(false); } }} maskClosable={!locked} closable={!locked} zIndex={CID_MODAL_Z_INDEX.business}
      footer={<Space><Button disabled={locked} onClick={() => { quoteGeneration.current++; setDialog(null); setQuoting(false); }}>取消</Button><Button disabled={!input || locked} loading={quoting} onClick={() => void estimate()}>估算费用</Button>
        {pending ? <Button type="primary" loading={busy} onClick={() => void resume()}>恢复原交易</Button> : <Button type="primary" disabled={!quoted || !own} loading={busy} onClick={submit}>签名并提交提案</Button>}</Space>}>
      <Space direction="vertical" size={12} style={{ width: '100%' }}>
        <label>付款账户</label>
        {dialog?.kind === 'transfer' ? <Select aria-label="付款账户" value={source} disabled={locked} style={{ width: '100%' }} onChange={setSource}
          options={ordinary.map(account => ({ value: account.accountId ?? '', disabled: !['main', 'named'].includes(account.accountKind), label: `${account.accountName}${account.accountKind === 'stake' || account.accountKind === 'clearing' ? '（禁止普通转出）' : ''}` }))}/>
          : <Input aria-label="付款账户" value={model?.accounts.find(account => account.accountId === source)?.accountName ?? ''} readOnly/>}
        <Input aria-label="付款账户地址" value={source ? tryEncodeCc58(source) : ''} readOnly/>
        <label>收款账户</label>
        <Input aria-label="收款账户" value={dialog?.kind === 'sweep' ? main?.accountId ? tryEncodeCc58(main.accountId) : '' : target} readOnly={dialog?.kind === 'sweep'} disabled={locked} onChange={event => setTarget(event.target.value)}/>
        <label>金额（元）</label><Input aria-label="资金金额" inputMode="decimal" value={amount} disabled={locked} onChange={event => setAmount(event.target.value)}/>
        {dialog?.kind !== 'sweep' && <><label>备注</label><Input aria-label="资金备注" value={remark} disabled={locked} onChange={event => setRemark(event.target.value)}/></>}
        {quoted && <Descriptions column={1} size="small" bordered>
          <Descriptions.Item label="执行手续费">{fundsMoney(quoted.feeFen)}</Descriptions.Item>
          <Descriptions.Item label="费用账户余额">{fundsMoney(quoted.feeBalanceFen)}</Descriptions.Item>
          <Descriptions.Item label="最低保留余额">{fundsMoney(quoted.minimumBalanceFen)}</Descriptions.Item>
          {quoted.maximumSweepFen && <Descriptions.Item label="本次划转上限">{fundsMoney(quoted.maximumSweepFen)}</Descriptions.Item>}
        </Descriptions>}
      </Space>
    </Modal>{chainSignModal}
  </Card>;
}
