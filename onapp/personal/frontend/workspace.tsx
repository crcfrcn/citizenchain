import { Alert, Button, ConfigProvider, Skeleton } from 'antd';
import { useEffect, useId, useState } from 'react';
import { AuthProvider, useAuthContext } from '../../../node/frontend/on/auth';
import type { PersonalAuth, PersonalIdentity } from '../../../node/frontend/on/auth';
import { LoginPage, LoginView } from '../../../node/frontend/on/login';
import { cidTheme, notice, PlatformBrand } from '../../../node/frontend/on/controls';
import type { CitizenPayLoader } from '../../src/frontend/main';

import { request } from '../../../node/frontend/on/http';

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

function PersonalLogin({ loadCitizenPay }: { loadCitizenPay: CitizenPayLoader }) {
  // 登录扫码期间预装载公开模块资源，登录后复用同一装载任务。
  useEffect(() => { void loadCitizenPay().catch(() => {}); }, [loadCitizenPay]);
  const { personalAuth, setPersonalAuth } = useAuthContext();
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

  if (!personalAuth) return <LoginPage brand={<PlatformBrand platform="链上应用平台" moduleName="个人应用" />}>
    <LoginView<never, PersonalIdentity> request={request} report={notice} onPersonalLogin={setPersonalAuth} />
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
