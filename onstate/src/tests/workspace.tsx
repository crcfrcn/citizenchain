// 验证模块同源装载、版本隔离、失败清理和会话工作台映射。 / Verify module same-source loading, version isolation, failure cleaning and session workbench mapping.

import { describe, expect, it, vi } from 'vitest';

describe('当前会话的密钥状态与工作台首屏', () => {
  const browserTest = process.env.ONSTATE_TEST_DOM ? it : it.skip;
  async function browser() {
    vi.resetModules();
    const { createRequire } = await import('node:module');
    const { isAbsolute } = await import('node:path');
    if (!isAbsolute(process.env.ONSTATE_TEST_DOM!)) throw new Error('DOM测试运行库必须是显式绝对路径');
    const { JSDOM } = createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
    const dom = new JSDOM('<div id="root"></div>', { url: 'https://onstate.example.invalid/' });
    for (const name of ['window', 'document', 'navigator', 'sessionStorage', 'HTMLElement', 'Element', 'ShadowRoot', 'SVGElement', 'getComputedStyle']) {
      vi.stubGlobal(name, dom.window[name]);
    }
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    vi.doMock('../../../node/frontend/on/controls', async original => ({ ...await original<typeof import('../../../node/frontend/on/controls')>(), notice: { success: vi.fn(), error: vi.fn(), warning: vi.fn() } }));
    const React = await import('react');
    const { createRoot } = await import('react-dom/client');
    const root = createRoot(document.getElementById('root')!);
    const auth = { walletEpoch:'1',personCid:'fixture-person',roleCodes:['REGISTRAR'],scopeProvinceNames:['贵州省'], setupRequired: false, accessToken: 'fixture-session', accountId: 'fixture-account', institutionCidNumber: 'fixture-institution',
      institutionCode: 'FRG', familyName: '测', givenName: '试', workspace: { workspace_kind: 'registry' } } as import('../../../node/frontend/on/auth').AdminAuth;
    return { React, root, auth, dispose: async () => {
      await React.act(async () => root.unmount());
      dom.window.close();
      vi.doUnmock('../../../node/frontend/on/controls');
      vi.doUnmock('../../../node/frontend/on/login');
      vi.unstubAllGlobals();
    } };
  }
  const response = (registered: boolean) => new Response(JSON.stringify({ code: 0, data: { registered } }));

  browserTest.each([
    ['nrc', '国家储委会'], ['prc', '省储委会'], ['prb', '省储行'],
  ])('%s 直接显示公开工作台且不加载旧机构会话', async (module, label) => {
    const context = await browser();
    const { React, root, auth } = context;
    const loader = await import('../frontend/modules');
    const load = vi.spyOn(loader, 'initializeModules').mockResolvedValue(undefined);
    const view = vi.spyOn(loader, 'publicGovernanceView').mockReturnValue(() =>
      React.createElement('p', null, '公开工作台'));
    const fetcher = vi.spyOn(globalThis, 'fetch');
    window.history.replaceState(null, '', '/?module=' + module);
    const cached = JSON.stringify(auth);
    sessionStorage.setItem('onstate_admin_auth', cached);
    try {
      const { default: App } = await import('../frontend/workspace');
      await React.act(async () => root.render(React.createElement(App)));
      expect(view).toHaveBeenCalledWith(module);
      expect(document.body.textContent).toContain('公开工作台');
      const brand = document.querySelector('header [data-platform-brand]');
      expect(brand?.querySelector('[data-platform-name]')?.textContent).toBe('链上中国平台');
      expect(brand?.querySelector('[data-platform-country]')?.textContent).toBe('中华民族联邦共和国');
      expect(brand?.querySelector('[data-platform-module]')?.textContent).toBe(label);
      expect(brand?.querySelector('[data-platform-flag] canvas[data-national-flag]')?.getAttribute('data-flag-source')).toMatch(/constitution\.png/u);
      const styles = brand?.querySelector('style')?.sheet?.cssRules;
      const rules = styles && Array.from(styles).filter((rule): rule is CSSStyleRule => 'selectorText' in rule);
      const flagRule = rules?.find(rule => rule.selectorText === '.citizen-platform-flag');
      const badgeRule = rules?.find(rule => rule.selectorText === '.citizen-platform-module');
      const labelRule = rules?.find(rule => rule.selectorText === '.citizen-platform-label');
      expect(flagRule?.style.getPropertyValue('background')).toBe('rgb(255 255 255 / 18%)');
      expect(flagRule?.style.getPropertyValue('border-radius')).toBe('10px');
      expect(badgeRule?.style.getPropertyValue('font-size')).toBe('10px');
      expect(labelRule?.style.getPropertyValue('top')).toBe('2px');
      expect(badgeRule?.style.getPropertyValue('padding')).toBe('2px 5px');
      expect(document.querySelectorAll('[data-platform-module]')).toHaveLength(1);
      expect(document.querySelector('.citizen-login-page')).toBeNull();
      expect(fetcher).not.toHaveBeenCalled();
      expect(sessionStorage.getItem('onstate_admin_auth')).toBe(cached);
    } finally { fetcher.mockRestore(); view.mockRestore(); load.mockRestore(); await context.dispose(); }
  });

  browserTest('纯链下岗位与未设置 Passkey 的会话维持受限入口', async () => {
    const context = await browser();
    const { React, root, auth } = context;
    const { AuthProvider, EMPTY_CAPABILITIES } = await import('../../../node/frontend/on/auth');
    const loader = await import('../frontend/modules');
    const load = vi.spyOn(loader, 'workspaceView').mockReturnValue(null);
    const fetcher = vi.spyOn(globalThis, 'fetch');
    try {
      const { WorkspaceRouter } = await import('../frontend/workspace');
      const onchain = { ...auth, institutionCode: 'NRC' };
      const render = (session: typeof auth) => root.render(React.createElement(AuthProvider, null,
        React.createElement(WorkspaceRouter, { auth: session, requestedModule: 'nrc', capabilities: EMPTY_CAPABILITIES })));
      await React.act(async () => render({ ...onchain, setupRequired: true }));
      expect(document.body.textContent).toContain('请先设置 Passkey 密钥');
      await React.act(async () => render({ ...onchain, roleCodes: ['LOCAL_FIXTURE'], localPermissions: [] }));
      expect(document.body.textContent).not.toContain('治理操作');
      expect(document.body.textContent).not.toContain('请先设置 Passkey 密钥');
      expect(document.querySelector('[role="tablist"]')).toBeNull();
      expect(load).not.toHaveBeenCalled();
      expect(fetcher).not.toHaveBeenCalled();
    } finally { fetcher.mockRestore(); load.mockRestore(); await context.dispose(); }
  });

  browserTest('登录快照无需密钥请求；换会话丢弃迟到刷新，首次设置同步全部入口', async () => {
    const context = await browser();
    const { React, root, auth } = context;
    const { AuthProvider } = await import('../../../node/frontend/on/auth');
    const { useAuth } = await import('../../../node/frontend/on/auth');
    const { usePasskeyRegistration } = await import('../../../node/frontend/on/auth');
    const passkeys = await import('../../../node/frontend/on/auth');
    const register = vi.spyOn(passkeys.passkeyClient, 'register').mockResolvedValue();
    let snapshot!: ReturnType<typeof useAuth>;
    let registration!: ReturnType<typeof usePasskeyRegistration>;
    function Consumer() {
      snapshot = useAuth(); registration = usePasskeyRegistration();
      return React.createElement('span', null, snapshot.passkeyState.status);
    }
    const pending: ((value: Response) => void)[] = [];
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async path => {
      expect(path).toBe('/api/node/auth/passkey/status');
      return new Promise<Response>(resolve => pending.push(resolve));
    });
    sessionStorage.setItem('onstate_admin_auth', JSON.stringify(auth));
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

  browserTest('未设置密钥不能进入业务工作台；设置后刷新失败可恢复且不重复注册', async () => {
    const context = await browser();
    const { React, root, auth } = context;
    const { useAuth } = await import('../../../node/frontend/on/auth');
    const passkeys = await import('../../../node/frontend/on/auth');
    const register = vi.spyOn(passkeys.passkeyClient, 'register').mockResolvedValue();
    let workspaceRenders = 0;
    const loader = await import('../frontend/modules');
    const workspace = vi.spyOn(loader, 'workspaceView').mockReturnValue((() => {
      workspaceRenders++; return React.createElement('div', null, 'fixture-workspace');
    }) as never);
    vi.doMock('../../../node/frontend/on/login', async original => ({ ...await original<typeof import('../../../node/frontend/on/login')>(), LoginView: ({onAdminLogin}: {
      onAdminLogin: (receipt: typeof auth) => void;
    }) => {
      return React.createElement('button', { onClick: () => onAdminLogin({ ...auth, setupRequired: true }) }, 'fixture-login');
    } }));
    const pending: ((value: Response) => void)[] = [];
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async path => {
      if (path === '/api/onstate/host/health') return new Response(JSON.stringify({ code: 0, data: { modules: [] } }));
      if (path === '/api/node/auth/check') return new Response(JSON.stringify({
        code: 0, data: { familyName: '', givenName: '', shortName: '测试机构' },
      }));
      expect(path).toBe('/api/node/auth/passkey/status');
      return new Promise<Response>(resolve => pending.push(resolve));
    });
    const button = (name: string) => [...document.querySelectorAll('button')].find(button => button.textContent?.replace(/\s/g, '') === name)!;
    try {
      const { default: App } = await import('../frontend/workspace');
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
  (process.env.ONSTATE_TEST_DOM ? it : it.skip)('登录后进入工作台，顶部不显示本人密钥设置', async () => {
    vi.resetModules();
    const { createRequire } = await import('node:module');
    const { JSDOM } = createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
    const dom = new JSDOM('<div id="root"></div>', { url: 'https://onstate.example.invalid/' });
    for (const name of ['window', 'document', 'navigator', 'sessionStorage', 'HTMLElement', 'Element', 'ShadowRoot', 'SVGElement', 'getComputedStyle']) vi.stubGlobal(name, dom.window[name]);
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    const React = await import('react');
    const { createRoot } = await import('react-dom/client');
    const root = createRoot(document.getElementById('root')!);
    const auth = { walletEpoch:'1',personCid:'fixture-person',roleCodes:['REGISTRAR'],scopeProvinceNames:['贵州省'], setupRequired: false, accessToken: 'key-session', accountId: 'key-account', institutionCidNumber: 'key-institution', institutionCode: 'FRG', familyName: '测', givenName: '试', workspace: { workspace_kind: 'registry' } };
    vi.doMock('antd', async original => {
      const antd = await original<typeof import('antd')>();
      return { ...antd, Select: ({value, options, onChange}: {
        value: string; options: {value: string; label: string}[]; onChange: (value: string) => void;
      }) => React.createElement('select', { 'aria-label': '业务模块', value,
        onChange: (event: import('react').ChangeEvent<HTMLSelectElement>) => onChange(event.currentTarget.value) },
        options.map(option => React.createElement('option', {key: option.value, value: option.value}, option.label))) };
    });
    vi.doMock('../frontend/modules', async original => ({
      ...await original<typeof import('../frontend/modules')>(),
      initializeModules: async () => {},
      workspaceEntry: () => ({ id: 'registry' }),
      moduleEntries: () => [{ id: 'registry' }, { id: 'legislation' }],
      resolveModuleLanding: () => 'workspace',
      workspaceView: () => () => React.createElement('span', null, '业务工作台'),
    }));
    vi.doMock('../../../node/frontend/on/login', async original => ({ ...await original<typeof import('../../../node/frontend/on/login')>(), LoginView: ({onAdminLogin}: {
      onAdminLogin: (receipt: typeof auth) => void;
    }) => { return React.createElement('button', { onClick: () => onAdminLogin(auth) }, '测试登录');
    } }));
    vi.doMock('../../../node/frontend/on/controls', async original => ({ ...await original<typeof import('../../../node/frontend/on/controls')>(), notice: { success: vi.fn(), error: vi.fn() } }));
    const { useAuth } = await import('../../../node/frontend/on/auth');
    const client = await import('../../../node/frontend/on/auth');
    const register = vi.spyOn(client.passkeyClient, 'register').mockResolvedValue();
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async path => {
      expect(path).toBe('/api/node/auth/check');
      return new Response(JSON.stringify({ code: 0, data: {
        familyName: '张', givenName: '三', shortName: '测试简称',
      } }));
    });
    try {
      const { default: App } = await import('../frontend/workspace');
      await React.act(async () => root.render(React.createElement(App)));
      await React.act(async () => [...document.querySelectorAll('button')].find(b => b.textContent === '测试登录')!.click());
      expect(document.body.textContent).toContain('业务工作台');
      expect(document.body.textContent).not.toContain('管理员列表');
      expect(fetcher).toHaveBeenCalledTimes(1);
      expect(document.querySelector('header')?.textContent).toContain('测试简称·张三');
      expect(document.querySelector('header [data-platform-module]')?.textContent).toBe('注册局');
      const selector = document.querySelector<HTMLSelectElement>('select[aria-label="业务模块"]')!;
      async function choose(value: string) {
        await React.act(async () => {
          selector.value = value;
          selector.dispatchEvent(new dom.window.Event('change', { bubbles: true }));
        });
      }
      await choose('legislation');
      expect(document.querySelector('header [data-platform-module]')?.textContent).toBe('立法院');
      await choose('');
      expect(document.querySelector('header [data-platform-module]')?.textContent).toBe('注册局');
      expect(sessionStorage.getItem('onstate_admin_auth')).not.toContain('张');
      expect(document.querySelector('[aria-label="本人密钥设置"]')).toBeNull();
      expect(register).not.toHaveBeenCalled();
    } finally {
      await React.act(async () => root.unmount()); register.mockRestore(); fetcher.mockRestore();
      vi.doUnmock('antd'); vi.doUnmock('../frontend/modules'); vi.doUnmock('../../../node/frontend/on/login'); vi.doUnmock('../../../node/frontend/on/controls');
      dom.window.close(); vi.unstubAllGlobals(); vi.resetModules();
    }
  });
});
