// 验证模块同源装载、版本隔离、失败清理和会话工作台映射。 / Verify module same-source loading, version isolation, failure cleaning and session workbench mapping.

import { describe, expect, it, vi } from 'vitest';

describe('模块前端装载与重启边界', () => {
  type Asset = import('../frontend/modules').ModuleAsset;
  type ElementFixture = { tag: string; src?: string; href?: string; onload?: ((event: Event) => unknown) | null; onerror?: ((event: Event) => unknown) | null; removed: boolean; remove: () => void };
  const asset = (id: string, codes = ['FRG']): Asset => ({
    id, version: '1.0.0', interface_version: 3, script: '/modules/' + id + '/module.js?v=1.0.0',
    stylesheet: '/modules/' + id + '/module.css?v=1.0.0', exports: ['Workspace'], institution_codes: codes, workspace: 'Workspace',
  });
  async function fixture(items: Asset[], options: { badVersion?: string; badStyle?: string; badScript?: string; pendingScript?: string; pendingHealth?: boolean; healthFailsOnce?: boolean; firstStatus?: number } = {}) {
    vi.resetModules();
    const elements: ElementFixture[] = [];
    const views = Object.fromEntries(items.map(item => [item.id, () => null]));
    const modules = Object.fromEntries(items.map(item => [item.id, {
      Workspace: views[item.id], CitizenPayPanel: views[item.id],
      __onstate: { id: item.id, version: options.badVersion === item.id ? '2.0.0' : item.version, interface_version: 3 },
    }]));
    vi.stubGlobal('window', { location: { href: 'https://onstate.crcfrcn.com/', origin: 'https://onstate.crcfrcn.com' } });
    vi.stubGlobal('OnStateModules', { ...modules });
    vi.stubGlobal('document', {
      createElement: (tag: string) => {
        const element: ElementFixture = { tag, removed: false, remove: () => { element.removed = true; } };
        return element;
      },
      head: { append: (...nodes: ElementFixture[]) => {
        elements.push(...nodes);
        for (const node of nodes) {
          if (node.tag === 'link' && options.badStyle && node.href?.includes('/' + options.badStyle + '/')) node.onerror?.(new Event('error'));
          else if (node.tag === 'script' && options.badScript && node.src?.includes('/' + options.badScript + '/')) node.onerror?.(new Event('error'));
          else if (!(node.tag === 'script' && options.pendingScript && node.src?.includes('/' + options.pendingScript + '/'))) {
            const id = node.tag === 'script' ? items.find(item => node.src?.includes('/' + item.id + '/'))?.id : undefined;
            if (id) globalThis.OnStateModules[id] = modules[id];
            node.onload?.(new Event('load'));
          }
        }
      } },
    });
    let healthAttempts = 0;
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (_input, init) => {
      healthAttempts++;
      if ((options.healthFailsOnce || options.firstStatus) && healthAttempts === 1) {
        return new Response(JSON.stringify({ code: 1004, traceId: '4a012237-37eb-43fa-83fb-3bbf535e2641' }), { status: options.firstStatus ?? 503 });
      }
      if (options.pendingHealth) return new Promise<Response>((_resolve, reject) => {
        init?.signal?.addEventListener('abort', () => reject(new Error('aborted')), { once: true });
      });
      const wire = items.map(({interface_version, institution_codes, ...rest}) => ({
        ...rest, interfaceVersion: interface_version, institutionCodes: institution_codes,
      }));
      return new Response(JSON.stringify({ code: 0, data: { modules: wire } }));
    });
    const loader = { ...await import('../../../node/frontend/on/http'), ...await import('../frontend/modules') };
    return { loader, fetcher, elements, views,
      healthAttempts: () => healthAttempts, dispose: () => { fetcher.mockRestore(); vi.unstubAllGlobals(); vi.useRealTimers(); } };
  }

  it('模块清单 404 后合并并发重试，不重复加载已就绪的资源', async () => {
    const context = await fixture([asset('example')], { firstStatus: 404 });
    const load = (retry = false) => context.loader.loadModuleView('/api/onstate/fixture/manifest', 'example', 'Workspace', retry);
    try {
      await expect(load()).rejects.toThrow('404');
      expect(context.elements).toHaveLength(0);
      await expect(Promise.all([load(true), load(true)])).resolves.toEqual([context.views.example, context.views.example]);
      await expect(load()).resolves.toBe(context.views.example);
      expect(context.healthAttempts()).toBe(2);
      expect(context.elements).toHaveLength(2);
    } finally { context.dispose(); }
  });

  it('模块资源装载失败后可重试，失败节点不留在页面', async () => {
    const options = { badStyle: 'example' };
    const context = await fixture([asset('example')], options);
    const load = (retry = false) => context.loader.loadModuleView('/api/onstate/fixture/manifest', 'example', 'Workspace', retry);
    try {
      await expect(load()).rejects.toThrow('样式装载失败');
      expect(context.elements).toHaveLength(2);
      expect(context.elements.every(element => element.removed)).toBe(true);
      options.badStyle = '';
      await expect(load(true)).resolves.toBe(context.views.example);
      expect(context.elements.filter(element => !element.removed)).toHaveLength(2);
      expect(context.healthAttempts()).toBe(2);
    } finally { context.dispose(); }
  });

  it('页面启动读取最新模块清单并加载内容哈希地址，同一页面只加载一次', async () => {
    const example = {
      ...asset('example'),
      script: `/modules/example/module.js?v=${'a'.repeat(64)}`,
      stylesheet: `/modules/example/module.css?v=${'b'.repeat(64)}`,
    };
    const context = await fixture([example]);
    try {
      await context.loader.initializeModules();
      await context.loader.initializeModules();
      expect(context.fetcher).toHaveBeenCalledTimes(1);
      expect(context.fetcher).toHaveBeenCalledWith('/api/onstate/host/health', expect.objectContaining({ cache: 'no-store' }));
      expect(context.elements.map(element => element.href ?? element.src)).toEqual([
        'https://onstate.crcfrcn.com' + example.stylesheet,
        'https://onstate.crcfrcn.com' + example.script,
      ]);
      expect(context.loader.moduleView('example', 'Workspace')).toBe(context.views.example);
      expect(() => context.loader.moduleView('missing', 'Workspace')).toThrow('未装载');
    } finally { context.dispose(); }
  });
  it('后端前端版本不符时只隔离该模块，不替换其他模块', async () => {
    const context = await fixture([asset('broken'), asset('ready', ['NJD'])], { badVersion: 'broken' });
    try {
      await context.loader.initializeModules();
      expect(() => context.loader.moduleView('broken', 'Workspace')).toThrow('不匹配');
      expect(context.loader.moduleView('ready', 'Workspace')).toBe(context.views.ready);
    } finally { context.dispose(); }
  });
  it('样式失败及跨源资源均拒绝，不能执行外部模块脚本', async () => {
    const foreign = { ...asset('foreign'), script: 'https://other.invalid/modules/foreign/module.js' };
    const context = await fixture([asset('broken'), foreign], { badStyle: 'broken' });
    try {
      await context.loader.initializeModules();
      expect(() => context.loader.moduleView('broken', 'Workspace')).toThrow('样式装载失败');
      expect(() => context.loader.moduleView('foreign', 'Workspace')).toThrow('资源地址无效');
      expect(context.elements.filter(element => element.src?.startsWith('https://other.invalid'))).toEqual([]);
    } finally { context.dispose(); }
  });
  it('脚本失败清理本模块资源和导出，其他模块保持', async () => {
    const context = await fixture([asset('broken'), asset('ready', ['NJD'])], { badScript: 'broken' });
    try {
      await context.loader.initializeModules();
      expect(() => context.loader.moduleView('broken', 'Workspace')).toThrow('脚本装载失败');
      expect(globalThis.OnStateModules.broken).toBeUndefined();
      expect(context.elements.filter(element => (element.src ?? element.href)?.includes('/broken/')).every(element => element.removed)).toBe(true);
      expect(context.elements.filter(element => (element.src ?? element.href)?.includes('/ready/')).every(element => !element.removed)).toBe(true);
      expect(context.loader.moduleView('ready', 'Workspace')).toBe(context.views.ready);
    } finally { context.dispose(); }
  });
  it('迟迟不结束的资源超时隔离，清理计时器并结束本次启动', async () => {
    vi.useFakeTimers();
    const context = await fixture([asset('slow'), asset('ready', ['NJD'])], { pendingScript: 'slow' });
    try {
      const startup = context.loader.initializeModules();
      await vi.advanceTimersByTimeAsync(16000);
      await startup;
      expect(() => context.loader.moduleView('slow', 'Workspace')).toThrow('装载超时');
      expect(context.loader.moduleView('ready', 'Workspace')).toBe(context.views.ready);
      expect(context.elements.filter(element => (element.src ?? element.href)?.includes('/slow/')).every(element => element.removed && !element.onload && !element.onerror)).toBe(true);
      expect(globalThis.OnStateModules.slow).toBeUndefined();
      globalThis.OnStateModules.slow = { Workspace: () => null, __onstate: { id: 'slow', version: '1.0.0', interface_version: 3 } };
      expect(globalThis.OnStateModules.slow).toBeUndefined();
      expect(() => context.loader.moduleView('slow', 'Workspace')).toThrow('装载超时');
      expect(vi.getTimerCount()).toBe(0);
      await context.loader.initializeModules();
      expect(context.healthAttempts()).toBe(1);
    } finally { context.dispose(); }
  });
  it('健康清单临时失败后只重试一次', async () => {
    const context = await fixture([asset('registry')], { healthFailsOnce: true });
    try {
      await context.loader.initializeModules();
      expect(context.healthAttempts()).toBe(2);
      expect(context.loader.moduleView('registry', 'Workspace')).toBe(context.views.registry);
    } finally { context.dispose(); }
  });
  it('健康清单两次超时后结束等待，不创建资源节点', async () => {
    vi.useFakeTimers();
    const context = await fixture([], { pendingHealth: true });
    try {
      const rejected = expect(context.loader.initializeModules()).rejects.toThrow('清单请求超时');
      await vi.advanceTimersByTimeAsync(31000);
      await rejected;
      expect(context.healthAttempts()).toBe(2);
      expect(context.elements).toEqual([]);
      expect(vi.getTimerCount()).toBe(0);
    } finally { context.dispose(); }
  });
  it('准确实例工作台优先；同一机构类出现冲突时拒绝猜测归属', async () => {
    const context = await fixture([asset('generic'), asset('instance')]);
    try {
      await context.loader.initializeModules();
      const auth = { institutionCode: 'FRG', workspace: { workspace_modules: ['instance'] } } as never;
      expect(context.loader.workspaceView(auth)).toBe(context.views.instance);
      expect(() => context.loader.workspaceView({ institutionCode: 'FRG' } as never)).toThrow('归属冲突');
      expect(context.loader.workspaceView({ institutionCode: 'UNKNOWN' } as never)).toBeNull();
    } finally { context.dispose(); }
  });
  it('模块落点依据已装载资源和扫码后的机构授权', async () => {
    const context = await fixture([asset('registry'), asset('legislation', ['NLG']), asset('private', ['SFGF'])]);
    try {
      await context.loader.initializeModules();
      const registry = { institutionCode:'FRG', workspace:{workspace_kind:'registry',workspace_modules:[]} } as never;
      const privateInstitution = { institutionCode:'SFGF', workspace:{workspace_kind:'private',workspace_modules:['private']} } as never;
      const legislature = { institutionCode:'NLG', workspace:{workspace_kind:'legislation',workspace_modules:[]}, capabilities:{canViewLegislation:true} } as never;
      expect(context.loader.resolveModuleLanding(registry, 'registry')).toBe('workspace');
      expect(context.loader.resolveModuleLanding(registry, 'private')).toBe('forbidden');
      expect(context.loader.resolveModuleLanding(privateInstitution, 'private')).toBe('workspace');
      // 此夹具声明了专属工作台，按声明分发，不再按模块名称返回专用标记。 / This fixtures declares an exclusive workbench, distributes according to the declaration, and no longer returns the dedicated mark by module name.
      expect(context.loader.resolveModuleLanding(legislature, 'legislation')).toBe('workspace');
      expect(context.loader.resolveModuleLanding(registry, 'legislation')).toBe('forbidden');
      expect(context.loader.resolveModuleLanding(registry, 'judicial')).toBe('unavailable');
      expect(context.loader.resolveModuleLanding(registry, 'https://other.example/')).toBe('unavailable');
    } finally { context.dispose(); }
  });

});

// 浏览器生命周期验收由调用方显式交付已安装的 DOM 测试运行库，不下载或新增产品依赖。 / Browser lifecycle acceptance explicitly delivers the installed DOM test runtime library by the caller, and does not download or add product dependencies.

// 验证独立前端构建产物的装载和模块交付边界。 / Verify the loading and module delivery boundaries of independent front-end build artifacts.

import { readFileSync } from 'node:fs';
import { dirname, join, normalize } from 'node:path';
import type { AdminAuth } from '../../../node/frontend/on/auth';
import type { InstitutionWorkspace } from '../frontend/workspace';
import { SECURITY_GRANT_HEADER, PASSKEY_ASSERTION_HEADER, passkeySubmitHeaders, securityGrantSubmitHeaders, commitAdminAction, rustConst } from '../frontend/testing';

(process.env.ONSTATE_TEST_MODULE_ROOT ? it : it.skip)('实际IIFE装载复用宿主React、认证Provider与真实后端声明', async () => {
  vi.resetModules();
  const { realpathSync } = await import('node:fs');
  const { isAbsolute } = await import('node:path');
  const { execFile } = await import('node:child_process');
  const { promisify } = await import('node:util');
  const { createContext, runInContext, runInNewContext } = await import('node:vm');
  const moduleRoot = process.env.ONSTATE_TEST_MODULE_ROOT!;
  if (!isAbsolute(moduleRoot) || realpathSync(moduleRoot) !== moduleRoot) throw new Error('模块验收必须使用本轮实际绝对目录');
  const React = await import('react');
  const { renderToString } = await import('react-dom/server');
  const bindings = { SharedSDK: await import("../frontend/index") };
  // 执行宿主真实初始化表达式，SDK字段只取真实公开index.ts。 / Execute the host's real initialization expression, and the SDK field only takes the real public index.ts.
  const onstate = join(import.meta.dirname, '../../../onstate');
  const main = readFileSync(join(onstate, 'src/frontend/main.tsx'), 'utf8');
  const initializer = main.match(/globalThis\.OnStatePlatform = (Object\.freeze\(\{[\s\S]*?\}\));/);
  if (!initializer) throw new Error('宿主公开对象初始化声明不存在');
  const sdk = runInNewContext(initializer[1], bindings) as Readonly<Record<string, unknown>>;
  const { AuthProvider, readStoredAuth } = await import('../../../node/frontend/on/auth');
  const { WorkbenchLayout } = await import('../../../node/frontend/on/controls');
  const { workspaceLayout } = await import('../frontend/cards');
  const withLayout = (view: import('react').ReactNode) =>
    React.createElement(WorkbenchLayout.Provider, { value: workspaceLayout }, view);
  const { EMPTY_CAPABILITIES } = await import('../frontend/modules');
  type CapabilityCase = {
    code: string;
    owner: string;
    kind: InstitutionWorkspace['workspace_kind'];
    flags: string[];
    sections: InstitutionWorkspace['workspace_sections'];
  };
  // 本批模块共用节点的能力金标；其他业务金标仍由各自模块维护。
  const capabilityCases = ['registry', 'legislation', 'judicial'].flatMap(owner =>
    JSON.parse(readFileSync(join(onstate, owner, 'tests/capabilities.json'), 'utf8')) as CapabilityCase[]);
  const reserveCases = (JSON.parse(readFileSync(join(onstate, '../node/on/tests/capabilities.json'), 'utf8')) as CapabilityCase[])
    .filter(item => item.owner !== null);
  capabilityCases.push(...reserveCases);
  const courtyard = JSON.parse(readFileSync(join(onstate, 'courtyard/tests/appointment-flow.json'), 'utf8')) as {
    navigation: string[]; capabilities: CapabilityCase;
    layout: { roleActions: Record<string, string[]>; dialogTitles: string[]; informationFields: string[]; representativeFields: string[] };
  };
  capabilityCases.push(courtyard.capabilities);
  const assets: import('../frontend/modules').ModuleAsset[] = [];
  const scripts = new Map<string, string>();
  const execute = promisify(execFile);
  const ids: unknown = JSON.parse(process.env.ONSTATE_TEST_MODULE_IDS || 'null');
  if (!Array.isArray(ids) || !ids.length || new Set(ids).size !== ids.length || ids.some(id => typeof id !== 'string' || !/^[a-z][a-z0-9_]{0,63}$/.test(id))) throw new Error('缺少所选模块ID');
  for (const id of ids as string[]) {
    const directory = join(moduleRoot, id);
    const executable = join(directory, 'onstate-' + id + (process.platform === 'win32' ? '.exe' : ''));
    if (realpathSync(directory) !== directory || realpathSync(executable) !== executable) throw new Error('验收模块不能经过链接');
    const { stdout } = await execute(executable, ['--describe'], { encoding: 'utf8', timeout: 10000, maxBuffer: 1024 * 1024 });
    const description = JSON.parse(stdout) as { id: string; version: string; interface_version: number; frontend_exports: string[]; frontend_workspace: string | null; workspaces: Record<string, unknown> };
    expect(description.id).toBe(id);
    expect(description.interface_version).toBe(3);
    const reserve = reserveCases.find(item => item.owner === id);
    if (reserve) {
      expect(description.workspaces).toEqual({ [reserve.code]: { kind: reserve.kind, sections: reserve.sections } });
      const golden = JSON.parse(readFileSync(join(onstate,id,'tests/routes.json'),'utf8')) as { path: string; methods: string[] }[];
      const routes = (description as unknown as { routes: { path: string; methods: string[] }[] }).routes;
      expect(routes.map(({path,methods}) => ({path,methods:methods.map(method => method.toLowerCase())}))).toEqual(
        golden.map(({path,methods}) => ({path,methods})),
      );
    }
    const base = '/modules/' + description.id + '/';
    assets.push({ id: description.id, version: description.version, interface_version: description.interface_version,
      exports: description.frontend_exports, workspace: description.frontend_workspace, institution_codes: Object.keys(description.workspaces), script: base + 'module.js', stylesheet: base + 'module.css' });
    scripts.set(base + 'module.js', readFileSync(join(directory, 'frontend/module.js'), 'utf8'));
  }
  expect(assets.length).toBeGreaterThan(0);
  const sharedModules: Record<string, import('../frontend/modules').LoadedModule> = Object.create(null);
  const sandbox = createContext({ OnStatePlatform: Object.freeze(sdk), OnStateModules: sharedModules, console, setTimeout, clearTimeout,
    URL, URLSearchParams, TextEncoder, TextDecoder, AbortController });
  const dom = { window, document };
  vi.stubGlobal('OnStateModules', sharedModules);
  vi.stubGlobal('window', { location: { href: 'https://onstate.crcfrcn.com/', origin: 'https://onstate.crcfrcn.com' } });
  vi.stubGlobal('document', {
    createElement: (tag: string) => ({ tag, remove() {}, onload: null, onerror: null }),
    head: { append: (...elements: { tag: string; src?: string; onload?: ((event: Event) => void) | null }[]) => {
      for (const element of elements) {
        if (element.tag === 'script') {
          const path = new URL(element.src!, 'https://onstate.crcfrcn.com/').pathname;
          const script = scripts.get(path);
          if (!script) throw new Error('验收脚本不存在');
          runInContext(script, sandbox, { timeout: 10000 });
          globalThis.OnStateModules = sandbox.OnStateModules;
        }
        element.onload?.(new Event('load'));
      }
    } },
  });
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (path) => {
    expect(path).toBe('/api/onstate/host/health');
    return new Response(JSON.stringify({ code: 0, data: { modules: assets } }));
  });
  sandbox.window = globalThis.window; sandbox.document = globalThis.document;
  sandbox.crypto = globalThis.crypto; sandbox.navigator = globalThis.navigator;
  let stored = '';
  vi.stubGlobal('sessionStorage', { getItem: () => stored || null, setItem: (_key: string, value: string) => { stored = value; }, removeItem: () => { stored = ''; } });
  try {
    const loader = await import('../frontend/modules');
    await loader.initializeModules();
    for (const asset of assets) {
      for (const name of asset.exports) expect(typeof loader.moduleView(asset.id, name)).toBe('function');
      expect(asset.id).not.toBe('personal');
      if (asset.id === 'citizenpay') {
        expect(asset.workspace).toBeNull();
        const View = loader.moduleView<Record<string, unknown>>('citizenpay', 'CitizenPayPanel');
        const html = renderToString(React.createElement(View, { accessToken: 'recipient-module-fixture' }));
        expect(html).not.toContain('查看收款码');
        expect(sandbox.OnStatePlatform.react).toBe(React);
        continue;
      }
      const golden = capabilityCases.find(item => item.owner === asset.id);
      if (!golden) throw new Error('缺少模块工作台金标');
      const capabilities = { ...EMPTY_CAPABILITIES };
      for (const flag of golden.flags) capabilities[flag as keyof typeof capabilities] = true;
      const auth: AdminAuth = {
        setupRequired: false,
        accessToken: 'fixture-session',
        accountId: 'fixture-account',
        institutionCidNumber: 'fixture-institution',
        institutionCode: golden.code,
        personCid: 'fixture-person',
        walletEpoch: '1',
        roleCodes: ['LR', 'SYSTEM_ADINISTRATOR'],
        scopeProvinceNames: [],
        familyName: '测',
        givenName: '试',
        capabilities,
        workspace: { workspace_kind: golden.kind, workspace_title: 'fixture', workspace_sections: golden.sections, workspace_modules: [] },
      };
      stored = JSON.stringify(auth);
      expect(readStoredAuth()).toEqual(auth);
      const View = loader.moduleView<Record<string, unknown>>(asset.id, asset.workspace ?? asset.exports[0]);
      const html = renderToString(React.createElement(AuthProvider, null,
        withLayout(React.createElement(View, { auth, capabilities, passkeyRegistered: true, cidMeta: null, setCidMeta: () => {} }))));
      expect(typeof html).toBe('string');
      if (reserveCases.some(item => item.owner === asset.id)) {
        expect(html).toContain('机构全称');
        expect(html).toContain(golden.code);
        expect(html).toContain('导入原投票文件');
        expect(html).toContain('决议销毁');
        expect(html.includes('安全基金')).toBe(asset.id === 'nrc');
        expect(html.includes('两和基金')).toBe(asset.id === 'nrc');
        expect(html.includes('决议发行')).toBe(asset.id !== 'prb');
        expect(html.includes('协议升级')).toBe(asset.id !== 'prb');
        expect(html.includes('验证密钥')).toBe(asset.id !== 'prb');
        expect(loader.resolveModuleLanding(auth, asset.id)).toBe('workspace');
        expect(loader.resolveModuleLanding({ ...auth, institutionCode: 'FRG' }, asset.id)).toBe('forbidden');
        for (const other of reserveCases.filter(item => item.owner !== asset.id)) {
          expect(loader.resolveModuleLanding({ ...auth, institutionCode: other.code }, asset.id)).toBe('forbidden');
        }
        // 在实际装载的模块中点击查询。断线保持原签名，最终失败只释放本条请求。
        vi.stubGlobal('window', dom.window);
        vi.stubGlobal('document', dom.document);
        vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
        const originalMatchMedia = Object.getOwnPropertyDescriptor(dom.window, 'matchMedia');
        Object.defineProperty(dom.window, 'matchMedia', { configurable: true, value: (media: string) => ({
          media, matches: false, addListener() {}, removeListener() {}, addEventListener() {},
          removeEventListener() {}, dispatchEvent: () => true,
        }) });
        Object.assign(sandbox, dom);
        const { createRoot } = await import('react-dom/client');
        const container = dom.document.createElement('div');
        dom.document.body.append(container);
        const root = createRoot(container);
        const key = `onstate-governance:${JSON.stringify([auth.institutionCidNumber, auth.personCid, auth.accountId, auth.walletEpoch])}`;
        dom.window.localStorage.setItem(key + ':original', JSON.stringify({
          requestId: 'original', accountId: auth.accountId, signature: 'synthetic-original-signature',
        }));
        let receiptStatus = 'unknown';
        const receiptRequests: string[] = [];
        fetcher.mockImplementation(async (input, init) => {
          const url = new URL(String(input), dom.window.location.origin);
          expect(init?.method ?? 'GET').toBe('GET');
          if (url.pathname === `/api/onstate/${asset.id}/governance/receipt`) {
            expect(url.searchParams.get('requestId')).toBe('original');
            expect(url.searchParams.get('accountId')).toBe(auth.accountId);
            receiptRequests.push(url.pathname);
            return new Response(JSON.stringify({ code: 0, data: { status: receiptStatus } }));
          }
          let data: unknown;
          switch (url.pathname) {
            case `/api/onstate/${asset.id}/governance/proposals`:
              data = { proposals: { items: [], nextStartId: null }, payments: { items: [], nextCursor: null } }; break;
            case '/api/node/institutions/own': data = { accounts: [] }; break;
            case '/api/node/cid/labels': data = { institutionLabels: [] }; break;
            default: throw new Error(`产物界面发起非预期请求 ${url.pathname}`);
          }
          return new Response(JSON.stringify({ code: 0, data }));
        });
        try {
          await React.act(async () => root.render(React.createElement(AuthProvider, null,
            withLayout(React.createElement(View, { auth, capabilities, passkeyRegistered: true })))));
          const query = () => Array.from(container.querySelectorAll('button')).find(button => button.textContent === '查询结果')!;
          await React.act(async () => query().click());
          expect(container.textContent).toContain('结果未知');
          expect(dom.window.localStorage.getItem(key + ':original')).not.toBeNull();
          receiptStatus = 'finalized_failed';
          await React.act(async () => query().click());
          expect(container.textContent).toContain('链上执行失败');
          expect(dom.window.localStorage.getItem(key + ':original')).toBeNull();
          expect(receiptRequests).toHaveLength(2);
        } finally {
          await React.act(async () => root.unmount());
          container.remove();
          dom.window.localStorage.removeItem(key + ':original');
          if (originalMatchMedia) Object.defineProperty(dom.window, 'matchMedia', originalMatchMedia);
          else Reflect.deleteProperty(dom.window, 'matchMedia');
        }
      }
      if (asset.id === 'courtyard') {
        const positions = courtyard.navigation.map(label => html.indexOf('>' + label + '<'));
        expect(positions.every(position => position >= 0)).toBe(true);
        expect(positions).toEqual([...positions].sort((left, right) => left - right));
        expect(loader.resolveModuleLanding(auth, 'courtyard')).toBe('workspace');
        expect(loader.resolveModuleLanding({ ...auth, institutionCode: 'FRG' }, 'courtyard')).toBe('forbidden');
        // 实际 IIFE 装载后挂载到 DOM。所有读取由夹具提供，任何写入都使验收失败。
        vi.stubGlobal('window', dom.window);
        vi.stubGlobal('document', dom.document);
        vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
        const matchMedia = Object.getOwnPropertyDescriptor(dom.window,'matchMedia');
        Object.defineProperty(dom.window,'matchMedia',{configurable:true,value:(media: string) => ({
          media, matches:false, onchange:null, addListener(){}, removeListener(){},
          addEventListener(){}, removeEventListener(){}, dispatchEvent:() => true,
        })});
        Object.assign(sandbox,dom);
        const decisions = Array.from({ length:21 }, (_, index) => ({
          decision:{ id:'fixture-decision-'+index, cidNumber:'fixture-target', change:{kind:'administrator'},
            personCid:'fixture-person', operation:'appoint', expiresAt:2200000000 },
          approvals:[], requestId:'fixture-request', txHash:'fixture-hash', blockNumber:42,
        }));
        const institution = {
          cidNumber:auth.institutionCidNumber, fullName:'中华民族联邦共和国总统府', shortName:'总统府',
          fullNameZh:'中华民族联邦共和国总统府', shortNameZh:'总统府', fullNameEn:'Presidential Office', shortNameEn:'Office',
          category:'GOV_INSTITUTION', status:'ACTIVE', p1:'0', provinceName:'中枢省', cityName:'锦程市',
        };
        const unexpected: string[] = [];
        fetcher.mockImplementation(async (input,init) => {
          const path = new URL(String(input),'https://onstate.crcfrcn.com').pathname;
          let data: unknown;
          if ((init?.method ?? 'GET') === 'GET') {
            if (path === '/api/onstate/courtyard/decisions') data = decisions;
            if (path === '/api/onstate/courtyard/lookup') data = [];
            if (path === '/api/onstate/courtyard/system/lookup') data = {roles:[]};
            if (path === '/api/node/institutions/own') data = {institution};
            if (path === `/api/node/institutions/${auth.institutionCidNumber}/governance`) {
              data = {representative:{familyName:'张',givenName:'三',personCid:'CN990-CTZN1-000000001-2026'}};
            }
          }
          if (data === undefined) {
            unexpected.push(path);
            throw new Error('产物界面发起非预期请求');
          }
          return new Response(JSON.stringify({code:0,data}));
        });
        const { createRoot } = await import('react-dom/client');
        const container = dom.document.createElement('div');
        dom.document.body.append(container);
        const root = createRoot(container);
        const panel = () => container.querySelector('[role="tabpanel"]:not([hidden])')!;
        const pager = () => {
          expect(panel().querySelector('.ant-card-extra [data-directory-pager]')).toBeNull();
          const footer = panel().querySelector<HTMLElement>('.ant-card-body [data-directory-pager]')!;
          expect(footer.previousElementSibling?.querySelector('table')).not.toBeNull();
          expect(footer.style.justifyContent).toBe('flex-end');
          return footer;
        };
        const button = (name: string, area: ParentNode) => {
          const value = [...area.querySelectorAll('button')].find(item => item.textContent?.replace(/\s+/gu,'') === name);
          if (!value) throw new Error('未找到按钮 ' + name);
          return value;
        };
        const click = async (name: string, area: ParentNode = panel()) => {
          await React.act(async () => { button(name,area).click(); });
        };
        try {
          for (const [role,allowed] of Object.entries(courtyard.layout.roleActions)) {
            const roleAuth = {...auth,roleCodes:[role]};
            await React.act(async () => root.render(React.createElement(AuthProvider,{
              key:role, children:withLayout(React.createElement(View,{auth:roleAuth})),
            })));
            await click('下一页',pager());
            expect(pager().textContent).toContain('第2页');
            await click('任职管理',container);
            expect(pager().textContent).toContain('第1页');
            const actions = panel().querySelector('.ant-card-extra')!;
            expect([...actions.querySelectorAll('button')].map(item=>item.textContent?.replace(/\s+/gu,''))
              .filter(text=>text==='总统任免职'||text==='系统设置')).toEqual(allowed);
            for (const action of allowed) {
              await click(action,actions);
              const dialog=dom.document.querySelector('[role="dialog"]')!;
              const title=dialog.querySelector<HTMLElement>('.ant-modal-title > div')!;
              expect(title.textContent).toBe(courtyard.layout.dialogTitles[action==='总统任免职'?0:1]);
              expect(title.style.textAlign).toBe('center');
              await click('取消',dialog);
            }
          }
          await click('下一页',pager());
          expect(pager().textContent).toContain('第2页');
          await click('详情');
          const detail=panel().querySelector<HTMLElement>('.ant-card-head-title > div')!;
          expect(detail.querySelector<HTMLElement>(':scope > span')?.style.textAlign).toBe('center');
          expect(detail.querySelector(':scope > span')?.textContent).toBe(courtyard.layout.dialogTitles[0]);
          const back = button('返回列表',detail.firstElementChild!);
          expect(back.querySelector('.anticon-left')).not.toBeNull();
          expect(back.classList.contains('ant-btn-text')).toBe(true);
          expect(panel().textContent).toContain('fixture-hash');
          await click('返回列表');
          expect(pager().textContent).toContain('第2页');
          await click('机构信息',container);
          const fields = (table: Element) => [...table.querySelectorAll('.ant-descriptions-item-label')].map(label => {
            expect(label.nextElementSibling?.matches('.ant-descriptions-item-content')).toBe(true);
            return label.textContent?.trim();
          });
          const info = panel().querySelector('.ant-descriptions table')!;
          expect([...info.querySelectorAll('tr')].map(row=>row.querySelectorAll('.ant-descriptions-item-label').length)).toEqual([3,3,3,3]);
          expect(fields(info)).toEqual(courtyard.layout.informationFields);
          const representative = panel().querySelector('section[aria-label="法定代表人"]')!;
          expect(info.compareDocumentPosition(representative) & dom.window.Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
          expect(fields(representative)).toEqual(courtyard.layout.representativeFields);
          expect(representative.textContent).toContain('张三');
          expect(unexpected).toEqual([]);
        } finally {
          await React.act(async () => root.unmount());
          container.remove();
          if (matchMedia) Object.defineProperty(dom.window,'matchMedia',matchMedia);
          else Reflect.deleteProperty(dom.window,'matchMedia');
        }
      }

      expect(sandbox.OnStatePlatform.react).toBe(React);
      expect(sandbox.OnStatePlatform.platform_authentication_AuthContext).toBe(bindings.SharedSDK.platform_authentication_AuthContext);
    }
  } finally { fetcher.mockRestore(); vi.unstubAllGlobals(); }
}, 60000);
