import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { Button, Input } from 'antd';
import {
  DirectoryCard, GovernanceTransactionDialog, GovernanceOperationForm, InstitutionCitizenPay, IdentityCidText,
  AmountInput, WalletAddressInput, tryEncodeCc58, roleOption,
  directoryActionStyle, formatBalance, governanceAmount, governanceField, useGovernanceFlow, useGovernancePublicRead,
  type AdminAuth, type GovernanceOperation, type GovernanceTransaction, type ProposalListItem, type ProposalPageResult,
  type PublicProposal,
} from '@citizenchain/onstate-platform';
import leftArrow from '../../../assets/icons/left.svg?url';
import rightArrow from '../../../assets/icons/right.svg?url';

const backArrow = <img src={leftArrow} width={16} height={16} alt="" aria-hidden="true" />;


export const governanceBase = '/api/onstate/prb/governance';
const actions = {
  transfer: { title: '转账', roles: ['ACCOUNT_ADMINISTRATOR'] },
  destroy: { title: '决议销毁', roles: ['DIRECTOR'] },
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
  const rolesFor = (action: Action) => actions[action].roles.filter(role => auth.roleCodes.includes(role));
  const roles = selected ? rolesFor(selected) : [];

  const buttons = (Object.keys(actions) as Action[]).map(action =>
    <Button key={action} autoInsertSpace={false} disabled={flow.blocked || !rolesFor(action).length}
      onClick={() => setSelected(action)}>{actions[action].title}</Button>);
  const form = <>
    {selected && roles.length > 0 && <GovernanceOperationForm key={selected} title={actions[selected].title}
      roles={roles} disabled={flow.blocked} onSubmit={(form, role) => void flow.act(() =>
        flow.prepare(selected, role, draftTransaction(selected, form, role).input))}>
      <OperationFields selected={selected} />
    </GovernanceOperationForm>}
  </>;
  return <>
    <style>{workbenchStyles}</style>
    <ProposalBrowser cid={auth.institutionCidNumber} revision={revision} onVote={setVote}
      actions={<div role="group" aria-label="工作台操作按钮" style={directoryActionStyle}>{buttons}<InstitutionCitizenPay transfer auth={auth} /></div>}>
      {flow.feedback}{flow.pendingRecords}{form}{flow.chainSignModal}
    </ProposalBrowser>
    {vote && <GovernanceTransactionDialog width={640} base={base} module="prb" cid={auth.institutionCidNumber}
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
    {pay && <GovernanceTransactionDialog base={base} module="prb" cid={cid} operation={{ key:'citizenpay', title:'公民付转账' }}
      onClose={() => setPay(false)} onRecorded={updateProposals}
      authorizedContent={auth => <InstitutionCitizenPay auth={auth} transfer openTransfer onTransferClose={() => setPay(false)} />} />}
    {operation?.ballot && <GovernanceTransactionDialog width={640} base={base} module="prb" cid={cid} operation={operation}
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

  async function prepare(form: FormData, role: string) {
    setBusy(true);
    setError('');
    try { setTransaction({ ...await draftTransaction(action, form, role), candidateRoles: actions[action].roles }); }
    catch (reason) { setError(reason instanceof Error ? reason.message : '交易参数无效'); }
    finally { setBusy(false); }
  }

  return <GovernanceTransactionDialog width={640} base={base} module="prb" cid={cid} operation={operation} transaction={transaction} onBack={() => setTransaction(undefined)}
    onClose={onClose} onRecorded={onRecorded}>
    {error && <p role="alert">{error}</p>}
    <GovernanceOperationForm title={operation.title} roles={actions[action].roles} active={!transaction} deferRole
      disabled={busy} submitLabel="核对并签名" onSubmit={(form, role) => void prepare(form, role)}>
      <OperationFields selected={action} />
    </GovernanceOperationForm>
  </GovernanceTransactionDialog>;
}

function draftTransaction(action: Action, form: FormData, role: string): GovernanceTransaction {
  return { kind: action, role, input: {
    amount: governanceAmount(form, 'amount'), recipient: governanceField(form, 'recipient'), remark: governanceField(form, 'remark'),
  } };
}

function OperationFields({selected}: {selected: Action}) {
  const [recipient, setRecipient] = useState('');
  return <>
      {selected === 'transfer' && <>
        <div>收款地址<WalletAddressInput label="收款地址" name="recipient" required value={recipient} onChange={setRecipient} /></div>
        <label>备注<Input name="remark" /></label>
      </>}
      <label>金额（分）<AmountInput name="amount" integer pattern="[1-9][0-9,]*" required /></label>
  </>;
}

function ProposalBrowser({ cid, revision, onVote, actions, children }: {
  cid: string; revision: number; onVote: (operation: GovernanceOperation) => void;
  actions: ReactNode; children?: ReactNode;
}) {
  const [cursor, setCursor] = useState<string>();
  const [selected, setSelected] = useState<ProposalListItem>();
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
        <div className="prb-proposal-grid">
          {page?.data?.items.map(item => <button type="button" key={item.proposalId}
            className="prb-proposal-card" aria-label={'查看提案 ' + item.displayId}
            onClick={event => {
              returnTo.current = {
                card: event.currentTarget,
                top: event.currentTarget.closest<HTMLElement>('[data-workspace-panel]')?.scrollTop ?? 0,
              };
              setSelected(item);
            }}>
            <span className="prb-proposal-row">
              <span><small>{item.kindLabel}</small> <strong>{item.displayId}</strong></span>
              <span className="prb-proposal-status" data-status={item.status}>{item.statusLabel}</span>
            </span>
            <span className="prb-proposal-row">
              <span>{item.card?.actionLabel || item.summary}</span>
              {item.card?.amountFen != null && <strong>{formatBalance(item.card.amountFen)}</strong>}
            </span>
            {item.card?.remark && <small className="prb-proposal-remark">{item.card.remark}</small>}
          </button>)}
        </div>
        {(cursor || page?.data?.nextStartId) && <div className="prb-detail-toolbar">
          {cursor && <Button icon={backArrow} onClick={() => setCursor(undefined)}>返回首页提案</Button>}
          {page?.data?.nextStartId && <Button icon={<img src={rightArrow} width={16} height={16} alt="" aria-hidden="true" />} iconPosition="end" onClick={() => setCursor(page.data?.nextStartId || undefined)}>下一页提案</Button>}
        </div>}
      </section>
      {selected && <section aria-label="提案详情">
        <header className="prb-detail-toolbar prb-detail-navigation">
          <Button icon={backArrow} onClick={() => { setSelected(undefined); }}>返回</Button>
          <span className="prb-proposal-status" data-status={result?.data?.meta.status ?? selected.status}>
            {result?.data?.meta.status === selected.status || !result?.data
              ? selected.statusLabel
              : ['投票中', '已通过', '已否决', '已执行', '执行失败'][result.data.meta.status] || selected.statusLabel}
          </span>
        </header>
        {!result?.data && <h3 ref={heading} tabIndex={-1}>{selected.kindLabel} {selected.displayId}</h3>}
        {!result && <p role="status">正在读取提案详情</p>}
        {result?.error && <p role="alert">{result.error}</p>}
        {result?.data && <ProposalFacts proposal={result.data} summary={selected.summary} heading={<div className="prb-detail-title">
          <h3 ref={heading} tabIndex={-1}><span>{selected.kindLabel}</span><strong>{selected.displayId}</strong></h3>
          {result.data.fullName && <p>{result.data.fullName}</p>}
          {result.data.announcementEnd != null && <p>公告截止区块 {result.data.announcementEnd}</p>}
        </div>} onVote={(role, approve) =>
          onVote({key: 'vote', title: approve ? '确认赞成票' : '确认反对票',
            ballot: {institutionCid: cid, proposalId: selected.proposalId, role, approve}})} />}
        {result?.data?.frozenVoteView && <ProposalVoters view={result.data.frozenVoteView} />}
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
    <section className="prb-detail-card">
      {payment ? <><header className="prb-detail-heading">
        {heading}<div className="prb-detail-amount"><span>转账金额</span><strong>{formatBalance(payment.amountFen)}</strong></div>
      </header><dl className="prb-detail-fields prb-payment-fields">
        {row('转出账户', account(transfer?.fundingAccountId ?? fund?.institutionAccountId))}
        {row('收款账户', payment.beneficiaryAccountId ? account(payment.beneficiaryAccountId) : '本机构主账户')}
        {row('备注', payment.remark || '—')}
        {transfer?.proposerAccountId && row('发起人', account(transfer.proposerAccountId))}
      </dl></> : <>{heading}
        {upgrade && <dl className="prb-detail-fields">{row('原因', upgrade.reason)}
          {row('代码哈希', <code>{upgrade.codeHashHex.startsWith('0x') ? upgrade.codeHashHex : '0x' + upgrade.codeHashHex}</code>)}
          {row('提案人', account(upgrade.proposerAccountId))}</dl>}
        {destroy && <dl className="prb-detail-fields">{row('决议销毁', formatBalance(destroy.amountFen))}
          {row('账户地址', account(destroy.institutionAccountId))}</dl>}
        {issuance && <><dl className="prb-detail-fields">{row('决议发行', formatBalance(issuance.totalAmountFen))}
          {row('原因', issuance.reason)}{row('提案人', account(issuance.proposerAccountId))}</dl>
          <ul className="prb-issuance-list">{issuance.allocations.map(item => <li key={item.recipientAccountId}>
            {account(item.recipientAccountId)} <strong>{formatBalance(item.amountFen)}</strong>
          </li>)}</ul></>}
        {fee && <dl className="prb-detail-fields">{row('账户地址', account(fee.institutionAccountId))}
          {row('费率', fee.newRateBp / 100 + '%')}</dl>}
        {!upgrade && !destroy && !issuance && !fee && summary && <p>{summary}</p>}
      </>}
    </section>
    <section className="prb-detail-card">
      <header className="prb-detail-heading"><h3>投票进度</h3>
        {proposal.meta.kind === 1 && <span>当前阶段：{['内部阶段', '联合阶段', '公民阶段'][proposal.meta.stage] ?? '未知'}</span>}
      </header>
      {!tallies.some(([, tally]) => tally) && <p>暂无投票数据</p>}
      {tallies.map(([title, tally, threshold]) => tally && <div key={title} className="prb-vote-tally">
        <div className="prb-detail-heading"><strong>{title}</strong><span>赞成 {tally.yes} 票 / 反对 {tally.no} 票
          {threshold != null && `（通过线 ${threshold}）`}</span></div>
        <div className="prb-vote-bar" role="meter" aria-label={title} aria-valuemin={0} aria-valuemax={100}
          aria-valuenow={Math.round(100 * tally.yes / (tally.yes + tally.no || 1))}>
          <div style={{ width: (100 * tally.yes / (tally.yes + tally.no || 1)) + '%' }} />
        </div>
      </div>)}
      {(proposal.voteRoles ?? []).map(role => <div key={role} className="prb-detail-toolbar">
        {proposal.voteRoles.length > 1 && <span>{roleOption(role).label}</span>}
        {[true, false].map(approve => <Button key={String(approve)} autoInsertSpace={false} onClick={() => onVote(role, approve)}>
          {approve ? '赞成' : '反对'}
        </Button>)}
      </div>)}
    </section>
  </>;
}

/** 卡片按提案冻结岗位和原票据排序，岗位名单只补齐原持票人的资料。 */
function ProposalVoters({ view }: { view: NonNullable<PublicProposal['frozenVoteView']> }) {
  const { roles } = view;
  const day = (value: number) => value ? new Date(value * 86400000).toISOString().slice(0, 10).replaceAll('-', '/') : '—';
  return <section aria-label="提案人员">
    {view.scopeError && <p role="alert">{view.scopeError}</p>}
    {view.profileError && <p role="alert">{view.profileError}</p>}
    {roles.filter(role => role.error && !role.voters.length).map(role => <p role="alert" key={role.roleCode}>{role.error}</p>)}
    {!roles.length && <p>原提案中没有该机构的冻结票据</p>}
    <div className="prb-frozen-grid">{roles.flatMap((role, roleIndex) => role.voters.map((voter, index) => {
      const person = voter.profile;
      const roleName = role.roleName ?? (role.roleCode === 'COMMITTEE_MEMBER' ? '委员' : role.roleCode === 'DIRECTOR' ? '董事' : '岗位未记录');
      const name = person ? (person.familyName + person.givenName).trim() || '未填写' : role.historicalWallets ? '历史钱包' : '未填写';
      const term = !person ? '—' : !person.termRequired ? '无固定任期'
        : person.termStart || person.termEnd ? day(person.termStart) + '-' + day(person.termEnd) : '待写入';
      const status = voter.voteError ? '投票状态未知：' + voter.voteError : voter.vote === true ? '赞成' : voter.vote === false ? '反对' : '未投票';
      return <article key={`${role.cidNumber}:${role.roleCode}:${voter.personCid ?? voter.accountId ?? index}`} className="prb-detail-card">
        <header className="prb-detail-heading">
          <span className="prb-vote-index">{roles.slice(0, roleIndex).reduce((count, item) => count + item.voters.length, index + 1)}</span>
          <strong><span>{roleName}</span><i className="prb-voter-dot" aria-hidden="true" /><span>{name}</span></strong>
          <span className="prb-proposal-status" data-status={voter.voteError ? 4 : voter.vote === true ? 1 : voter.vote === false ? 2 : 0}>{status}</span>
        </header>
        <dl className="prb-detail-fields">
          <div className="prb-voter-term">
            <div><dt>来源</dt><dd>{person?.source || '—'}</dd></div>
            <div><dt>任期</dt><dd>{term}</dd></div>
          </div>
          <div><dt>账户余额</dt><dd>{voter.balanceFen == null ? '—' : formatBalance(voter.balanceFen)}</dd></div>
          <div><dt>身份CID号</dt><dd><IdentityCidText value={voter.personCid ?? '—'} /></dd></div>
          <div><dt>{role.historicalWallets ? '历史账户' : '绑定主账户'}</dt><dd><code>{voter.accountId ? tryEncodeCc58(voter.accountId) : '无有效当前绑定'}</code></dd></div>
        </dl>
        {role.error && <p role="alert">{role.error}</p>}
      </article>;
    }))}</div>
  </section>;
}

const workbenchStyles = `
.prb-proposal-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; }
.prb-proposal-card {
  width: 100%; min-height: 80px; padding: 12px; border: 1px solid #d5e6e3; border-radius: 8px;
  background: #f8fcfb; color: #0f172a; font: inherit; cursor: pointer; text-align: left;
}
.prb-proposal-card:hover { background: #f0fdfa; border-color: #0d9488; }
.prb-proposal-card:focus-visible { outline: 2px solid #0f766e; outline-offset: 2px; }
.prb-proposal-row, .prb-detail-toolbar {
  display: flex; justify-content: space-between; align-items: center; flex-wrap: wrap; gap: 8px; margin-bottom: 6px;
}
.prb-detail-toolbar { margin-top: 12px; }
.prb-proposal-row small, .prb-proposal-remark { color: #475569; }
.prb-proposal-remark { display: block; overflow-wrap: anywhere; }
.prb-proposal-status { padding: 2px 8px; border-radius: 10px; color: #0f5c55; background: #ccfbf1; font-size: 12px; }
.prb-proposal-status[data-status="0"] { color: #115e59; background: #ccfbf1; }
.prb-proposal-status[data-status="2"] { color: #991b1b; background: #fee2e2; }
.prb-proposal-status[data-status="4"] { color: #92400e; background: #fef3c7; }

.prb-proposal-card { min-width: 0; overflow-wrap: anywhere; }
.prb-detail-card { margin: 12px 0; border: 1px solid #d5e6e3; border-radius: 10px; background: #f8fcfb; padding: 16px; }
.prb-detail-navigation { margin: 0 0 16px; }
.prb-detail-card h3 { margin: 0; font-size: 16px; }
.prb-detail-title h3 { display: flex; align-items: baseline; flex-wrap: wrap; gap: 0 12px; }
.prb-detail-title h3 strong { color: #475569; font-variant-numeric: tabular-nums; }
.prb-detail-title p { margin: 4px 0 0; color: #475569; }
.prb-detail-heading { display: flex; align-items: baseline; justify-content: space-between; flex-wrap: wrap; gap: 8px; }
.prb-detail-amount { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: flex-end; gap: 4px 8px; margin: 0 0 0 auto; color: #115e59; }
.prb-detail-amount span, .prb-payment-fields dt { display: block; font-size: 12px; }
.prb-detail-amount strong { font-size: 23px; font-variant-numeric: tabular-nums; }
.prb-detail-fields { margin: 8px 0 0; }
.prb-detail-fields > div { display: grid; grid-template-columns: 110px minmax(0, 1fr); gap: 6px; padding: 8px 0; border-bottom: 1px solid #d5e6e3; }
.prb-detail-fields > div:last-child { border-bottom: 0; }
.prb-detail-fields dt { color: #475569; }
.prb-detail-fields dd { margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
.prb-detail-fields.prb-payment-fields { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; margin-top: 12px; }
.prb-detail-fields.prb-payment-fields > div { grid-template-columns: 48px minmax(0, 1fr); align-items: baseline; gap: 8px; min-width: 0; border: 0; padding: 0; }
.prb-payment-fields dt { white-space: nowrap; }
.prb-payment-fields dd { font-size: 13px; }
.prb-issuance-list { padding: 0; list-style: none; }
.prb-issuance-list li { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 6px; overflow-wrap: anywhere; }
.prb-vote-tally { margin: 14px 0; }
.prb-vote-bar { height: 10px; margin-top: 5px; overflow: hidden; border-radius: 8px; background: #fecaca; }
.prb-vote-bar > div { height: 100%; background: #0d9488; }
.prb-frozen-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, max(268px, calc((100% - 36px) / 4))), 1fr)); gap: 12px; }
.prb-frozen-grid article { margin: 0; display: grid; align-content: start; gap: 9px; padding: 10px 12px 14px; }
.prb-frozen-grid header { min-height: 28px; align-items: center; justify-content: flex-start; gap: 7px; padding-bottom: 8px; border-bottom: 1px solid #d5e6e3; }
.prb-frozen-grid header strong { display: flex; align-items: center; gap: 6px; flex: 1; min-width: 0; overflow-wrap: anywhere; }
.prb-frozen-grid .prb-voter-dot { flex: 0 0 3px; height: 3px; border-radius: 50%; background: currentColor; }
.prb-frozen-grid .prb-detail-fields { margin: 0; display: grid; gap: 7px; }
.prb-vote-index { background: #ccfbf1; border-radius: 6px; color: #115e59; font-size: 12px; font-weight: 700; width: 28px; height: 28px; display: grid; place-items: center; flex-shrink: 0; }
.prb-frozen-grid .prb-detail-fields > div { padding: 0; border-bottom: 0; }
.prb-frozen-grid .prb-detail-fields > div:not(.prb-voter-term),
.prb-frozen-grid .prb-voter-term > div { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 6px; align-items: start; min-width: 0; }
.prb-frozen-grid .prb-detail-fields > .prb-voter-term { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
.prb-frozen-grid dt { white-space: nowrap; }
.prb-frozen-grid header > span:last-child { flex-shrink: 0; max-width: 48%; overflow-wrap: anywhere; white-space: normal; }
@media (min-width: 1100px) { .prb-proposal-grid { grid-template-columns: repeat(5, minmax(0, 1fr)); } }
@media (max-width: 600px) {
  .prb-proposal-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .prb-detail-fields.prb-payment-fields { grid-template-columns: minmax(0, 1fr); }
}
`;
