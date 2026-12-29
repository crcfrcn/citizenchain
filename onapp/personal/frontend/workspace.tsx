import { Alert, Button, ConfigProvider, Modal, Radio, Skeleton, Space, theme } from 'antd';
import { useEffect, useId, useRef, useState } from 'react';
import { AuthProvider, useAuthContext } from '../../../node/frontend/on/auth';
import type { PersonalAuth, PersonalIdentity } from '../../../node/frontend/on/auth';
import { LoginPage, LoginView } from '../../../node/frontend/on/login';
import { cidTheme, notice, PlatformBrand } from '../../../node/frontend/on/controls';
import type { CitizenPayLoader } from '../../src/frontend/main';

import { ApiError, request } from '../../../node/frontend/on/http';
import { decodeCc58 } from '../../../node/frontend/on/codes';
import { RegistrationSignButton, useChainSign, WalletAddressInput } from '../../../node/frontend/on/signing';

type PersonalAuthCheck = Omit<PersonalAuth, "accessToken"> & { familyName: string; givenName: string };

function checkPersonalAuth(auth: PersonalAuth, signal?: AbortSignal): Promise<PersonalAuthCheck> {
  return request('/api/onapp/personal/auth/check', { headers: { Authorization: `Bearer ${auth.accessToken}` }, signal });
}

function personalLogout(auth: PersonalAuth): Promise<void> {
  return request('/api/onapp/personal/auth/logout', { method: 'POST', headers: { Authorization: `Bearer ${auth.accessToken}` } });
}

type PayView = 'account' | 'receipts';

const personalTabs = [
  { key: 'receipts', title: '首页' },
  { key: 'account', title: '公民付' },
] as const;

export function PersonalWorkspace({ auth, loadCitizenPay }: { auth: PersonalAuth; loadCitizenPay: CitizenPayLoader }) {
  const [{ active, visited }, setTabs] = useState({
    active: 'receipts' as PayView, visited: new Set<PayView>(['receipts']),
  });
  const [attempt, setAttempt] = useState(0);
  const [content, setContent] = useState<{
    panel?: Awaited<ReturnType<CitizenPayLoader>>;
    failed?: boolean;
  }>({});
  useEffect(() => {
    let current = true;
    void loadCitizenPay(attempt > 0).then(panel => {
      if (current) setContent({ panel });
    }).catch(error => {
      if (current) {
        console.error('装载个人公民付失败', error);
        setContent({ failed: true });
      }
    });
    return () => { current = false; };
  }, [attempt, loadCitizenPay]);
  const Panel = content.panel;

  const select = (key: PayView) => {
    setTabs(current => ({
      active: key,
      visited: current.visited.has(key) ? current.visited : new Set([...current.visited, key]),
    }));
  };

  const id = useId();
  return (
    <div style={{ height: '100%', display: 'flex', flexDirection: 'column', minHeight: 0 }}>
      <div role="tablist" aria-label="个人工作台" style={{
        display: 'flex', gap: 6, marginBottom: 20, padding: '8px 12px',
        background: 'rgba(255,255,255,0.08)', backdropFilter: 'blur(12px)',
        borderRadius: 14, border: '1px solid rgba(255,255,255,0.1)',
        width: 'fit-content', flexWrap: 'wrap', flexShrink: 0,
      }}>
        {personalTabs.map((tab, index) => {
          const selected = active === tab.key;
          return <button
            key={tab.key}
            id={id + '-' + tab.key}
            type="button"
            role="tab"
            aria-selected={selected}
            aria-controls={id + '-panel-' + tab.key}
            tabIndex={selected ? 0 : -1}
            onClick={() => select(tab.key)}
            onKeyDown={event => {
              let next: number;
              switch (event.key) {
                case 'ArrowLeft': next = (index + personalTabs.length - 1) % personalTabs.length; break;
                case 'ArrowRight': next = (index + 1) % personalTabs.length; break;
                case 'Home': next = 0; break;
                case 'End': next = personalTabs.length - 1; break;
                default: return;
              }
              event.preventDefault();
              const target = personalTabs[next];
              event.currentTarget.ownerDocument.getElementById(id + '-' + target.key)?.focus();
              select(target.key);
            }}
            style={{
              padding: '8px 20px', borderRadius: 10, border: 'none', cursor: 'pointer',
              fontSize: 14, fontWeight: 500, transition: 'all 0.2s ease',
              background: selected ? 'linear-gradient(135deg, #0d9488, #0f766e)' : 'transparent',
              color: selected ? '#fff' : 'rgba(255,255,255,0.7)',
              boxShadow: selected ? '0 2px 8px rgba(13,148,136,0.35)' : undefined,
            }}
          >{tab.title}</button>;
        })}
      </div>
      {personalTabs.map(tab => <div key={tab.key} id={id + '-panel-' + tab.key} role="tabpanel"
        data-workspace-panel style={{ flex: 1, minHeight: 0, minWidth: 0, overflow: 'auto' }}
        aria-labelledby={id + '-' + tab.key} aria-hidden={tab.key !== active} hidden={tab.key !== active}>
        {Panel && visited.has(tab.key) && <Panel accessToken={auth.accessToken} personalView={tab.key} />}
        {!Panel && tab.key === active && (content.failed
          ? <Alert type="error" showIcon message="公民付暂不可用" action={<Button size="small" onClick={() => {
            setContent({});
            setAttempt(value => value + 1);
          }}>重试</Button>} />
          : <div role="status" aria-label="正在加载公民付"><Skeleton active paragraph={{ rows: 4 }} /></div>)}
      </div>)}
    </div>
  );
}

type RegistrationKind = 'NATP' | 'CTZN';
type Wallets = [string, string, string];
type RegistrationDraft = { id: string; kind: RegistrationKind; cid: string; wallets: Wallets; expiresAt: number };
type RegistrationSign = { requestId: string; signRequest: string };
type PreparedRegistration = { draft: RegistrationDraft; backups: [RegistrationSign, RegistrationSign] };
type MainRegistration = { nonce: number; signingHash: string; requestId: string };
type RegistrationResult = { state: 'pending' } | { state: 'failed'; message: string } | { state: 'finalized'; cid: string };
const walletLabels = ['主账户', '副账户 1', '副账户 2'] as const;
const registrationPath = '/api/onapp/personal/registration';
const registrationKey = 'personal-registration';

function registerRequest<T>(path: string, data: unknown, signal: AbortSignal) {
  return request<T>(`${registrationPath}/${path}`, {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(data), signal,
  });
}

function storedRegistration(id?: string | null) {
  try {
    if (id === null) sessionStorage.removeItem(registrationKey);
    else if (id !== undefined) sessionStorage.setItem(registrationKey, id);
    else return sessionStorage.getItem(registrationKey);
  } catch {
    // 浏览器禁用会话存储时，当前页面仍可按请求号查回。
  }
  return null;
}

function PersonalRegistration({ onClose }: { onClose(): void }) {
  const { token } = theme.useToken();
  const [kind, setKind] = useState<RegistrationKind>();
  const [wallets, setWallets] = useState<Wallets>(['', '', '']);
  const [prepared, setPrepared] = useState<PreparedRegistration>();
  const [backups, setBackups] = useState<[string?, string?]>([]);
  const [main, setMain] = useState<{ material: MainRegistration; response: string }>();
  const [busy, setBusy] = useState(false);
  const active = useRef<AbortController | null>(null);
  const [message, setMessage] = useState('');
  const [pending, setPending] = useState(() => storedRegistration());
  const [cid, setCid] = useState('');
  const { signChain, chainSignModal } = useChainSign('公民钱包签名');

  useEffect(() => () => active.current?.abort(), []);
  useEffect(() => {
    if (!pending) return;
    const controller = new AbortController();
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        const result = await request<RegistrationResult>(`${registrationPath}/status/${encodeURIComponent(pending)}`, { signal: controller.signal });
        if (controller.signal.aborted) return;
        if (result.state === 'pending') {
          timer = setTimeout(poll, 2500);
          return;
        }
        storedRegistration(null);
        setPending(null);
        setPrepared(undefined);
        setBackups([]);
        setMain(undefined);
        if (result.state === 'finalized') {
          setMessage('');
          setCid(result.cid);
        } else setMessage(result.message);
      } catch (error) {
        if (controller.signal.aborted) return;
        if (error instanceof ApiError && error.status === 404 && error.errorCode === 'registration_not_found') {
          storedRegistration(null);
          setPending(null);
          setMessage('未找到提交记录，请重新确认');
        } else if (error instanceof ApiError && (error.status === 401 || error.status === 403)) {
          setMessage(error.message);
        } else timer = setTimeout(poll, 3000);
      }
    };
    timer = setTimeout(poll, 1500);
    return () => { controller.abort(); clearTimeout(timer); };
  }, [pending]);

  const reset = () => {
    active.current?.abort();
    setPrepared(undefined);
    setBackups([]);
    setMain(undefined);
    setMessage('');
  };
  const perform = async (operation: (signal: AbortSignal) => Promise<void>) => {
    if (active.current) return;
    const controller = new AbortController();
    active.current = controller;
    setBusy(true);
    setMessage('');
    try {
      await operation(controller.signal);
    } catch (error) {
      if (!controller.signal.aborted) {
        if (error instanceof ApiError && error.errorCode === 'signature_expired') reset();
        setMessage(error instanceof Error ? error.message : '注册请求失败');
      }
    } finally {
      active.current = null;
      setBusy(false);
    }
  };

  const scan = (index: number) => perform(async signal => {
    if (!kind) throw new Error('请选择居民或公民');
    if (prepared && prepared.draft.expiresAt * 1000 <= Date.now()) {
      reset();
      setMessage('签名已过期，请重新签名');
      return;
    }
    const accounts = wallets.map((wallet, slot) => {
      if (!wallet.trim()) throw new Error(`请输入${walletLabels[slot]}地址`);
      try { return decodeCc58(wallet.trim()); }
      catch { throw new Error(`${walletLabels[slot]} 地址无效`); }
    }) as Wallets;
    for (let slot = 0; slot < accounts.length; slot++) {
      const first = accounts.indexOf(accounts[slot]);
      if (first < slot) throw new Error(`${walletLabels[first]}与${walletLabels[slot]}地址相同`);
    }
    const current = prepared ?? await registerRequest<PreparedRegistration>('prepare', { kind, wallets: accounts }, signal);
    if (signal.aborted) return;
    setPrepared(current);
    const sign = async (item: RegistrationSign) => {
      const signed = await signChain(item.requestId, item.signRequest, {
        signal, expectedAccountId: accounts[index], expiresAt: current.draft.expiresAt, captureResponse: true,
        expectedAccountLabel: walletLabels[index],
        title: `${walletLabels[index]}签名`, qrHint: `使用${walletLabels[index]}钱包扫码签名`,
      });
      return signed.response!;
    };
    if (index === 0) {
      if (!backups[0] || !backups[1]) return;
      const input = { draft: current.draft, backups: [backups[0], backups[1]] };
      const { sign: item, ...material } = await registerRequest<MainRegistration & { sign: RegistrationSign }>('main', input, signal);
      const response = await sign(item);
      await registerRequest('review', { ...input, material, response }, signal);
      if (!signal.aborted) setMain({ material, response });
    } else {
      const slot = index === 1 ? 0 : 1;
      const response = await sign(current.backups[slot]);
      await registerRequest('approve', { draft: current.draft, slot, response }, signal);
      if (!signal.aborted) setBackups(previous => slot === 0 ? [response, previous[1]] : [previous[0], response]);
    }
  });

  const submit = () => perform(async signal => {
    if (!prepared || !main || !backups[0] || !backups[1]) return;
    const id = prepared.draft.id;
    storedRegistration(id);
    try {
      const result = await registerRequest<RegistrationResult>('submit', {
        draft: prepared.draft, backups, material: main.material, response: main.response,
      }, signal);
      if (signal.aborted) return;
      if (result.state === 'pending') setPending(id);
      else {
        storedRegistration(null);
        if (result.state === 'finalized') setCid(result.cid);
        else { reset(); setMessage(result.message); }
      }
    } catch (error) {
      if (signal.aborted) return;
      if (error instanceof ApiError && error.errorCode) {
        storedRegistration(null);
        if (error.errorCode === 'nonce_changed' || error.errorCode === 'runtime_changed') setMain(undefined);
        throw error;
      }
      setPending(id);
    }
  });

  return <>
    <Modal open centered width={580} title="链上居民/公民注册" onCancel={onClose}
      styles={{
        header: { textAlign: 'center', borderBottom: `1px solid ${token.colorBorderSecondary}`, paddingBottom: 12, marginBottom: 16 },
        footer: { textAlign: 'center' },
      }}
      footer={cid ? null : <Button type="primary" onClick={() => void submit()} disabled={!main || !!pending} loading={busy}>确认注册</Button>}>
      {cid ? <Alert type="success" message="注册成功" description={cid} /> : <Space direction="vertical" size={16} style={{ display: 'flex' }}>
        <div style={{ display: 'grid', gap: 8 }}>
          <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'baseline', gap: '0 8px' }}>
            <span>身份类型</span>
            <span style={{ color: token.colorTextTertiary, fontSize: token.fontSizeSM }}>（居民不可升级为投票/竞选公民）</span>
          </div>
          <Radio.Group aria-label="身份类型" value={kind} disabled={busy || !!pending} onChange={event => {
            reset(); setKind(event.target.value);
          }} options={[{ label: '居民', value: 'NATP' }, { label: '公民', value: 'CTZN' }]} />
        </div>
        {walletLabels.map((label, index) => {
          const signed = index === 0 ? !!main : !!backups[index - 1];
          const locked = index === 0 && (!backups[0] || !backups[1]);
          return <div key={label}>
            <div style={{ display: 'flex', justifyContent: 'space-between' }}><span>{index === 0 ? label : '副账户'}</span>
              {signed ? <span>已签名</span> : <RegistrationSignButton disabled={busy || !!pending || locked} onClick={() => void scan(index)} />}
            </div>
            <WalletAddressInput label={label} value={wallets[index]} disabled={busy || !!pending} onChange={value => {
              reset(); setWallets(previous => previous.map((wallet, slot) => slot === index ? value : wallet) as Wallets);
            }} />
          </div>;
        })}
        {message && <Alert type="error" message={message} />}
        {pending && <Alert type="info" message="提交结果待确认" />}
      </Space>}
    </Modal>
    {chainSignModal}
  </>;
}

function PersonalLogin({ loadCitizenPay }: { loadCitizenPay: CitizenPayLoader }) {
  // 登录扫码期间预装载公开模块资源，登录后复用同一装载任务。
  useEffect(() => { void loadCitizenPay().catch(() => {}); }, [loadCitizenPay]);
  const { personalAuth, setPersonalAuth } = useAuthContext();
  const [registering, setRegistering] = useState(false);
  const [header, setHeader] = useState<{ token: string; name: string }>();
  const token = personalAuth?.accessToken;

  useEffect(() => {
    if (!personalAuth) return;
    const controller = new AbortController();
    void checkPersonalAuth(personalAuth, controller.signal).then(profile => {
      if (controller.signal.aborted) return;
      const family = profile.familyName.trim();
      const given = profile.givenName.trim();
      setHeader({ token: personalAuth.accessToken, name: family && given ? family + given : '匿名用户' });
    }).catch(() => {});
    return () => controller.abort();
  }, [personalAuth]);

  if (!personalAuth) return <LoginPage brand={<PlatformBrand platform="链上应用平台" moduleName="个人应用" />}
    actions={<button type="button" className="citizen-login-register" onClick={() => setRegistering(true)}>注册</button>}>
    <LoginView<never, PersonalIdentity> request={request} report={notice} onPersonalLogin={setPersonalAuth} />
    {registering && <PersonalRegistration onClose={() => setRegistering(false)} />}
  </LoginPage>;
  return <ConfigProvider theme={cidTheme}><section className="onapp-personal-workspace" style={{
    boxSizing: 'border-box', height: '100dvh', display: 'flex', flexDirection: 'column',
    overflow: 'hidden', background: 'linear-gradient(145deg, #0f172a, #134e4a 42%, #0f766e)',
    fontFamily: cidTheme.token?.fontFamily,
  }}>
    <header style={{
      display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap',
      boxSizing: 'border-box', minHeight: 72, gap: 12, padding: '6px clamp(12px, 4vw, 32px)', color: 'white', background: 'rgba(13,148,136,0.7)',
    }}>
      <PlatformBrand platform="链上应用平台" moduleName="个人应用" />
      <div className="citizen-platform-header-actions">
        <span style={{
          display: 'inline-flex', alignItems: 'center', gap: 8,
          fontSize: 14, fontWeight: 500, padding: '6px 16px',
          background: 'rgba(255,255,255,0.12)', border: '1px solid rgba(255,255,255,0.15)', borderRadius: 8,
        }}>
          <span>个人</span><span aria-hidden="true">·</span><span>{header?.token === token ? header?.name : '匿名用户'}</span>
        </span>
        <Button size="small" danger style={{
          background: 'rgba(255,255,255,0.1)', borderColor: 'rgba(255,255,255,0.25)',
          color: '#fca5a5', fontWeight: 500, borderRadius: 8,
        }} onClick={() => {
          void personalLogout(personalAuth).catch(() => {});
          setPersonalAuth(null);
        }}>退出</Button>
      </div>
    </header>
    <div style={{ padding: 'clamp(12px, 2vw, 24px)', flex: 1, minHeight: 0, minWidth: 0 }}>
      <PersonalWorkspace key={personalAuth.accessToken} auth={personalAuth} loadCitizenPay={loadCitizenPay} />
    </div>
  </section></ConfigProvider>;
}

export function PersonalApplication({ loadCitizenPay }: { loadCitizenPay: CitizenPayLoader }) {
  return <AuthProvider personalOnly><PersonalLogin loadCitizenPay={loadCitizenPay} /></AuthProvider>;
}
