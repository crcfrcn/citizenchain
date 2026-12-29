import { OperationModal, RoleSelect, roleOption } from '@citizenchain/onstate-platform/controls/modalStack';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { DirectoryCard, DirectoryPager } from '@citizenchain/onstate-platform/controls/cardStyles';
import { Alert, Button, Descriptions, Form, Input, Select, Space, Table, Tag } from 'antd';
import { LeftOutlined, ScanOutlined } from '@ant-design/icons';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { passkeySubmitHeaders } from '@citizenchain/onstate-platform/authentication/security';
import { adminRequest } from '@citizenchain/onstate-platform/http';
import { ScanAccountModal } from '@citizenchain/onstate-platform/qr/ScanAccountModal';
import { useChainSign } from '@citizenchain/onstate-platform/qr/useChainSign';
import type { GovernanceRole } from '@citizenchain/onstate-platform/institutions/governance';

const endpoint = '/api/onstate/courtyard';
const pageSize = 20;
const titles = { presidential: '总统府总统任免职决定', system: '总统府系统设置' };
type Flow = keyof typeof titles;
const flowEndpoint = (flow: Flow) => flow === 'system' ? endpoint + '/system' : endpoint;
const presidentRoles = ['LR', 'PRESIDENT'];
// 岗位码使用 Runtime 原值；界面名称仍是「系统管理员」。
const systemAdministrator = 'SYSTEM_ADINISTRATOR';
const names: Record<string,string> = { LR: '法定代表人', PRESIDENT: '总统', [systemAdministrator]: '系统管理员', ACCOUNT_ADMINISTRATOR: '账户管理员' };
const label = (role: string) => roleOption(role, names[role]).label;

type Person = { personCid: string; familyName: string; givenName: string };
type Operation = 'appoint' | 'remove';
type Change =
  | { kind: 'administrator'; previous?: string; person?: string }
  | { kind: 'representative'; personCid?: string; familyName?: string; givenName?: string }
  | { kind: 'accountAdministrators'; people: string[] };
type Decision = { id: string; cidNumber: string; change: Change; personCid: string; operation: Operation; mode?: number; expectedStateHash: string; expiresAt: number };
type Requested = { requestId: string; signRequest: string; expiresAt: number };
type Signer = { roleCode: string; personCid: string };
type Signed = { requestId: string; accountId: string; signature: string };
type Proof = Signer & Omit<Signed,'requestId'>;
type Review = { expectedStateHash: string; signers: Signer[] };
type DecisionRecord = { decision: Decision; approvals: Proof[]; requestId?: string; txHash?: string; blockNumber?: number; failure?: string };
type Target = { cidNumber: string; name: string };
type RoleOptions = { roles: GovernanceRole[] };

function post<T>(auth: AdminAuth, path: string, body: unknown, signal?: AbortSignal, headers?: HeadersInit) {
  return adminRequest<T>(path, auth, { method: 'POST', signal, headers: headers ?? {'content-type':'application/json'}, body: JSON.stringify(body) });
}

function lookup<T>(flow: Flow, auth: AdminAuth, query: URLSearchParams, signal?: AbortSignal) {
  return adminRequest<T>(flowEndpoint(flow) + '/lookup?' + query, auth, { signal });
}

export function decisionStatus(record: DecisionRecord, now = Date.now()) {
  if (record.txHash && record.blockNumber != null) return '已生效';
  if (record.failure) return '提交失败';
  if (record.requestId) return '提交待确认';
  if (record.decision.expiresAt * 1000 <= now) return '签名已失效';
  return '待继续签署';
}

export function buildChange(role: GovernanceRole, operation: Operation, person: Person): Change {
  const active = role.assignments.filter(row => row.effective);
  const exists = active.some(row => row.personCid === person.personCid);
  if ((operation === 'remove') !== exists) {
    throw new Error(operation === 'remove' ? '该人员没有此岗位的有效任职' : '该人员已在此岗位任职');
  }
  const add = operation === 'appoint';
  switch (role.roleCode) {
    case 'LR':
      if (!add) return { kind: 'representative' };
      if (!person.familyName || !person.givenName) throw new Error('该人员缺少可核验的姓名');
      return { kind: 'representative', personCid: person.personCid, familyName: person.familyName, givenName: person.givenName };
    case systemAdministrator:
      return add ? { kind: 'administrator', person: person.personCid } : { kind: 'administrator', previous: person.personCid };
    case 'ACCOUNT_ADMINISTRATOR':
      return { kind: 'accountAdministrators', people: [
        ...active.map(row => row.personCid).filter(cid => cid !== person.personCid),
        ...(add ? [person.personCid] : []),
      ] };
    default:
      throw new Error('该岗位须按专用任免程序办理');
  }
}

function positionLabel(change: Change) {
  switch (change.kind) {
    case 'administrator': return '系统管理员';
    case 'representative': return '法定代表人';
    case 'accountAdministrators': return '账户管理员';
  }
}

function actorRole(auth: AdminAuth, flow: Flow) {
  return (flow === 'system' ? ['LR',systemAdministrator] : presidentRoles)
    .find(role => auth.roleCodes.includes(role)) ?? '';
}

export function Appointments({ auth, overview = false, workbenchActions }: { auth: AdminAuth; overview?: boolean; workbenchActions?: ReactNode }) {
  const [records, setRecords] = useState<DecisionRecord[]>([]);
  const [error,setError] = useState('');
  const [form,setForm] = useState<Flow>();
  const [page,setPage] = useState(1);
  const [detail,setDetail] = useState<string>();
  const refresh = useCallback(async () => {
    try {
      const list = await adminRequest<DecisionRecord[]>(endpoint+'/decisions', auth);
      setRecords(list); setError('');
    } catch (err) { setError(err instanceof Error ? err.message : '读取任免记录失败'); }
  }, [auth]);
  useEffect(() => { void refresh(); }, [refresh]);
  const current = records.find(item => item.decision.id === detail);

  if (current) {
    const { decision } = current;
    const flow = decision.mode === undefined ? 'presidential' : 'system';
    const Form = flow === 'system' ? SystemSettingsForm : DecisionForm;
    const name = decision.change.kind === 'representative'
      ? [decision.change.familyName, decision.change.givenName].filter(Boolean).join('') : '';
    const fieldsStyle = { label:{ whiteSpace:'nowrap' as const }, content:{ overflowWrap:'anywhere' as const } };
    return <DirectoryCard title={<div style={{ display:'grid', gridTemplateColumns:'minmax(0,1fr) minmax(0,2fr) minmax(0,1fr)', alignItems:'center', gap:8 }}>
      <div><Button type="text" icon={<LeftOutlined/>} style={{ paddingInline:0 }} onClick={() => setDetail(undefined)}>返回列表</Button></div>
      <span style={{ textAlign:'center', whiteSpace:'normal' }}>{titles[flow]}</span>
    </div>}>
      <Descriptions bordered size="small" column={{ xs:1, sm:2 }} layout="horizontal" styles={fieldsStyle} items={[
        { key:'id', label:'决定编号', span:'filled', children:decision.id },
        { key:'cid', label:'机构身份CID号', children:decision.cidNumber },
        { key:'role', label:'岗位', children:positionLabel(decision.change) },
        { key:'operation', label:'任免职操作', children:decision.operation === 'appoint' ? '任职' : '免职' },
        { key:'status', label:'状态', children:decisionStatus(current) },
        { key:'person', label:'人员身份CID号', children:decision.personCid },
        ...(name ? [{ key:'name', label:'任免人员姓名', children:name }] : []),
        ...(decision.change.kind === 'accountAdministrators' ? [{
          key:'roster', label:'变更后的账户管理员', span:'filled' as const, children:decision.change.people.join('、') || '无',
        }] : []),
      ]}/>
      {/* 签署人和链上回执各占独立行，长标识保持可见。 */}
      <Descriptions bordered size="small" column={1} layout="horizontal" styles={fieldsStyle} style={{ marginTop:16 }} items={[
        { key:'approvals', label:'已签岗位', children:current.approvals.length ? <ul style={{ listStyle:'none', margin:0, padding:0 }}>
          {current.approvals.map(proof => <li key={proof.roleCode + ':' + proof.personCid}>
            <Tag>{label(proof.roleCode)}</Tag>{proof.personCid}
          </li>)}
        </ul> : '—' },
        ...(decision.expiresAt ? [{ key:'expiry', label:'签署截止时间', children:new Date(decision.expiresAt * 1000).toISOString().replace('T',' ').replace(/\.000Z$/u,' UTC') }] : []),
        ...(current.requestId ? [{ key:'request', label:'交易请求编号', children:current.requestId }] : []),
        ...(current.txHash ? [{ key:'receipt', label:'交易哈希', children:current.txHash }] : []),
        ...(current.blockNumber != null ? [{ key:'block', label:'最终区块', children:current.blockNumber }] : []),
        ...(current.failure ? [{ key:'failure', label:'失败原因', children:current.failure }] : []),
      ]}/>
      {/* 原全体管理员模式的历史决定仍可查看，已提交交易继续按原请求回查。 */}
      {decision.mode !== 1 && actorRole(auth,flow) &&
        <Form key={decision.id} auth={auth} record={current} onClose={() => setDetail(undefined)} onSaved={refresh}/>}
    </DirectoryCard>;
  }

  const lastPage = Math.max(1, Math.ceil(records.length / pageSize));
  const currentPage = Math.min(page, lastPage);
  const CreateForm = form === 'system' ? SystemSettingsForm : DecisionForm;
  return <>
    <DirectoryCard title={overview ? '任免职记录' : '任职列表'}
      actions={overview ? workbenchActions : <Space wrap>
        {actorRole(auth,'presidential') && <Button type="primary" onClick={() => setForm('presidential')}>总统任免职</Button>}
        {actorRole(auth,'system') && <Button onClick={() => setForm('system')}>系统设置</Button>}
      </Space>}>
      {error && <Alert type="error" message={error} action={<Button onClick={() => void refresh()}>刷新</Button>}/>}
      <Table rowKey={row => row.decision.id} pagination={false} dataSource={records.slice((currentPage - 1) * pageSize,currentPage * pageSize)} columns={[
        { title:'机构', render: (_, row) => row.decision.cidNumber },
        { title:'岗位', render: (_, row) => positionLabel(row.decision.change) },
        { title:'状态', render: (_, row) => <Tag>{decisionStatus(row)}</Tag> },
        { title:'操作', render: (_, row) => <Button type="link" onClick={() => setDetail(row.decision.id)}>详情</Button> },
      ]}/>
      <DirectoryPager page={currentPage} first={() => setPage(1)} previous={() => setPage(currentPage - 1)}
        next={currentPage < lastPage ? () => setPage(currentPage + 1) : undefined}/>
    </DirectoryCard>
    {form && <CreateForm auth={auth} onClose={() => setForm(undefined)} onSaved={refresh}/>}
  </>;
}

type FormProps = { auth: AdminAuth; record?: DecisionRecord; onClose: () => void; onSaved: () => Promise<void> };

export function DecisionForm(props: FormProps) {
  return <AppointmentForm {...props} flow="presidential"/>;
}

export function SystemSettingsForm(props: FormProps) {
  return <AppointmentForm {...props} flow="system"/>;
}

function AppointmentForm({ auth, record, onClose, onSaved, flow }: FormProps & { flow: Flow }) {
  const own = flow === 'system';
  const path = flowEndpoint(flow);
  const [operation,setOperation] = useState<Operation>('appoint');
  const [target,setTarget] = useState('');
  const [query,setQuery] = useState('');
  const [targets,setTargets] = useState<Target[]>([]);
  const [options,setOptions] = useState<RoleOptions>();
  const [selectedRole,setRole] = useState('');
  const role = options?.roles.length === 1 ? options.roles[0].roleCode
    : options?.roles.some(item => item.roleCode === selectedRole) ? selectedRole : '';
  const [account,setAccount] = useState('');
  const [person,setPerson] = useState<Person>();
  const [scan,setScan] = useState(false);
  const [decision,setDecision] = useState<Decision | undefined>(record?.decision);
  const [review,setReview] = useState<Review>();
  const [proofs,setProofs] = useState<Proof[]>(record?.approvals ?? []);
  const [submission,setSubmission] = useState<Signed>();
  const [busy,setBusy] = useState(false);
  const [error,setError] = useState('');
  const operationRef = useRef<AbortController | null>(null);
  const lookupRef = useRef<AbortController | null>(null);
  const { signChain, chainSignModal } = useChainSign(titles[flow]);
  const cid = own ? auth.institutionCidNumber : target;
  const picked = options?.roles.find(item => item.roleCode === role);

  const invalidate = () => { setDecision(undefined); setReview(undefined); setProofs([]); setSubmission(undefined); setError(''); };
  const fail = (err: unknown) => setError(err instanceof Error ? err.message : '任免操作失败');

  useEffect(() => () => { operationRef.current?.abort(); lookupRef.current?.abort(); }, []);
  useEffect(() => {
    if (record || !cid) return;
    const controller = new AbortController();
    lookup<RoleOptions>(flow,auth, new URLSearchParams({ target: cid }), controller.signal)
      .then(result => { if (!controller.signal.aborted) setOptions(result); }).catch(err => { if (!controller.signal.aborted) fail(err); });
    return () => controller.abort();
  }, [auth, cid, flow, record]);
  useEffect(() => {
    if (record || own) return;
    const controller = new AbortController();
    lookup<Target[]>(flow,auth, new URLSearchParams({ query }), controller.signal)
      .then(result => { if (!controller.signal.aborted) setTargets(result); }).catch(err => { if (!controller.signal.aborted) fail(err); });
    return () => controller.abort();
  }, [auth, query, flow, own, record]);

  async function identify(value: string) {
    lookupRef.current?.abort();
    const controller = new AbortController(); lookupRef.current = controller;
    setAccount(value); setPerson(undefined); invalidate();
    try {
      const match = await lookup<Person>(flow,auth, new URLSearchParams({ account: value }), controller.signal);
      if (!controller.signal.aborted) setPerson(match);
    } catch (err) { if (!controller.signal.aborted) fail(err); }
  }

  // 首签锁定同一决定及链上审阅摘要。签齐后仍须签署实际交易，确认按钮才可广播。
  async function loadDecision(signal: AbortSignal): Promise<[Decision, Review]> {
    const payload = decision ?? (() => {
      if (!picked || !person || !cid) throw new Error('请完整填写任免资料');
      return { cidNumber:cid, change:buildChange(picked,operation,person), personCid:person.personCid, operation, mode:own ? 0 : undefined };
    })();
    const actor = actorRole(auth, flow);
    if (!actor) throw new Error('当前岗位无权办理此项任免');
    const draft = decision ?? { ...payload, id:crypto.randomUUID() };
    const metadata = review ?? await post<Review>(auth, path+'/sign', {
      decision:draft, actorRoleCode:actor, step:{phase:'review'},
    }, signal);
    if (decision && decision.expectedStateHash !== metadata.expectedStateHash) throw new Error('任免状态已变化');
    const saved = decision ?? {
      ...draft, expectedStateHash:metadata.expectedStateHash, expiresAt:Math.floor(Date.now()/1000)+600,
    };
    setDecision(saved); setReview(metadata);
    return [saved,metadata];
  }

  async function persist(saved: Decision, approved: Proof[], signed: Signed | undefined, signal: AbortSignal) {
    try {
      await post(auth,path+'/decisions',{ decision:saved, approvals:approved, submission:signed },signal);
    } finally {
      if (!signal.aborted) await onSaved();
    }
    if (!record) onClose();
  }

  async function run(task: (signal: AbortSignal) => Promise<void>) {
    if (operationRef.current) return;
    const controller = new AbortController(); operationRef.current = controller;
    setBusy(true); setError('');
    try { await task(controller.signal); } catch (err) { if (!controller.signal.aborted) fail(err); }
    finally { if (operationRef.current === controller) {operationRef.current = null;setBusy(false);} }
  }

  function quorum(approved: Proof[], metadata: Review) {
    const actor = actorRole(auth,flow);
    if (!approved.some(proof => proof.roleCode === actor && proof.accountId === auth.accountId)) return false;
    if (own) return approved.some(proof => proof.roleCode === 'LR') && approved.length > metadata.signers.length / 2;
    return presidentRoles.every(code => approved.some(proof => proof.roleCode === code));
  }

  function sign(roleCode: string) {
    void run(async signal => {
      const [saved, metadata] = await loadDecision(signal);
      const actor = actorRole(auth, flow);
      const candidates = metadata.signers.filter(item =>
        item.roleCode === roleCode && !proofs.some(proof => proof.roleCode === roleCode && proof.personCid === item.personCid));
      // 系统管理员有多人时，优先收集实际发起岗位本人签名。
      const signer = candidates.find(item => item.personCid === auth.personCid) ?? candidates[0];
      if (!signer) throw new Error('当前没有可签署的该岗位');
      const request = await post<Requested>(auth,path+'/sign',{
        decision:saved,actorRoleCode:actor,
        step:{phase:"approval",...signer,accountId:signer.personCid===auth.personCid ? auth.accountId : undefined},
      },signal);
      const signed = await signChain(request.requestId,request.signRequest,{signal,expiresAt:request.expiresAt});
      const proof = {...signer,accountId:signed.accountId,signature:signed.signature};
      await post(auth,path+'/sign',{decision:saved,actorRoleCode:actor,step:{phase:"verify",proof}},signal);
      const next = [...proofs,proof]; setProofs(next);
      if (quorum(next,metadata)) await finish(saved,next,signal);
    });
  }

  async function finish(saved: Decision, approved: Proof[], signal: AbortSignal) {
    const actor = actorRole(auth,flow);
    const headers = await passkeySubmitHeaders(auth,{'content-type':'application/json'});
    signal.throwIfAborted();
    const request = await post<Requested>(auth,path+'/sign',{
      decision:saved,actorRoleCode:actor,step:{phase:"transaction",approvals:approved},
    },signal,headers);
    const signed = {...await signChain(request.requestId,request.signRequest,{
      signal, expiresAt:request.expiresAt, expectedAccountId:auth.accountId,
    }),requestId:request.requestId};
    setSubmission(signed);
    if (record) await persist(saved,approved,signed,signal);
  }

  const both = !!decision && !!review && quorum(proofs,review);
  const canConfirm = !!decision && proofs.length > 0 && (both ? !!submission : decision.mode !== undefined || proofs.length === 1);
  const canSign = !!record || !!(picked && person);
  const rows = own ? ['LR',systemAdministrator] : presidentRoles;
  const signs = <Space direction="vertical">
    {rows.map(code => <Space key={code}>
      <span>{label(code)}签名</span>
      <Button disabled={busy || !canSign || both || (!own && proofs.some(proof=>proof.roleCode===code))}
        onClick={() => sign(code)}>扫码签名</Button>
      {proofs.filter(proof=>proof.roleCode===code).map(proof=><Tag key={proof.personCid} color="green">签名通过</Tag>)}
    </Space>)}
    {both && !submission && <Button disabled={busy} onClick={()=>void run(signal=>finish(decision!,proofs,signal))}>签署最终交易</Button>}
    {submission && <Tag color="green">签名完成</Tag>}
  </Space>;
  const notice = error && <Alert type="error" message={error}/>;
  if (record) {
    if (record.txHash || record.failure || (record.requestId && !submission) || record.decision.expiresAt*1000<=Date.now()) return null;
    return <>{notice}{signs}
      {submission && <Button disabled={busy} onClick={()=>void run(signal=>persist(record.decision,proofs,submission,signal))}>继续核对提交</Button>}
      {!both && proofs.length > record.approvals.length && <Button disabled={busy} onClick={()=>void run(signal=>persist(record.decision,proofs,undefined,signal))}>保存签名</Button>}
      {chainSignModal}</>;
  }
  return <>
    <OperationModal open title={titles[flow]} draftChanged={!!account || !!selectedRole || proofs.length > 0} okText="确认" onCancel={onClose}
      confirmLoading={busy}
      okButtonProps={{disabled:!canConfirm || busy}}
      onOk={()=>{if (decision) void run(signal=>persist(decision,proofs,submission,signal));}}>
      <Form layout="vertical">
        <Form.Item label="任免职操作"><Select value={operation} disabled={busy} onChange={value=>{setOperation(value);invalidate();}}
          options={[{value:'appoint',label:'任职'},{value:'remove',label:'免职'}]}/></Form.Item>
        {own && <Form.Item label="机构">本机构</Form.Item>}
        <Form.Item label="机构／岗位"><Space.Compact style={{width:'100%'}}>
          {!own && <Select aria-label="目标机构" showSearch filterOption={false} onSearch={setQuery}
            value={target||undefined} placeholder="查询机构" style={{width:'60%'}} disabled={busy}
            options={targets.map(item=>({value:item.cidNumber,label:item.name??item.cidNumber}))}
            onChange={value=>{setTarget(value);setOptions(undefined);setRole('');invalidate();}}/>}
          <RoleSelect label="目标岗位" value={role} disabled={busy}
            options={options?.roles.map(item => roleOption(item.roleCode, item.roleName)) ?? []}
            onChange={value=>{setRole(value);invalidate();}}/>
        </Space.Compact></Form.Item>
        <Form.Item label="任免人员" extra={person&& <span>{person.familyName}{person.givenName} {person.personCid}</span>}>
          <Space.Compact style={{width:'100%'}}>
            <Input aria-label="任免人员地址" placeholder="CC58、公钥或以太坊地址" value={account} disabled={busy}
              onChange={event=>{lookupRef.current?.abort();setAccount(event.target.value);setPerson(undefined);invalidate();}}
              onPressEnter={()=>void identify(account)} onBlur={()=>{if(account.trim()&&!person) void identify(account);}}/>
            <Button aria-label="扫描任免人员账户码" icon={<ScanOutlined/>} disabled={busy} onClick={()=>setScan(true)}/>
          </Space.Compact>
        </Form.Item>
        <Form.Item label="签名确认">{signs}</Form.Item>
      </Form>
      {notice}
    </OperationModal>
    <ScanAccountModal open={scan} onClose={()=>setScan(false)} onResolved={value=>{setScan(false);void identify(value);}}/>
    {chainSignModal}
  </>;
}
