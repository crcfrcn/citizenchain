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

  it('链上中国已登记模块的页头名称符合金标', async () => {
    const { moduleDisplayName } = await import('../frontend/modules');
    const expected = {
      nrc: '国家储委会', prc: '省储委会', prb: '省储行', courtyard: '总统府',
      registry: '注册局', legislation: '立法院', judicial: '司法院', citizenpay: '公民付',
    };
    for (const [id, label] of Object.entries(expected)) expect(moduleDisplayName(id)).toBe(label);
    expect(moduleDisplayName(null)).toBeUndefined();
    expect(moduleDisplayName('constructor')).toBeUndefined();
  });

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
  const scan = vi.fn(async (_id: string, _request: string, options?: { expectedAccountId?: string }) => ({
    accountId: options?.expectedAccountId ?? 'fixture-account', signature: 'fixture-signature', response: 'fixture-response',
  }));
  vi.doMock('../../../node/frontend/on/signing', async original => ({
    ...await original<typeof import('../../../node/frontend/on/signing')>(),
    useChainSign: () => ({ signChain: scan, chainSignModal: null }),
  }));
  const bindings = { SharedSDK: await import("../frontend/index") };
  // 执行宿主真实初始化表达式，SDK字段只取真实公开index.ts。 / Execute the host's real initialization expression, and the SDK field only takes the real public index.ts.
  const onstate = join(import.meta.dirname, '../../../onstate');
  const main = readFileSync(join(onstate, 'src/frontend/main.tsx'), 'utf8');
  const initializer = main.match(/globalThis\.OnStatePlatform = (Object\.freeze\(\{[\s\S]*?\}\));/);
  if (!initializer) throw new Error('宿主公开对象初始化声明不存在');
  const sdk = runInNewContext(initializer[1], bindings) as Readonly<Record<string, unknown>>;
  const { AuthProvider, readStoredAuth } = await import('../../../node/frontend/on/auth');
  const { encodeCc58 } = await import('../../../node/frontend/on/codes');
  const citizenPayAccount = '0x' + '22'.repeat(32);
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
  // 实际产物的页签、发起按钮文案与顺序。表决从提案详情进入。
  const reserveTabs = ['工作台', '公民付', '账户管理', '任职管理', '岗位管理', '机构管理'];
  const rosterPersonCid = 'CN220-CTZN2-198805200-2026';
  const { operationDialog } = JSON.parse(readFileSync(join(onstate, 'src/tests/layout.json'), 'utf8')) as {
    operationDialog: { workbenchWidth: number; issuanceWidth: number };
  };
  const reserveLayout = JSON.parse(readFileSync(join(onstate, 'src/tests/layout.json'), 'utf8')).reserveWorkspaces as
    Record<string, { proposalCardBackground: string; wideColumns: number; roster: { roleCode: string; fixtureSeats: number } }>;
  const reserveActions: Record<string, readonly string[]> = {
    nrc: ['转账', '安全基金转账', '两和基金转账', '决议销毁', '决议发行', '验证密钥', '协议升级'],
    prc: ['转账', '决议销毁', '决议发行', '验证密钥', '协议升级'],
    prb: ['转账', '决议销毁'],
  };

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
      expect(description.frontend_exports).toEqual([description.frontend_workspace, id[0].toUpperCase() + id.slice(1) + 'PublicWorkspace']);
      expect(description.workspaces).toEqual({ [reserve.code]: { kind: reserve.kind, sections: reserve.sections } });
      type ReserveRoute = { path: string; methods: string[]; group: string; body_limit: number };
      const golden = JSON.parse(readFileSync(join(onstate,id,'tests/routes.json'),'utf8')) as ReserveRoute[];
      const actual = description as unknown as { routes: ReserveRoute[]; signing: unknown };
      expect(actual.routes.map(({path,methods,group,body_limit}) => ({path,methods:methods.map(method => method.toLowerCase()),group,body_limit}))).toEqual(
        golden.map(({path,methods,group,body_limit}) => ({path,methods,group,body_limit})),
      );
      const purpose = id.toUpperCase() + '_WORKSPACE_GOVERNANCE';
      expect(actual.signing).toEqual({
        receipt_purposes: [purpose],
        historical_ballot: {
          purpose,
          routes: [['POST', 'prepare'], ['POST', 'recover'], ['GET', 'receipt']]
            .map(([method, name]) => ({ method, path: '/api/onstate/' + id + '/governance/' + name })),
        },
      });
    }
    const base = '/modules/' + description.id + '/';
    assets.push({ id: description.id, version: description.version, interface_version: description.interface_version,
      exports: description.frontend_exports, workspace: description.frontend_workspace, institution_codes: Object.keys(description.workspaces), script: base + 'module.js', stylesheet: base + 'module.css' });
    scripts.set(base + 'module.js', readFileSync(join(directory, 'frontend/module.js'), 'utf8'));
  }
  expect(assets.length).toBeGreaterThan(0);
  const sharedModules: Record<string, import('../frontend/modules').LoadedModule> = Object.create(null);
  let detectSignature: Parameters<typeof bindings.SharedSDK.CitizenSignatureModal>[0]['onDetected'] | undefined;
  const platform = { ...sdk, CitizenSignatureModal(props: Parameters<typeof bindings.SharedSDK.CitizenSignatureModal>[0]) {
    detectSignature = props.onDetected;
    return React.createElement(bindings.SharedSDK.CitizenSignatureModal, props);
  } };
  const sandbox = createContext({ OnStatePlatform: Object.freeze(platform), OnStateModules: sharedModules, console,
    setTimeout, clearTimeout, setInterval, clearInterval, URL, URLSearchParams, TextEncoder, TextDecoder,
    AbortController, AbortSignal, Headers });
  const dom = { window, document };
  vi.stubGlobal('OnStateModules', sharedModules);
  vi.stubGlobal('window', { location: { href: 'https://onstate.crcfrcn.com/', origin: 'https://onstate.crcfrcn.com' } });
  const resourceDocument = {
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
  };
  vi.stubGlobal('document', resourceDocument);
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
        expect(html).not.toContain('导入原投票文件');
        expect(html).toContain('工作台操作按钮');
        const tabPositions = reserveTabs.map(title => html.indexOf('>' + title + '</button>'));
        expect(tabPositions.every(position => position >= 0)).toBe(true);
        expect(tabPositions).toEqual([...tabPositions].sort((left, right) => left - right));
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
        let proposalReads = 0;
        let rosterActivated = false;
        let payFallback: 'account' | 'empty' | 'error' = 'account';
        const receiptRequests: string[] = [];
        const optionsReads: string[] = [];
        const prepares: Record<string, unknown>[] = [];
        const submissions: Record<string, unknown>[] = [];
        const ownInstitution = '/api/node/institutions/' + auth.institutionCidNumber;
        const governanceBase = `/api/onstate/${asset.id}/governance`;
        fetcher.mockImplementation(async (input, init) => {
          const url = new URL(String(input), dom.window.location.origin);
          if (url.pathname === governanceBase + '/grandpa') {
            expect(init?.method).toBe('POST');
            const body = JSON.parse(String(init?.body));
            let data: unknown = { pending: false };
            if (body.action === 'begin') {
              expect(new Headers(init?.headers).get(PASSKEY_ASSERTION_HEADER)).toBe('fake-passkey-assertion');
              expect(body).toEqual({ action: 'begin', role: 'LR', password: '测试节点密码',
                emergency: false, all_administrators: true });
              data = { draftId: 'fixture-draft', oldPublicKey: 'former', newPublicKey: 'replacement',
                signers: [{ role: 'LR', person: auth.personCid, account: auth.accountId }] };
            } else if (body.action === 'approval') {
              expect(body).toEqual({ action: 'approval', draft: 'fixture-draft', role: 'LR', person: auth.personCid });
              data = { requestId: 'fixture-approval', requestJson: '{}' };
            } else if (body.action === 'collect') {
              expect(body).toEqual({ action: 'collect', draft: 'fixture-draft', approval: 'fixture-approval', response: 'fixture-response' });
              data = { ready: true };
            } else {
              expect(body).toEqual({ action: 'status' });
            }
            return new Response(JSON.stringify({ code: 0, data }));
          }
          if (url.pathname === governanceBase + '/prepare') {
            expect(init?.method).toBe('POST');
            expect(new Headers(init?.headers).get(PASSKEY_ASSERTION_HEADER)).toBe('fake-passkey-assertion');
            const body = JSON.parse(String(init?.body));
            prepares.push(body);
            return new Response(JSON.stringify({ code: 0, data: {
              requestId: `fixture-${body.kind}`, signRequest: JSON.stringify({ e: 4000000000 }),
            } }));
          }
          if (url.pathname === '/api/node/chain/submit') {
            expect(init?.method).toBe('POST');
            const body = JSON.parse(String(init?.body));
            submissions.push(body);
            expect(body).toEqual({ requestId: `fixture-${prepares.at(-1)?.kind}`,
              accountId: auth.accountId, signature: 'fixture-signature' });
            return new Response(JSON.stringify({ code: 0, data: { txHash: 'fixture-tx' } }));
          }
          expect(init?.method ?? 'GET').toBe(url.pathname === governanceBase + '/activation' ? 'POST' : 'GET');
          if (url.pathname === governanceBase + '/options') {
            const kind = url.searchParams.get('kind');
            expect(['issuance', 'upgrade']).toContain(kind);
            optionsReads.push(kind!);
            const data = kind === 'issuance' ? { recipients: [{ shortName: '中枢省储委会', cidNumber: 'ZS001-PRC0E-016974075-2026', accountId: '0x54bad80b12cedbf7a1569fb96d18d90c4793949a356eb16c6304841af81001dd' }] } : { pow: { injectedFixture: 8 } };
            return new Response(JSON.stringify({ code: 0, data }));
          }
          if (url.pathname === governanceBase + '/receipt') {
            expect(url.searchParams.get('requestId')).toBe('original');
            expect(url.searchParams.get('accountId')).toBe(auth.accountId);
            receiptRequests.push(url.pathname);
            return new Response(JSON.stringify({ code: 0, data: { status: receiptStatus } }));
          }
          let data: unknown;
          switch (url.pathname) {
            case governanceBase + '/activation': {
              expect(init?.method).toBe('POST');
              expect(new Headers(init?.headers).has('authorization')).toBe(false);
              expect(url.searchParams.get('cid')).toBe(auth.institutionCidNumber);
              const body = JSON.parse(String(init?.body));
              expect(body.person).toBe(rosterPersonCid);
              if (body.action === 'begin') {
                data = { requestId: 'fixture-role-access', requestJson: JSON.stringify({ p: 'QR_V1', k: 1,
                  i: 'fixture-role-access', e: Math.floor(Date.now() / 1000) + 300,
                  b: { a: 900, s: 0, u: 'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA', d: 'b25zdGF0ZQ' } }) };
              } else {
                expect(body).toEqual({ action: 'verify', person: rosterPersonCid,
                  request_id: 'fixture-role-access', response: 'fixture-wallet-proof' });
                rosterActivated = true;
                data = { activated: true };
              }
              break;
            }
            case governanceBase + '/public': {
              const view = url.searchParams.get('view');
              const cid = url.searchParams.get('cid');
              const cursor = url.searchParams.get('start');
              if (view === 'institutions') {
                data = [{ cid: auth.institutionCidNumber, province: '本省' }];
                if (asset.id !== 'nrc') (data as unknown[]).push({ cid: 'other-province', province: '另一省' });
              } else if (view === 'proposals') {
                expect([auth.institutionCidNumber, 'other-province']).toContain(cid);
                if (cursor === 'proposal-error') return new Response(JSON.stringify({ code: 1, message: '提案分页测试失败' }), { status: 503 });
                proposalReads++;
                data = { items: [{ proposalId: cursor ? '8' : '7',
                  displayId: cid === 'other-province' ? '另一省提案' : cursor ? '第二页提案' : '本机构提案',
                  kindLabel: '内部表决', status: 0, statusLabel: '投票中', summary: '公开摘要',
                  card: { actionLabel: '转账', amountFen: '1234', remark: '公开备注' } }],
                  nextStartId: cursor ? 'proposal-error' : 'proposal-next' };
              } else if (view === 'roster') {
                expect([auth.institutionCidNumber, 'other-province']).toContain(cid);
                expect(new Headers(init?.headers).has('authorization')).toBe(false);
                const { roleCode, fixtureSeats } = reserveLayout[asset.id].roster;
                data = { cid, roleCode, roleActive: true, seats: fixtureSeats, termRequired: true, balanceUnavailable: false,
                  assignments: [{
                    personCid: rosterPersonCid, familyName: cid === 'other-province' ? '另省' : '测试', givenName: '人员',
                    accountId: citizenPayAccount, effective: true, activated: cid === 'other-province' || rosterActivated, balanceFen: '0', assignmentSourceLabel: '创世', termStart: 1, termEnd: 2,
                  }, {
                    personCid: 'CN951-CTZN1-539598435-2026', familyName: '另', givenName: '一位',
                    accountId: null, effective: false, activated: false, balanceFen: null, assignmentSourceLabel: '决议', termStart: 0, termEnd: 0,
                  }] };
              } else if (view === 'options') {
                data = { recipients: [{ shortName: '中枢省储委会', cidNumber: 'ZS001-PRC0E-016974075-2026',
                  accountId: '0x54bad80b12cedbf7a1569fb96d18d90c4793949a356eb16c6304841af81001dd' }] };
              } else if (view === 'institution') {
                data = { representative: null, accounts: [{ accountName: '公民付账户', accountId: '机构账户', accountKind: 'pay' }],
                  roles: [{ roleName: '公开岗位', roleCode: 'DIRECTOR', seats: 1, assignments: [] }] };
              } else {
                expect([auth.institutionCidNumber, 'other-province']).toContain(cid);
                data = { meta: { proposalId: url.searchParams.get('id'), status: 0 }, voteRoles: ['原岗位'],
                  frozenVoteView: { scopeError: null, profileError: null, roles: [{
                    cidNumber: cid, roleCode: 'COMMITTEE_MEMBER', roleName: '委员', historicalWallets: false, error: null,
                    voters: [{ personCid: rosterPersonCid, accountId: citizenPayAccount, vote: false, voteError: null,
                      balanceFen: '123456', profile: { familyName: '冻结', givenName: '成员',
                        source: '创世', termRequired: true, termStart: 1, termEnd: 2 } }],
                  }] } };
              }
              break;
            }
            case '/api/onstate/citizenpay/context':
              data = { cid: auth.institutionCidNumber, kind: 'institution', account: citizenPayAccount,
                compatible: true, qr: '' }; break;
            case '/api/onstate/citizenpay/receipts':
              data = { items: [], page: 1, pageSize: 10, total: 0 }; break;
            case '/api/node/institutions/own':
              if (payFallback === 'error') return new Response(JSON.stringify({ code: 1, message: '账户测试失败' }), { status: 503 });
              data = { institution: { cidNumber: auth.institutionCidNumber, institutionCode: golden.code, fullName: '夹具机构' },
                accounts: [
                  { cidNumber: '其他机构', accountKind: 'pay', accountName: '公民付账户', accountId: '其他机构账户' },
                  ...(payFallback === 'account'
                    ? [{ cidNumber: auth.institutionCidNumber, accountKind: 'pay', accountName: '公民付账户', accountId: '本机构备用地址' }] : []),
                ] }; break;
            case '/api/node/cid/labels': data = { institutionLabels: [] }; break;
            case ownInstitution + '/accounts': data = []; break;
            case ownInstitution + '/account-operations': data = { items: [] }; break;
            case ownInstitution + '/governance':
              data = { cidNumber: auth.institutionCidNumber, roles: [], proposerRoles: [] }; break;
            default: throw new Error(`产物界面发起非预期请求 ${url.pathname}`);
          }
          return new Response(JSON.stringify({ code: 0, data }));
        });
        try {
          const render = (session = auth) => root.render(React.createElement(AuthProvider, null,
            withLayout(React.createElement(View, { auth: session, capabilities, passkeyRegistered: true }))));
          await React.act(async () => render());
          const tabs = () => Array.from(container.querySelectorAll<HTMLButtonElement>('[role="tab"]'));
          const selected = () => tabs().find(tab => tab.getAttribute('aria-selected') === 'true');
          const buttons = () => Array.from(container.querySelectorAll<HTMLButtonElement>('[aria-label="工作台操作按钮"] button'));
          const query = () => Array.from(container.querySelectorAll('button')).find(button => button.textContent === '查询结果')!;
          expect(tabs().map(tab => tab.textContent)).toEqual(reserveTabs);
          expect(selected()?.textContent).toBe('工作台');
          expect(buttons().map(button => button.textContent)).toEqual(reserveActions[asset.id]);
          expect(buttons()[0].disabled).toBe(true);
          expect(container.querySelector<HTMLElement>('.ant-card-extra [aria-label="工作台操作按钮"]')?.style.justifyContent).toBe('flex-end');

          await React.act(async () => query().click());
          expect(container.textContent).toContain('结果未知');
          expect(dom.window.localStorage.getItem(key + ':original')).not.toBeNull();

          const click = async (text: string) => {
            const button = Array.from(container.querySelectorAll('button')).find(item => item.textContent === text || item.getAttribute('aria-label') === text)!;
            expect(button).toBeDefined();
            await React.act(async () => button.click());
          };
          async function verifySeatPages(panel: Element) {
            const seats = reserveLayout[asset.id].roster.fixtureSeats;
            const rows = () => Array.from(panel.querySelectorAll('article'));
            const pager = panel.querySelector<HTMLElement>('.ant-card-body [data-directory-pager]')!;
            expect(panel.querySelector('.ant-card-extra [data-directory-pager]')).toBeNull();
            expect(pager.style.justifyContent).toBe('flex-end');
            const pageButton = (text: string) => [...pager.querySelectorAll('button')]
              .find(button => button.textContent?.replace(/\s+/gu, '') === text)!;
            const seatNumbers: number[] = [];
            for (let offset = 0; offset < seats; offset += 20) {
              const currentRows = rows();
              expect(currentRows).toHaveLength(Math.min(20, seats - offset));
              seatNumbers.push(...currentRows.map(card => Number(card.querySelector('[class$="-roster-index"]')?.textContent)));
              expect(pager.textContent).toContain('第' + (offset / 20 + 1) + '页');
              if (offset + 20 < seats) await React.act(async () => pageButton('下一页').click());
            }
            expect(seatNumbers).toEqual(Array.from({ length: seats }, (_, index) => index + 1));
            expect(rows().at(-1)?.getAttribute('aria-label')).toBe('第 ' + seats + ' 席 暂无任职');
            expect(rows().at(-1)?.querySelector('button')).toBeNull();
            expect(pageButton('下一页').disabled).toBe(true);
            await React.act(async () => pageButton('首页').click());
            return rows();
          }
          await click('查看提案 本机构提案');
          expect(container.querySelector('[aria-label="提案列表"]')?.hasAttribute('hidden')).toBe(true);
          expect(container.querySelector('[aria-label="提案详情"]')?.textContent).toContain('公开摘要');
          const back = [...container.querySelectorAll('[aria-label="提案详情"] button')].find(item => item.textContent === '返回');
          expect(back?.querySelector('img[alt=""]')?.getAttribute('src')).toMatch(/left\.svg|^data:image\/svg\+xml/);
          await click('返回');
          const next = [...container.querySelectorAll('button')].find(item => item.textContent === '下一页提案');
          expect(next?.querySelector('img[alt=""]')?.getAttribute('src')).toMatch(/right\.svg|^data:image\/svg\+xml/);
          await click('下一页提案');
          expect(container.textContent).toContain('第二页提案');
          await click('下一页提案');
          expect(container.textContent).toContain('提案分页测试失败');
          expect(container.textContent).toContain('第二页提案');
          expect(dom.window.localStorage.getItem(key + ':original')).not.toBeNull();

          // 键盘可进入机构信息，其他管理页签装配本机构的共用界面。
          await React.act(async () => selected()?.dispatchEvent(new dom.window.KeyboardEvent('keydown', { key: 'End', bubbles: true })));
          expect(selected()?.textContent).toBe('机构管理');
          expect(container.textContent).toContain('机构全称');
          for (const [title, panelHeading] of [
            ['公民付', '公民付'], ['账户管理', '账户管理'], ['任职管理', asset.id === 'prb' ? '董事列表' : '委员列表'], ['岗位管理', '链上岗位'],
          ]) {
            await React.act(async () => tabs().find(tab => tab.textContent === title)?.click());
            expect(selected()?.textContent).toBe(title);
            const panel = container.querySelector('[role="tabpanel"]:not([hidden])');
            expect(panel?.textContent).toContain(panelHeading);
          }
          await React.act(async () => selected()?.dispatchEvent(new dom.window.KeyboardEvent('keydown', { key: 'Home', bubbles: true })));
          expect(selected()?.textContent).toBe('工作台');
          expect(container.textContent).toContain('结果未知');
          expect(proposalReads).toBe(2);

          // 独立产物可用时核对实际公民付界面；缺失或装载失败时核对降级。
          const installedPay = sharedModules.citizenpay;
          const payAsset = assets.find(asset => asset.id === 'citizenpay');
          const head = dom.document.head;
          const append = head.append.bind(head);
          let failedLoads = 0;
          if (installedPay) {
            await click('公民付');
            expect(container.textContent).toContain(encodeCc58(citizenPayAccount));
            expect(container.textContent).not.toContain('公民付模块暂不可用');
            await click('工作台');
            delete sharedModules.citizenpay;
          }
          const failPayLoad = vi.spyOn(head, 'append').mockImplementation((...elements) => {
            const script = elements.find((element): element is HTMLScriptElement =>
              typeof element !== 'string' && element.nodeName === 'SCRIPT'
              && new URL((element as HTMLScriptElement).src).pathname === '/modules/citizenpay/module.js');
            if (script) {
              failedLoads++;
              script.dispatchEvent(new dom.window.Event('error'));
            } else {
              append(...elements);
            }
          });
          try {
            for (const [state, label] of [
              ['account', '本机构备用地址'], ['empty', '本机构无公民付账户'], ['error', '读取本机构公民付账户失败'],
            ] as const) {
              payFallback = state;
              await click('公民付');
              await vi.waitFor(() => {
                expect(container.textContent).toContain('公民付模块暂不可用');
                expect(container.textContent).toContain(label);
              });
              expect(container.textContent).not.toContain('其他机构账户');
              await click('工作台');
            }
            if (payAsset) expect(failedLoads).toBeGreaterThan(0);
          } finally {
            failPayLoad.mockRestore();
            payFallback = 'account';
            if (installedPay) {
              const originalFetch = fetcher.getMockImplementation()!;
              vi.stubGlobal('document', resourceDocument);
              fetcher.mockImplementation(async input => {
                expect(input).toBe('/api/onstate/host/health');
                return new Response(JSON.stringify({ code: 0, data: { modules: assets } }));
              });
              try {
                await loader.loadOnstateView('citizenpay', 'CitizenPayPanel', true);
              } finally {
                fetcher.mockImplementation(originalFetch);
                vi.stubGlobal('document', dom.document);
              }
            }
          }

          // 模拟页面重新挂载后仍能按原 ID 查询，终态只清理该笔记录。
          await React.act(async () => root.render(null));
          await React.act(async () => render());
          expect(query()).toBeDefined();
          expect(dom.window.localStorage.getItem(key + ':original')).not.toBeNull();
          receiptStatus = 'finalized_failed';
          await React.act(async () => query().click());
          expect(container.textContent).toContain('链上执行失败');
          expect(dom.window.localStorage.getItem(key + ':original')).toBeNull();
          expect(receiptRequests).toHaveLength(2);

          const authorized = { ...auth, roleCodes: [...auth.roleCodes, 'ACCOUNT_ADMINISTRATOR',
            asset.id === 'prb' ? 'DIRECTOR' : 'COMMITTEE_MEMBER'] };
          await React.act(async () => render(authorized));
          async function openOperation(title: string) {
            const button = buttons().find(candidate => candidate.textContent === title)!;
            expect(button.disabled).toBe(false);
            await React.act(async () => button.click());
            const form = container.querySelector<HTMLFormElement>(`form[aria-label="${title}"]`);
            expect(form).not.toBeNull();
            return form!;
          }

          async function submitOperation(form: HTMLFormElement, kind: string, input: Record<string, unknown>) {
            const role = (form.elements.namedItem('role') as HTMLSelectElement).value;
            const previous = submissions.length;
            await React.act(async () => form.dispatchEvent(new dom.window.Event('submit', { bubbles: true, cancelable: true })));
            expect(prepares.at(-1)).toEqual({ kind, role, input });
            expect(submissions).toHaveLength(previous + 1);
          }
          function fill(form: HTMLFormElement, name: string, value: string) {
            (form.elements.namedItem(name) as HTMLInputElement).value = value;
          }

          const transfer = await openOperation('转账');
          fill(transfer, 'recipient', 'fixture-payee');
          fill(transfer, 'amount', '1200');
          await submitOperation(transfer, 'transfer', { recipient: 'fixture-payee', amount: '1200', remark: '' });

          const destroy = await openOperation('决议销毁');
          fill(destroy, 'amount', '2100');
          await submitOperation(destroy, 'destroy', { recipient: '', amount: '2100', remark: '' });
          if (asset.id === 'nrc') {
            for (const [title, kind] of [['安全基金转账', 'safety_fund'], ['两和基金转账', 'reconciliation_fund']]) {
              const fund = await openOperation(title);
              fill(fund, 'recipient', 'fixture-payee');
              fill(fund, 'amount', '1234');
              await submitOperation(fund, kind, { recipient: 'fixture-payee', amount: '1234', remark: '' });
            }
          }
          if (asset.id !== 'prb') {
            const issuance = await openOperation('决议发行');
            fill(issuance, 'reason', '测试发行');
            expect(issuance.textContent).toContain('中枢省储委会');
            fill(issuance, '0x54bad80b12cedbf7a1569fb96d18d90c4793949a356eb16c6304841af81001dd', '4,500');
            await submitOperation(issuance, 'issuance', { reason: '测试发行', allocations: [{ account: '0x54bad80b12cedbf7a1569fb96d18d90c4793949a356eb16c6304841af81001dd', amount: '4500' }] });

            const upgrade = await openOperation('协议升级');
            fill(upgrade, 'reason', '测试升级');
            const wasm = new File([new Uint8Array([0, 97, 115, 109])], 'fixture.wasm');
            Object.defineProperty(wasm, 'arrayBuffer', { value: async () => new Uint8Array([0, 97, 115, 109]).buffer });
            const originalGet = FormData.prototype.get;
            const capturedFile = vi.spyOn(FormData.prototype, 'get').mockImplementation(function (this: FormData, name) {
              return name === 'wasm' ? wasm : originalGet.call(this, name);
            });
            try {
              await submitOperation(upgrade, 'upgrade', { reason: '测试升级', wasm: 'AGFzbQ==', pow: { injectedFixture: 8 } });
            } finally { capturedFile.mockRestore(); }

            const keyForm = await openOperation('验证密钥');
            const keyRoles = keyForm.elements.namedItem('role') as HTMLSelectElement;
            expect([...keyRoles.options].map(option => option.text)).toEqual(['选择岗位', '法定代表人', '系统管理员']);
            fill(keyForm, 'role', 'LR');
            fill(keyForm, 'password', '测试节点密码');
            (keyForm.elements.namedItem('allAdministrators') as HTMLInputElement).checked = true;
            await React.act(async () => keyForm.dispatchEvent(new dom.window.Event('submit', { bubbles: true, cancelable: true })));
            const collect = Array.from(container.querySelectorAll('button')).find(button => button.textContent?.endsWith('联署') && button.textContent?.startsWith('法定代表人'))!;
            await React.act(async () => collect.click());
            await click('签名提交换钥');
            expect(prepares.at(-1)).toEqual({ kind: 'grandpa', role: 'LR', input: { draft: 'fixture-draft' } });
            expect(optionsReads).toEqual(['issuance', 'upgrade']);
          }

          // 真实模块公开入口直接显示六项导航，浏览不携带机构凭据。
          const Public = loader.publicGovernanceView(asset.id);
          if (!Public) throw new Error('缺少公开治理工作台导出');
          fetcher.mockClear();
          await React.act(async () => root.render(React.createElement(Public)));
          expect(tabs().map(tab => tab.textContent)).toEqual(reserveTabs);
          const workbenchPanel = container.querySelector('[role="tabpanel"]:not([hidden])')!;
          expect(workbenchPanel.textContent).not.toContain(loader.moduleDisplayName(asset.id)!);
          expect(workbenchPanel.querySelector('.ant-card-head-title')?.textContent).toBe('提案列表');
          expect(workbenchPanel.querySelector('h3')?.textContent).not.toBe('提案列表');
          expect(workbenchPanel.textContent).toContain('公民付转账');
          const card = container.querySelector<HTMLButtonElement>('button[aria-label="查看提案 本机构提案"]')!;
          expect(card.textContent).toContain('内部表决');
          expect(card.textContent).toContain('12.34');
          expect(card.textContent).toContain('公开备注');
          expect(dom.window.getComputedStyle(card).backgroundColor).toBe(reserveLayout[asset.id].proposalCardBackground);
          expect([...container.querySelectorAll('style')].some(style => style.textContent?.includes(
            `.${asset.id}-proposal-grid { grid-template-columns: repeat(${reserveLayout[asset.id].wideColumns}, minmax(0, 1fr)); }`
          ))).toBe(true);
          const panel = container.querySelector<HTMLElement>('[role="tabpanel"]:not([hidden])')!;
          panel.scrollTop = 46;
          await click('查看提案 本机构提案');
          expect(container.querySelector('[aria-label="提案详情"]')?.textContent).toContain('公开摘要');
          const publicVoter = container.querySelector('[aria-label="提案人员"] article')!;
          expect(publicVoter.textContent).toContain('冻结成员');
          expect(publicVoter.textContent).toContain('1970/01/02-1970/01/03');
          expect(publicVoter.textContent).toContain('反对');
          expect(publicVoter.textContent).toContain('绑定主账户');
          expect(publicVoter.textContent).toContain(encodeCc58(citizenPayAccount));
          expect(container.textContent).not.toContain('管理员投票状态');
          expect(panel.scrollTop).toBe(0);
          expect(buttons()).toHaveLength(0);
          const detailBack = [...container.querySelectorAll('[aria-label="提案详情"] button')].find(item => item.textContent === '返回');
          expect(detailBack?.querySelector('img[alt=""]')?.getAttribute('src')).toMatch(/left\.svg|^data:image\/svg\+xml/);
          await click('返回');
          expect(panel.scrollTop).toBe(46);
          expect(dom.window.document.activeElement).toBe(card);
          const oldButtons = ['刷新', '查看及签署付款', '确认付款'];
          expect([...container.querySelectorAll('button')].some(button => oldButtons.includes(button.textContent?.replace(/\s/g, '') ?? ''))).toBe(false);
          expect(container.textContent).not.toContain('使用历史票据表决');
          expect(fetcher.mock.calls.map(([path]) => new URL(String(path), 'https://fixture.test').pathname))
            .toEqual(Array(3).fill(governanceBase + '/public'));
          expect(fetcher.mock.calls.every(([, init]) => !new Headers(init?.headers).has('authorization'))).toBe(true);
          for (const tab of ['公民付', '账户管理', '任职管理', '岗位管理', '机构管理']) {
            await click(tab);
            const publicPanel = container.querySelector('[role="tabpanel"]:not([hidden])')!;
            expect(publicPanel.querySelector('[data-citizen-login-card]')).toBeNull();
            if (tab === '公民付') expect(publicPanel.querySelector('.ant-descriptions')?.textContent).toContain('机构公民付账户');
            if (tab === '账户管理') {
              expect(publicPanel.querySelector('table')?.textContent).toContain('账户地址');
              expect([...publicPanel.querySelectorAll('button')].some(button => button.textContent === '增加')).toBe(true);
            }
            if (tab === '岗位管理') {
              expect(publicPanel.querySelector('table')?.textContent).toContain('有效任职');
              expect([...publicPanel.querySelectorAll('.ant-card-extra button')].some(button => button.textContent === '添加')).toBe(true);
            }
            if (tab === '机构管理') {
              expect(publicPanel.querySelector('.ant-descriptions')?.textContent).toContain('身份CID号');
              const representative = publicPanel.querySelector('[aria-label="法定代表人"]');
              expect(representative?.querySelector('.representative-portrait')).toBeTruthy();
              expect(representative?.querySelector('.ant-descriptions')?.textContent).toContain('姓名');
            }
            if (tab === '任职管理') {
              const seats = reserveLayout[asset.id].roster.fixtureSeats;
              const cards = await verifySeatPages(publicPanel);
              expect(publicPanel.textContent).toContain('共 ' + seats + ' 席');
              expect(cards[0].textContent).toContain('测试人员');
              expect(cards[0].textContent).toContain('创世');
              expect(cards[0].textContent).toContain('绑定主账户');
              expect(cards[0].textContent).toContain('1970/01/02-1970/01/03');
              expect(cards[0].textContent).toContain('0.00');
              expect(cards[0].textContent).toContain(encodeCc58(citizenPayAccount));
              expect(cards[0].querySelector('[data-identity-cid]')?.getAttribute('data-identity-cid')).toBe(rosterPersonCid);
              expect(cards[1].textContent).toContain('待写入');
              expect(cards[1].textContent).toContain('无有效绑定');
              expect(cards[1].textContent).toContain('账户余额—');
              const activation = cards[0].querySelector('button')!;
              expect(activation.textContent).toBe('激活');
              expect(activation.disabled).toBe(false);
              expect(cards[1].querySelector('button')?.disabled).toBe(true);
              expect(fetcher.mock.calls.some(([path]) => String(path).includes('/activation?'))).toBe(false);
              await React.act(async () => activation.click());
              const activationDialog = dom.window.document.querySelector('[role="dialog"]')!;
              expect(activationDialog, publicPanel.querySelector('[role="alert"]')?.textContent ?? JSON.stringify(fetcher.mock.calls.map(([path]) => String(path)))).not.toBeNull();
              expect(activationDialog.textContent).toContain('激活 ·');
              expect(activationDialog.querySelector('[data-citizen-login-card]')).toBeNull();
              expect(detectSignature).toBeTypeOf('function');
              await React.act(async () => { await detectSignature?.('fixture-wallet-proof'); });
              expect(cards[0].textContent).toContain('已激活');
            }
          }
          await click('工作台');
          await click(reserveActions[asset.id][0]);
          const dialogs = dom.window.document.querySelector('[role="dialog"]');
          expect((dialogs as HTMLElement | null)?.style.width).toBe(`min(${operationDialog.workbenchWidth}px, 96vw)`);
          expect(dialogs?.querySelector('form[aria-label="转账"]')).toBeTruthy();
          expect(dialogs?.querySelector('[data-citizen-login-card]')).toBeNull();
          expect(dialogs?.textContent).not.toContain('扫描签名钱包账户码');
          expect(dialogs?.querySelector('.ant-modal-footer')).toBeNull();
          expect(dialogs?.querySelector<HTMLElement>('.ant-modal-header')?.style.borderBottomWidth).toBe('1px');
          expect(dialogs?.querySelector('button[aria-label="扫描账户码"]')).toBeTruthy();
          const cancel = [...dialogs!.querySelectorAll<HTMLButtonElement>('.ant-modal-header button')]
            .find(item => item.textContent === '取消');
          expect(cancel).toBeDefined();
          await React.act(async () => cancel!.click());
          if (asset.id !== 'prb') {
            await click('决议发行');
            const issuance = dom.window.document.querySelector('form[aria-label="决议发行"]')!.closest<HTMLElement>('[role="dialog"]')!;
            expect(issuance.style.width).toBe(`min(${operationDialog.issuanceWidth}px, 96vw)`);
            const close = [...issuance.querySelectorAll<HTMLButtonElement>('.ant-modal-header button')].find(button => button.textContent === '取消')!;
            await React.act(async () => close.click());
          }
          if (asset.id !== 'nrc') {
            await click('选择省级机构');
            const trigger = container.querySelector<HTMLButtonElement>('[aria-label="选择省级机构"]')!;
            expect(trigger.getAttribute('aria-expanded')).toBe('true');
            await React.act(async () => trigger.dispatchEvent(new dom.window.KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true })));
            expect(dom.window.document.activeElement?.textContent).toBe('本省');
            await React.act(async () => dom.window.document.activeElement?.dispatchEvent(
              new dom.window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true })));
            expect(trigger.getAttribute('aria-expanded')).toBe('false');
            await click('选择省级机构');
            await click('另一省');
            expect(trigger.textContent).toBe('另一省');
            expect(container.textContent).toContain('另一省提案');
            expect(container.textContent).not.toContain('本机构提案');
            await click('任职管理');
            expect(container.textContent).toContain('另省人员');
            expect(container.textContent).toContain('已激活');
            expect(container.textContent).not.toContain('测试人员');
            await verifySeatPages(container.querySelector('[role="tabpanel"]:not([hidden])')!);
          }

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
              const title=dialog.querySelector<HTMLElement>('[data-operation-title]')!;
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
          expect(back.querySelector('img[alt=""]')?.getAttribute('src')).toMatch(/left\.svg|^data:image\/svg\+xml/);
          expect(back.classList.contains('ant-btn-text')).toBe(true);
          expect(panel().textContent).toContain('fixture-hash');
          await click('返回列表');
          expect(pager().textContent).toContain('第2页');
          await click('机构管理',container);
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
  } finally { fetcher.mockRestore(); vi.doUnmock('../../../node/frontend/on/signing'); vi.unstubAllGlobals(); }
}, 60000);
