import { useEffect, useRef, useState } from 'react';
import { Alert, Button, Descriptions, Form, Input, Pagination, Select, Space, Table } from 'antd';
import { LeftOutlined } from '@ant-design/icons';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { passkeySubmitHeaders } from '@citizenchain/onstate-platform/authentication/security';
import { IdentityCidText } from '@citizenchain/onstate-platform/codes/identityCid';
import { IdentityCidInput } from '@citizenchain/onstate-platform/controls/IdentityCidInput';
import { DirectoryCard } from '@citizenchain/onstate-platform/controls/cardStyles';
import { DirectOperationDialogs, OperationModal } from '@citizenchain/onstate-platform/controls/modalStack';
import { configurationCanSubmit, dateFromDay, dayFromDate, type GovernanceDraft, type GovernanceRole } from '@citizenchain/onstate-platform/institutions/governance';
import { adminRequest } from '@citizenchain/onstate-platform/http';
import { useChainSign } from '@citizenchain/onstate-platform/qr/useChainSign';

const administrator = 'SYSTEM_ADINISTRATOR';
const roleNames: Record<string, string> = {
  LR: '法定代表人', [administrator]: '系统管理员', ACCOUNT_ADMINISTRATOR: '账户管理员',
  CITY_REGISTRY_COMMISSIONER: '市注册局专员', FEDERAL_REGISTRY_COMMISSIONER: '联邦注册局专员',
};
const roleName = (code: string) => roleNames[code] ?? code;
type Change = Extract<NonNullable<GovernanceDraft['appointment']>, {
  kind: 'representative' | 'administrator' | 'accountAdministrators' | 'registryCommissioners'
}>;
type Decision = { cidNumber: string; change: Change; mode?: 0 | 1; expectedStateHash?: string; expiresAt?: number };
type Signer = { roleCode: string; personCid: string };
type Approval = Signer & { currentWallet: boolean };
type Review = { expectedStateHash: string; signers: Signer[]; expiresAt: number };
type Signed = { requestId: string; accountId: string; signature: string };
type Request = { requestId: string; signRequest: string; expiresAt: number };
type Entry = { id: string; decision: Decision; approvals: Approval[]; requestId?: string | null;
  txHash?: string | null; blockNumber?: number | null; failure?: string | null };
type Listing = { items: Entry[]; hasMore: boolean; actorRoles: string[] };
type Options = { roles: GovernanceRole[]; actorRoles: string[]; own: boolean };
type Term = { personCid: string; start: string; end: string };

function path(cidNumber: string) {
  return '/api/onstate/registry/institutions/' + encodeURIComponent(cidNumber) + '/appointments';
}
function post<T>(path: string, auth: AdminAuth, body: unknown, signal: AbortSignal, headers?: HeadersInit) {
  return adminRequest<T>(path, auth, { method: 'POST', signal,
    headers: headers ?? { 'content-type': 'application/json' }, body: JSON.stringify(body) });
}
function status(record: Entry) {
  if (record.txHash && record.blockNumber != null) return '已生效';
  if (record.failure) return '提交失败';
  if (record.requestId) return '提交待确认';
  if ((record.decision.expiresAt ?? 0) * 1000 <= Date.now()) return '签名已失效';
  return '待继续签署';
}
function describe(decision: Decision) {
  const change = decision.change;
  const commissioner = decision.cidNumber.includes('-FRG') ? 'FEDERAL_REGISTRY_COMMISSIONER' : 'CITY_REGISTRY_COMMISSIONER';
  switch (change.kind) {
    case 'representative': return { role: 'LR', action: change.personCid ? '设置法定代表人' : '解除法定代表人', people: change.personCid ? [change.personCid] : [] };
    case 'administrator': return { role: administrator, action: change.previous && change.person ? '更换系统管理员'
      : change.person ? '增加系统管理员' : '解除系统管理员', people: [change.previous, change.person].filter((person): person is string => !!person) };
    case 'accountAdministrators': return { role: 'ACCOUNT_ADMINISTRATOR', action: '调整账户管理员', people: change.people };
    case 'registryCommissioners': return { role: commissioner, action: '调整注册局专员', people: change.members.map(member => member.personCid) };
  }
}

function peopleText(people: string[]) {
  return people.map(person => <IdentityCidText key={person} value={person} />).reduce<React.ReactNode[]>((items, person) =>
    items.length ? [...items, '、', person] : [person], []);
}

export function RegistryAppointments({ auth, cidNumber }: { auth: AdminAuth; cidNumber: string }) {
  const key = JSON.stringify([cidNumber, auth.institutionCidNumber, auth.accessToken, auth.walletEpoch, auth.accountId, auth.roleCodes]);
  return <RegistryAppointmentList key={key} auth={auth} cidNumber={cidNumber} />;
}

function RegistryAppointmentList({ auth, cidNumber }: { auth: AdminAuth; cidNumber: string }) {
  const endpoint = path(cidNumber);
  const [page, setPage] = useState(0);
  const [list, setList] = useState<Listing>();
  const [record, setRecord] = useState<Entry>();
  const [selected, select] = useState<string>();
  const [editing, setEditing] = useState(false);
  const [revision, setRevision] = useState(0);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);
  const reload = () => setRevision(previous => previous + 1);
  useEffect(() => {
    const controller = new AbortController();
    const read = async () => {
      setError('');
      setLoading(true);
      try {
        if (selected) {
          const entry = await adminRequest<Entry>(endpoint + '/' + selected, auth, { signal: controller.signal });
          if (!controller.signal.aborted) setRecord(entry);
        } else {
          const listing = await adminRequest<Listing>(endpoint + '?page=' + page, auth, { signal: controller.signal });
          if (!controller.signal.aborted) setList(listing);
        }
      } catch (failure) {
        if (!controller.signal.aborted) setError(failure instanceof Error ? failure.message : '读取任职记录失败');
      } finally {
        if (!controller.signal.aborted) setLoading(false);
      }
    };
    void read();
    return () => controller.abort();
  }, [auth, endpoint, page, revision, selected]);

  const failure = error && <Alert type="error" message={error} action={<Button onClick={reload}>重试</Button>} />;
  const current = record?.id === selected ? record : undefined;
  const change = current && describe(current.decision);
  const open = (id: string) => { setLoading(true); setError(''); select(id); };
  return <DirectOperationDialogs.Provider value>
    {selected ? <DirectoryCard title="任职详情">
      <Button icon={<LeftOutlined />} onClick={() => { select(undefined); setRecord(undefined); setError(''); }}>返回列表</Button>
      {failure || (current && change && <>
        <Descriptions bordered size="small" column={1} style={{ marginTop: 16 }} items={[
          { key: 'cid', label: '机构 CID', children: <IdentityCidText value={cidNumber} /> },
          { key: 'role', label: '岗位', children: roleName(change.role) },
          { key: 'operation', label: '任免事项', children: change.action },
          { key: 'people', label: '人员', children: peopleText(change.people) },
          ...(current.decision.change.kind === 'registryCommissioners' ? [{
            key: 'term', label: '任期', children: current.decision.change.members.map(member => <div key={member.personCid}>
              <IdentityCidText value={member.personCid} /> {member.termStart && member.termEnd
                ? dateFromDay(member.termStart) + ' 至 ' + dateFromDay(member.termEnd) : '无任期'}
            </div>),
          }] : []),
          { key: 'status', label: '状态', children: status(current) },
          { key: 'approvals', label: '已签岗位', children: current.approvals.map(proof => <div key={proof.roleCode + proof.personCid}>
            {roleName(proof.roleCode)} · <IdentityCidText value={proof.personCid} />
          </div>) },
          ...(current.txHash ? [{ key: 'receipt', label: '交易回执', children: current.txHash + ' · 区块 ' + current.blockNumber }] : []),
          ...(current.failure ? [{ key: 'failure', label: '失败原因', children: current.failure }] : []),
        ]} />
        {status(current) === '待继续签署' && !!list?.actorRoles.length &&
          <Button type="primary" style={{ marginTop: 16 }} onClick={() => setEditing(true)}>继续签署</Button>}
      </>)}
    </DirectoryCard> : <DirectoryCard title="任职列表" actions={list?.actorRoles.length
        ? <Button type="primary" disabled={loading || !!error} onClick={() => setEditing(true)}>发起任职</Button> : undefined}>
      {failure || <>
        <Table rowKey="id" loading={loading} dataSource={list?.items ?? []} pagination={false} columns={[
          { title: '任职简介', render: (_, entry) => <Button type="link" onClick={() => open(entry.id)}>{describe(entry.decision).action}</Button> },
          { title: '岗位', render: (_, entry) => roleName(describe(entry.decision).role) },
          { title: '人员', render: (_, entry) => peopleText(describe(entry.decision).people) },
          { title: '状态', render: (_, entry) => status(entry) },
        ]} locale={{ emptyText: '暂无任职记录' }} />
        <Pagination simple current={page + 1} pageSize={20}
          total={page * 20 + (list?.items.length ?? 0) + Number(list?.hasMore ?? false)}
          disabled={loading} onChange={value => setPage(value - 1)} style={{ alignSelf: 'flex-end', marginTop: 16 }} />
      </>}
    </DirectoryCard>}
    {editing && <AppointmentForm auth={auth} cidNumber={cidNumber} record={current}
      actors={list?.actorRoles ?? []} close={() => setEditing(false)}
      saved={entry => { setEditing(false); setRecord(entry); open(entry.id); reload(); }} />}
  </DirectOperationDialogs.Provider>;
}

function AppointmentForm({ auth, cidNumber, record, actors, close, saved }: {
  auth: AdminAuth; cidNumber: string; record?: Entry; actors: string[]; close: () => void; saved: (entry: Entry) => void;
}) {
  const endpoint = path(cidNumber);
  const [options, setOptions] = useState<Options>();
  const [roleCode, setRoleCode] = useState<string>();
  const [mode, setMode] = useState<0 | 1>(record?.decision.mode ?? 0);
  const [actor, setActor] = useState<string>();
  const [previous, setPrevious] = useState<string>();
  const [person, setPerson] = useState('');
  const [familyName, setFamilyName] = useState('');
  const [givenName, setGivenName] = useState('');
  const [members, setMembers] = useState<Term[]>([]);
  const [review, setReview] = useState<Review>();
  const [decision, setDecision] = useState(record?.decision);
  const [signed, setSigned] = useState<Signed>();
  const [signerIndex, setSignerIndex] = useState<number>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [id] = useState(() => record?.id ?? crypto.randomUUID());
  const operation = useRef<AbortController | null>(null);
  const { signChain, chainSignModal } = useChainSign('机构任职签名');
  const own = auth.institutionCidNumber === cidNumber;
  const selectedMode = own ? mode : undefined;
  const actorRoles = (options?.actorRoles ?? actors).filter(code => selectedMode !== 1 || code === administrator);
  const actorRole = actor && actorRoles.includes(actor) ? actor : actorRoles[0];
  const role = options?.roles.find(item => item.roleCode === roleCode);
  const approvals = record?.approvals ?? [];
  const approvalRole = review?.signers.find(item => item.roleCode === actorRole && item.personCid === auth.personCid);
  const currentSigned = approvals.some(item => item.roleCode === actorRole && item.personCid === auth.personCid && item.currentWallet);
  const quorum = review && currentSigned && (own
    ? configurationCanSubmit(review.signers, approvals, approvalRole, 2, selectedMode)
    : new Set(approvals.map(item => item.personCid)).size === approvals.length &&
      (approvals.length === 2 && approvals.filter(item => item.roleCode === administrator).length === 1
        || approvals.length === 3 && approvals.every(item => item.roleCode === actorRole)));
  const candidates = review?.signers.filter(item => !approvals.some(proof => proof.personCid === item.personCid &&
    (!own || proof.roleCode === item.roleCode))) ?? [];
  const candidate = signerIndex === undefined ? undefined : candidates[signerIndex];

  useEffect(() => {
    if (record) return;
    const controller = new AbortController();
    adminRequest<Options>(endpoint + '/options', auth, { signal: controller.signal })
      .then(value => {
        if (controller.signal.aborted) return;
        setOptions(value);
        if (value.own && !value.actorRoles.includes('LR')) setMode(1);
      }).catch(failure => { if (!controller.signal.aborted) setError(String(failure instanceof Error ? failure.message : failure)); });
    return () => controller.abort();
  }, [auth, endpoint, record]);
  useEffect(() => () => operation.current?.abort(), []);

  function selectRole(code: string) {
    setRoleCode(code);
    setPrevious(undefined);
    setPerson('');
    setFamilyName('');
    setGivenName('');
    setMembers((options?.roles.find(item => item.roleCode === code)?.assignments ?? []).filter(item => item.active)
      .map(item => ({ personCid: item.personCid, start: dateFromDay(item.termStart), end: dateFromDay(item.termEnd) })));
  }

  function buildChange(): Change {
    if (!role) throw new Error('请选择岗位');
    const cid = person.trim();
    if (role.roleCode === 'LR') {
      if (cid && familyName.trim() && givenName.trim()) return { kind: 'representative', personCid: cid, familyName: familyName.trim(), givenName: givenName.trim() };
      if (previous && !cid && !familyName.trim() && !givenName.trim()) return { kind: 'representative' };
      throw new Error('请填写拟任人员和姓名，或选择解除现任法定代表人');
    }
    if (role.roleCode === administrator) {
      if (!previous && !cid) throw new Error('请选择离任人员或填写拟任人员 CID');
      return { kind: 'administrator', previous, person: cid || undefined };
    }
    const people = members.map(item => item.personCid.trim());
    if (people.some(item => !item) || new Set(people).size !== people.length) throw new Error('请填写各任职人员的 CID，同一人员勿重复');
    if (people.length < role.minAssignments || people.length > role.maxAssignments) throw new Error('任职人数不符合岗位要求');
    if (role.roleCode === 'ACCOUNT_ADMINISTRATOR') return { kind: 'accountAdministrators', people };
    return { kind: 'registryCommissioners', members: members.map((item, index) => {
      const termStart = role.termRequired ? dayFromDate(item.start) : 0;
      const termEnd = role.termRequired ? dayFromDate(item.end) : 0;
      if (termEnd < termStart) throw new Error('任期结束日期不能早于开始日期');
      return { personCid: people[index], termStart, termEnd };
    }) };
  }

  const sign = <T,>(value: Decision, step: unknown, signal: AbortSignal, headers?: HeadersInit) => post<T>(
    endpoint + '/sign', auth, { id, decision: value, actorRoleCode: actorRole, step }, signal, headers,
  );
  const read = (signal: AbortSignal) => adminRequest<Entry>(endpoint + '/' + id, auth, { signal });

  async function run(task: (signal: AbortSignal) => Promise<void>) {
    if (operation.current) return;
    const controller = new AbortController();
    operation.current = controller;
    setBusy(true);
    setError('');
    try { await task(controller.signal); }
    catch (failure) { if (!controller.signal.aborted) setError(failure instanceof Error ? failure.message : '任免操作失败'); }
    finally { operation.current = null; if (!controller.signal.aborted) setBusy(false); }
  }

  async function reviewDecision(signal: AbortSignal) {
    const draft = decision ?? { cidNumber, change: buildChange(), mode: selectedMode };
    const checked = await sign<Review>(draft, { phase: 'review' }, signal);
    signal.throwIfAborted();
    setDecision({ ...draft, expectedStateHash: checked.expectedStateHash, expiresAt: checked.expiresAt });
    setReview(checked);
  }

  async function approve(signal: AbortSignal) {
    if (!decision || !candidate) return;
    const request = await sign<Request>(decision, { phase: 'approval', ...candidate }, signal);
    const result = await signChain(request.requestId, request.signRequest, { signal, expiresAt: request.expiresAt });
    signal.throwIfAborted();
    await sign(decision, { phase: 'save', proof: { ...candidate, accountId: result.accountId, signature: result.signature } }, signal);
    const entry = await read(signal);
    if (!signal.aborted) saved(entry);
  }

  async function submit(signal: AbortSignal) {
    if (!decision) return;
    let transaction = signed;
    if (!transaction) {
      const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' });
      signal.throwIfAborted();
      const request = await sign<Request>(decision, { phase: 'transaction' }, signal, headers);
      const result = await signChain(request.requestId, request.signRequest, { signal, expiresAt: request.expiresAt, expectedAccountId: auth.accountId });
      signal.throwIfAborted();
      transaction = { requestId: request.requestId, accountId: result.accountId, signature: result.signature };
      setSigned(transaction);
    }
    await post(endpoint + '/' + id + '/submit', auth, transaction, signal);
    const entry = await read(signal);
    if (!signal.aborted) saved(entry);
  }

  const work = !review ? reviewDecision : quorum ? submit : approve;
  return <>
    <OperationModal open title={record ? '继续签署' : '发起任职'} onCancel={close} cancelText="关闭"
      okText={!review ? '审阅任免' : quorum ? '签名提交任职' : '扫码签署并保存'}
      onOk={() => void run(work)} confirmLoading={busy}
      okButtonProps={{ disabled: !actorRole || (!review ? !record && !role : !quorum && !candidate) }}>
      {error && <Alert type="error" message={error} />}
      <Form layout="vertical">
        <Form.Item label="目标机构"><IdentityCidText value={cidNumber} /></Form.Item>
        {own && !record && !review && <Form.Item label="联署方式">
          <Select aria-label="联署方式" value={mode} onChange={setMode} options={[
            { value: 0, label: '法定代表人参与的严格多数' }, { value: 1, label: '全体系统管理员签署' },
          ]} />
        </Form.Item>}
        {!review && <Form.Item label="发起岗位"><Select aria-label="发起岗位" value={actorRole} onChange={setActor}
          options={actorRoles.map(code => ({ value: code, label: roleName(code) }))} /></Form.Item>}
        {!record && !review && <>
          <Form.Item label="任职岗位"><Select aria-label="任职岗位" value={roleCode} loading={!options && !error}
            onChange={selectRole} options={options?.roles.map(item => ({ value: item.roleCode, label: item.roleName }))} /></Form.Item>
          {role && (role.roleCode === 'LR' || role.roleCode === administrator) && <>
            <Form.Item label="离任人员"><Select aria-label="离任人员" allowClear value={previous} onChange={setPrevious}
              options={role.assignments.filter(item => item.active).map(item => ({ value: item.personCid, label: item.personCid }))} /></Form.Item>
            <Form.Item label="拟任人员"><IdentityCidInput aria-label="拟任人员 CID" value={person} onChange={event => setPerson(event.target.value)} /></Form.Item>
            {role.roleCode === 'LR' && person && <Space>
              <Input aria-label="姓" placeholder="姓" value={familyName} onChange={event => setFamilyName(event.target.value)} />
              <Input aria-label="名" placeholder="名" value={givenName} onChange={event => setGivenName(event.target.value)} />
            </Space>}
          </>}
          {role && role.roleCode !== 'LR' && role.roleCode !== administrator && <Space direction="vertical">
            {members.map((member, index) => {
              const update = (patch: Partial<Term>) => setMembers(rows => rows.map((row, i) => i === index ? { ...row, ...patch } : row));
              return <Space key={index} wrap>
                <IdentityCidInput aria-label={'任职人员 CID ' + (index + 1)} value={member.personCid}
                  onChange={event => update({ personCid: event.target.value })} />
                {role.termRequired && <>
                  <Input aria-label="任期开始" type="date" value={member.start} onChange={event => update({ start: event.target.value })} />
                  <Input aria-label="任期结束" type="date" value={member.end} onChange={event => update({ end: event.target.value })} />
                </>}
                <Button onClick={() => setMembers(rows => rows.filter((_, i) => i !== index))}>移除</Button>
              </Space>;
            })}
            <Button onClick={() => setMembers(rows => [...rows, { personCid: '', start: '', end: '' }])}>添加任职人员</Button>
          </Space>}
        </>}
        {decision && review && <>
          <Form.Item label="任免事项">{describe(decision).action} {peopleText(describe(decision).people)}</Form.Item>
          {!quorum && <Form.Item label="签署岗位和人员"><Select aria-label="签署岗位和人员" value={signerIndex}
            onChange={setSignerIndex} options={candidates.map((item, index) => ({
              value: index, label: roleName(item.roleCode) + ' · ' + item.personCid,
            }))} /></Form.Item>}
        </>}
      </Form>
    </OperationModal>
    {chainSignModal}
  </>;
}
