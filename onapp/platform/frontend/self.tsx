import React, { useEffect, useRef, useState } from 'react';
import type { FormEvent, ReactNode } from 'react';
import { Alert, Button, Input, Space } from 'antd';

type Choice = { code: string; label: string };
type Kind = Choice & { branch: boolean; chooseProfit: boolean };
type Institution = { cid: string; fullName: string };
type Person = { cid: string; name: { familyName: string; givenName: string } | null; wallets: string[] };
type Prepared = { requestId: string; signRequest: string };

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
  administrators: string[];
};

export type SelfRegistrationApi = {
  cities(province: string): Promise<Choice[]>;
  cityRegistry(province: string, city: string): Promise<Institution>;
  parent(cid: string): Promise<Institution>;
  representative(cid: string): Promise<Person>;
  administrator(cid: string): Promise<Person>;
  prepare(draft: Draft): Promise<Prepared>;
  submit(requestId: string, signature: string): Promise<Status>;
  status(requestId: string): Promise<Status>;
};

type Props = {
  moduleId: string;
  api: SelfRegistrationApi;
  kinds: Kind[];
  provinces: Choice[];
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

export default function SelfRegistration({ moduleId, api, kinds, provinces, renderSign, onFinalized }: Props) {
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
  const [representativeCid, setRepresentativeCid] = useState('');
  const [representative, setRepresentative] = useState<Person>();
  const [signer, setSigner] = useState('');
  const [adminCid, setAdminCid] = useState('');
  const [admins, setAdmins] = useState<Person[]>([]);
  const lookups = useRef({ province: 0, city: 0, parent: 0, representative: 0, administrator: 0 });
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

  async function prepare(event: FormEvent) {
    event.preventDefault();
    if (!kind || !registry || !representative || !signer || (kind.branch && !parent) || busy) return;
    setBusy(true);
    setError('');
    try {
      setPrepared(await api.prepare({
        names,
        institution,
        profitable: kind.chooseProfit ? profit === 'yes' : undefined,
        province,
        city,
        parentCid: kind.branch ? parent?.cid : undefined,
        representativeCid: representative.cid,
        signer,
        administrators: admins.map(admin => admin.cid),
      }));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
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
    setError('');
  }

  if (receipt) return <div role="status">机构 CID <output>{receipt.institutionCid}</output></div>;

  return (
    <section aria-label="机构自主注册">
      {error && <Alert type="error" message={error} />}
      <form onSubmit={event => void prepare(event)}>
        <fieldset disabled={busy || pending || !!prepared}>
          <Space direction="vertical">
            <label>机构类型 <select required value={institution} onChange={e => changeKind(e.target.value)}>
              <option value="" />{choiceOptions(kinds)}
            </select></label>
            {kind?.chooseProfit && <label>盈利属性 <select required value={profit} onChange={e => setProfit(e.target.value)}>
              <option value="" /><option value="yes">营利</option><option value="no">非营利</option>
            </select></label>}
            {nameLabels.map((label, index) => (
              <label key={label}>{label}<Input required maxLength={128} value={names[index]} onChange={event => {
                const value = event.target.value;
                setNames(previous => {
                  const next: Names = [...previous];
                  next[index] = value;
                  return next;
                });
              }} /></label>
            ))}
            <label>所在省 <select required value={province} onChange={e => changeProvince(e.target.value)}>
              <option value="" />{choiceOptions(provinces)}
            </select></label>
            <label>所在市 <select required disabled={!cities.length} value={city} onChange={e => changeCity(e.target.value)}>
              <option value="" />{choiceOptions(cities)}
            </select></label>
            <label>所属市注册局<Input readOnly value={registry?.fullName ?? ''} /></label>
            {kind?.branch && <>
              <label>上级法人 CID<Input required value={parentCid} onChange={event => {
                ++lookups.current.parent;
                setParentCid(event.target.value);
                setParent(undefined);
              }} onBlur={event => lookupParent(event.target.value)} onPressEnter={event => {
                event.preventDefault();
                lookupParent(event.currentTarget.value);
              }} /></label>
              <label>上级法人名称<Input readOnly value={parent?.fullName ?? ''} /></label>
            </>}
            <label>法定代表人 CID<Input required value={representativeCid} onChange={event => {
              ++lookups.current.representative;
              setRepresentativeCid(event.target.value);
              setRepresentative(undefined);
              setSigner('');
            }} /></label>
            <Button disabled={!representativeCid.trim()} onClick={() => void lookup('representative',
              () => api.representative(representativeCid.trim()), value => {
                setRepresentative(value);
                setSigner(value.wallets[0] ?? '');
              })}>查询法定代表人</Button>
            <label>法定代表人姓名<Input readOnly value={representative ? displayName(representative) : ''} /></label>
            {representative && <label>签名钱包 <select required value={signer} onChange={e => setSigner(e.target.value)}>
              {representative.wallets.map(wallet => <option key={wallet} value={wallet}>{wallet}</option>)}
            </select></label>}
            <label>首任系统管理员 CID<Input value={adminCid} onChange={event => {
              ++lookups.current.administrator;
              setAdminCid(event.target.value);
            }} /></label>
            <Button disabled={!adminCid.trim()} onClick={() => void lookup('administrator',
              () => api.administrator(adminCid.trim()), value => {
                if (admins.some(admin => admin.cid === value.cid)) {
                  setError('系统管理员 CID 重复');
                  return;
                }
                setAdmins(previous => [...previous, value]);
                setAdminCid('');
              })}>添加管理员</Button>
            {admins.length > 0 && <ul>{admins.map(admin => <li key={admin.cid}>
              {displayName(admin) || '管理员'} {admin.cid}{' '}
              <Button aria-label={`移除 ${admin.cid}`} onClick={() => setAdmins(previous => previous.filter(person => person.cid !== admin.cid))}>移除</Button>
            </li>)}</ul>}
            <Button type="primary" htmlType="submit" loading={busy}
              disabled={!kind || !registry || !representative || !signer || (kind.branch && !parent) || (kind.chooseProfit && !profit)}>
              生成签名请求
            </Button>
          </Space>
        </fieldset>
      </form>
      {prepared && !pending && <>
        {renderSign(prepared.signRequest, response => void submit(response))}
        <Button onClick={editDraft}>返回修改</Button>
      </>}
      {pending && <span role="status">等待链上最终确认</span>}
    </section>
  );
}
