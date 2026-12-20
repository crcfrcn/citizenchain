import React, { useEffect, useRef, useState } from 'react';
import type { FormEvent, ReactNode } from 'react';
import { Alert, Button, Input, Typography } from 'antd';

type Choice = { code: string; label: string };
type Kind = Choice & { branch: boolean; chooseProfit: boolean };
type Institution = { cid: string; fullName: string };
type Person = { cid: string; name: { familyName: string; givenName: string } | null; wallets: string[] };
type Prepared = { requestId: string; signRequest: string };
type Approval = { state: 'ready'; signRequest: string; expiresAt: number } | { state: 'signed' };
type Admin = { id: number; person?: Person; wallet: string };

export type Receipt = { institutionCid: string; txHash: string; finalizedBlockHash: string };

type Status =
  | { state: 'ready'; prepared: Prepared }
  | { state: 'pending'; txHash: string }
  | { state: 'failed'; message: string }
  | { state: 'finalized'; receipt: Receipt };

const nameLabels = ['机构全称', '机构简称', '中文全称', '中文简称', '英文全称', '英文简称'] as const;
type Names = [string, string, string, string, string, string];

export type Draft = {
  names: Names;
  institution: string;
  profitable?: boolean;
  province: string;
  city: string;
  parentCid?: string;
  representativeCid: string;
  signer: string;
  administrators: { cid: string; wallet: string }[];
};

export type SelfRegistrationApi = {
  cities(province: string): Promise<Choice[]>;
  cityRegistry(province: string, city: string): Promise<Institution>;
  parent(cid: string): Promise<Institution>;
  representative(cid: string): Promise<Person>;
  administrator(cid: string): Promise<Person>;
  approval(input: { draft: Draft; index: number; expiresAt?: number; response?: string }): Promise<Approval>;
  prepare(input: { draft: Draft; expiresAt: number; approvals: string[] }): Promise<Prepared>;
  submit(requestId: string, signature: string): Promise<Status>;
  status(requestId: string): Promise<Status>;
};

type Props = {
  moduleId: string;
  api: SelfRegistrationApi;
  kinds: Kind[];
  provinces: Choice[];
  minimumAdministrators: number;
  renderSign(request: string, onSigned: (response: string) => void): ReactNode;
  onFinalized(receipt: Receipt): void;
};

function displayName(person: Person): string {
  return person.name ? person.name.familyName + person.name.givenName : '';
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : '操作失败，请重试';
}

function choiceOptions(choices: Choice[]) {
  return choices.map(choice => <option key={choice.code} value={choice.code}>{choice.label}</option>);
}

function RequiredLabel({ children }: { children: string }) {
  return <span>{children}<span className="registration-required" aria-hidden="true"/></span>;
}

function PersonFields({ role, read, wallet, disabled, onChange }: {
  role: '法定代表人' | '系统管理员';
  read(cid: string): Promise<Person>;
  wallet: string;
  disabled: boolean;
  onChange(person?: Person, wallet?: string): void;
}) {
  const [cid, setCid] = useState('');
  const [person, setPerson] = useState<Person>();
  const [error, setError] = useState('');
  const change = useRef(onChange);
  change.current = onChange;
  useEffect(() => {
    const query = cid.trim();
    if (!query) return;
    let current = true;
    const timer = setTimeout(() => void read(query).then(value => {
      if (!current) return;
      if (role === '法定代表人' && !displayName(value)) {
        setError('该 CID 在链上没有姓名，不能担任法定代表人。');
        return;
      }
      setPerson(value);
      change.current(value, value.wallets[0] ?? '');
    }).catch(cause => {
      if (current) setError(errorMessage(cause));
    }), 250);
    return () => { current = false; clearTimeout(timer); };
  }, [cid, read, role]);
  const representative = role === '法定代表人';
  const identity = <>
    <label className="registration-cid"><RequiredLabel>身份CID号</RequiredLabel><Input required disabled={disabled}
      aria-label={role + '身份CID号'} value={cid}
      aria-invalid={Boolean(error)} onChange={event => {
        setCid(event.target.value);
        setPerson(undefined);
        setError('');
        onChange();
      }}/></label>
    <label className="registration-name">{representative ? <RequiredLabel>姓名</RequiredLabel> : '姓名'}
      <Input readOnly aria-required={representative || undefined} aria-label={role + '姓名'} value={person ? displayName(person) : ''}/>
    </label>
  </>;
  return <>
    {representative ? identity : <div className="registration-identity">{identity}</div>}
    <label className="registration-wallet"><RequiredLabel>签名钱包</RequiredLabel><select required aria-label={role + '签名钱包'} value={wallet}
      disabled={disabled || !person} onChange={event => onChange(person, event.target.value)}>
      <option value="">请选择</option>
      {person?.wallets.map(value => <option key={value} value={value}>{value}</option>)}
    </select></label>
    {error && <div className="registration-error" role="alert">{error}</div>}
  </>;
}

export default function SelfRegistration({ moduleId, api, kinds, provinces, minimumAdministrators, renderSign, onFinalized }: Props) {
  const storageKey = 'onapp:registration:' + moduleId;
  const [activeId, setActiveId] = useState(() => {
    try { return sessionStorage.getItem(storageKey) || ''; } catch { return ''; }
  });
  const [prepared, setPrepared] = useState<Prepared>();
  const [pending, setPending] = useState(Boolean(activeId));
  const [receipt, setReceipt] = useState<Receipt>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [names, setNames] = useState<Names>(['', '', '', '', '', '']);
  const [institution, setInstitution] = useState('');
  const [profit, setProfit] = useState('');
  const [province, setProvince] = useState('');
  const [cities, setCities] = useState<Choice[]>([]);
  const [city, setCity] = useState('');
  const [registry, setRegistry] = useState<Institution>();
  const [parentCid, setParentCid] = useState('');
  const [parent, setParent] = useState<Institution>();
  const [representative, setRepresentative] = useState<Person>();
  const [signer, setSigner] = useState('');
  const [admins, setAdmins] = useState<Admin[]>(() =>
    Array.from({ length: minimumAdministrators }, (_, id) => ({ id, wallet: '' })));
  const nextAdmin = useRef(minimumAdministrators);
  const [expiry, setExpiry] = useState<number>();
  const [approvalRequests, setApprovalRequests] = useState<Record<number, string>>({});
  const [approvals, setApprovals] = useState<Record<number, string>>({});
  const [signature, setSignature] = useState('');
  const signing = useRef(false);
  const draftRevision = useRef(0);
  const lookups = useRef({ province: 0, city: 0, parent: 0 });
  const submitting = useRef(false);
  const awaiting = useRef(false);
  const delivered = useRef('');
  const kind = kinds.find(item => item.code === institution);

  // 输入更新后丢弃对应旧请求，避免慢响应覆盖新选择。
  // Ignore stale lookups after the corresponding input changes.
  async function lookup<T>(key: keyof typeof lookups.current, read: () => Promise<T>, apply: (value: T) => void) {
    const revision = ++lookups.current[key];
    setError('');
    try {
      const value = await read();
      if (lookups.current[key] === revision) apply(value);
    } catch (cause) {
      if (lookups.current[key] === revision) setError(errorMessage(cause));
    }
  }

  function changeProvince(value: string) {
    ++lookups.current.province;
    ++lookups.current.city;
    setProvince(value);
    setCities([]);
    setCity('');
    setRegistry(undefined);
    setError('');
    if (value) void lookup('province', () => api.cities(value), setCities);
  }

  function changeCity(value: string) {
    ++lookups.current.city;
    setCity(value);
    setRegistry(undefined);
    setError('');
    if (value) void lookup('city', () => api.cityRegistry(province, value), setRegistry);
  }

  function changeKind(value: string) {
    ++lookups.current.parent;
    setInstitution(value);
    setProfit('');
    setParentCid('');
    setParent(undefined);
    setError('');
  }

  function lookupParent(value: string) {
    const cid = value.trim();
    if (cid && cid !== parent?.cid) void lookup('parent', () => api.parent(cid), setParent);
  }

  const ready = Boolean(kind && registry && representative?.name && signer &&
    (!kind.branch || parent) && (!kind.chooseProfit || profit) &&
    names.every(name => name.trim()) && admins.length >= minimumAdministrators && admins.every(admin => admin.person && admin.wallet));
  const distinct = new Set(admins.map(admin => admin.person?.cid)).size === admins.length;
  const allApproved = admins.every(admin => !!approvals[admin.id]);

  function invalidate() {
    ++draftRevision.current;
    setExpiry(undefined);
    setApprovalRequests({});
    setApprovals({});
    setSignature('');
    setError('');
  }

  useEffect(() => {
    if (!expiry || prepared || pending) return;
    const timer = setTimeout(() => {
      ++draftRevision.current;
      setExpiry(undefined);
      setApprovalRequests({});
      setApprovals({});
      setError('登记签名已过期，请重新生成签名请求。');
    }, Math.max(0, expiry * 1000 - Date.now()));
    return () => clearTimeout(timer);
  }, [expiry, pending, prepared]);

  function draft(): Draft | undefined {
    if (!ready || !kind || !representative) return;
    if (!distinct) {
      setError('系统管理员 CID 重复');
      return;
    }
    return {
      names, institution, profitable: kind.chooseProfit ? profit === 'yes' : undefined,
      province, city, parentCid: kind.branch ? parent?.cid : undefined,
      representativeCid: representative.cid, signer,
      administrators: admins.map(admin => ({ cid: admin.person!.cid, wallet: admin.wallet })),
    };
  }

  async function sign(index?: number, response?: string) {
    const current = draft();
    if (!current || signing.current) return;
    const revision = draftRevision.current;
    signing.current = true;
    setBusy(true);
    setError('');
    try {
      if (index === undefined) {
        if (!allApproved || !expiry) return;
        const result = await api.prepare({
          draft: current, expiresAt: expiry, approvals: admins.map(admin => approvals[admin.id]),
        });
        if (draftRevision.current === revision) setPrepared(result);
      } else {
        const id = admins[index].id;
        const result = await api.approval({ draft: current, index, expiresAt: expiry, response });
        if (draftRevision.current !== revision) return;
        if (result.state === 'ready') {
          setExpiry(result.expiresAt);
          setApprovalRequests(previous => ({ ...previous, [id]: result.signRequest }));
        } else if (response) {
          setApprovals(previous => ({ ...previous, [id]: response }));
        }
      }
    } catch (cause) {
      if (draftRevision.current === revision) setError(errorMessage(cause));
    } finally {
      signing.current = false;
      setBusy(false);
    }
  }

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    if (signature) void submit(signature);
  }

  function acceptStatus(result: Status, requestId: string) {
    if (result.state === 'ready') {
      setPrepared(result.prepared);
      setPending(false);
      return;
    }
    setPrepared(undefined);
    if (result.state === 'pending') {
      setPending(true);
      return;
    }
    try { sessionStorage.removeItem(storageKey); } catch { /* 当前页面仍能显示结果。 */ }
    setActiveId('');
    setPending(false);
    setSignature('');
    if (result.state === 'failed') {
      setError(result.message);
      return;
    }
    setReceipt(result.receipt);
    if (delivered.current !== requestId) {
      delivered.current = requestId;
      onFinalized(result.receipt);
    }
  }

  const accept = useRef(acceptStatus);
  accept.current = acceptStatus;

  useEffect(() => {
    if (!activeId || !pending) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const check = async () => {
      if (!awaiting.current) {
        try {
          const result = await api.status(activeId);
          if (stopped) return;
          setError('');
          accept.current(result, activeId);
          if (result.state !== 'pending') return;
        } catch (cause) {
          if (stopped) return;
          setError(errorMessage(cause));
        }
      }
      timer = setTimeout(() => void check(), 2500);
    };
    void check();
    return () => { stopped = true; clearTimeout(timer); };
  }, [activeId, api, pending]);

  async function submit(response: string) {
    if (!prepared || submitting.current) return;
    const { requestId } = prepared;
    submitting.current = true;
    awaiting.current = true;
    setError('');
    try {
      // 先保存原请求编号，再提交签名。刷新后只通过该编号查链。
      // Persist the original request before sending a signature; refresh resumes that request.
      sessionStorage.setItem(storageKey, requestId);
      setActiveId(requestId);
      setPending(true);
      acceptStatus(await api.submit(requestId, response), requestId);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      awaiting.current = false;
      submitting.current = false;
    }
  }

  function editDraft() {
    try { sessionStorage.removeItem(storageKey); } catch { /* 当前页面仍可修改。 */ }
    setActiveId('');
    setPrepared(undefined);
    invalidate();
  }

  if (receipt) return <div role="status">机构身份CID号 <output>{receipt.institutionCid}</output></div>;

  return (
    <section className="registration" aria-labelledby="registration-title">
      {error && <Alert type="error" message={error} />}
      <form noValidate onSubmit={onSubmit}>
        <fieldset className="registration-card" aria-labelledby="organization-title"
          disabled={busy || pending || !!prepared} onChange={invalidate}>
          <h2 id="organization-title">机构信息</h2>
          <div className="registration-scope">
            <label><RequiredLabel>机构类型</RequiredLabel><select required value={institution} onChange={e => changeKind(e.target.value)}>
              <option value="">请选择</option>{choiceOptions(kinds)}
            </select></label>
            <label><RequiredLabel>所在省</RequiredLabel><select required value={province} onChange={e => changeProvince(e.target.value)}>
              <option value="">请选择</option>{choiceOptions(provinces)}
            </select></label>
            <label><RequiredLabel>所在市</RequiredLabel><select required disabled={!cities.length} value={city} onChange={e => changeCity(e.target.value)}>
              <option value="">请选择</option>{choiceOptions(cities)}
            </select></label>
            <label>所属市注册局<Input readOnly value={registry?.fullName ?? ''} /></label>
          </div>
          {kind?.chooseProfit && <label><RequiredLabel>盈利属性</RequiredLabel><select required value={profit} onChange={e => setProfit(e.target.value)}>
            <option value="">请选择</option><option value="yes">营利</option><option value="no">非营利</option>
          </select></label>}
          {kind?.branch && <div className="registration-scope">
            <label><RequiredLabel>上级法人身份CID号</RequiredLabel><Input required value={parentCid} onChange={event => {
              ++lookups.current.parent;
              setParentCid(event.target.value);
              setParent(undefined);
            }} onBlur={event => lookupParent(event.target.value)}/></label>
            <label>上级法人名称<Input readOnly value={parent?.fullName ?? ''} /></label>
          </div>}
          <div className="registration-names">
            {[0, 2, 4, 1, 3, 5].map(index => (
              <label key={nameLabels[index]}><RequiredLabel>{nameLabels[index]}</RequiredLabel><Input required maxLength={128} value={names[index]} onChange={event => {
                const value = event.target.value;
                setNames(previous => {
                  const next: Names = [...previous];
                  next[index] = value;
                  return next;
                });
              }}/></label>
            ))}
          </div>
        </fieldset>
        <section className="registration-card" aria-labelledby="representative-title">
          <h2 id="representative-title">法定代表人</h2>
          <div className="registration-person registration-representative">
            <PersonFields role="法定代表人" read={api.representative} wallet={signer}
              disabled={busy || pending || !!prepared} onChange={(person, wallet = '') => {
                if (prepared) return;
                invalidate();
                setRepresentative(person);
                setSigner(wallet);
              }}/>
            <Button className="registration-request" disabled={!ready || !allApproved || busy || pending || !!prepared}
              onClick={() => void sign()}>生成签名请求</Button>
            {signature && <span className="registration-signed" role="status">已签名</span>}
            {prepared && !pending && !signature && <div className="registration-exchange">
              {renderSign(prepared.signRequest, setSignature)}
            </div>}
            {prepared && !pending && <Button onClick={editDraft}>返回修改</Button>}
          </div>
        </section>
        <section className="registration-card" aria-labelledby="administrators-title">
          <h2 id="administrators-title">系统管理员<Typography.Text className="registration-minimum" type="secondary">（每个机构至少添加{minimumAdministrators}名系统管理员）</Typography.Text></h2>
          <div className="registration-admins">
            {admins.map((admin, index) => (
              <article key={admin.id} className="registration-admin" aria-label="系统管理员">
                <header><h3>系统管理员</h3>{admin.id >= minimumAdministrators && <Button className="registration-remove" type="text"
                  aria-label="删除管理员" disabled={busy || pending || !!prepared}
                  onClick={() => { invalidate(); setAdmins(previous => previous.filter(row => row.id !== admin.id)); }}>×</Button>}</header>
                <div className="registration-person">
                  <PersonFields role="系统管理员" read={api.administrator} wallet={admin.wallet}
                    disabled={busy || pending || !!prepared} onChange={(person, wallet = '') => {
                      if (prepared) return;
                      invalidate();
                      setAdmins(previous => previous.map(row => row.id === admin.id ? { ...row, person, wallet } : row));
                    }}/>
                  <Button className="registration-request" disabled={!ready || busy || pending || !!prepared || !!approvals[admin.id]}
                    onClick={() => void sign(index)}>生成签名请求</Button>
                  {approvals[admin.id] && <span className="registration-signed" role="status">已签名</span>}
                  {approvalRequests[admin.id] && !approvals[admin.id] && <div className="registration-exchange">
                    {renderSign(approvalRequests[admin.id], response => void sign(index, response))}
                  </div>}
                </div>
              </article>
            ))}
          </div>
          <Button disabled={busy || pending || !!prepared} onClick={() => {
            invalidate();
            const id = nextAdmin.current++;
            setAdmins(previous => [...previous, { id, wallet: '' }]);
          }}>添加管理员</Button>
        </section>
        {pending && <span role="status">等待链上最终确认</span>}
        <div className="registration-footer"><Button type="primary" htmlType="submit"
          disabled={!signature || busy || pending}>提交注册</Button></div>
      </form>
    </section>
  );
}
