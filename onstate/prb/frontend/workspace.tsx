import { useState } from 'react';
import { Button, Input } from 'antd';
import {
  AccountManageSection, AssignmentsView, DirectoryCard, GovernanceBallot, GovernanceOperationForm,
  GovernanceWorkbench, GovernanceCitizenPay, OwnInstitutionInfoPanel, RolesView, WorkspaceTabs,
  governanceField, institutionGovernanceTabs, useGovernanceFlow, type AdminAuth, type HistoricalBallotInput,
} from '@citizenchain/onstate-platform';

const base = '/api/onstate/prb/governance';
const actions = {
  transfer: { title: '转账', roles: ['ACCOUNT_ADMINISTRATOR'] },
  destroy: { title: '决议销毁', roles: ['DIRECTOR'] },
} as const;
type Action = keyof typeof actions;
type Tab = typeof institutionGovernanceTabs[number]['key'];

export function PrbWorkspace({ auth }: { auth: AdminAuth }) {
  if (typeof GovernanceWorkbench !== 'function') {
    return <p role="status">更新节点和链上中国基础宿主后可办理治理业务。</p>;
  }
  return <PrbTabs auth={auth} />;
}

function PrbTabs({ auth }: { auth: AdminAuth }) {
  const [active, setActive] = useState<Tab>('workbench');
  const panels = {
    workbench: <PrbOperations auth={auth} />,
    citizenpay: <GovernanceCitizenPay auth={auth} />,
    accounts: <AccountManageSection auth={auth} frame={DirectoryCard} />,
    assignments: <AssignmentsView auth={auth} cidNumber={auth.institutionCidNumber} frame={DirectoryCard} />,
    roles: <RolesView auth={auth} cidNumber={auth.institutionCidNumber} frame={DirectoryCard} />,
    information: <OwnInstitutionInfoPanel auth={auth} frame={DirectoryCard} />,
  };
  // 工作台在页签切换时保持挂载，保留冷签过程和原回执。
  return <WorkspaceTabs label={auth.shortName || '省储行'} tabs={institutionGovernanceTabs} active={active} onChange={setActive}>
    {tab => tab === 'workbench' || tab === active ? panels[tab] : null}
  </WorkspaceTabs>;
}

function PrbOperations({ auth }: { auth: AdminAuth }) {
  const [selected, setSelected] = useState<Action>();
  const flow = useGovernanceFlow(auth, base, undefined, () => setSelected(undefined));
  const rolesFor = (action: Action) => actions[action].roles.filter(role => auth.roleCodes.includes(role));
  const roles = selected ? rolesFor(selected) : [];

  const buttons = (Object.keys(actions) as Action[]).map(action =>
    <Button key={action} autoInsertSpace={false} disabled={flow.blocked || !rolesFor(action).length}
      onClick={() => setSelected(action)}>{actions[action].title}</Button>);
  return <GovernanceWorkbench auth={auth} flow={flow} actions={buttons}>
    {selected && roles.length > 0 && <GovernanceOperationForm key={selected} title={actions[selected].title}
      roles={roles} disabled={flow.blocked} onSubmit={(form, role) => void flow.act(() =>
        flow.prepare(selected, role, { amount: governanceField(form, 'amount'),
          recipient: governanceField(form, 'recipient'), remark: governanceField(form, 'remark') }))}>
      {selected === 'transfer' && <>
        <label>收款地址<Input name="recipient" required /></label>
        <label>备注<Input name="remark" /></label>
      </>}
      <label>金额（分）<Input name="amount" inputMode="numeric" pattern="[1-9][0-9]*" required /></label>
    </GovernanceOperationForm>}
  </GovernanceWorkbench>;
}

export function HistoricalBallotWorkspace({ auth, historicalBallot }: {
  auth: AdminAuth; historicalBallot: HistoricalBallotInput;
}) {
  if (typeof GovernanceBallot !== 'function') return <p role="status">更新链上中国基础宿主后可办理历史票据。</p>;
  return <GovernanceBallot auth={auth} base={base} historicalBallot={historicalBallot} />;
}
