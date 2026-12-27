import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { Button, Input } from 'antd';
import {
  DirectoryCard, GovernanceTransactionDialog, GovernanceOperationForm,
  directoryActionStyle, formatBalance, governanceField, useGovernanceFlow, useGovernancePublicRead,
  type AdminAuth, type GovernanceOperation, type GovernanceTransaction, type ProposalListItem, type ProposalPageResult,
  type PublicProposal,
} from '@citizenchain/onstate-platform';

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
      actions={<div role="group" aria-label="工作台操作按钮" style={directoryActionStyle}>{buttons}</div>}>
      {flow.feedback}{flow.pendingRecords}{form}{flow.chainSignModal}
    </ProposalBrowser>
    {vote && <GovernanceTransactionDialog base={base} module="prb" cid={auth.institutionCidNumber}
      operation={vote} onClose={() => setVote(undefined)} onRecorded={refreshProposals} />}
  </>;
}


/** 公开提案与本模块的治理表单。公开浏览和交易验证各自维持原有流程。 */
export function PublicWorkbench({ cid }: { cid: string }) {
  const [operation, setOperation] = useState<GovernanceOperation>();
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
      </div>
    } />
    {operation?.ballot && <GovernanceTransactionDialog base={base} module="prb" cid={cid} operation={operation}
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
    try { setTransaction(await draftTransaction(action, form, role)); }
    catch (reason) { setError(reason instanceof Error ? reason.message : '交易参数无效'); }
    finally { setBusy(false); }
  }

  return <GovernanceTransactionDialog base={base} module="prb" cid={cid} operation={operation} transaction={transaction}
    onClose={onClose} onRecorded={onRecorded}>
    {error && <p role="alert">{error}</p>}
    <GovernanceOperationForm title={operation.title} roles={actions[action].roles}
      disabled={busy} submitLabel="核对并签名" onSubmit={(form, role) => void prepare(form, role)}>
      <OperationFields selected={action} />
    </GovernanceOperationForm>
  </GovernanceTransactionDialog>;
}

function draftTransaction(action: Action, form: FormData, role: string): GovernanceTransaction {
  return { kind: action, role, input: {
    amount: governanceField(form, 'amount'), recipient: governanceField(form, 'recipient'), remark: governanceField(form, 'remark'),
  } };
}

function OperationFields({selected}: {selected: Action}) {
  return <>
      {selected === 'transfer' && <>
        <label>收款地址<Input name="recipient" required /></label>
        <label>备注<Input name="remark" /></label>
      </>}
      <label>金额（分）<Input name="amount" inputMode="numeric" pattern="[1-9][0-9]*" required /></label>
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

  return <DirectoryCard title={selected ? undefined : '工作台'} actions={selected ? undefined : actions}>
    <div ref={browser}>
      {children && <div hidden={!!selected}>{children}</div>}
      <section aria-label="提案列表" hidden={!!selected}>
        <h3>提案列表</h3>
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
          {cursor && <Button onClick={() => setCursor(undefined)}>返回首页提案</Button>}
          {page?.data?.nextStartId && <Button onClick={() => setCursor(page.data?.nextStartId || undefined)}>下一页提案</Button>}
        </div>}
      </section>
      {selected && <section aria-label="提案详情">
        <header className="prb-detail-toolbar">
          <Button onClick={() => setSelected(undefined)}>← 返回</Button>
          <span className="prb-proposal-status" data-status={result?.data?.meta.status ?? selected.status}>
            {result?.data?.meta.status === selected.status || !result?.data
              ? selected.statusLabel
              : ['投票中', '通过', '否决', '已执行', '执行失败'][result.data.meta.status] || selected.statusLabel}
          </span>
        </header>
        <h3 ref={heading} tabIndex={-1}>提案 {selected.displayId}</h3>
        {!result && <p role="status">正在读取提案详情</p>}
        {result?.error && <p role="alert">{result.error}</p>}
        {result?.data && <ProposalFacts proposal={result.data} summary={selected.summary} onVote={(role, approve) =>
          onVote({key: 'vote', title: approve ? '确认赞成票' : '确认反对票',
            ballot: {institutionCid: cid, proposalId: selected.proposalId, role, approve}})} />}
      </section>}
    </div>
  </DirectoryCard>;
}

function ProposalFacts({ proposal, summary, onVote }: {
  proposal: PublicProposal; summary: string; onVote: (role: string, approve: boolean) => void;
}) {
  const transfer = proposal.transferDetail;
  const fund = proposal.safetyFundDetail;
  const destroy = proposal.resolutionDestroyDetail;
  const upgrade = proposal.runtimeUpgradeDetail;
  const fields: Array<[string, string | number | null | undefined]> = [
    ['公告截止区块', proposal.announcementEnd],
    ['转出账户', transfer?.fundingAccountId ?? fund?.institutionAccountId],
    ['收款账户', transfer?.beneficiaryAccountId ?? fund?.beneficiaryAccountId],
    ['金额', transfer ? formatBalance(transfer.amountFen) : fund ? formatBalance(fund.amountFen) : null],
    ['备注', transfer?.remark ?? fund?.remark],
    ['销毁账户', destroy?.institutionAccountId],
    ['销毁金额', destroy && formatBalance(destroy.amountFen)],
    ['发行总额', proposal.resolutionIssuanceTotal && formatBalance(proposal.resolutionIssuanceTotal)],
    ['理由', upgrade?.reason ?? proposal.resolutionIssuanceReason],
    ['WASM 哈希', upgrade?.codeHashHex],
  ];
  return <>
    {proposal.fullName && <p>{proposal.fullName}</p>}
    {summary && <p>{summary}</p>}
    {fields.some(([, value]) => value != null && value !== '') && <dl className="prb-proposal-facts">
      {fields.filter(([, value]) => value != null && value !== '').map(([label, value]) =>
        <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}
    </dl>}
    {([['内部表决', proposal.internalTally], ['机构联合表决', proposal.jointTally], ['公投', proposal.referendumTally]] as const)
      .map(([label, tally]) => tally && <section key={label} className="prb-vote-tally">
        <h4>{label}</h4>
        <meter aria-label={label + '赞成比例'} min={0} max={Math.max(1, tally.yes + tally.no)} value={tally.yes} />
        <p>赞成 {tally.yes}　反对 {tally.no}</p>
      </section>)}
    {(proposal.voteRoles ?? []).map(role => <div key={role} className="prb-detail-toolbar">
      {proposal.voteRoles.length > 1 && <span>{role}</span>}
      {[true, false].map(approve => <Button key={String(approve)} autoInsertSpace={false} onClick={() => onVote(role, approve)}>
        {approve ? '赞成' : '反对'}
      </Button>)}
    </div>)}
  </>;
}

const workbenchStyles = `
.prb-proposal-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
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
.prb-proposal-facts { margin: 12px 0; border: 1px solid #d5e6e3; border-radius: 8px; background: #f8fcfb; }
.prb-proposal-facts > div { display: grid; grid-template-columns: minmax(90px, 22%) 1fr; gap: 8px; border-bottom: 1px solid #d5e6e3; padding: 8px 12px; }
.prb-proposal-facts > div:last-child { border-bottom: 0; }
.prb-proposal-facts dt { color: #475569; }
.prb-proposal-facts dd { margin: 0; overflow-wrap: anywhere; }
.prb-vote-tally meter { width: 100%; max-width: 440px; }
@media (max-width: 600px) { .prb-proposal-grid { grid-template-columns: minmax(0, 1fr); } }
`;
