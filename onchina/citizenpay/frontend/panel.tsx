import { Alert, Button, Descriptions, Input, Modal, Select, Space, Spin, Tabs, Typography } from 'antd';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { request } from '@gmb/onchina-platform/http';
import { decodeCc58, encodeCc58 } from '@gmb/onchina-platform/codes/cc58';
import { passkeySubmitHeaders } from '@gmb/onchina-platform/authentication/security';
import { useChainSign } from '@gmb/onchina-platform/qr/useChainSign';
import { DirectoryCard } from '@gmb/onchina-platform/controls/cardStyles';
import { Projects } from './projects';
import { Receipts } from './receipts';
import { Agreements } from './agreements';

export type MerchantRequest = <T>(path: string, init?: RequestInit) => Promise<T>;
export type Anchor = { genesisHash: string; blockHash: string; blockHeight: number };

type Context = {
  cid: string;
  kind: 'personal' | 'institution';
  account: string;
  mainWallet?: string;
  backupWallets?: [string, string] | null;
  userName?: string | null;
  balances?: Record<string, string>;
  compatible: boolean;
  canOperate: boolean;
  anchor: Anchor;
};

type PersonalView = 'account' | 'receipts' | 'projects';

function Address({ account }: { account?: string }) {
  if (!account || !/^0x[0-9a-f]{64}$/.test(account)) return '—';
  const address = encodeCc58(account);
  return <Typography.Text copyable={{ text: address, tooltips: false }}>{address}</Typography.Text>;
}

function AccountLabel({ name, kind }: { name: string; kind: '收款账户' | '签名账户' }) {
  return <>{name}<Typography.Text type="secondary" style={{ fontSize: 12 }}>（{kind}）</Typography.Text></>;
}

function AccountValue({ account, fen }: { account?: string; fen?: string }) {
  const amount = fen !== undefined && /^\d+$/.test(fen) ? BigInt(fen) : null;
  const balance = amount === null ? '—' : `${amount / 100n}.${String(amount % 100n).padStart(2, '0')}元`;
  return <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr) max-content', alignItems: 'center', gap: 12 }}>
    <span style={{ overflowWrap: 'anywhere' }}><Address account={account} /></span>
    <span aria-label="链上余额" style={{ textAlign: 'right', fontVariantNumeric: 'tabular-nums', maxWidth: 'min(22ch, 34vw)', overflowWrap: 'anywhere' }}>{balance}</span>
  </div>;
}

export function CitizenPayPanel({ accessToken, institutionAuth, personalView }: {
  accessToken: string; institutionAuth?: AdminAuth; personalView?: PersonalView;
}) {
  const call: MerchantRequest = useCallback(<T,>(path: string, init?: RequestInit) => {
    const headers = new Headers(init?.headers);
    headers.set('Authorization', `Bearer ${accessToken}`);
    if (init?.body) headers.set('Content-Type', 'application/json');
    return request<T>(`/api/citizenpay/${path}`, { ...init, headers });
  }, [accessToken]);
  const [result, setResult] = useState<{ token: string; data?: Context; error?: string }>();
  useEffect(() => {
    if (personalView === 'receipts') return;
    const abort = new AbortController();
    call<Context>(personalView === 'account' ? 'context?view=account' : 'context', { signal: abort.signal }).then(data => {
      if (!abort.signal.aborted) setResult({ token: accessToken, data });
    }).catch((error: unknown) => {
      if (!abort.signal.aborted) setResult({ token: accessToken, error: error instanceof Error ? error.message : '读取收款主体失败' });
    });
    return () => abort.abort();
  }, [accessToken, call, personalView]);

  if (personalView === 'receipts') return <Receipts key={accessToken} call={call} personal />;
  if (result?.token !== accessToken) return <Spin />;
  if (!result.data) return <Alert type="error" showIcon message={result.error} />;
  const merchant = result.data;
  if (personalView && merchant.kind !== 'personal') return null;
  if (personalView === 'projects') return <Projects key={accessToken} call={call} compatible={merchant.compatible} />;
  if (personalView === 'account') {
    const accountRow = (key: string, name: string, kind: '收款账户' | '签名账户', account?: string) => ({
      key, label: <AccountLabel name={name} kind={kind} />,
      children: <AccountValue account={account} fen={account ? merchant.balances?.[account] : undefined} />,
    });
    return <DirectoryCard title="公民付">{merchant.anchor && <PayoutControl key={`${merchant.anchor.genesisHash}:${merchant.account}`} call={call} merchant={merchant} />}<Descriptions bordered column={1} styles={{ label: { width: 'clamp(8.25rem, 16%, 10.5rem)' } }} items={[
      { key: 'name', label: '用户姓名', children: merchant.userName || '匿名用户' },
      { key: 'cid', label: '身份CID号', children: merchant.cid },
      accountRow('account', '公民付账户', '收款账户', merchant.account),
      accountRow('main', '绑定主账户', '签名账户', merchant.mainWallet),
      accountRow('first', '绑定副账户', '签名账户', merchant.backupWallets?.[0]),
      accountRow('second', '绑定副账户', '签名账户', merchant.backupWallets?.[1]),
    ]} /></DirectoryCard>;
  }
  if (merchant.kind !== 'institution' || (institutionAuth && merchant.cid !== institutionAuth.institutionCidNumber)) return null;
  return <section key={accessToken} aria-label="公民付" style={{ display: 'flex', flexDirection: 'column', flex: 1, minWidth: 0 }}>
    <Descriptions bordered column={1} items={[
      { key: 'cid', label: '收款 CID', children: merchant.cid },
      { key: 'account', label: '机构公民付账户', children: <Address account={merchant.account} /> },
    ]} />
    {merchant.anchor && institutionAuth && <OrgoutControl call={call} merchant={merchant} auth={institutionAuth} />}
    {!merchant.compatible && <Alert type="info" showIcon message="当前链尚未开放可用的公民付接口。" />}
    <Tabs className="onchina-citizenpay-tabs" items={[
      { key: 'projects', label: '收款项目', children: <Projects call={call} compatible={merchant.compatible} canOperate={merchant.canOperate === true} /> },
      { key: 'receipts', label: '到账记录', children: <Receipts call={call} /> },
      { key: 'agreements', label: '续费合约', children: <Agreements call={call} institutionAuth={merchant.canOperate ? institutionAuth : undefined} /> },
    ]} />
  </section>;
}

type Approval = { accountId: string; signature: string };
type PayoutQuote = {
  payload: string; payoutId: string; threshold: number; wallets: string[] | null;
  source: string; recipient: string; amount: string; maxFee: string; validUntilMs: number;
};
type PayoutQr = { requestId: string; signRequest: string; expiresAt: number };
type PreparedPayout = PayoutQr & { nonce: number; signingHash: string; call: string };
type Cursor = { height: number; hash: string };
type Attempt = { txHash: string; payoutId: string; from: Cursor; cursor?: Cursor };
type PayoutStatus = {
  status: 'pending' | 'finalized' | 'failed' | 'receiptMismatch'; cursor?: Cursor;
  amount?: string; fee?: string;
};

function payoutAccount(input: string) {
  const value = input.trim();
  return /^0x[0-9a-f]{64}$/.test(value) ? value : decodeCc58(value);
}

function money(fen: string) {
  const value = BigInt(fen);
  return `${value / 100n}.${String(value % 100n).padStart(2, '0')} 元`;
}

function PayoutControl({ call, merchant }: {
  call: MerchantRequest; merchant: Context;
}) {
  const key = `citizenpay:payout:${merchant.anchor.genesisHash}:${merchant.account}`;
  const [attempt, setAttempt] = useState<Attempt | null>(() => {
    try { return JSON.parse(localStorage.getItem(key) ?? 'null') as Attempt | null; }
    catch { return null; }
  });
  const [open, setOpen] = useState(false);
  const [recipient, setRecipient] = useState('');
  const [amount, setAmount] = useState('');
  const [wallet, setWallet] = useState('');
  const [submitter, setSubmitter] = useState(merchant.mainWallet ?? '');
  const [quote, setQuote] = useState<PayoutQuote>();
  const [approvals, setApprovals] = useState<Approval[]>([]);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const operationLock = useRef(false);
  const [receipt, setReceipt] = useState<PayoutStatus>({ status: 'pending' });
  const { status } = receipt;
  const { signChain, chainSignModal } = useChainSign('公民付出款签名');

  function post<T>(endpoint: string, body: unknown, headers?: HeadersInit) {
    return call<T>(`payout/${endpoint}`, { method: 'POST', body: JSON.stringify(body), headers });
  }

  async function run(operation: () => Promise<void>) {
    if (operationLock.current) return;
    operationLock.current = true;
    setBusy(true);
    setError('');
    try { await operation(); }
    catch (error) { setError(error instanceof Error ? error.message : '出款未完成'); }
    finally { operationLock.current = false; setBusy(false); }
  }

  function save(record: Attempt) {
    localStorage.setItem(key, JSON.stringify(record));
    setAttempt(record);
  }

  async function inspect(record: Attempt) {
    const result = await post<PayoutStatus>('status', record);
    save({ ...record, cursor: result.cursor });
    setReceipt(result);
  }

  function reset() {
    localStorage.removeItem(key);
    setAttempt(null);
    setQuote(undefined);
    setApprovals([]);
    setReceipt({ status: 'pending' });
    setError('');
  }

  return <>
    <Button onClick={() => setOpen(true)}>{attempt ? '查看出款' : '公民付出款'}</Button>
    <Modal title="公民付出款" open={open} onCancel={() => (!busy || attempt !== null) && setOpen(false)}
      footer={null} maskClosable={false} closable={!busy || attempt !== null}>
      <Space direction="vertical" style={{ width: '100%' }}>
        {error && <Alert type="error" message={error} />}
        {attempt ? <>
          <Typography.Text copyable>{attempt.txHash}</Typography.Text>
          <Typography.Text>{({
            pending: '等待原交易最终确认',
            finalized: '已最终确认',
            failed: '原交易执行失败',
            receiptMismatch: '原交易与出款回执不一致',
          })[status]}</Typography.Text>
          {status === 'finalized' && receipt.amount && receipt.fee &&
            <Typography.Text>到账本金 {money(receipt.amount)} · 执行手续费 {money(receipt.fee)}</Typography.Text>}
          <Button disabled={busy} onClick={() => void run(() => inspect(attempt))}>查询原交易</Button>
          {status !== 'pending' && <Button onClick={reset}>发起新出款</Button>}
        </> : !quote ? <>
          <Input aria-label="收款账户" placeholder="收款账户" value={recipient} disabled={busy} onChange={e => setRecipient(e.target.value)} />
          <Input aria-label="出款金额（元）" placeholder="出款金额（元）" value={amount} disabled={busy} onChange={e => setAmount(e.target.value)} />
          <Button type="primary" disabled={busy} onClick={() => void run(async () => {
            if (!/^\d+(?:\.\d{1,2})?$/.test(amount.trim())) throw new Error('请输入有效出款金额');
            const [whole, fraction = ''] = amount.trim().split('.');
            const principal = (BigInt(whole) * 100n + BigInt(fraction.padEnd(2, '0'))).toString();
            setQuote(await post<PayoutQuote>('quote', { recipient: payoutAccount(recipient), amount: principal }));
            setApprovals([]);
            setWallet('');
          })}>报价</Button>
        </> : <>
          <Descriptions column={1} items={[
            { key: 'source', label: '转出账户', children: <Address account={quote.source} /> },
            { key: 'recipient', label: '收款账户', children: <Address account={quote.recipient} /> },
            { key: 'amount', label: '到账本金', children: money(quote.amount) },
            { key: 'fee', label: '手续费上限', children: money(quote.maxFee) },
          ]} />
          {quote.wallets ? <Select aria-label="批准钱包" placeholder="批准钱包" disabled={busy} value={wallet || undefined}
            options={quote.wallets.filter(account => approvals.every(item => item.accountId !== account))
              .map(account => ({ value: account, label: encodeCc58(account) }))}
            onChange={setWallet} style={{ width: '100%' }} /> :
            <Input aria-label="批准钱包" placeholder="批准钱包" disabled={busy} value={wallet} onChange={e => setWallet(e.target.value)} />}
          <Button disabled={busy || !wallet || approvals.length >= quote.threshold}
            onClick={() => void run(async () => {
              const signer = payoutAccount(wallet);
              if (approvals.some(item => item.accountId === signer)) throw new Error('该钱包已批准');
              const review = await post<PayoutQr>('review', { payload: quote.payload, signer });
              const approval = await signChain(review.requestId, review.signRequest, {
                expectedAccountId: signer, expiresAt: review.expiresAt,
              });
              setApprovals([...approvals, { accountId: approval.accountId, signature: approval.signature }]);
              setWallet('');
            })}>收集批准 ({approvals.length}/{quote.threshold})</Button>
          <Input aria-label="提交钱包" placeholder="提交钱包" disabled={busy} value={submitter} onChange={e => setSubmitter(e.target.value)} />
          <Space>
            <Button disabled={busy} onClick={reset}>重新报价</Button>
            <Button type="primary" disabled={busy || approvals.length < quote.threshold} onClick={() => void run(async () => {
              const signer = payoutAccount(submitter);
              const prepared = await post<PreparedPayout>('prepare', { payload: quote.payload, submitter: signer, approvals });
              const outer = await signChain(prepared.requestId, prepared.signRequest, {
                expectedAccountId: signer, expiresAt: prepared.expiresAt,
              });
              const signed = {
                submitter: signer, signature: outer.signature,
                nonce: prepared.nonce, call: prepared.call, signingHash: prepared.signingHash,
              };
              const packed = await post<{ txHash: string; anchor: Anchor }>('pack', signed);
              const record = { txHash: packed.txHash, payoutId: quote.payoutId,
                from: { height: packed.anchor.blockHeight, hash: packed.anchor.blockHash } };
              save(record);
              const result = await post<{ status: string; message?: string }>(
                'submit', { ...signed, txHash: packed.txHash },
              );
              if (result.status === 'notSubmitted') {
                localStorage.removeItem(key);
                setAttempt(null);
                throw new Error(result.message ?? '交易未提交');
              }
              await inspect(record);
            })}>签名并提交</Button>
          </Space>
        </>}
      </Space>
    </Modal>
    {chainSignModal}
  </>;
}

type OrgoutAttempt = {
  txHash: string;
  from: { height: number; hash: string };
  cursor?: { height: number; hash: string };
  op: 'propose' | 'vote';
  proposalId?: string;
};
type OrgoutProposal = {
  proposalId: string; state: number; endBlock: number; yes: number; no: number; threshold: number | null;
  source: string; recipient: string; amount: string; maxFee: string; validUntilMs: number;
  voteRoles: string[]; receipt: { amount: string; fee: string; blockNumber: number } | null;
};

function OrgoutControl({ call, merchant, auth }: {
  call: MerchantRequest; merchant: Context; auth: AdminAuth;
}) {
  const key = `citizenpay:orgout:${merchant.anchor.genesisHash}:${merchant.cid}:${auth.personCid}`;
  const [attempt, setAttempt] = useState<OrgoutAttempt | null>(() => {
    try { return JSON.parse(localStorage.getItem(key) ?? 'null') as OrgoutAttempt | null; }
    catch { return null; }
  });
  const [open, setOpen] = useState(false);
  const [id, setId] = useState('');
  const [proposal, setProposal] = useState<OrgoutProposal>();
  const [role, setRole] = useState('');
  const [voteRole, setVoteRole] = useState('');
  const [recipient, setRecipient] = useState('');
  const [amount, setAmount] = useState('');
  const [expiry, setExpiry] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const operation = useRef(false);
  const { signChain, chainSignModal } = useChainSign('机构公民付签名');

  function post<T>(endpoint: string, body: unknown, headers?: HeadersInit) {
    return call<T>(`orgout/${endpoint}`, {method: 'POST', body: JSON.stringify(body), headers});
  }

  async function run(action: () => Promise<void>) {
    if (operation.current) return;
    operation.current = true;
    setBusy(true);
    setError('');
    try { await action(); }
    catch (failure) { setError(failure instanceof Error ? failure.message : '机构出款操作失败'); }
    finally { operation.current = false; setBusy(false); }
  }

  function save(next: OrgoutAttempt | null) {
    if (next) localStorage.setItem(key, JSON.stringify(next));
    else localStorage.removeItem(key);
    setAttempt(next);
  }

  async function read(proposalId: string) {
    if (!/^\d{1,39}$/.test(proposalId)) throw new Error('请输入提案编号');
    setProposal(await post<OrgoutProposal>('proposal', {proposalId}));
    setId(proposalId);
    setVoteRole('');
  }

  async function inspect(record: OrgoutAttempt) {
    const value = await post<{status: string; proposalId?: string; cursor?: OrgoutAttempt['cursor']}>('status', {
      txHash: record.txHash, from: record.from, cursor: record.cursor,
    });
    if (value.status === 'pending') {
      save({...record, cursor: value.cursor});
      return;
    }
    if (value.status !== 'finalized' || (record.op === 'propose' && !value.proposalId)) {
      save(null);
      throw new Error('原交易失败或未返回机构出款提案编号');
    }
    const proposalId = value.proposalId ?? record.proposalId;
    if (proposalId) await read(proposalId);
    save(null);
  }

  async function submit(input: Record<string, unknown> & {op: 'propose' | 'vote'; proposalId?: string}) {
    const pending = await post<PreparedPayout & {submitter: string}>('prepare', input);
    const proof = await signChain(pending.requestId, pending.signRequest, {
      expectedAccountId: pending.submitter, expiresAt: pending.expiresAt,
    });
    const signed = {
      call: pending.call, submitter: pending.submitter, signature: proof.signature,
      nonce: pending.nonce, signingHash: pending.signingHash,
    };
    const packed = await post<{txHash: string; anchor: Anchor}>('pack', signed);
    const headers = await passkeySubmitHeaders(auth);
    const record = {txHash: packed.txHash, op: input.op, proposalId: input.proposalId,
      from: {height: packed.anchor.blockHeight, hash: packed.anchor.blockHash}};
    save(record);
    const result = await post<{status: string; message?: string}>('submit', {...signed, txHash: record.txHash}, headers);
    if (result.status === 'notSubmitted') {
      save(null);
      throw new Error(result.message ?? '交易未提交');
    }
    await inspect(record);
  }

  const roleOptions = auth.roleCodes.map(code => ({value: code, label: code}));
  return <>
    <Button onClick={() => setOpen(true)}>机构公民付出款</Button>
    <Modal title="机构公民付出款" open={open} footer={null} onCancel={() => setOpen(false)}>
      <Space direction="vertical" style={{width: '100%'}}>
        {error && <Alert type="error" message={error} />}
        {attempt ? <>
          <Typography.Text copyable>{attempt.txHash}</Typography.Text>
          <Button disabled={busy} onClick={() => void run(() => inspect(attempt))}>查询原交易</Button>
        </> : <>
          <Space>
            <Input aria-label="出款提案编号" placeholder="提案编号" value={id} onChange={event => setId(event.target.value)} />
            <Button disabled={busy} onClick={() => void run(() => read(id))}>查询提案</Button>
          </Space>
          {proposal && <>
            <Descriptions column={1} items={[
              {key: 'source', label: '转出账户', children: <Address account={proposal.source} />},
              {key: 'recipient', label: '收款账户', children: <Address account={proposal.recipient} />},
              {key: 'amount', label: '本金', children: money(proposal.amount)},
              {key: 'fee', label: '执行费上限', children: money(proposal.maxFee)},
              {key: 'expiry', label: '执行期限', children: new Date(proposal.validUntilMs).toLocaleString()},
              {key: 'state', label: '状态', children: ['投票中', '通过待执行', '否决', '已执行', '执行失败'][proposal.state]},
              {key: 'tally', label: '票数', children: `赞成 ${proposal.yes} · 反对 ${proposal.no} · 门槛 ${proposal.threshold ?? '—'}`},
              ...(proposal.receipt ? [{key: 'receipt', label: '回执', children: `到账 ${money(proposal.receipt.amount)} · 执行费 ${money(proposal.receipt.fee)}`}] : []),
            ]} />
            {proposal.voteRoles.length > 0 && <Space>
              <Select aria-label="表决岗位" placeholder="表决岗位" value={voteRole || undefined}
                options={proposal.voteRoles.map(code => ({value: code, label: code}))} onChange={setVoteRole} />
              {[true, false].map(approve => <Button key={String(approve)} disabled={busy || !voteRole}
                onClick={() => void run(() => submit({op: 'vote', proposalId: proposal.proposalId, role: voteRole, approve}))}>
                {approve ? '赞成' : '反对'}
              </Button>)}
            </Space>}
            <Button onClick={() => setProposal(undefined)}>返回建案</Button>
          </>}
          {!proposal && <>
            <Select aria-label="发起岗位" placeholder="发起岗位" value={role || undefined} options={roleOptions} onChange={setRole} />
            <Input aria-label="机构出款收款账户" placeholder="收款账户" value={recipient} onChange={event => setRecipient(event.target.value)} />
            <Input aria-label="机构出款金额（元）" placeholder="金额（元）" value={amount} onChange={event => setAmount(event.target.value)} />
            <Input aria-label="出款执行期限" type="datetime-local" value={expiry} onChange={event => setExpiry(event.target.value)} />
            <Button type="primary" disabled={busy || !role} onClick={() => void run(async () => {
              const value = amount.trim();
              if (!/^\d+(?:\.\d{1,2})?$/.test(value)) throw new Error('请输入有效出款金额');
              const [whole, fraction = ''] = value.split('.');
              const principal = (BigInt(whole) * 100n + BigInt(fraction.padEnd(2, '0'))).toString();
              const validUntilMs = new Date(expiry).getTime();
              if (!Number.isSafeInteger(validUntilMs) || validUntilMs <= Date.now()) throw new Error('请选择有效执行期限');
              await submit({op: 'propose', role, recipient: payoutAccount(recipient), amount: principal, validUntilMs});
            })}>签名发起提案</Button>
          </>}
        </>}
      </Space>
    </Modal>
    {chainSignModal}
  </>;
}
