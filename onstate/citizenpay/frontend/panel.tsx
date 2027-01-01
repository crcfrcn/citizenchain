import { AmountInput, OperationModal, OperationAction, RoleSelect, roleOption } from '@citizenchain/onstate-platform/controls/modalStack';
import { Alert, Button, Descriptions, Input, Select, Space, Skeleton, Tabs, Typography } from 'antd';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { request } from '@citizenchain/onstate-platform/http';
import { decodeCc58, encodeCc58 } from '@citizenchain/onstate-platform/codes/cc58';
import { passkeySubmitHeaders } from '@citizenchain/onstate-platform/authentication/security';
import { WalletAddressInput } from '@citizenchain/onstate-platform/qr/ScanAccountModal';
import { useChainSign } from '@citizenchain/onstate-platform/qr/useChainSign';
import { DirectoryCard } from '@citizenchain/onstate-platform/controls/cardStyles';
import { SigningQr } from '@citizenchain/onstate-platform/qr/SigningQr';
import { Receipts } from './receipts';
import leftArrow from '../../../assets/icons/left.svg?url';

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
  qr: string;
  anchor: Anchor;
};

type PersonalView = 'account' | 'receipts';

function AccountCode({ value }: { value: string }) {
  const [open, setOpen] = useState(false);
  const [ready, setReady] = useState(false);
  const picture = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open || !picture.current) return;
    const update = () => setReady(!!picture.current?.querySelector('svg'));
    const observer = new MutationObserver(update);
    observer.observe(picture.current, { childList: true, subtree: true });
    update();
    return () => observer.disconnect();
  }, [open]);
  const download = () => {
    const svg = picture.current?.querySelector('svg');
    if (!svg) return;
    const url = URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(svg)], { type: 'image/svg+xml;charset=utf-8' }));
    const link = document.createElement('a');
    link.href = url;
    link.download = '公民付收款码.svg';
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 0);
  };
  return <>
    <style>{`.citizenpay-code-thumb .citizen-qr{width:48px}.citizenpay-code-modal .citizen-qr{margin-inline:auto}`}</style>
    <button type="button" aria-label="公民付收款码" className="citizenpay-code-thumb"
      onClick={() => { setReady(false); setOpen(true); }}
      style={{ display: 'block', marginLeft: 'auto', width: 48, height: 48, padding: 0, border: 0, background: 'white', cursor: 'pointer' }}>
      <SigningQr value={value} size={48} />
    </button>
    <OperationModal open={open} title="公民付收款码" dismissible cancelText="关闭" onCancel={() => setOpen(false)}>
      <div className="citizenpay-code-modal" style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 16 }}>
        <div ref={picture} style={{ width: '100%' }}>{open && <SigningQr value={value} />}</div>
        <Button type="primary" size="small" disabled={!ready} onClick={download}>下载二维码</Button>
      </div>
    </OperationModal>
  </>;
}

function TransferTrigger({ onClick }: { onClick: () => void }) {
  return <button type="button" aria-label="转账" onClick={onClick} style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 8, width: 48, padding: '12px 0', marginBottom: 12, border: 0, background: 'transparent', color: 'inherit', cursor: 'pointer' }}>
    <span style={{ display: 'grid', placeItems: 'center', width: 48, height: 48, borderRadius: 8, background: 'var(--ant-color-primary, #0d9488)', color: '#fff' }}>
      <svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" aria-hidden="true"><path d="M4 7h15m-4-4 4 4-4 4M20 17H5m4-4-4 4 4 4" /></svg>
    </span><span style={{ lineHeight: '20px' }}>转账</span>
  </button>;
}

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

export function CitizenPayPanel({ accessToken, institutionAuth, personalView, frame: Frame, transfer = false, openTransfer = false, onTransferClose }: {
  accessToken: string; institutionAuth?: AdminAuth; personalView?: PersonalView; frame?: typeof DirectoryCard; transfer?: boolean; openTransfer?: boolean; onTransferClose?: () => void;
}) {
  const call: MerchantRequest = useCallback(<T,>(path: string, init?: RequestInit) => {
    const headers = new Headers(init?.headers);
    headers.set('Authorization', `Bearer ${accessToken}`);
    if (init?.body) headers.set('Content-Type', 'application/json');
    return request<T>(`/api/onstate/citizenpay/${path}`, { ...init, headers });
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
  if (result?.token !== accessToken || !result.data) {
    if (transfer && !openTransfer) return null;
    const status = result?.token === accessToken
      ? <Alert type="error" showIcon message={result.error} />
      : <Skeleton active paragraph={{ rows: 4 }} />;
    return Frame ? <Frame title="公民付">{status}</Frame> : status;
  }
  const merchant = result.data;
  if (personalView && merchant.kind !== 'personal') return null;
  if (personalView === 'account') {
    const accountRow = (key: string, name: string, kind: '收款账户' | '签名账户', account?: string) => ({
      key, label: <AccountLabel name={name} kind={kind} />,
      children: <AccountValue account={account} fen={account ? merchant.balances?.[account] : undefined} />,
    });
    return <DirectoryCard title="公民付">{merchant.anchor && <PayoutControl key={`${merchant.anchor.genesisHash}:${merchant.account}`} call={call} merchant={merchant} />}<Descriptions bordered column={1} styles={{ label: { width: 'clamp(8.25rem, 16%, 10.5rem)' } }} items={[
      { key: 'name', label: '用户姓名', children: merchant.userName === undefined ? '—' : merchant.userName || '匿名用户' },
      { key: 'cid', label: '身份CID号', children: merchant.cid },
      accountRow('account', '公民付账户', '收款账户', merchant.account),
      { key: 'qr', label: '公民付收款码', children: <AccountCode value={merchant.qr} /> },
      accountRow('main', '绑定主账户', '签名账户', merchant.mainWallet),
      accountRow('first', '绑定副账户', '签名账户', merchant.backupWallets?.[0]),
      accountRow('second', '绑定副账户', '签名账户', merchant.backupWallets?.[1]),
    ]} /></DirectoryCard>;
  }
  if (merchant.kind !== 'institution' || (institutionAuth && merchant.cid !== institutionAuth.institutionCidNumber)) return null;
  const details = <><Descriptions bordered column={1} items={[
      { key: 'cid', label: '收款 CID', children: merchant.cid },
      { key: 'account', label: '公民付账户', children: <Address account={merchant.account} /> },
      { key: 'qr', label: '公民付收款码', children: <AccountCode value={merchant.qr} /> },
    ]} />
    {!merchant.compatible && <Alert type="info" showIcon message="当前链尚未开放可用的公民付接口。" />}</>;
  if (transfer) {
    return merchant.anchor && institutionAuth
      ? <OrgoutControl key={accessToken} call={call} merchant={merchant} auth={institutionAuth} openOnMount={openTransfer} onClose={onTransferClose} />
      : openTransfer ? <Alert type="info" message="当前机构暂不可办理公民付转账" /> : null;
  }
  if (Frame) return <Receipts call={call} frame={Frame} title="公民付">{details}</Receipts>;
  return <section key={accessToken} aria-label="公民付" style={{ display: 'flex', flexDirection: 'column', flex: 1, minWidth: 0 }}>
    {details}
    <Tabs className="onstate-citizenpay-tabs" items={[
      { key: 'receipts', label: '到账记录', children: <Receipts call={call} /> },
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
type Attempt = Pick<PayoutQuote, 'payoutId' | 'recipient' | 'amount' | 'maxFee'> & { txHash: string; from: Cursor; cursor?: Cursor };
type PayoutStatus = {
  status: 'pending' | 'finalized' | 'failed' | 'receiptMismatch'; txHash?: string; payoutId?: string; cursor?: Cursor;
  recipient?: string; amount?: string; fee?: string; blockNumber?: number;
};

function validFen(value: unknown): value is string {
  return typeof value === 'string' && /^(0|[1-9]\d{0,38})$/.test(value) && BigInt(value) < (1n << 128n);
}

// 原记录损坏或本地存储不可用时，不能把未决出款当作一次新请求。
function savedAttempt<T extends Attempt | OrgoutAttempt>(key: string, personal: boolean): T | null | undefined {
  try {
    const raw = localStorage.getItem(key);
    if (raw === null) return null;
    const value = JSON.parse(raw);
    const hash = (text: unknown) => typeof text === 'string' && /^0x[0-9a-f]{64}$/.test(text);
    const anchor = (v: Cursor) => hash(v?.hash) && Number.isSafeInteger(v.height) && v.height >= 0;
    if (!hash(value.txHash) || !anchor(value.from) || (value.cursor != null && !anchor(value.cursor))) return;
    if (personal ? (!hash(value.payoutId) || !hash(value.recipient) ||
        !validFen(value.amount) || value.amount === '0' || !validFen(value.maxFee)) : !(value.op === 'propose' ||
        (value.op === 'sign' && typeof value.proposalId === 'string' && /^\d{1,39}$/.test(value.proposalId)))) return;
    return value;
  } catch { return undefined; }
}

// 金额按整分处理，禁止浮点误差和超出链上 u128 的请求。
function principalFen(input: string) {
  const value = input.trim();
  if (!/^\d{1,39}(?:\.\d{1,2})?$/.test(value)) throw new Error('请输入有效出款金额');
  const [whole, fraction = ''] = value.split('.');
  const fen = BigInt(whole) * 100n + BigInt(fraction.padEnd(2, '0'));
  if (fen <= 0n || fen >= (1n << 128n)) throw new Error('请输入有效出款金额');
  return fen.toString();
}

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
  const [attempt, setAttempt] = useState(() => savedAttempt<Attempt>(key, true));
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
    // 按原哈希查单；只在本机将回执与签署时的不可变报价比较。
    const { txHash, payoutId, from, cursor } = record;
    const result = await post<PayoutStatus>('status', { txHash, payoutId, from, cursor });
    // 扫完一轮仍未确认时清除分页位置，下轮从最新最终块继续查原哈希。
    if (result.status === 'pending') save({ ...record, cursor: result.cursor });
    if (result.status === 'finalized' && (result.txHash !== txHash ||
        result.payoutId !== payoutId || result.recipient !== record.recipient ||
        result.amount !== record.amount || !validFen(result.fee) || BigInt(result.fee) > BigInt(record.maxFee) ||
        result.blockNumber === undefined || !Number.isSafeInteger(result.blockNumber) ||
        result.blockNumber <= from.height)) {
      setReceipt({status: 'receiptMismatch'});
      return;
    }
    setReceipt(result);
  }

  function reset() {
    if (attempt) localStorage.removeItem(key);
    setAttempt(null);
    setQuote(undefined);
    setApprovals([]);
    setReceipt({ status: 'pending' });
    setError('');
  }

  if (attempt === undefined) return <Alert type="error" message="无法核对本机出款记录" />;
  return <>
    <TransferTrigger onClick={() => setOpen(true)} />
    <OperationModal directCancel title="公民付出款" open={open} busy={busy && attempt === null} onCancel={() => setOpen(false)}>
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
          {(status === 'failed' || status === 'finalized') && <Button disabled={busy} onClick={reset}>发起新出款</Button>}
        </> : !quote ? <>
          <WalletAddressInput label="收款账户" placeholder="收款账户" value={recipient} disabled={busy} onChange={setRecipient} />
          <AmountInput aria-label="出款金额（元）" placeholder="出款金额（元）" value={amount} disabled={busy} onChange={setAmount} />
          <Button type="primary" disabled={busy} onClick={() => void run(async () => {
            const principal = principalFen(amount);
            const target = payoutAccount(recipient);
            if (target === merchant.account) throw new Error('不能向本账户出款');
            const next = await post<PayoutQuote>('quote', { recipient: target, amount: principal });
            if (next.source !== merchant.account || next.recipient !== target || next.amount !== principal ||
                !validFen(next.maxFee) || !/^0x[0-9a-f]{64}$/.test(next.payoutId) ||
                next.threshold !== 2 || next.wallets?.length !== 3 || new Set(next.wallets).size !== 3) {
              throw new Error('出款报价与当前账户不一致');
            }
            setQuote(next);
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
              if (quote.validUntilMs <= Date.now()) throw new Error('出款已过期，请重新报价');
              const signer = payoutAccount(wallet);
              if (approvals.some(item => item.accountId === signer)) throw new Error('该钱包已批准');
              const review = await post<PayoutQr>('review', { payload: quote.payload, signer });
              const approval = await signChain(review.requestId, review.signRequest, {
                expectedAccountId: signer, expiresAt: review.expiresAt,
              });
              if (approval.accountId !== signer) throw new Error('批准钱包不一致');
              setApprovals([...approvals, { accountId: approval.accountId, signature: approval.signature }]);
              setWallet('');
            })}>收集批准 ({approvals.length}/{quote.threshold})</Button>
          <Input aria-label="提交钱包" placeholder="提交钱包" disabled={busy} value={submitter} onChange={e => setSubmitter(e.target.value)} />
          <Space>
            <Button disabled={busy} onClick={reset}>重新报价</Button>
            <Button type="primary" disabled={busy || approvals.length < quote.threshold} onClick={() => void run(async () => {
              if (quote.validUntilMs <= Date.now()) throw new Error('出款已过期，请重新报价');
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
              // 定位信息和原报价必须先持久化。写入失败直接退出，不向节点广播。
              if (packed.anchor.genesisHash !== merchant.anchor.genesisHash) throw new Error('出款交易所属链不一致');
              const record: Attempt = { txHash: packed.txHash, payoutId: quote.payoutId,
                recipient: quote.recipient, amount: quote.amount, maxFee: quote.maxFee,
                from: { height: packed.anchor.blockHeight, hash: packed.anchor.blockHash } };
              if (localStorage.getItem(key) !== null) throw new Error('请重新打开页面核对原出款');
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
    </OperationModal>
    {chainSignModal}
  </>;
}

type OrgoutAttempt = {
  txHash: string;
  from: { height: number; hash: string };
  cursor?: { height: number; hash: string };
  op: 'propose' | 'sign';
  proposalId?: string;
};
type OrgoutProposal = {
  proposalId: string; state: number; signed: number; required: number;
  source: string; recipient: string; amount: string; maxFee: string; validUntilMs: number;
  canSign: boolean; receipt: { amount: string; fee: string; blockNumber: number } | null;
};

function OrgoutControl({ call, merchant, auth, openOnMount, onClose }: {
  call: MerchantRequest; merchant: Context; auth: AdminAuth;
  openOnMount: boolean;
  onClose?: () => void;
}) {
  const revised = auth.institutionCode !== 'PRS' && auth.workspace?.workspace_kind !== 'legislation';
  const key = `citizenpay:orgout:${merchant.anchor.genesisHash}:${merchant.cid}:${auth.personCid}`;
  const [attempt, setAttempt] = useState(() => savedAttempt<OrgoutAttempt>(key, false));
  const [open, setOpen] = useState(openOnMount);
  const [id, setId] = useState('');
  const [proposal, setProposal] = useState<OrgoutProposal>();
  const [role, setRole] = useState('');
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
    const next = await post<OrgoutProposal>('proposal', {proposalId});
    if (next.proposalId !== proposalId || next.source !== merchant.account ||
        (next.state === 3) !== !!next.receipt) throw new Error('出款提案与回执不一致');
    setProposal(next);
    setId(proposalId);
  }

  async function inspect(record: OrgoutAttempt) {
    const value = await post<{status: string; proposalId?: string; cursor?: OrgoutAttempt['cursor']}>('status', {
      txHash: record.txHash, from: record.from, cursor: record.cursor,
    });
    if (value.status === 'pending') {
      save({...record, cursor: value.cursor});
      return;
    }
    if (value.status === 'failed') {
      save(null);
      throw new Error('原交易执行失败');
    }
    // 未核实提案编号和对应回执时只能继续查询原交易。
    if (value.status !== 'finalized' || !value.proposalId ||
        (record.op === 'sign' && value.proposalId !== record.proposalId)) {
      throw new Error('原交易与出款请求编号尚未核对');
    }
    await read(value.proposalId);
    save(null);
  }

  async function submit(input: Record<string, unknown> & {op: 'propose' | 'sign'; proposalId?: string}) {
    const pending = await post<PreparedPayout & {submitter: string}>('prepare', input);
    if (pending.submitter !== auth.accountId) throw new Error('机构签名账户不一致');
    const proof = await signChain(pending.requestId, pending.signRequest, {
      expectedAccountId: pending.submitter, expiresAt: pending.expiresAt,
    });
    const signed = {
      call: pending.call, submitter: pending.submitter, signature: proof.signature,
      nonce: pending.nonce, signingHash: pending.signingHash,
    };
    const packed = await post<{txHash: string; anchor: Anchor}>('pack', signed);
    if (packed.anchor.genesisHash !== merchant.anchor.genesisHash) throw new Error('出款交易所属链不一致');
    const headers = await passkeySubmitHeaders(auth);
    const record = {txHash: packed.txHash, op: input.op, proposalId: input.proposalId,
      from: {height: packed.anchor.blockHeight, hash: packed.anchor.blockHash}};
    if (localStorage.getItem(key) !== null) throw new Error('请重新打开页面核对原出款');
    save(record);
    const result = await post<{status: string; message?: string}>('submit', {...signed, txHash: record.txHash}, headers);
    if (result.status === 'notSubmitted') {
      save(null);
      throw new Error(result.message ?? '交易未提交');
    }
    await inspect(record);
  }

  const roleOptions = auth.roleCodes.filter(code => code === 'ACCOUNT_ADMINISTRATOR').map(code => roleOption(code));
  const selectedRole = roleOptions.length === 1 ? roleOptions[0].value : roleOptions.some(item => item.value === role) ? role : '';
  if (attempt === undefined) {
    const alert = <Alert type="error" message="无法核对本机出款记录" />;
    return alert;
  }
  const dialog = <>
    <OperationModal directCancel={revised} title="机构公民付出款" open={open} busy={busy}
      dismissible={!!attempt} onCancel={() => {
        setId(''); setProposal(undefined); setRole(''); setRecipient(''); setAmount(''); setExpiry(''); setError('');
        setOpen(false); onClose?.();
      }}>
      <Space direction="vertical" style={{width: '100%'}}>
        {error && <Alert type="error" message={error} />}
        {attempt ? <>
          <Typography.Text copyable>{attempt.txHash}</Typography.Text>
          <OperationAction><Button type="primary" loading={busy} onClick={() => void run(() => inspect(attempt))}>查询原交易</Button></OperationAction>
        </> : <>
          <Space>
            <Input aria-label="出款请求编号" placeholder="提案编号" value={id} onChange={event => setId(event.target.value)} />
            <Button disabled={busy} onClick={() => void run(() => read(id))}>查询出款</Button>
          </Space>
          {proposal && <>
            <Descriptions column={1} items={[
              {key: 'source', label: '转出账户', children: <Address account={proposal.source} />},
              {key: 'recipient', label: '收款账户', children: <Address account={proposal.recipient} />},
              {key: 'amount', label: '本金', children: money(proposal.amount)},
              {key: 'fee', label: '执行费上限', children: money(proposal.maxFee)},
              {key: 'expiry', label: '执行期限', children: new Date(proposal.validUntilMs).toLocaleString()},
              {key: 'state', label: '状态', children: proposal.state === 3 ? '已执行' : proposal.state === 2 ? '已过期' : '待签名'},
              {key: 'tally', label: '签署进度', children: `已签 ${proposal.signed} / 所需 ${proposal.required}`},
              ...(proposal.receipt ? [{key: 'receipt', label: '回执', children: `到账 ${money(proposal.receipt.amount)} · 执行费 ${money(proposal.receipt.fee)}`}] : []),
            ]} />
            {proposal.state === 0 && proposal.canSign && roleOptions.length > 0 && <OperationAction><Button type="primary" disabled={busy}
                onClick={() => void run(() => submit({op: 'sign', proposalId: proposal.proposalId}))}>签署出款</Button></OperationAction>}
            <Button icon={<img src={leftArrow} width={16} height={16} alt="" aria-hidden="true" />} onClick={() => setProposal(undefined)}>返回发起出款</Button>
          </>}
          {!proposal && roleOptions.length > 0 && <>
            <RoleSelect label="发起岗位" value={selectedRole} options={roleOptions} onChange={setRole} disabled={busy} />
            {revised ? <>
              <WalletAddressInput label="机构出款收款账户" placeholder="收款账户" value={recipient} disabled={busy} onChange={setRecipient} />
              <AmountInput aria-label="机构出款金额（元）" placeholder="金额（元）" value={amount} disabled={busy} onChange={setAmount} />
            </> : <>
              <Input aria-label="机构出款收款账户" placeholder="收款账户" value={recipient} onChange={event => setRecipient(event.target.value)} />
              <Input aria-label="机构出款金额（元）" placeholder="金额（元）" value={amount} onChange={event => setAmount(event.target.value)} />
            </>}
            <Input aria-label="出款执行期限" type="datetime-local" value={expiry} onChange={event => setExpiry(event.target.value)} />
            <OperationAction><Button type="primary" disabled={busy || !selectedRole} onClick={() => void run(async () => {
              const principal = principalFen(amount);
              const validUntilMs = new Date(expiry).getTime();
              if (!Number.isSafeInteger(validUntilMs) || validUntilMs <= Date.now()) throw new Error('请选择有效执行期限');
              await submit({op: 'propose', role: selectedRole, recipient: payoutAccount(recipient), amount: principal, validUntilMs});
            })}>签名发起出款</Button></OperationAction>
          </>}
        </>}
      </Space>
    </OperationModal>
    {chainSignModal}
  </>;
  return <>
    {!openOnMount && <Button autoInsertSpace={false} onClick={() => setOpen(true)}>公民付转账</Button>}
    {dialog}
  </>;
}
