import React, { useEffect, useRef, useState } from 'react';
import type { FormEvent, ReactNode } from 'react';
import { Alert, Button, Input, Typography } from 'antd';
import { BackArrow } from '../../../node/frontend/on/controls';
import { CitizenSignaturePanel } from '../../../node/frontend/on/qr';
import { claimRegistrationSeat, registrationNamePrefix, RegistrationSignerFields, RegistrationSignButton, SearchSuffix, SigningDialog, WalletAddressInput } from '../../../node/frontend/on/signing';

type Choice = { code: string; label: string };
type Kind = Choice & { chooseProfit: boolean };
type Institution = { cid: string; fullName: string; recipient?: string; principal?: number; fee?: number };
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

type NameCheck = { status: 'checking' | 'available' | 'duplicate' | 'error'; message?: string };
const nameStatuses = {
  checking: { label: '搜索中', type: 'secondary' },
  available: { label: '商号可用', type: 'success' },
  duplicate: { label: '商号不可用', type: 'danger' },
  error: { label: '查询失败', type: 'danger' },
} as const;

export type Draft = {
  tradeName: string;
  tradeArea: string;
  institution: string;
  profitable?: boolean;
  province: string;
  city: string;
  representativeCid: string;
  signer: string;
  administrators: { cid: string; wallet: string }[];
};

export type SelfRegistrationApi = {
  checkTradeName(name: string, signal: AbortSignal): Promise<{ exists: boolean; root?: string }>;
  cities(province: string): Promise<Choice[]>;
  cityRegistry(province: string, city: string): Promise<Institution>;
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
  onFinalized(receipt: Receipt): void;
};

function displayName(person: Person): string {
  const { familyName, givenName } = person.name ?? {};
  return familyName && givenName ? familyName + givenName : '';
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

function PersonFields({ role, read, wallet, disabled, onChange, actions, titleId }: {
  role: '法定代表人' | '系统管理员';
  read(wallet: string): Promise<Person>;
  wallet: string;
  disabled: boolean;
  onChange(person: Person | undefined, wallet: string): boolean;
  actions: ReactNode;
  titleId?: string;
}) {
  const [person, setPerson] = useState<Person>();
  const [error, setError] = useState('');
  const change = useRef(onChange);
  const latestWallet = useRef(wallet);
  const scanVersion = useRef(0);
  const verifiedScan = useRef('');
  change.current = onChange;
  latestWallet.current = wallet;
  useEffect(() => {
    const query = wallet.trim();
    if (!query || verifiedScan.current === query) return;
    let current = true;
    const timer = setTimeout(() => void read(query).then(value => {
      if (!current || latestWallet.current !== wallet) return;
      if (!change.current(value, wallet)) {
        change.current(undefined, '');
        setError('该人员已占用本岗位的其他席位');
        return;
      }
      setPerson(value);
    }).catch(cause => {
      if (current) setError(errorMessage(cause));
    }), 250);
    return () => { current = false; clearTimeout(timer); };
  }, [wallet, read]);
  async function scan(address: string) {
    const version = ++scanVersion.current;
    setError('');
    try {
      const value = await read(address);
      if (version !== scanVersion.current) return;
      if (!change.current(value, address)) {
        setError('该人员已占用本岗位的其他席位');
        return;
      }
      verifiedScan.current = address;
      setPerson(value);
    } catch (cause) {
      if (version === scanVersion.current) setError(errorMessage(cause));
    }
  }
  useEffect(() => () => { ++scanVersion.current; }, [read, disabled]);

  return <>
    <RegistrationSignerFields role={role} actions={actions} titleId={titleId}
      wallet={<div className="registration-wallet"><RequiredLabel>签名钱包</RequiredLabel>
        <WalletAddressInput label={role + '签名钱包'} value={wallet} disabled={disabled} onScan={address => void scan(address)} onChange={address => {
          ++scanVersion.current;
          verifiedScan.current = '';
          latestWallet.current = address;
          setPerson(undefined);
          setError('');
          onChange(undefined, address);
        }}/>
      </div>}
      cid={<label><RequiredLabel>身份CID号</RequiredLabel>
        <Input readOnly aria-label={role + '身份CID号'} value={person?.cid ?? ''} />
      </label>}
      name={<label>姓名
        <Input readOnly disabled={disabled}
          aria-label={role + '姓名'} value={person ? displayName(person) : ''} />
      </label>} />
    {error && <div className="registration-error" role="alert">{error}</div>}
  </>;
}

// 自主注册的两类席位复用统一扫码面板，回执只由扫码交付。
function RegistrationSignature({title,request,onScan,onCancel}:{
  title:string; request:string; onScan:(response:string)=>void; onCancel:()=>void;
}) {
  const [error,setError]=useState('');
  return <SigningDialog open title={title} onCancel={onCancel}>
    <CitizenSignaturePanel qrValue={request} onDetected={onScan} onScannerError={setError}/>
    {error&&<Alert type="error" message={error}/>}
  </SigningDialog>;
}

export default function SelfRegistration({ moduleId, api, kinds, provinces, minimumAdministrators, onFinalized }: Props) {
  const storageKey = 'onapp:registration:' + moduleId;
  const [activeId, setActiveId] = useState(() => {
    try { return sessionStorage.getItem(storageKey) || ''; } catch { return ''; }
  });
  const [prepared, setPrepared] = useState<Prepared>();
  const [pending, setPending] = useState(Boolean(activeId));
  const [receipt, setReceipt] = useState<Receipt>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [nameCheck, setNameCheck] = useState<NameCheck>();
  const nameRequest = useRef<AbortController | undefined>(undefined);
  const [tradeName, setTradeName] = useState('');
  const [tradeArea, setTradeArea] = useState('provinceCity');
  const [openSign, setOpenSign] = useState<'representative' | number>();
  const [institution, setInstitution] = useState('');
  const [profit, setProfit] = useState('');
  const [province, setProvince] = useState('');
  const [cities, setCities] = useState<Choice[]>([]);
  const [city, setCity] = useState('');
  const [registry, setRegistry] = useState<Institution>();


  const [representative, setRepresentative] = useState<Person>();
  const [signer, setSigner] = useState('');
  const [admins, setAdmins] = useState<Admin[]>(() =>
    Array.from({ length: minimumAdministrators }, (_, id) => ({ id, wallet: '' })));
  const nextAdmin = useRef(minimumAdministrators);
  const occupiedSeats = useRef(new Map<string, { role: string; cid: string }>());
  const [expiry, setExpiry] = useState<number>();
  const [approvalRequests, setApprovalRequests] = useState<Record<number, string>>({});
  const [approvals, setApprovals] = useState<Record<number, string>>({});
  const [signature, setSignature] = useState('');
  const signing = useRef(false);
  const draftRevision = useRef(0);
  const lookups = useRef({ province: 0, city: 0 });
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
    setInstitution(value);
    setProfit('');
    setError('');
  }

  useEffect(() => () => nameRequest.current?.abort(), []);

  async function checkTradeName() {
    nameRequest.current?.abort();
    const name = tradeName.trim();
    if (!name) return;
    const request = new AbortController();
    nameRequest.current = request;
    setNameCheck({ status: 'checking' });
    try {
      const { exists, root } = await api.checkTradeName(name, request.signal);
      if (!request.signal.aborted) setNameCheck({ status: exists ? 'duplicate' : 'available', message: root });
    } catch (cause) {
      if (!request.signal.aborted) {
        const message = errorMessage(cause);
        setNameCheck({ status: 'error', message: message === '当前链上版本尚不支持商号查询'
          ? message : '商号查询失败，请稍后重试' });
      }
    }
  }
  const provinceLabel = provinces.find(option => option.code === province)?.label ?? '';
  const cityLabel = cities.find(option => option.code === city)?.label ?? '';
  const areaLabel = registrationNamePrefix(tradeArea, provinceLabel, cityLabel);
  const availableName = nameCheck?.status === 'available';
  const duplicateName = nameCheck?.status === 'duplicate';
  const checkingName = nameCheck?.status === 'checking';
  const nameStatus = nameCheck && nameStatuses[nameCheck.status];
  const ready = Boolean(kind && registry && representative && signer &&
    (!kind.chooseProfit || profit) &&
    !duplicateName && !checkingName && tradeName.trim() && admins.length >= minimumAdministrators && admins.every(admin => admin.person && admin.wallet));
  const distinct = new Set(admins.map(admin => admin.person?.cid)).size === admins.length;
  const allApproved = admins.every(admin => !!approvals[admin.id]);

  function invalidate() {
    ++draftRevision.current;
    setExpiry(undefined);
    setApprovalRequests({});
    setOpenSign(undefined);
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
      setOpenSign(undefined);
      setApprovals({});
      setError('登记签名已过期，请重新生成签名请求。');
    }, Math.max(0, expiry * 1000 - Date.now()));
    return () => clearTimeout(timer);
  }, [expiry, pending, prepared]);

  function draft(): Draft | undefined {
    if (!ready || !kind || !representative) return;
    if (!distinct) {
      setError('该人员已占用本岗位的其他席位');
      return;
    }
    return {
      tradeName: tradeName.trim(), tradeArea, institution, profitable: kind.chooseProfit ? profit === 'yes' : undefined,
      province, city,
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
        if (draftRevision.current === revision) {
          setPrepared(result);
          setOpenSign('representative');
        }
      } else {
        const id = admins[index].id;
        const result = await api.approval({ draft: current, index, expiresAt: expiry, response });
        if (draftRevision.current !== revision) return;
        if (result.state === 'ready') {
          setExpiry(result.expiresAt);
          setApprovalRequests(previous => ({ ...previous, [id]: result.signRequest }));
          setOpenSign(id);
        } else if (response) {
          setApprovals(previous => ({ ...previous, [id]: response }));
          setOpenSign(undefined);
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
          <div className="registration-names">
            <label><span><RequiredLabel>商号</RequiredLabel>
              <Typography.Text role="status" type={nameStatus?.type ?? 'secondary'} style={{ marginInlineStart: 8 }}>
                {nameStatus?.label ?? '请搜索'}
              </Typography.Text>
            </span>
              <Input aria-label="商号" maxLength={96} value={tradeName} status={duplicateName ? 'error' : undefined}
                onChange={event => {
                  nameRequest.current?.abort();
                  setNameCheck(undefined);
                  setTradeName(event.target.value);
                }}
                suffix={<SearchSuffix label="查询商号" loading={checkingName} onSearch={() => void checkTradeName()} />} />
              {duplicateName && <Typography.Text type="danger">该商号受注册商号保护{nameCheck?.message && `（${nameCheck.message}）`}，请由注册局按注册商号办理</Typography.Text>}
              {nameCheck?.status === 'error' && <Typography.Text type="danger">{nameCheck.message}</Typography.Text>}
            </label>
            <label>机构名称抬头<select value={tradeArea} disabled={!availableName} onChange={event => setTradeArea(event.target.value)}>
              <option value="provinceCity">{provinceLabel + cityLabel || '省＋市'}</option>
              <option value="none">无行政区</option>
              <option value="province">{provinceLabel || '省'}</option>
              <option value="city">{cityLabel || '市'}</option>
            </select></label>
            <label>机构全称<Input readOnly value={tradeName.trim() && kind && province && city ? areaLabel + tradeName.trim() + kind.label : ''} /></label>
          </div>
        </fieldset>
        <section className="registration-card" aria-labelledby="representative-title">
          <PersonFields role="法定代表人" titleId="representative-title" read={api.representative} wallet={signer}
            disabled={busy || pending || !!prepared} onChange={(person, wallet = '') => {
              if (prepared || !claimRegistrationSeat(occupiedSeats.current, 'representative', '法定代表人', person?.cid)) return false;
              invalidate();
              setRepresentative(person);
              setSigner(wallet);
              return true;
            }} actions={<>
              <RegistrationSignButton disabled={!ready || !allApproved || busy || pending || !!signature}
                onClick={() => prepared ? setOpenSign('representative') : void sign()} />
              {signature && <span className="registration-signed" role="status">已签名</span>}
              {prepared && !pending && <Button icon={<BackArrow />} onClick={editDraft}>返回修改</Button>}
            </>}/>
        </section>
        <section className="registration-card" aria-labelledby="administrators-title">
          <h2 id="administrators-title">系统管理员<Typography.Text className="registration-minimum" type="secondary">（每个机构至少添加{minimumAdministrators}名系统管理员）</Typography.Text></h2>
          <div className="registration-admins">
            {admins.map((admin, index) => (
              <article key={admin.id} className="registration-admin" aria-label="系统管理员">
                <PersonFields role="系统管理员" read={api.administrator} wallet={admin.wallet}
                  disabled={busy || pending || !!prepared} onChange={(person, wallet = '') => {
                    if (prepared || !claimRegistrationSeat(occupiedSeats.current, String(admin.id), '系统管理员', person?.cid)) return false;
                    invalidate();
                    setAdmins(previous => previous.map(row => row.id === admin.id ? { ...row, person, wallet } : row));
                    return true;
                  }} actions={<>
                    <RegistrationSignButton disabled={!ready || busy || pending || !!prepared || !!approvals[admin.id]}
                      onClick={() => approvalRequests[admin.id] ? setOpenSign(admin.id) : void sign(index)} />
                    {approvals[admin.id] && <span className="registration-signed" role="status">已签名</span>}
                    {admin.id >= minimumAdministrators && <Button type="text" danger aria-label="删除管理员"
                      disabled={busy || pending || !!prepared}
                      onClick={() => { occupiedSeats.current.delete(String(admin.id)); invalidate(); setAdmins(previous => previous.filter(row => row.id !== admin.id)); }}>删除</Button>}
                  </>}/>
              </article>
            ))}
          </div>
          <Button disabled={busy || pending || !!prepared || admins.length >= 20} onClick={() => {
            invalidate();
            const id = nextAdmin.current++;
            setAdmins(previous => [...previous, { id, wallet: '' }]);
          }}>添加管理员</Button>
        </section>
        {openSign === 'representative' && prepared && !pending && <RegistrationSignature
          key={prepared.signRequest} title="法定代表人登记签名" request={prepared.signRequest}
          onCancel={() => setOpenSign(undefined)}
          onScan={response => { setSignature(response); setOpenSign(undefined); }}/>}
        {typeof openSign === 'number' && approvalRequests[openSign] && <RegistrationSignature
          key={approvalRequests[openSign]} title="系统管理员登记确认" request={approvalRequests[openSign]}
          onCancel={() => setOpenSign(undefined)}
          onScan={response => void sign(admins.findIndex(admin => admin.id === openSign), response)}/>}
        {registry?.principal !== undefined && registry.fee !== undefined && <Typography.Paragraph>
          收款注册局：{registry.fullName} · 公民付账户：{registry.recipient}<br />
          注册费 {(registry.principal / 100).toFixed(2)} 元，手续费 {(registry.fee / 100).toFixed(2)} 元，
          法定代表人钱包合计支付 {((registry.principal + registry.fee) / 100).toFixed(2)} 元
        </Typography.Paragraph>}
        {pending && <span role="status">等待链上最终确认</span>}
        <div className="registration-footer"><Button type="primary" htmlType="submit"
          disabled={!signature || busy || pending}>提交注册</Button></div>
      </form>
    </section>
  );
}
