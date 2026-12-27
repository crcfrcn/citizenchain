import { useEffect, useRef, useState, type FormEvent, type ReactNode } from 'react';
import { assertPasskey, PASSKEY_ASSERTION_HEADER, type AdminAuth } from './auth';
import { adminHeaders, request } from './http';
import { OwnInstitutionInfoPanel } from './orgs';
import type { HistoricalBallotInput } from './login';
import type { ProposalFullInfo } from '../proposal/types';
import { submitChainSign, useChainSign, type ChainSignPrepare } from './signing';

const actions = {
  transfer: '转账',
  safety_fund: '安全基金',
  reconciliation_fund: '两和基金',
  destroy: '决议销毁',
  issuance: '决议发行',
  upgrade: '协议升级',
  grandpa: '验证密钥',
} as const;
type Action = keyof typeof actions;
type Module = 'nrc' | 'prc' | 'prb';
export function reserveGovernanceModule(module: string | null): Module | undefined {
  if (module === 'nrc' || module === 'prc' || module === 'prb') return module;
}
type Item = { proposalId: string; displayId: string; summary: string; statusLabel: string };
type Payment = { proposalId: string; kind: string; amountFen: string; sourceAccountId: string;
  beneficiaryAccountId: string; remark: string; status: number; signed: number; required: number; canSign: boolean; signDisabledReason?: string };
type Page = { proposals: { items: Item[]; nextStartId: string | null; warning?: string };
  payments: { items: Payment[]; nextCursor: string | null } };
type Detail = ProposalFullInfo;
type UpgradeOptions = { recipients?: string[]; pow?: Record<string, number> };
type KeyStatus = { pending: boolean; oldPublicKey?: string; newPublicKey?: string; txHash?: string;
  draft?: (KeyDraft & { approved: string[]; ready: boolean }) | null };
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
  // Retain the previous single-record key until that exact request has a terminal result.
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

type KeyDraft = { draftId: string; role: string; oldPublicKey: string; newPublicKey: string;
  signers: { role: string; person: string; account: string }[] };

async function governanceRequest<T>(path: string, auth: AdminAuth, init: RequestInit = {}, passkey = false) {
  const headers = new Headers(adminHeaders(auth));
  if (init.body) headers.set('content-type', 'application/json');
  if (passkey) headers.set(PASSKEY_ASSERTION_HEADER, await assertPasskey(auth));
  return request<T>(path, { ...init, headers });
}

const roleFor = (action: Action, module: Module) =>
  ['transfer', 'safety_fund', 'reconciliation_fund'].includes(action)
    ? ['ACCOUNT_ADMINISTRATOR'] : action === 'grandpa'
      ? ['LR', 'SYSTEM_ADINISTRATOR'] : [module === 'prb' ? 'DIRECTOR' : 'COMMITTEE_MEMBER'];

const canDisplay = (action: Action, module: Module) =>
  (module === 'nrc' || (action !== 'safety_fund' && action !== 'reconciliation_fund'))
  && (module !== 'prb' || !['issuance', 'upgrade', 'grandpa'].includes(action));

function text(form: FormData, name: string) {
  return String(form.get(name) ?? '').trim();
}

function toBase64(buffer: ArrayBuffer) {
  let result = '';
  const bytes = new Uint8Array(buffer);
  for (let i = 0; i < bytes.length; i += 16384) {
    result += String.fromCharCode(...bytes.subarray(i, i + 16384));
  }
  return btoa(result);
}

/** 三个工作台共享资料、办理和回执。所有真实授权由节点及链上权限复核。 */
export function ReserveGovernance({ auth, module, historicalBallot }: {
  auth: AdminAuth; module: Module; historicalBallot?: HistoricalBallotInput;
}) {
  const base = `/api/onstate/${module}/governance`;
  const institutionKey = `onstate-governance:${JSON.stringify([auth.institutionCidNumber, auth.personCid, auth.accountId, auth.walletEpoch])}`;
  const storageKey = historicalBallot
    ? `onstate-ballot:${JSON.stringify([institutionKey, historicalBallot.proposalId, historicalBallot.role])}`
    : institutionKey;
  const [page, setPage] = useState<Page>();
  const [proposal, setProposal] = useState<Detail>();
  const [mode, setMode] = useState<Action>();
  const [options, setOptions] = useState<UpgradeOptions>();
  const [draft, setDraft] = useState<KeyDraft>();
  const [keyStatus, setKeyStatus] = useState<KeyStatus>();
  const [approved, setApproved] = useState<string[]>([]);
  const [quorum, setQuorum] = useState(false);
  const [pending, setPending] = useState<Pending[]>([]);
  const [busy, setBusy] = useState(false);
  const inFlight = useRef(false);
  const [error, setError] = useState('');
  const [receipt, setReceipt] = useState('');
  const [ballotPrepared, setBallotPrepared] = useState(false);
  const { signChain, chainSignModal } = useChainSign('治理冷签');

  function load(signal?: AbortSignal, next?: string, paymentCursor?: string) {
    const query = new URLSearchParams();
    if (next) query.set('start', next);
    if (paymentCursor) query.set('payment_cursor', paymentCursor);
    return governanceRequest<Page>(`${base}/proposals?${query}`, auth, { signal }).then(setPage);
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
      setMode(undefined);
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
    const result = await governanceRequest<Receipt>(`${base}/receipt?${query}`, auth);
    finish(record, result);
    return result;
  }

  async function submit(record: Pending) {
    keep(record);
    try {
      const result = await submitChainSign(auth, record.requestId, record.accountId, record.signature);
      finish(record, { status: 'finalized', txHash: result.txHash });
    } catch (error) {
      // Only a verified terminal receipt unlocks this request. A network error
      // can occur after the transaction has already reached the pool.
      await lookup(record).catch(() => undefined);
      throw error;
    }
    if (!historicalBallot) await load();
  }
  async function prepare(kind: string, role: string, input: unknown) {
    if (pending.length) throw new Error('请先核对已签名的原交易');
    const prepared = await governanceRequest<ChainSignPrepare>(`${base}/prepare`, auth, {
      method: 'POST', body: JSON.stringify({ kind, role, input }),
    }, true);
    if (historicalBallot) setBallotPrepared(true);
    const expiry = (JSON.parse(prepared.signRequest) as { e?: number }).e;
    const signed = await signChain(prepared.requestId, prepared.signRequest, { expectedAccountId: auth.accountId, expiresAt: expiry });
    await submit({ requestId: prepared.requestId, ...signed });
  }
  async function selectProposal(id: string) {
    const info = await governanceRequest<Detail>(`${base}/proposals?id=${encodeURIComponent(id)}`, auth);
    setProposal(info);
  }
  async function selectAction(action: Action) {
    setMode(action); setOptions(undefined);
    if (action === 'grandpa') {
      const status = await governanceRequest<KeyStatus>(`${base}/grandpa`, auth, {method:'POST', body:'{"action":"status"}'});
      setKeyStatus(status);
      setDraft(status.txHash ? undefined : status.draft ?? undefined);
      setApproved(status.draft?.approved ?? []);
      setQuorum(status.draft?.ready ?? false);
    }
    if (action === 'upgrade' || action === 'issuance') {
      setOptions(await governanceRequest<UpgradeOptions>(`${base}/options?kind=${action}`, auth));
    }
  }

  async function submitAction(event: FormEvent<HTMLFormElement>, action: Action) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const role = text(form, 'role');
    await act(async () => {
      if (action === 'grandpa') {
        const change = await governanceRequest<KeyDraft>(`${base}/grandpa`, auth, {
          method: 'POST', body: JSON.stringify({ action: 'begin', role, password: text(form, 'password'),
            emergency: form.has('emergency'), all_administrators: form.has('allAdministrators') }),
        }, true);
        setDraft({ ...change, role }); setApproved([]); setQuorum(false);
      } else if (action === 'upgrade') {
        const wasm = form.get('wasm');
        if (!(wasm instanceof File) || wasm.size === 0 || wasm.size > 5 * 1024 * 1024) throw new Error('请选择不超过 5 MB 的 WASM 文件');
        await prepare(action, role, { reason: text(form, 'reason'), wasm: toBase64(await wasm.arrayBuffer()), pow: JSON.parse(text(form, 'pow')) });
      } else if (action === 'issuance') {
        await prepare(action, role, { reason: text(form, 'reason'), allocations: options?.recipients?.map(account =>
          ({ account, amount: text(form, account) })) });
      } else {
        await prepare(action, role, { recipient: text(form, 'recipient'), amount: text(form, 'amount'), remark: text(form, 'remark') });
      }
    });
  }

  async function oldVote(file: File) {
    if (pending.length) throw new Error('请先核对本机未确认交易');
    if (file.size > 128 * 1024) throw new Error('原投票文件过大');
    const recovered = await governanceRequest<{ status: string; txHash?: string; tx_hash?: string; requestId?: string; signature?: string }>(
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

  async function collect(signer: KeyDraft['signers'][number]) {
    if (!draft) return;
    const approval = await governanceRequest<{ requestId: string; requestJson: string }>(`${base}/grandpa`, auth, {
      method: 'POST', body: JSON.stringify({ action: 'approval', draft: draft.draftId, role: signer.role, person: signer.person }),
    });
    const signed = await signChain(approval.requestId, approval.requestJson, { expectedAccountId: signer.account, captureResponse: true });
    const result = await governanceRequest<{ready: boolean}>(`${base}/grandpa`, auth, {
      method: 'POST', body: JSON.stringify({action: 'collect', draft: draft.draftId, approval: approval.requestId, response: signed.response}),
    });
    setApproved(old => [...old, signer.role + ':' + signer.person]); setQuorum(result.ready);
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

  if (historicalBallot) {
    return <section aria-label="历史提案表决">
      <h2>历史提案 {historicalBallot.proposalId}</h2>
      <p>{historicalBallot.institutionCid}　{historicalBallot.role}</p>
      {feedback}{pendingRecords}
      {ballotPrepared && !receipt && !pending.length && <p>本次登录已用于准备签名。关闭冷签后，可重新扫码继续。</p>}
      {[true, false].map(approve => <button key={String(approve)} type="button" disabled={busy || ballotPrepared || pending.length > 0}
        onClick={() => void act(() => prepare('vote', historicalBallot.role, { id: historicalBallot.proposalId, approve }))}>
        {approve ? '赞成' : '反对'}
      </button>)}
      <label>导入原投票记录<input type="file" accept=".json,application/json" disabled={busy || ballotPrepared || pending.length > 0}
        onChange={event => { const file = event.currentTarget.files?.[0]; event.currentTarget.value = ''; if (file) void act(() => oldVote(file)); }} /></label>
      {chainSignModal}
    </section>;
  }

  const activeRoles = mode ? roleFor(mode, module).filter(role => auth.roleCodes.includes(role)) : [];
  const freeze = proposal?.frozenVoteView;
  const mayVote = freeze?.status === 0 && !freeze.scopeError && BigInt(freeze.blockNumber) <= BigInt(freeze.endBlock)
    && ((freeze.kind === 0 && freeze.stage === 0) || (freeze.kind === 1 && freeze.stage === 1));
  const votes = mayVote && freeze ? freeze.roles.filter(role => role.cidNumber === auth.institutionCidNumber && !role.error
    && role.voters.some(voter => voter.personCid === auth.personCid && voter.accountId === auth.accountId && voter.vote === null && !voter.voteError)) : [];

  let proposalPanel: ReactNode;
  if (proposal) {
    proposalPanel = <section aria-label="提案详情">
      <h3>提案 {proposal.meta.proposalId}</h3>
      <p>{page?.proposals.items.find(item => item.proposalId === proposal.meta.proposalId)?.summary}</p>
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

  return <>
    <OwnInstitutionInfoPanel auth={auth} />
    <section aria-label="治理操作">
      <h2>治理操作</h2>
      {feedback}{pendingRecords}
      {(Object.keys(actions) as Action[]).filter(action => canDisplay(action,module)).map(action =>
        <button key={action} type="button" disabled={busy || pending.length > 0 || !roleFor(action,module).some(role => auth.roleCodes.includes(role))}
          onClick={() => void act(() => selectAction(action))}>{actions[action]}</button>)}
      {mode && activeRoles.length > 0 && <form key={mode} onSubmit={event => void submitAction(event, mode)}>
        <h3>{actions[mode]}</h3>
        <label>办理岗位<select name="role">{activeRoles.map(role => <option key={role}>{role}</option>)}</select></label>
        {['transfer','safety_fund','reconciliation_fund'].includes(mode) && <>
          <label>收款地址<input name="recipient" required /></label><label>备注<input name="remark" /></label>
        </>}
        {['transfer','safety_fund','reconciliation_fund','destroy'].includes(mode) &&
          <label>金额（分）<input name="amount" inputMode="numeric" pattern="[1-9][0-9]*" required /></label>}
        {(mode === 'upgrade' || mode === 'issuance') && <label>理由<textarea name="reason" required /></label>}
        {mode === 'upgrade' && <>
          <label>Runtime WASM<input name="wasm" type="file" accept=".wasm" required /></label>
          {options && <label>PoW 参数<textarea name="pow" defaultValue={JSON.stringify(options.pow,null,2)} rows={8} required /></label>}
        </>}
        {mode === 'issuance' && options?.recipients?.map(account => <label key={account}>{account}（分）
          <input name={account} inputMode="numeric" pattern="[1-9][0-9]*" required />
        </label>)}
        {mode === 'grandpa' && <>
          {keyStatus?.pending && <p>本机候选公钥 <code>{keyStatus.newPublicKey}</code>　{keyStatus.txHash ?? '等待提交或最终确认'}</p>}
          <label>节点设备密码<input name="password" type="password" required autoComplete="current-password" /></label>
          <label><input name="emergency" type="checkbox" />应急恢复</label>
          <label><input name="allAdministrators" type="checkbox" />全体系统管理员联署</label>
        </>}
        <button type="submit" disabled={busy || pending.length > 0 || (mode === 'grandpa' && (!!draft || !!keyStatus?.pending))
          || ((mode === 'upgrade' || mode === 'issuance') && !options)}>
          {mode === 'grandpa' ? '准备换钥联署' : '核对并签名'}
        </button>
      </form>}
      {draft && <section aria-label="验证密钥联署">
        <p>现用公钥 <code>{draft.oldPublicKey}</code>　候选公钥 <code>{draft.newPublicKey}</code></p>
        {draft.signers.map(signer => {
          const id = signer.role + ':' + signer.person;
          return <button key={id} type="button" disabled={busy || approved.includes(id)} onClick={() => void act(() => collect(signer))}>
            {signer.role} {signer.person} {approved.includes(id) ? '已联署' : '联署'}
          </button>;
        })}
        <button type="button" disabled={busy || !quorum || pending.length > 0} onClick={() => void act(async () => {
          await prepare('grandpa', draft.role, {draft: draft.draftId}); setDraft(undefined);
        })}>签名提交换钥</button>
      </section>}
    </section>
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
      {page?.proposals.nextStartId && <button type="button" disabled={busy} onClick={() => void act(() => load(undefined,page.proposals.nextStartId!))}>下一页提案</button>}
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
      {page?.payments.nextCursor && <button type="button" disabled={busy} onClick={() => void act(() => load(undefined,undefined,page.payments.nextCursor!))}>下一页付款</button>}
    </section>
    {chainSignModal}
  </>;
}
