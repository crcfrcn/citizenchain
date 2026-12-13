// 验证模块同源装载、版本隔离、失败清理和会话工作台映射。 / Verify module same-source loading, version isolation, failure cleaning and session workbench mapping.

import { describe, expect, it, vi } from 'vitest';

describe('当前会话的密钥状态与工作台首屏', () => {
  const browserTest = process.env.ONCHINA_TEST_DOM ? it : it.skip;
  async function browser() {
    vi.resetModules();
    const { createRequire } = await import('node:module');
    const { isAbsolute } = await import('node:path');
    if (!isAbsolute(process.env.ONCHINA_TEST_DOM!)) throw new Error('DOM测试运行库必须是显式绝对路径');
    const { JSDOM } = createRequire(import.meta.url)(process.env.ONCHINA_TEST_DOM!);
    const dom = new JSDOM('<div id="root"></div>', { url: 'https://onchina.example.invalid/' });
    for (const name of ['window', 'document', 'navigator', 'sessionStorage', 'HTMLElement', 'Element', 'ShadowRoot', 'SVGElement', 'getComputedStyle']) {
      vi.stubGlobal(name, dom.window[name]);
    }
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    vi.doMock('./controls', async original => ({ ...await original<typeof import('./controls')>(), notice: { success: vi.fn(), error: vi.fn(), warning: vi.fn() } }));
    const React = await import('react');
    const { createRoot } = await import('react-dom/client');
    const root = createRoot(document.getElementById('root')!);
    const auth = { walletEpoch:'1',personCid:'fixture-person',roleCodes:['REGISTRAR'],scopeProvinceNames:['贵州省'], setupRequired: false, accessToken: 'fixture-session', accountId: 'fixture-account', institutionCidNumber: 'fixture-institution',
      institutionCode: 'FRG', familyName: '测', givenName: '试', workspace: { workspace_kind: 'registry' } } as import('./auth').AdminAuth;
    return { React, root, auth, dispose: async () => {
      await React.act(async () => root.unmount());
      dom.window.close();
      vi.doUnmock('./controls');
      vi.doUnmock('./auth');
      vi.unstubAllGlobals();
    } };
  }
  const response = (registered: boolean) => new Response(JSON.stringify({ code: 0, data: { registered } }));

  browserTest('登录快照无需密钥请求；换会话丢弃迟到刷新，首次设置同步全部入口', async () => {
    const context = await browser();
    const { React, root, auth } = context;
    const { AuthProvider } = await import('./auth');
    const { useAuth } = await import('./auth');
    const { usePasskeyRegistration } = await import('./auth');
    const passkeys = await import('./auth');
    const register = vi.spyOn(passkeys.passkeyClient, 'register').mockResolvedValue();
    let snapshot!: ReturnType<typeof useAuth>;
    let registration!: ReturnType<typeof usePasskeyRegistration>;
    function Consumer() {
      snapshot = useAuth(); registration = usePasskeyRegistration();
      return React.createElement('span', null, snapshot.passkeyState.status);
    }
    const pending: ((value: Response) => void)[] = [];
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async path => {
      expect(path).toBe('/api/admin/auth/passkey/status');
      return new Promise<Response>(resolve => pending.push(resolve));
    });
    sessionStorage.setItem('onchina_admin_auth', JSON.stringify(auth));
    try {
      await React.act(async () => root.render(React.createElement(AuthProvider, null, React.createElement(Consumer))));
      expect(snapshot.passkeyState).toEqual({ status: 'ready', registered: true });
      expect(fetcher).not.toHaveBeenCalled();
      let previous!: Promise<void>;
      await React.act(async () => { previous = snapshot.refreshPasskey(); });
      await React.act(async () => snapshot.setAuth({ ...auth, accessToken: 'fixture-next-session', institutionCidNumber: 'fixture-next-institution', setupRequired: true }));
      await React.act(async () => { pending[0](response(true)); await previous; });
      expect(snapshot.passkeyState).toEqual({ status: 'ready', registered: false });
      expect(registration.registered).toBe(false);
      await React.act(async () => {
        const action = registration.register();
        await vi.waitFor(() => expect(pending).toHaveLength(2));
        pending[1](response(true)); await action;
      });
      expect(register).toHaveBeenCalledTimes(1);
      expect(snapshot.auth?.setupRequired).toBe(false);
      expect(snapshot.passkeyState).toEqual({ status: 'ready', registered: true });
      expect(registration.registered).toBe(true);
      expect(fetcher).toHaveBeenCalledTimes(2);
      await React.act(async () => snapshot.logout());
      expect(snapshot.passkeyState.status).toBe('loading');
    } finally { register.mockRestore(); fetcher.mockRestore(); await context.dispose(); }
  });

  browserTest('个人页头显示本人姓和名，退出后的迟到响应不能覆盖新会话', async () => {
    const c = await browser();
    const { React, root } = c;
    const loader = await import('./modules');
    const view = vi.spyOn(loader, 'moduleView').mockReturnValue((() => React.createElement('div')) as never);
    const session = { cid: 'fixture-cid', wallet: 'fixture-wallet', mainWallet: 'fixture-main', genesisHash: 'fixture-chain' };
    vi.doMock('./auth', async original => ({
      ...await original<typeof import('./auth')>(),
      LoginView: ({ onPersonalLogin }: { onPersonalLogin: (auth: import('./auth').PersonalAuth) => void }) =>
        React.createElement(React.Fragment, null, ['first', 'second'].map(token => React.createElement('button', {
          key: token, onClick: () => onPersonalLogin({ ...session, accessToken: token }),
        }, token))),
    }));
    const reply = (data: object) => new Response(JSON.stringify({ code: 0, data }));
    let finishFirst!: (response: Response) => void;
    let firstSignal: AbortSignal | null | undefined;
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (path, init) => {
      if (path === '/api/health') return reply({ modules: [] });
      if (path === '/api/personal/auth/logout') return reply({});
      expect(path).toBe('/api/personal/auth/check');
      if (new Headers(init?.headers).get('authorization') === 'Bearer first') {
        firstSignal = init?.signal;
        return new Promise(resolve => { finishFirst = resolve; });
      }
      return reply({ ...session, familyName: '李', givenName: '四' });
    });
    const click = (name: string) => React.act(async () =>
      [...document.querySelectorAll('button')].find(button => button.textContent?.replace(/\s/g, '') === name)!.click());
    const header = () => document.querySelector('header')?.textContent ?? '';
    try {
      const { default: App } = await import('./workspace');
      await React.act(async () => root.render(React.createElement(App)));
      await click('first');
      expect(header()).toContain('个人·匿名用户');
      expect(header()).not.toContain(session.cid);
      await click('退出');
      expect(firstSignal?.aborted).toBe(true);
      await click('second');
      expect(header()).toContain('个人·李四');
      expect(sessionStorage.getItem('onchina_personal_auth')).not.toContain('李');
      await React.act(async () => finishFirst(reply({ ...session, familyName: '旧', givenName: '用户' })));
      expect(header()).toContain('个人·李四');
      expect(header()).not.toContain('旧用户');
      expect(fetcher.mock.calls.filter(([path]) => path === '/api/personal/auth/check')).toHaveLength(2);
    } finally { view.mockRestore(); fetcher.mockRestore(); await c.dispose(); }
  });

  browserTest('未设置密钥不能进入业务工作台；设置后刷新失败可恢复且不重复注册', async () => {
    const context = await browser();
    const { React, root, auth } = context;
    const { useAuth } = await import('./auth');
    const passkeys = await import('./auth');
    const register = vi.spyOn(passkeys.passkeyClient, 'register').mockResolvedValue();
    let workspaceRenders = 0;
    const loader = await import('./modules');
    const workspace = vi.spyOn(loader, 'workspaceView').mockReturnValue((() => {
      workspaceRenders++; return React.createElement('div', null, 'fixture-workspace');
    }) as never);
    vi.doMock('./auth', async original => ({ ...await original<typeof import('./auth')>(), LoginView: () => {
      const { setAuth } = useAuth();
      return React.createElement('button', { onClick: () => setAuth({ ...auth, setupRequired: true }) }, 'fixture-login');
    } }));
    const pending: ((value: Response) => void)[] = [];
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async path => {
      if (path === '/api/health') return new Response(JSON.stringify({ code: 0, data: { modules: [] } }));
      if (path === '/api/admin/auth/check') return new Response(JSON.stringify({
        code: 0, data: { familyName: '', givenName: '', shortName: '测试机构' },
      }));
      expect(path).toBe('/api/admin/auth/passkey/status');
      return new Promise<Response>(resolve => pending.push(resolve));
    });
    const button = (name: string) => [...document.querySelectorAll('button')].find(button => button.textContent?.replace(/\s/g, '') === name)!;
    try {
      const { default: App } = await import('./workspace');
      await React.act(async () => root.render(React.createElement(App)));
      await React.act(async () => button('fixture-login').click());
      expect(document.body.textContent).toContain('请先设置 Passkey 密钥');
      expect(pending).toHaveLength(0); expect(workspaceRenders).toBe(0);
      await React.act(async () => button('设置密钥').click());
      expect(workspaceRenders).toBe(0);
      await React.act(async () => pending[0](new Response('unavailable', { status: 503 })));
      expect(workspaceRenders).toBe(0);
      await React.act(async () => button('刷新状态').click());
      await React.act(async () => pending[1](response(true)));
      expect(document.body.textContent).toContain('fixture-workspace');
      expect(register).toHaveBeenCalledTimes(1);
    } finally { register.mockRestore(); fetcher.mockRestore(); workspace.mockRestore(); await context.dispose(); }
  });
});


describe('宿主登录后顶部入口', () => {
  (process.env.ONCHINA_TEST_DOM ? it : it.skip)('登录后进入工作台，顶部不显示本人密钥设置', async () => {
    vi.resetModules();
    const { createRequire } = await import('node:module');
    const { JSDOM } = createRequire(import.meta.url)(process.env.ONCHINA_TEST_DOM!);
    const dom = new JSDOM('<div id="root"></div>', { url: 'https://onchina.example.invalid/' });
    for (const name of ['window', 'document', 'navigator', 'sessionStorage', 'HTMLElement', 'Element', 'ShadowRoot', 'SVGElement', 'getComputedStyle']) vi.stubGlobal(name, dom.window[name]);
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    const React = await import('react');
    const { createRoot } = await import('react-dom/client');
    const root = createRoot(document.getElementById('root')!);
    const auth = { walletEpoch:'1',personCid:'fixture-person',roleCodes:['REGISTRAR'],scopeProvinceNames:['贵州省'], setupRequired: false, accessToken: 'key-session', accountId: 'key-account', institutionCidNumber: 'key-institution', institutionCode: 'FRG', familyName: '测', givenName: '试', workspace: { workspace_kind: 'registry' } };
    vi.doMock('./modules', async original => ({ ...await original<typeof import('./modules')>(), initializeModules: async () => {}, workspaceView: () => () => React.createElement('span', null, '业务工作台') }));
    vi.doMock('./auth', async original => ({ ...await original<typeof import('./auth')>(), LoginView: () => {
      const { setAuth } = useAuth(); return React.createElement('button', { onClick: () => setAuth(auth as never) }, '测试登录');
    } }));
    vi.doMock('./controls', async original => ({ ...await original<typeof import('./controls')>(), notice: { success: vi.fn(), error: vi.fn() } }));
    const { useAuth } = await import('./auth');
    const client = await import('./auth');
    const register = vi.spyOn(client.passkeyClient, 'register').mockResolvedValue();
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async path => {
      expect(path).toBe('/api/admin/auth/check');
      return new Response(JSON.stringify({ code: 0, data: {
        familyName: '张', givenName: '三', shortName: '测试简称',
      } }));
    });
    try {
      const { default: App } = await import('./workspace');
      await React.act(async () => root.render(React.createElement(App)));
      await React.act(async () => [...document.querySelectorAll('button')].find(b => b.textContent === '测试登录')!.click());
      expect(document.body.textContent).toContain('业务工作台');
      expect(document.body.textContent).not.toContain('管理员列表');
      expect(fetcher).toHaveBeenCalledTimes(1);
      expect(document.querySelector('header')?.textContent).toContain('测试简称·张三');
      expect(sessionStorage.getItem('onchina_admin_auth')).not.toContain('张');
      expect(document.querySelector('[aria-label="本人密钥设置"]')).toBeNull();
      expect(register).not.toHaveBeenCalled();
    } finally {
      await React.act(async () => root.unmount()); register.mockRestore(); fetcher.mockRestore();
      vi.doUnmock('./modules'); vi.doUnmock('./auth'); vi.doUnmock('./controls');
      dom.window.close(); vi.unstubAllGlobals(); vi.resetModules();
    }
  });
});
