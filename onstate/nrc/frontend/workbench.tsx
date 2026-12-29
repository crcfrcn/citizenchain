import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { Button, Input } from 'antd';
import {
  DirectoryCard, GovernanceTransactionDialog, GovernanceOperationForm, InstitutionCitizenPay, IdentityCidText,
  adminRequest, tryEncodeCc58, roleOption, type InstitutionProposalVotes,
  directoryActionStyle, formatBalance, governanceField, useGovernanceFlow, useGovernancePublicRead,
  type AdminAuth, type GovernanceOperation, type GovernanceTransaction, type ProposalListItem, type ProposalPageResult,
  type PublicProposal,
  governanceWasm, useGrandpaApprovals, type GovernanceOptions,
} from '@citizenchain/onstate-platform';

export const governanceBase = '/api/onstate/nrc/governance';
const actions = {
  transfer: { title: '转账', roles: ['ACCOUNT_ADMINISTRATOR'] },
  safety_fund: { title: '安全基金转账', roles: ['ACCOUNT_ADMINISTRATOR'] },
  reconciliation_fund: { title: '两和基金转账', roles: ['ACCOUNT_ADMINISTRATOR'] },
  destroy: { title: '决议销毁', roles: ['COMMITTEE_MEMBER'] },
  issuance: { title: '决议发行', roles: ['COMMITTEE_MEMBER'] },
  grandpa: { title: '验证密钥', roles: ['LR', 'SYSTEM_ADINISTRATOR'] },
  upgrade: { title: '协议升级', roles: ['COMMITTEE_MEMBER'] },
} as const;
type Action = keyof typeof actions;
const base = governanceBase;

export function AuthenticatedWorkbench({ auth }: { auth: AdminAuth }) {
  const [selected, setSelected] = useState<Action>();
  const [revision, setRevision] = useState(0);
  const [vote, setVote] = useState<GovernanceOperation>();
  const refreshProposals = () => setRevision(value => value + 1);
  const flow = useGovernanceFlow(auth, base, undefined, () => {
    setSelected(undefined);
    refreshProposals();
  });
  const [options, setOptions] = useState<GovernanceOptions>();
  const approvals = useGrandpaApprovals(flow);
  const rolesFor = (action: Action) => actions[action].roles.filter(role => auth.roleCodes.includes(role));
  const roles = selected ? rolesFor(selected) : [];

  async function select(action: Action) {
    setSelected(action);
    setOptions(undefined);
    if (action === 'grandpa') await approvals.refresh();
    if (action === 'issuance' || action === 'upgrade') {
      setOptions(await flow.read<GovernanceOptions>(`/options?kind=${action}`));
    }
  }

  async function submit(action: Action, form: FormData, role: string) {
    const transaction = await draftTransaction(action, form, role, options);
    if (action === 'grandpa') {
      await approvals.begin({
        role, password: String(transaction.input.password ?? ''), emergency: transaction.input.emergency === true,
        all_administrators: transaction.input.all_administrators === true,
      });
      return;
    }
    await flow.prepare(action, role, transaction.input);
  }

  const awaitingOptions = (selected === 'upgrade' || selected === 'issuance') && !options;
  const awaitingKey = selected === 'grandpa' && (!approvals.status || approvals.hasDraft || approvals.status.pending);
  const buttons = (Object.keys(actions) as Action[]).map(action =>
    <Button key={action} autoInsertSpace={false} disabled={flow.blocked || !rolesFor(action).length}
      onClick={() => void flow.act(() => select(action))}>{actions[action].title}</Button>);
  const form = <>
    {selected && roles.length > 0 && <GovernanceOperationForm key={selected} title={actions[selected].title}
      roles={roles} disabled={flow.blocked || awaitingOptions || awaitingKey}
      submitLabel={selected === 'grandpa' ? '准备换钥联署' : undefined}
      onSubmit={(form, role) => void flow.act(() => submit(selected, form, role))}>
      {selected === 'grandpa' && approvals.status?.pending &&
        <p>本机候选公钥 <code>{approvals.status.newPublicKey}</code>　{approvals.status.txHash ?? '等待提交或最终确认'}</p>}
      <OperationFields selected={selected} options={options} />
    </GovernanceOperationForm>}
    {selected === 'grandpa' && approvals.controls}
  </>;
  return <>
    <style>{workbenchStyles}</style>
    <ProposalBrowser cid={auth.institutionCidNumber} revision={revision} onVote={setVote}
      actions={<div role="group" aria-label="工作台操作按钮" style={directoryActionStyle}>{buttons}<InstitutionCitizenPay transfer auth={auth} /></div>}>
      {flow.feedback}{flow.pendingRecords}{form}{flow.chainSignModal}
    </ProposalBrowser>
    {vote && <GovernanceTransactionDialog base={base} module="nrc" cid={auth.institutionCidNumber}
      operation={vote} onClose={() => setVote(undefined)} onRecorded={refreshProposals} />}
  </>;
}


/** 公开提案与本模块的治理表单。公开浏览和交易验证各自维持原有流程。 */
export function PublicWorkbench({ cid }: { cid: string }) {
  const [operation, setOperation] = useState<GovernanceOperation>();
  const [pay, setPay] = useState(false);
  const [revision, setRevision] = useState(0);
  const selectedAction = operation && Object.hasOwn(actions, operation.key) ? operation.key as Action : undefined;
  const updateProposals = () => setRevision(value => value + 1);
  const close = () => setOperation(undefined);
  return <>
    <style>{workbenchStyles}</style>
    <ProposalBrowser cid={cid} revision={revision} onVote={setOperation} actions={
      <div role="group" aria-label="工作台操作按钮" style={directoryActionStyle}>
        {(Object.keys(actions) as Action[]).map(key => <Button key={key} autoInsertSpace={false}
          onClick={() => setOperation({key, title: actions[key].title})}>{actions[key].title}</Button>)}
        <Button autoInsertSpace={false} onClick={() => setPay(true)}>公民付转账</Button>
      </div>
    } />
    {pay && <GovernanceTransactionDialog base={base} module="nrc" cid={cid} operation={{ key:'citizenpay', title:'公民付转账' }}
      onClose={() => setPay(false)} onRecorded={updateProposals}
      authorizedContent={auth => <InstitutionCitizenPay auth={auth} transfer openTransfer onTransferClose={() => setPay(false)} />} />}
    {operation?.ballot && <GovernanceTransactionDialog base={base} module="nrc" cid={cid} operation={operation}
      onClose={close} onRecorded={updateProposals} />}
    {operation && selectedAction && <PublicOperation key={selectedAction} cid={cid} action={selectedAction}
      operation={operation} onClose={close} onRecorded={updateProposals} />}
  </>;
}

function PublicOperation({ cid, action, operation, onClose, onRecorded }: {
  cid: string; action: Action; operation: GovernanceOperation; onClose: () => void; onRecorded: () => void;
}) {
  const [transaction, setTransaction] = useState<GovernanceTransaction>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const needsOptions = action === 'upgrade' || action === 'issuance';
  const options = useGovernancePublicRead<GovernanceOptions>(base, needsOptions
    ? new URLSearchParams({ view: 'options', cid, kind: action }).toString() : null);

  async function prepare(form: FormData, role: string) {
    setBusy(true);
    setError('');
    try { setTransaction({ ...await draftTransaction(action, form, role, options?.data), candidateRoles: actions[action].roles }); }
    catch (reason) { setError(reason instanceof Error ? reason.message : '交易参数无效'); }
    finally { setBusy(false); }
  }

  return <GovernanceTransactionDialog base={base} module="nrc" cid={cid} operation={operation} transaction={transaction} onBack={() => setTransaction(undefined)}
    onClose={onClose} onRecorded={onRecorded}>
    {error && <p role="alert">{error}</p>}
    {options?.error && <p role="alert">{options.error}</p>}
    {needsOptions && !options && <p role="status">正在读取交易参数</p>}
    <GovernanceOperationForm title={operation.title} roles={actions[action].roles} active={!transaction} deferRole
      disabled={busy || (needsOptions && !options?.data)} submitLabel="核对并签名"
      onSubmit={(form, role) => void prepare(form, role)}>
      <OperationFields selected={action} options={options?.data} />
    </GovernanceOperationForm>
  </GovernanceTransactionDialog>;
}

async function draftTransaction(action: Action, form: FormData, role: string, options?: GovernanceOptions): Promise<GovernanceTransaction> {
  if (action === 'grandpa') return { kind: action, role, input: {
    password: governanceField(form, 'password'), emergency: form.has('emergency'),
    all_administrators: form.has('allAdministrators'),
  } };
  if (action === 'upgrade') return { kind: action, role, input: {
    reason: governanceField(form, 'reason'), wasm: await governanceWasm(form), pow: JSON.parse(governanceField(form, 'pow')),
  } };
  if (action === 'issuance') return { kind: action, role, input: {
    reason: governanceField(form, 'reason'),
    allocations: options?.recipients?.map(account => ({ account, amount: governanceField(form, account) })),
  } };
  return { kind: action, role, input: {
    amount: governanceField(form, 'amount'), recipient: governanceField(form, 'recipient'), remark: governanceField(form, 'remark'),
  } };
}

function OperationFields({selected, options}: {selected: Action; options?: GovernanceOptions}) {
  const payment = selected === 'transfer' || selected === 'safety_fund' || selected === 'reconciliation_fund';
  return <>
      {payment && <>
        <label>收款地址<Input name="recipient" required /></label>
        <label>备注<Input name="remark" /></label>
      </>}
      {(payment || selected === 'destroy') &&
        <label>金额（分）<Input name="amount" inputMode="numeric" pattern="[1-9][0-9]*" required /></label>}
      {(selected === 'upgrade' || selected === 'issuance') &&
        <label>理由<Input.TextArea name="reason" required /></label>}
      {selected === 'upgrade' && <>
        <label>Runtime WASM<input name="wasm" type="file" accept=".wasm" required /></label>
        {options && <label>PoW 参数<Input.TextArea name="pow" defaultValue={JSON.stringify(options.pow, null, 2)} rows={8} required /></label>}
      </>}
      {selected === 'issuance' && options?.recipients?.map(account => <label key={account}>{account}（分）
        <Input name={account} inputMode="numeric" pattern="[1-9][0-9]*" required />
      </label>)}
      {selected === 'grandpa' && <>
        <label>节点设备密码<Input name="password" type="password" required autoComplete="current-password" /></label>
        <label><input name="emergency" type="checkbox" />应急恢复</label>
        <label><input name="allAdministrators" type="checkbox" />全体系统管理员联署</label>
      </>}
  </>;
}

function ProposalBrowser({ cid, revision, onVote, actions, children }: {
  cid: string; revision: number; onVote: (operation: GovernanceOperation) => void;
  actions: ReactNode; children?: ReactNode;
}) {
  const [cursor, setCursor] = useState<string>();
  const [selected, setSelected] = useState<ProposalListItem>();
  const [showVotes, setShowVotes] = useState(false);
  const browser = useRef<HTMLDivElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const returnTo = useRef<{ top: number; card: HTMLButtonElement } | undefined>(undefined);
  const page = useGovernancePublicRead<ProposalPageResult>(base, new URLSearchParams({
    view: 'proposals', cid, ...(cursor ? {start: cursor} : {}),
  }).toString(), revision, true);
  const result = useGovernancePublicRead<PublicProposal>(base, selected
    ? new URLSearchParams({view: 'proposal', cid, id: selected.proposalId}).toString() : null, revision);
  useLayoutEffect(() => {
    const panel = browser.current?.closest<HTMLElement>('[data-workspace-panel]');
    if (selected) {
      if (panel) panel.scrollTop = 0;
      heading.current?.focus({preventScroll: true});
    } else if (returnTo.current) {
      if (panel) panel.scrollTop = returnTo.current.top;
      returnTo.current.card.focus({preventScroll: true});
      returnTo.current = undefined;
    }
  }, [selected]);
  const detailLoaded = !!result?.data;
  useLayoutEffect(() => {
    const target = heading.current;
    if (detailLoaded && target?.ownerDocument.activeElement === target?.ownerDocument.body) {
      target?.focus({ preventScroll: true });
    }
  }, [detailLoaded]);

  return <DirectoryCard title={selected ? undefined : '提案列表'} actions={selected ? undefined : actions}>
    <div ref={browser}>
      {children && <div hidden={!!selected}>{children}</div>}
      <section aria-label="提案列表" hidden={!!selected}>
        {page?.error && <p role="alert">{page.error}</p>}
        {page?.data?.warning && <p role="status">{page.data.warning}</p>}
        {!page && <p role="status">正在读取提案</p>}
        {page?.data?.items.length === 0 && <p>暂无提案</p>}
        <div className="nrc-proposal-grid">
          {page?.data?.items.map(item => <button type="button" key={item.proposalId}
            className="nrc-proposal-card" aria-label={'查看提案 ' + item.displayId}
            onClick={event => {
              returnTo.current = {
                card: event.currentTarget,
                top: event.currentTarget.closest<HTMLElement>('[data-workspace-panel]')?.scrollTop ?? 0,
              };
              setSelected(item);
            }}>
            <span className="nrc-proposal-row">
              <span><small>{item.kindLabel}</small> <strong>{item.displayId}</strong></span>
              <span className="nrc-proposal-status" data-status={item.status}>{item.statusLabel}</span>
            </span>
            <span className="nrc-proposal-row">
              <span>{item.card?.actionLabel || item.summary}</span>
              {item.card?.amountFen != null && <strong>{formatBalance(item.card.amountFen)}</strong>}
            </span>
            {item.card?.remark && <small className="nrc-proposal-remark">{item.card.remark}</small>}
          </button>)}
        </div>
        {(cursor || page?.data?.nextStartId) && <div className="nrc-detail-toolbar">
          {cursor && <Button onClick={() => setCursor(undefined)}>返回首页提案</Button>}
          {page?.data?.nextStartId && <Button onClick={() => setCursor(page.data?.nextStartId || undefined)}>下一页提案</Button>}
        </div>}
      </section>
      {selected && <section aria-label="提案详情">
        <header className="nrc-detail-toolbar nrc-detail-navigation">
          <Button onClick={() => { setShowVotes(false); setSelected(undefined); }}>← 返回</Button>
          <span className="nrc-proposal-status" data-status={result?.data?.meta.status ?? selected.status}>
            {result?.data?.meta.status === selected.status || !result?.data
              ? selected.statusLabel
              : ['投票中', '已通过', '已否决', '已执行', '执行失败'][result.data.meta.status] || selected.statusLabel}
          </span>
        </header>
        {!result?.data && <h3 ref={heading} tabIndex={-1}>{selected.kindLabel} {selected.displayId}</h3>}
        {!result && <p role="status">正在读取提案详情</p>}
        {result?.error && <p role="alert">{result.error}</p>}
        {result?.data && <ProposalFacts proposal={result.data} summary={selected.summary} heading={<div className="nrc-detail-title">
          <h3 ref={heading} tabIndex={-1}><span>{selected.kindLabel}</span><strong>{selected.displayId}</strong></h3>
          {result.data.fullName && <p>{result.data.fullName}</p>}
          {result.data.announcementEnd != null && <p>公告截止区块 {result.data.announcementEnd}</p>}
        </div>} onVote={(role, approve) =>
          onVote({key: 'vote', title: approve ? '确认赞成票' : '确认反对票',
            ballot: {institutionCid: cid, proposalId: selected.proposalId, role, approve}})} />}
        {result?.data?.frozenCount !== undefined && <section className="nrc-detail-card">
          {result.data.frozenCount == null && <p role="status">冻结票据汇总暂不可用</p>}
          <div className="nrc-detail-heading"><h3>管理员投票状态{result.data.frozenCount == null ? '' : `（${result.data.frozenCount} 人）`}</h3>
            <Button onClick={() => setShowVotes(!showVotes)}>{showVotes ? '收起管理员投票状态' : '查看管理员投票状态'}</Button>
          </div>
        </section>}
        {showVotes && <GovernanceTransactionDialog base={base} module="nrc" cid={cid}
          operation={{key:'frozen', title:'管理员投票状态'}} readOnly onClose={() => setShowVotes(false)} onRecorded={() => {}}
          authorizedContent={auth => <FrozenVotes auth={auth} id={selected.proposalId} />} />}
      </section>}
    </div>
  </DirectoryCard>;
}

/** 业务详情按桌面分组，链上中国使用本模块自己的提案视图。 */
function ProposalFacts({ proposal, summary, heading, onVote }: {
  proposal: PublicProposal; summary: string; heading: ReactNode; onVote: (role: string, approve: boolean) => void;
}) {
  const { transferDetail: transfer, safetyFundDetail: fund, resolutionDestroyDetail: destroy,
    runtimeUpgradeDetail: upgrade, resolutionIssuanceDetail: issuance, feeRateDetail: fee } = proposal;
  const payment = transfer ?? fund;
  const account = (value?: string | null) => <code>{value ? tryEncodeCc58(value) : '—'}</code>;
  const row = (label: string, value: ReactNode) => <div><dt>{label}</dt><dd>{value}</dd></div>;
  const tallies = [['内部投票', proposal.internalTally, undefined], ['联合投票', proposal.jointTally, 105],
    ['公民投票', proposal.referendumTally, undefined]] as const;
  return <>
    <section className="nrc-detail-card">
      {payment ? <><header className="nrc-detail-heading">
        {heading}<div className="nrc-detail-amount"><span>转账金额</span><strong>{formatBalance(payment.amountFen)}</strong></div>
      </header><dl className="nrc-detail-fields nrc-payment-fields">
        {row('转出账户', account(transfer?.fundingAccountId ?? fund?.institutionAccountId))}
        {row('收款账户', payment.beneficiaryAccountId ? account(payment.beneficiaryAccountId) : '本机构主账户')}
        {row('备注', payment.remark || '—')}
        {transfer?.proposerAccountId && row('发起人', account(transfer.proposerAccountId))}
      </dl></> : <>{heading}
        {upgrade && <dl className="nrc-detail-fields">{row('原因', upgrade.reason)}
          {row('代码哈希', <code>{upgrade.codeHashHex.startsWith('0x') ? upgrade.codeHashHex : '0x' + upgrade.codeHashHex}</code>)}
          {row('提案人', account(upgrade.proposerAccountId))}</dl>}
        {destroy && <dl className="nrc-detail-fields">{row('决议销毁', formatBalance(destroy.amountFen))}
          {row('账户地址', account(destroy.institutionAccountId))}</dl>}
        {issuance && <><dl className="nrc-detail-fields">{row('决议发行', formatBalance(issuance.totalAmountFen))}
          {row('原因', issuance.reason)}{row('提案人', account(issuance.proposerAccountId))}</dl>
          <ul className="nrc-issuance-list">{issuance.allocations.map(item => <li key={item.recipientAccountId}>
            {account(item.recipientAccountId)} <strong>{formatBalance(item.amountFen)}</strong>
          </li>)}</ul></>}
        {fee && <dl className="nrc-detail-fields">{row('账户地址', account(fee.institutionAccountId))}
          {row('费率', fee.newRateBp / 100 + '%')}</dl>}
        {!upgrade && !destroy && !issuance && !fee && summary && <p>{summary}</p>}
      </>}
    </section>
    <section className="nrc-detail-card">
      <header className="nrc-detail-heading"><h3>投票进度</h3>
        {proposal.meta.kind === 1 && <span>当前阶段：{['内部阶段', '联合阶段', '公民阶段'][proposal.meta.stage] ?? '未知'}</span>}
      </header>
      {!tallies.some(([, tally]) => tally) && <p>暂无投票数据</p>}
      {tallies.map(([title, tally, threshold]) => tally && <div key={title} className="nrc-vote-tally">
        <div className="nrc-detail-heading"><strong>{title}</strong><span>赞成 {tally.yes} 票 / 反对 {tally.no} 票
          {threshold != null && `（通过线 ${threshold}）`}</span></div>
        <div className="nrc-vote-bar" role="meter" aria-label={title} aria-valuemin={0} aria-valuemax={100}
          aria-valuenow={Math.round(100 * tally.yes / (tally.yes + tally.no || 1))}>
          <div style={{ width: (100 * tally.yes / (tally.yes + tally.no || 1)) + '%' }} />
        </div>
      </div>)}
      {(proposal.voteRoles ?? []).map(role => <div key={role} className="nrc-detail-toolbar">
        {proposal.voteRoles.length > 1 && <span>{roleOption(role).label}</span>}
        {[true, false].map(approve => <Button key={String(approve)} autoInsertSpace={false} onClick={() => onVote(role, approve)}>
          {approve ? '赞成' : '反对'}
        </Button>)}
      </div>)}
    </section>
  </>;
}

function FrozenVotes({ auth, id }: { auth: AdminAuth; id: string }) {
  const [data, setData] = useState<InstitutionProposalVotes>();
  const [error, setError] = useState('');
  useEffect(() => {
    const controller = new AbortController();
    void adminRequest<InstitutionProposalVotes>(base + '/proposals?' + new URLSearchParams({id}), auth, { signal: controller.signal })
      .then(value => { if (!controller.signal.aborted) setData(value); })
      .catch(reason => { if (!controller.signal.aborted) setError(reason instanceof Error ? reason.message : String(reason)); });
    return () => controller.abort();
  }, [auth, id]);
  if (error) return <p role="alert">{error}</p>;
  if (!data) return <p role="status">正在读取冻结票据</p>;
  const view = data.frozenVoteView;
  const roles = view?.roles.filter(role => role.cidNumber === auth.institutionCidNumber) ?? [];
  const people = new Set(roles.flatMap(role => role.voters.map(voter => voter.personCid ?? voter.accountId).filter(Boolean)));
  const day = (value: number) => value ? new Date(value * 86400000).toISOString().slice(0, 10).replaceAll('-', '/') : '—';
  return <section aria-label="管理员投票状态">
    <h3>管理员投票状态（{people.size} 人）</h3>
    {view?.scopeError && <p role="alert">{view.scopeError}</p>}
    {!view?.scopeError && !roles.length && <p>原提案中没有该机构的冻结票据</p>}
    {roles.filter(role => role.error).map(role => <p role="alert" key={role.roleCode}>{role.error}</p>)}
    <div className="nrc-frozen-grid">{roles.flatMap((role, roleIndex) => role.voters.map((voter, index) => {
      const person = role.historicalWallets ? undefined : data.frozenProfiles?.find(row =>
        row.roleCode === role.roleCode && row.personCid === voter.personCid && row.accountId === voter.accountId);
      const vote = voter.voteError ? '投票状态未知' : voter.vote === true ? '赞成' : voter.vote === false ? '反对' : '未投票';
      return <article key={role.roleCode + ':' + index} className="nrc-detail-card">
        <header className="nrc-detail-heading">
          <span className="nrc-vote-index">{roles.slice(0, roleIndex).reduce((total, item) => total + item.voters.length, index + 1)}</span>
          <strong>{person?.roleName ?? (role.roleCode === 'COMMITTEE_MEMBER' ? '委员' : role.roleCode === 'DIRECTOR' ? '董事' : role.roleCode)}
            {' · '}{person ? (person.familyName + person.givenName).trim() || '未填写' : role.historicalWallets ? '历史钱包' : '未填写'}</strong>
          <span className="nrc-proposal-status" data-status={voter.voteError ? 4 : voter.vote === false ? 2 : 1}>{vote}</span>
        </header>
        <dl className="nrc-detail-fields">
          <div><dt>来源</dt><dd>{person?.source || '—'}</dd></div>
          <div><dt>任期</dt><dd>{!person ? '—' : person.termRequired ? day(person.termStart) + '–' + day(person.termEnd) : '无固定任期'}</dd></div>
          <div><dt>账户余额</dt><dd>{person?.balanceFen == null ? '—' : formatBalance(person.balanceFen)}</dd></div>
          <div><dt>身份CID号</dt><dd>{voter.personCid ? <IdentityCidText value={voter.personCid} /> : '—'}</dd></div>
          <div><dt>{role.historicalWallets ? '历史账户' : '绑定账户'}</dt><dd><code>{voter.accountId ? tryEncodeCc58(voter.accountId) : '无有效当前绑定'}</code></dd></div>
        </dl>
      </article>;
    }))}</div>
  </section>;
}

const workbenchStyles = `
.nrc-proposal-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; }
.nrc-proposal-card {
  width: 100%; min-height: 80px; padding: 12px; border: 1px solid #d5e6e3; border-radius: 8px;
  background: #f8fcfb; color: #0f172a; font: inherit; cursor: pointer; text-align: left;
}
.nrc-proposal-card:hover { background: #f0fdfa; border-color: #0d9488; }
.nrc-proposal-card:focus-visible { outline: 2px solid #0f766e; outline-offset: 2px; }
.nrc-proposal-row, .nrc-detail-toolbar {
  display: flex; justify-content: space-between; align-items: center; flex-wrap: wrap; gap: 8px; margin-bottom: 6px;
}
.nrc-detail-toolbar { margin-top: 12px; }
.nrc-proposal-row small, .nrc-proposal-remark { color: #475569; }
.nrc-proposal-remark { display: block; overflow-wrap: anywhere; }
.nrc-proposal-status { padding: 2px 8px; border-radius: 10px; color: #0f5c55; background: #ccfbf1; font-size: 12px; }
.nrc-proposal-status[data-status="0"] { color: #115e59; background: #ccfbf1; }
.nrc-proposal-status[data-status="2"] { color: #991b1b; background: #fee2e2; }
.nrc-proposal-status[data-status="4"] { color: #92400e; background: #fef3c7; }

.nrc-proposal-card { min-width: 0; overflow-wrap: anywhere; }
.nrc-detail-card { margin: 12px 0; border: 1px solid #d5e6e3; border-radius: 10px; background: #f8fcfb; padding: 16px; }
.nrc-detail-navigation { margin: 0 0 16px; }
.nrc-detail-card h3 { margin: 0; font-size: 16px; }
.nrc-detail-title h3 { display: flex; align-items: baseline; flex-wrap: wrap; gap: 0 12px; }
.nrc-detail-title h3 strong { color: #475569; font-variant-numeric: tabular-nums; }
.nrc-detail-title p { margin: 4px 0 0; color: #475569; }
.nrc-detail-heading { display: flex; align-items: baseline; justify-content: space-between; flex-wrap: wrap; gap: 8px; }
.nrc-detail-amount { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: flex-end; gap: 4px 8px; margin: 0 0 0 auto; color: #115e59; }
.nrc-detail-amount span, .nrc-payment-fields dt { display: block; font-size: 12px; }
.nrc-detail-amount strong { font-size: 23px; font-variant-numeric: tabular-nums; }
.nrc-detail-fields { margin: 8px 0 0; }
.nrc-detail-fields > div { display: grid; grid-template-columns: 110px minmax(0, 1fr); gap: 6px; padding: 8px 0; border-bottom: 1px solid #d5e6e3; }
.nrc-detail-fields > div:last-child { border-bottom: 0; }
.nrc-detail-fields dt { color: #475569; }
.nrc-detail-fields dd { margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
.nrc-detail-fields.nrc-payment-fields { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; margin-top: 12px; }
.nrc-detail-fields.nrc-payment-fields > div { grid-template-columns: 48px minmax(0, 1fr); align-items: baseline; gap: 8px; min-width: 0; border: 0; padding: 0; }
.nrc-payment-fields dt { white-space: nowrap; }
.nrc-payment-fields dd { font-size: 13px; }
.nrc-issuance-list { padding: 0; list-style: none; }
.nrc-issuance-list li { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 6px; overflow-wrap: anywhere; }
.nrc-vote-tally { margin: 14px 0; }
.nrc-vote-bar { height: 10px; margin-top: 5px; overflow: hidden; border-radius: 8px; background: #fecaca; }
.nrc-vote-bar > div { height: 100%; background: #0d9488; }
.nrc-frozen-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, max(268px, calc((100% - 36px) / 4))), 1fr)); gap: 12px; }
.nrc-frozen-grid article { padding: 10px 12px 14px; }
.nrc-frozen-grid header { justify-content: flex-start; gap: 7px; }
.nrc-frozen-grid header strong { flex: 1; min-width: 0; overflow-wrap: anywhere; }
.nrc-vote-index { background: #ccfbf1; border-radius: 6px; color: #115e59; font-size: 12px; padding: 3px 6px; }
.nrc-frozen-grid .nrc-detail-fields > div { grid-template-columns: 85px minmax(0, 1fr); }
@media (min-width: 1100px) { .nrc-proposal-grid { grid-template-columns: repeat(5, minmax(0, 1fr)); } }
@media (max-width: 600px) {
  .nrc-proposal-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .nrc-detail-fields.nrc-payment-fields { grid-template-columns: minmax(0, 1fr); }
}
`;
