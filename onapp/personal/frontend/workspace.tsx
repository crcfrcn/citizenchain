import { Button, ConfigProvider } from 'antd';
import { useEffect, useState, type CSSProperties } from 'react';
import { cidTheme } from '@gmb/onstate-platform/controls/cardStyles';
import { AuthProvider, LoginView, useAuthContext } from '../../../onstate/platform/frontend/auth';
import type { PersonalAuth } from '../../../onstate/platform/frontend/auth';
import { WorkspaceTabs } from '../../../onstate/platform/frontend/workspace';
import { ApplicationCitizenPayPanel as CitizenPayPanel } from '../../../onstate/platform/frontend/modules';

import { request } from '../../../onstate/platform/frontend/http';

type PersonalAuthCheck = Omit<PersonalAuth, "accessToken"> & { familyName: string; givenName: string };

function checkPersonalAuth(auth: PersonalAuth, signal?: AbortSignal): Promise<PersonalAuthCheck> {
  return request('/api/personal/auth/check', { headers: { Authorization: `Bearer ${auth.accessToken}` }, signal });
}

function personalLogout(auth: PersonalAuth): Promise<void> {
  return request('/api/personal/auth/logout', { method: 'POST', headers: { Authorization: `Bearer ${auth.accessToken}` } });
}

type PayView = 'account' | 'receipts' | 'projects';

const personalTabs = [
  { key: 'receipts', title: '首页' },
  { key: 'account', title: '公民付' },
  { key: 'projects', title: '收款项目' },
] as const;

export function PersonalWorkspace({ auth }: { auth: PersonalAuth }) {
  const [{ active, visited }, setTabs] = useState({
    active: 'receipts' as PayView, visited: new Set<PayView>(['receipts']),
  });

  const select = (key: PayView) => {
    setTabs(current => ({
      active: key,
      visited: current.visited.has(key) ? current.visited : new Set([...current.visited, key]),
    }));
  };

  return <WorkspaceTabs label="个人工作台" tabs={personalTabs} active={active} onChange={select}>
    {view => visited.has(view) ? <CitizenPayPanel accessToken={auth.accessToken} personalView={view} /> : null}
  </WorkspaceTabs>;
}

function PersonalLogin() {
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

  if (!personalAuth) return <ConfigProvider theme={cidTheme}>
    <section className="onapp-scan-page onapp-personal-login" style={{
      '--personal-login-accent': cidTheme.token?.colorPrimary,
      fontFamily: cidTheme.token?.fontFamily,
    } as CSSProperties}>
      <header><h1>个人应用</h1></header>
      <LoginView onPersonalLogin={setPersonalAuth} />
    </section>
  </ConfigProvider>;
  return <>
    <h1>个人应用</h1>
    <header style={{ display: 'flex', justifyContent: 'flex-end', alignItems: 'center', gap: 12 }}>
      <span>个人</span><span>{header?.token === token ? header?.name : '匿名用户'}</span>
      <Button onClick={() => {
        void personalLogout(personalAuth).catch(() => {});
        setPersonalAuth(null);
      }}>退出</Button>
    </header>
    <PersonalWorkspace key={personalAuth.accessToken} auth={personalAuth} />
  </>;
}

export function PersonalApplication() {
  return <AuthProvider personalOnly><PersonalLogin /></AuthProvider>;
}
