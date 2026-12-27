import { useEffect, useState } from 'react';
import { Button, Input } from 'antd';
import {
  AccountManageSection, AssignmentsView, DirectoryCard, PublicGovernanceWorkbench, GovernanceOperationForm,
  GovernanceWorkbench, GovernanceCitizenPay, OwnInstitutionInfoPanel, RolesView, WorkspaceTabs,
  governanceField, institutionGovernanceTabs, useGovernanceFlow, type AdminAuth,
  governanceWasm, useGrandpaApprovals, type GovernanceOptions,
} from '@citizenchain/onstate-platform';

const base = '/api/onstate/nrc/governance';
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
type Tab = typeof institutionGovernanceTabs[number]['key'];

export function NrcWorkspace({ auth }: { auth: AdminAuth }) {
  if (typeof GovernanceWorkbench !== 'function') {
    return <p role="status">更新节点和链上中国基础宿主后可办理治理业务。</p>;
  }
  return <NrcTabs auth={auth} />;
}

function NrcTabs({ auth }: { auth: AdminAuth }) {
  const [active, setActive] = useState<Tab>('workbench');
  const panels = {
    workbench: <NrcOperations auth={auth} />,
    citizenpay: <GovernanceCitizenPay auth={auth} />,
    accounts: <AccountManageSection auth={auth} frame={DirectoryCard} />,
    assignments: <AssignmentsView auth={auth} cidNumber={auth.institutionCidNumber} frame={DirectoryCard} />,
    roles: <RolesView auth={auth} cidNumber={auth.institutionCidNumber} frame={DirectoryCard} />,
    information: <OwnInstitutionInfoPanel auth={auth} frame={DirectoryCard} />,
  };
  // 工作台在页签切换时保持挂载，保留冷签过程和原回执。
  return <WorkspaceTabs label={auth.shortName || '国家储委会'} tabs={institutionGovernanceTabs} active={active} onChange={setActive}>
    {tab => tab === 'workbench' || tab === active ? panels[tab] : null}
  </WorkspaceTabs>;
}

function NrcOperations({ auth, initialAction }: { auth: AdminAuth; initialAction?: Action }) {
  const [selected, setSelected] = useState<Action | undefined>(initialAction);
  const flow = useGovernanceFlow(auth, base, undefined, () => setSelected(undefined));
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

  useEffect(() => {
    if (initialAction && rolesFor(initialAction).length) void flow.act(() => select(initialAction));
  }, [initialAction]);

  async function submit(action: Action, form: FormData, role: string) {
    if (action === 'grandpa') {
      await approvals.begin({
        role, password: governanceField(form, 'password'), emergency: form.has('emergency'),
        all_administrators: form.has('allAdministrators'),
      });
      return;
    }
    if (action === 'upgrade') {
      await flow.prepare(action, role, {
        reason: governanceField(form, 'reason'), wasm: await governanceWasm(form),
        pow: JSON.parse(governanceField(form, 'pow')),
      });
      return;
    }
    if (action === 'issuance') {
      await flow.prepare(action, role, {
        reason: governanceField(form, 'reason'),
        allocations: options?.recipients?.map(account => ({ account, amount: governanceField(form, account) })),
      });
      return;
    }
    const input = { amount: governanceField(form, 'amount'), recipient: governanceField(form, 'recipient'),
      remark: governanceField(form, 'remark') };
    await flow.prepare(action, role, input);
  }

  const payment = selected === 'transfer' || selected === 'safety_fund' || selected === 'reconciliation_fund';
  const awaitingOptions = (selected === 'upgrade' || selected === 'issuance') && !options;
  const awaitingKey = selected === 'grandpa' && (!approvals.status || approvals.hasDraft || approvals.status.pending);
  const buttons = (Object.keys(actions) as Action[]).map(action =>
    <Button key={action} autoInsertSpace={false} disabled={flow.blocked || !rolesFor(action).length}
      onClick={() => void flow.act(() => select(action))}>{actions[action].title}</Button>);
  if (initialAction && !rolesFor(initialAction).length) {
    return <p role="alert">当前身份没有办理该操作的岗位权限</p>;
  }
  const form = <>
    {selected && roles.length > 0 && <GovernanceOperationForm key={selected} title={actions[selected].title}
      roles={roles} disabled={flow.blocked || awaitingOptions || awaitingKey}
      submitLabel={selected === 'grandpa' ? '准备换钥联署' : undefined}
      onSubmit={(form, role) => void flow.act(() => submit(selected, form, role))}>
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
        {approvals.status?.pending && <p>本机候选公钥 <code>{approvals.status.newPublicKey}</code>　{approvals.status.txHash ?? '等待提交或最终确认'}</p>}
        <label>节点设备密码<Input name="password" type="password" required autoComplete="current-password" /></label>
        <label><input name="emergency" type="checkbox" />应急恢复</label>
        <label><input name="allAdministrators" type="checkbox" />全体系统管理员联署</label>
      </>}
    </GovernanceOperationForm>}
    {selected === 'grandpa' && approvals.controls}
  </>;
  if (initialAction) return <>{flow.feedback}{flow.pendingRecords}{form}{flow.chainSignModal}</>;
  return <GovernanceWorkbench auth={auth} flow={flow} actions={buttons}>{form}</GovernanceWorkbench>;
}

export function NrcPublicWorkspace() {
  const publicActions = (Object.keys(actions) as Action[]).map(key => ({ key, title: actions[key].title }));
  return <PublicGovernanceWorkbench module="nrc" title="国家储委会" actions={publicActions} render={(key, auth) => {
    switch (key) {
      case 'payments': return <NrcOperations auth={auth} />;
      case 'citizenpay': return <GovernanceCitizenPay auth={auth} />;
      case 'accounts': return <AccountManageSection auth={auth} frame={DirectoryCard} />;
      case 'assignments': return <AssignmentsView auth={auth} cidNumber={auth.institutionCidNumber} frame={DirectoryCard} />;
      case 'roles': return <RolesView auth={auth} cidNumber={auth.institutionCidNumber} frame={DirectoryCard} />;
      default: return Object.hasOwn(actions, key) ? <NrcOperations auth={auth} initialAction={key as Action} /> : null;
    }
  }} />;
}
