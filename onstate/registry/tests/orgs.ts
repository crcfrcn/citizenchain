import { describe, expect, it, onTestFinished, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { SECURITY_GRANT_HEADER, PASSKEY_ASSERTION_HEADER } from '@citizenchain/onstate-platform/testing';
import type { GovernanceState } from '@citizenchain/onstate-platform/institutions/governance';

// 验证注册局普通业务的登记请求和提交状态。


const regPerson=(n:number)=>`CN220-CTZN2-${String(198805200+n).padStart(9,'0')}-2026`;
const regIdentity={personCid:regPerson(8),walletEpoch:'1',roleCodes:['FEDERAL_REGISTRY_COMMISSIONER'],occupyRoles:[{code:'FEDERAL_REGISTRY_COMMISSIONER',province:''}],scopeProvinceNames:['贵州省'],actorInstitutionCid:'ZS001-FRG07-249474503-2026'};

describe('机构本地资料与照片写入', () => {
  it('保存资料和上传照片只取一次Passkey，不请求冷签prepare或commit', async () => {
    const { updateInstitution, uploadLegalRepresentativePhoto } = await import('../frontend/orgs');
    const { assertPasskey } = await import('@citizenchain/onstate-platform/authentication/passkeyClient');
    const auth = { setupRequired: false, accessToken: 'fixture-session' } as never;
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async () => new Response(JSON.stringify({ code: 0, data: {} })));
    try {
      for (const run of [() => updateInstitution(auth, 'fixture', { clearParent: true }), () => uploadLegalRepresentativePhoto(auth, new File(['photo'], 'photo.png', { type: 'image/png' }))]) {
        fetcher.mockClear(); vi.mocked(assertPasskey).mockClear();
        await run();
        expect(assertPasskey).toHaveBeenCalledTimes(1);
        expect(fetcher).toHaveBeenCalledTimes(1);
        const [path, init] = fetcher.mock.calls[0];
        expect(String(path)).toMatch(/^\/api\/onstate\/registry\/institutions\//);
        const headers = new Headers(init?.headers);
        expect(headers.get(PASSKEY_ASSERTION_HEADER)).toBe('fake-passkey-assertion');
        expect(headers.has(SECURITY_GRANT_HEADER)).toBe(false);
      }
    } finally { fetcher.mockRestore(); vi.mocked(assertPasskey).mockClear(); }
  });
});

describe('机构信息通用字段与法代分离', () => {
  const browserTest = process.env.ONSTATE_TEST_DOM ? it : it.skip;
  const detail = (patch: Record<string, unknown> = {}) => ({
    institution: {
      cidNumber: 'GZ018-UNIN1-000000001-2026', institutionCode: 'UNIN', category: 'PRIVATE_INSTITUTION',
      subjectProperty: 'F', status: 'ACTIVE', fullName: '合成机构全称', shortName: '合成简称',
      fullNameZh: '合成中文全称', shortNameZh: '合成中文简称', fullNameEn: 'Synthetic Full', shortNameEn: 'Synthetic',
      provinceName: '贵州省', cityName: '绥阳市', townName: '合成镇', p1: '0',
      createdAt: '2026-01-01T00:00:00Z', parentCidNumber: 'fixture-parent', ...patch,
    }, accounts: [], creatorFamilyName: '合成', creatorGivenName: '管理员', creatorInstitutionCode: 'CITY_REGISTRY',
  });
  const common = ['机构全称', '机构简称', '机构码', '中文全称', '中文简称', '机构类别', '英文全称', '英文简称', '主体状态', '身份CID号', '盈利属性', '辖区', '创建时间', '创建用户'];

  browserTest('各类机构保持相同前列，专属字段追加且信息表没有法代资料', async () => {
    vi.resetModules();
    const React = await import('react');
    const { renderToStaticMarkup } = await import('react-dom/server');
    const { createRequire } = await import('node:module');
    const { JSDOM } = createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
    vi.doMock('@citizenchain/onstate-platform/institutions/institutionLabels', async original => ({ ...await original<typeof import('@citizenchain/onstate-platform/institutions/institutionLabels')>(), useInstitutionCodeLabels: () => ({ UNIN: '非法人组织', FRG: '联邦注册局', CREG: '市注册局' }) }));
    try {
      const { InstitutionInfoTable } = await import('../frontend/orgs');
      const cases: [Record<string, unknown>, string[]][] = [
        [{ institutionCode: 'FRG', category: 'GOV_INSTITUTION', subjectProperty: 'G' }, []],
        [{ institutionCode: 'CREG', category: 'GOV_INSTITUTION', subjectProperty: 'G' }, []],
        [{ institutionCode: 'CGOV', category: 'GOV_INSTITUTION', subjectProperty: 'G' }, []],
        [{ institutionCode: 'GSCH', category: 'GOV_INSTITUTION', educationType: 'PRIMARY_SCHOOL' }, ['教育分类']],
        ...(['SOLE', 'PARTNERSHIP', 'COMPANY', 'CORPORATION', 'WELFARE', 'ASSOCIATION'] as const).map(privateType => [
          { institutionCode: 'SFGY', privateType, hasLegalPersonality: true }, ['私权类型', '法人资格'],
        ] as [Record<string, unknown>, string[]]),
        [{ privateType: 'PARTNERSHIP', partnershipKind: 'LIMITED', hasLegalPersonality: false }, ['私权类型', '法人资格', '合伙类型']],
        [{ institutionCode: 'SFSC', educationType: 'PRIMARY_SCHOOL', hasLegalPersonality: true }, ['教育分类', '法人资格']],
      ];
      for (const [patch, extra] of cases) {
        const html = renderToStaticMarkup(React.createElement(InstitutionInfoTable, { detail: detail(patch) as never }));
        const dom = new JSDOM(html);
        try {
          const columns = [...dom.window.document.querySelectorAll('.institution-information')];
          expect(columns).toHaveLength(1);
          const labels = [...columns[0].querySelectorAll('.ant-descriptions-item-label')].map(node => node.textContent);
          expect(labels).toEqual([...common, ...extra]);
          expect(columns[0].querySelectorAll('tr')[0].querySelectorAll('th')).toHaveLength(3);
          expect(dom.window.document.body.textContent).not.toContain('法定代表人');
          expect(dom.window.document.body.textContent).not.toContain('证件照');
          expect(dom.window.document.body.textContent).toContain('贵州省 / 绥阳市 / 合成镇');
        } finally { dom.window.close(); }
      }
      const html = renderToStaticMarkup(React.createElement(InstitutionInfoTable, { detail: detail({ shortName: null }) as never, showParent: true, parentName: '合成父机构' }));
      const dom = new JSDOM(html);
      try {
        const label = [...dom.window.document.querySelectorAll('th')].find(node => node.textContent === '机构简称')!;
        expect(label.nextElementSibling!.textContent).toBe('-');
        expect(dom.window.document.body.textContent).toContain('所属法人名称');
        expect(dom.window.document.body.textContent).toContain('所属法人CID');
      } finally { dom.window.close(); }
    } finally {
      vi.doUnmock('@citizenchain/onstate-platform/institutions/institutionLabels'); vi.resetModules();
    }
  });

  browserTest('所属法人编辑只提交本页字段，法代合并在机构信息下方', async () => {
    vi.resetModules();
    const { createRequire } = await import('node:module');
    const { JSDOM } = createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
    const dom = new JSDOM('<div id="root"></div>', { url: 'https://onstate.example.invalid/', pretendToBeVisual: true });
    const computed = dom.window.getComputedStyle.bind(dom.window);
    dom.window.getComputedStyle = (element: Element) => computed(element);
    dom.window.matchMedia = () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} });
    for (const name of ['window', 'document', 'navigator', 'HTMLElement', 'HTMLBodyElement', 'Element', 'ShadowRoot', 'SVGElement', 'getComputedStyle','Node','MutationObserver','requestAnimationFrame','cancelAnimationFrame']) vi.stubGlobal(name, dom.window[name]);
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    const React = await import('react');
    const { assertPasskey } = await import('@citizenchain/onstate-platform/authentication/passkeyClient');
    const assertion = vi.mocked(assertPasskey);
    assertion.mockClear();
    vi.doMock('@citizenchain/onstate-platform/controls/notice', async original => ({ ...await original<typeof import('@citizenchain/onstate-platform/controls/notice')>(), notice: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() } }));
    vi.doMock('@citizenchain/onstate-platform/institutions/institutionLabels', async original => ({ ...await original<typeof import('@citizenchain/onstate-platform/institutions/institutionLabels')>(), useInstitutionCodeLabels: () => ({ UNIN: '非法人组织' }) }));
    const signChain = vi.fn().mockResolvedValue({ accountId: regAccount(8), signature: 'fixture-signature' });
    const submitChainSign = vi.fn().mockResolvedValue({});
    let registrarCidNumber = regIdentity.actorInstitutionCid;
    vi.doMock('@citizenchain/onstate-platform/qr/useChainSign', async original => ({ ...await original<typeof import('@citizenchain/onstate-platform/qr/useChainSign')>(), useChainSign: () => ({ signChain, chainSignModal: null }), submitChainSign }));
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (url, init) => {
      if (String(url).includes('search-parents')) return new Response(JSON.stringify({ code: 0, data: [] }));
      if (String(url).endsWith('/governance')) return new Response(JSON.stringify({ code: 0, data: {
        ...registrationState(), cidNumber: detail().institution.cidNumber,
      } }));
      if (String(url).endsWith('/cid/meta')) return new Response(JSON.stringify({ code: 0, data: { allProvinces: [], provinces: [] } }));
      if (String(url).endsWith('/names/prepare')) {
        const body = JSON.parse(String(init?.body));
        return new Response(JSON.stringify({ code: 0, data: {
          requestId: 'names', signRequest: body.signResponse ? 'officer-qr' : 'holder-qr',
          accountId: regAccount(8), expiresAt: Math.floor(Date.now() / 1000) + 120, registrarCidNumber,
        } }));
      }
      if (init?.method === 'PATCH') return new Response(JSON.stringify({ code: 0, data: detail().institution }));
      throw new Error('unexpected request: ' + String(url));
    });
    const onReload = vi.fn();
    const onBack = vi.fn();
    const { PrivateDetailLayout } = await import('../frontend/orgs');
    const { createRoot } = await import('react-dom/client');
    const root = createRoot(document.getElementById('root')!);
    const auth = { ...regIdentity, setupRequired: false, accessToken: 'fixture-session', institutionCode: 'FRG', institutionCidNumber: regIdentity.actorInstitutionCid };
    const flush = () => React.act(async () => { await new Promise(resolve => setTimeout(resolve, 40)); });
    const render = (canWrite = true, patch: Record<string, unknown> = {}, canUpdateNames = false, structuredTradeName = false) => React.act(async () => root.render(React.createElement(PrivateDetailLayout, { auth: auth as never, detail: { ...detail(patch), canUpdateNames, structuredTradeName } as never, canWrite, loading: false, onReload, onBack })));
    const button = (text: string) => [...document.querySelectorAll('button')].find(node => node.textContent?.replace(/\s/g, '') === text)!;
    const click = async (text: string) => { expect(button(text)).toBeTruthy(); await React.act(async () => button(text).click()); await flush(); };
    try {
      await render(); await flush();
      expect(button('法定代表人')).toBeUndefined();
      expect(document.querySelector('section[aria-label="法定代表人"]')).toBeTruthy();
      expect(document.querySelector('section[aria-label="法定代表人"]')?.textContent).toContain('暂无法定代表人');
      expect(document.querySelector('section[aria-label="法定代表人"] button:not([aria-label="法定代表人证件照"])')).toBeNull();
      expect(document.querySelector('input[aria-label="目标机构CID"]')).toBeNull();
      expect(document.querySelector('.institution-information')!.textContent).not.toContain('法定代表人');
      await click('编辑');
      expect([...document.querySelectorAll('.ant-form-item-label')].map(node => node.textContent)).toEqual(['所属法人']);
      await click('取消');
      expect(fetcher.mock.calls.filter(([, init]) => init?.method === 'PATCH')).toHaveLength(0);
      expect(assertion).not.toHaveBeenCalled();
      await click('编辑'); await click('保存');
      const writes = fetcher.mock.calls.filter(([, init]) => init?.method === 'PATCH');
      expect(writes).toHaveLength(1);
      expect(JSON.parse(String(writes[0][1]?.body))).toEqual({ parentCidNumber: 'fixture-parent' });
      expect(new Headers(writes[0][1]?.headers).get(PASSKEY_ASSERTION_HEADER)).toBe('fake-passkey-assertion');
      expect(onReload).toHaveBeenCalledTimes(1);
      await render(false); await flush(); expect(button('编辑')).toBeUndefined();
      await render(true, { institutionCode: 'SFGT' }); await flush(); expect(button('编辑')).toBeUndefined();
      expect(button('修改名称')).toBeUndefined();
      await render(true, { institutionCode: 'SFGT' }, true); await flush();
      expect(button('修改名称')).toBeUndefined();
      await click('编辑');
      expect(document.querySelector<HTMLInputElement>('input[aria-label="全称"]')?.value).toBe(detail().institution.fullName);
      expect(document.body.textContent).toContain('所属注册局');
      expect(document.body.textContent).toContain('注册省');
      expect(document.body.textContent).toContain('注册市');
      await click('取消');
      expect(fetcher.mock.calls.filter(([url]) => String(url).endsWith('/names/prepare'))).toHaveLength(0);
      expect(signChain).not.toHaveBeenCalled();
      expect(submitChainSign).not.toHaveBeenCalled();
      expect(onReload).toHaveBeenCalledTimes(1);
      await render(true, { institutionCode: 'SFGT' }, true, true); await flush();
      await click('编辑');
      for (const label of ['全称', '中文全称', '英文全称']) {
        expect(document.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)?.readOnly).toBe(true);
      }
      for (const label of ['简称', '中文简称', '英文简称']) {
        expect(document.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)?.readOnly).toBe(false);
      }
      await click('取消');

      const draft = { institutionCode: 'SFGT', provinceCode: 'GZ', cityCode: '018',
        legalRepresentative: { account_id: regAccount(8), cid_number: regPerson(8) } };
      for (const outcome of ['failed', 'same', 'cross'] as const) {
        onReload.mockClear(); onBack.mockClear(); signChain.mockClear(); submitChainSign.mockClear();
        registrarCidNumber = outcome === 'cross' ? 'GD001-CREGB-537639153-2026' : auth.institutionCidNumber;
        signChain.mockResolvedValueOnce({ accountId: regAccount(8), signature: 'holder', response: 'holder-response' });
        let finish!: () => void;
        submitChainSign.mockImplementationOnce(() => new Promise((resolve, reject) => {
          finish = () => outcome === 'failed' ? reject(new Error('未最终确认')) : resolve({ txHash: 'fixture-finalized' });
        }));
        await render(true, draft, true); await flush();
        if (!button('保存')) await click('编辑');
        const name = document.querySelector<HTMLInputElement>('input[aria-label="全称"]')!;
        await React.act(async () => {
          Object.getOwnPropertyDescriptor(Object.getPrototypeOf(name), 'value')!.set!.call(name, '修改后的名称');
          name.dispatchEvent(new window.Event('input', { bubbles: true }));
        });
        await click('保存');
        expect(signChain.mock.calls.map(([, qr]) => qr)).toEqual(['holder-qr', 'officer-qr']);
        expect(onReload).not.toHaveBeenCalled();
        expect(onBack).not.toHaveBeenCalled();
        await React.act(async () => finish());
        await flush();
        expect(onReload).toHaveBeenCalledTimes(outcome === 'same' ? 1 : 0);
        expect(onBack).toHaveBeenCalledTimes(outcome === 'cross' ? 1 : 0);
        if (outcome === 'failed') await click('取消');
      }

    } finally {
      await React.act(async () => root.unmount()); fetcher.mockRestore(); dom.window.close(); vi.unstubAllGlobals();
      for (const path of ['@citizenchain/onstate-platform/institutions/institutionLabels', '@citizenchain/onstate-platform/qr/useChainSign', '@citizenchain/onstate-platform/controls/notice']) vi.doUnmock(path);
      assertion.mockClear();
      vi.resetModules();
    }
  }, 15000);
});

describe('注册局正常机构浏览入口', () => {
  it('按后端能力保留业务和两个注册局入口，不再显示人员名单', async () => {
    vi.resetModules();
    const React = await import('react');
    const { renderToStaticMarkup } = await import('react-dom/server');
    vi.doMock('../frontend/citizens', () => ({ CitizensView: () => React.createElement('div', { 'data-page': 'citizens' }) }));
    try {
      const { RegistryWorkspace } = await import('../frontend/workspace');
      const { EMPTY_CAPABILITIES } = await import('@citizenchain/onstate-platform/workspace/modules');
      const capabilities = { ...EMPTY_CAPABILITIES, canViewCitizens: true, canViewCityRegistry: true, canViewFederalRegistry: true };
      const props = { auth: { accountId: 'fixture-account', institutionCidNumber: 'ZS001-FRG07-249474503-2026', institutionCode: 'FRG' } as never, capabilities, cidMeta: null, setCidMeta: () => {} };
      const ready = renderToStaticMarkup(React.createElement(RegistryWorkspace, props));
      expect(ready).toContain('data-page="citizens"');
      expect(ready).toContain('>市注册局</button>'); expect(ready).toContain('>联邦注册局</button>');
      expect(ready).not.toContain('管理员');
      const denied = renderToStaticMarkup(React.createElement(RegistryWorkspace, { ...props, capabilities: EMPTY_CAPABILITIES }));
      expect(denied).toContain('当前身份没有可访问的工作台入口'); expect(denied).not.toContain('data-page');
    } finally { vi.doUnmock('../frontend/citizens'); vi.resetModules(); }
  });
});

describe('机构操作记录读取', () => {
  const browserTest = process.env.ONSTATE_TEST_DOM ? it : it.skip;
  browserTest('按targetCid查询，失败显示重试而非零条记录，重试后显示真实记录', async () => {
    vi.resetModules();
    const { createRequire } = await import('node:module');
    const { isAbsolute } = await import('node:path');
    if (!isAbsolute(process.env.ONSTATE_TEST_DOM!)) throw new Error('DOM测试运行库必须是显式绝对路径');
    const { JSDOM } = createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
    const dom = new JSDOM('<div id="root"></div>', { url: 'https://onstate.example.invalid/', pretendToBeVisual: true });
    dom.window.matchMedia = () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} });
    for (const name of ['window', 'document', 'navigator', 'HTMLElement', 'Element', 'ShadowRoot', 'SVGElement','Node','MutationObserver','requestAnimationFrame','cancelAnimationFrame']) vi.stubGlobal(name, dom.window[name]);
    vi.stubGlobal('getComputedStyle', (element: Element) => dom.window.getComputedStyle(element));
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    vi.doMock('@citizenchain/onstate-platform/institutions/institutionLabels', async original => ({ ...await original<typeof import('@citizenchain/onstate-platform/institutions/institutionLabels')>(), useInstitutionCodeLabels: () => ({}) }));
    const React = await import('react');
    const { createRoot } = await import('react-dom/client');
    const root = createRoot(document.getElementById('root')!);
    const fetcher = vi.spyOn(globalThis, 'fetch')
      .mockResolvedValueOnce(new Response('Failed to deserialize query string', { status: 400 }))
      .mockResolvedValueOnce(new Response(JSON.stringify({ code: 0, data: [{ seq: 1, action: 'CITIZEN_CREATE', actorAccountId: '', detail: {}, createdAt: '2026-01-01T00:00:00Z' }] })));
    try {
      const { OperationRecords } = await import('../frontend/orgs');
      await React.act(async () => root.render(React.createElement(OperationRecords, { auth: { accessToken: 'fixture-session' } as never, cidNumber: 'fixture & cid' })));
      expect(document.body.textContent).toContain('请求参数错误');
      expect(document.body.textContent).not.toContain('操作记录(0)');
      const retry = [...document.querySelectorAll('button')].find(button => button.textContent?.replace(/\s/g, '') === '重试')!;
      await React.act(async () => retry.click());
      expect(document.body.textContent).toContain('操作记录(1)');
      expect(document.body.textContent).toContain('注册局录入公民');
      expect(fetcher).toHaveBeenCalledTimes(2);
      for (const [path, init] of fetcher.mock.calls) {
        const url = new URL(String(path), 'https://example.invalid');
        expect([...url.searchParams]).toEqual([['targetCid', 'fixture & cid'], ['limit', '1000']]);
        expect(new Headers(init?.headers).get('authorization')).toBe('Bearer fixture-session');
      }
    } finally {
      await React.act(async () => root.unmount());
      fetcher.mockRestore(); dom.window.close();
      vi.doUnmock('@citizenchain/onstate-platform/institutions/institutionLabels');
      vi.unstubAllGlobals(); vi.resetModules();
    }
  });
});

describe('机构治理真实请求', () => {
const auth = { ...regIdentity, institutionCidNumber: 'NX013-CREGN-937676656-2026', roleCodes:['R_GOV'], accessToken: 'test-session', accountId: '0x' + '11'.repeat(32) } as never;
it('机构治理准备等待一次Passkey，保留请求且失败不重试', async () => {
    const { assertPasskey } = await import('@citizenchain/onstate-platform/authentication/passkeyClient');
    const { prepareInstitutionGovernance } = await import('@citizenchain/onstate-platform/institutions/governance');
    const governance = { cidNumber: regCid, proposerRoleCode: 'R_GOV',
      assignmentChanges: [{roleCode:'R_BUSINESS',assignments:[{personCid:regPerson(2),termStart:0,termEnd:0}]}] };
    const operations = [{ path: '/api/node/institutions/governance/prepare', payload: governance,
      run: () => prepareInstitutionGovernance(auth, governance) }];
    const assertion = vi.mocked(assertPasskey);
    const fetcher = vi.spyOn(globalThis, 'fetch');
    const prepared = { requestId: 'fixture-request', signRequest: 'fixture-sign-request' };
    try {
      for (const operation of operations) {
        assertion.mockReset(); fetcher.mockReset();
        let complete!: (value: string) => void;
        assertion.mockReturnValueOnce(new Promise<string>(resolve => { complete = resolve; }));
        fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 0, data: prepared })));
        const pending = operation.run();
        expect(assertion).toHaveBeenCalledTimes(1);
        expect(assertion).toHaveBeenCalledWith(auth);
        expect(fetcher).not.toHaveBeenCalled();
        complete('fake-passkey-assertion');
        await expect(pending).resolves.toEqual(prepared);
        expect(fetcher).toHaveBeenCalledTimes(1);
        const [path, init] = fetcher.mock.calls[0];
        const headers = new Headers(init?.headers);
        expect(path).toBe(operation.path);
        expect(init?.method).toBe('POST');
        expect(headers.get('authorization')).toBe('Bearer test-session');
        expect(headers.get('content-type')).toBe('application/json');
        expect(headers.get(PASSKEY_ASSERTION_HEADER)).toBe('fake-passkey-assertion');
        expect(headers.has(SECURITY_GRANT_HEADER)).toBe(false);
        expect(JSON.parse(String(init?.body))).toEqual(operation.payload);

        for (const failure of [new Error('cancelled'), new Error('verification failed')]) {
          assertion.mockReset(); fetcher.mockClear();
          assertion.mockRejectedValueOnce(failure);
          await expect(operation.run()).rejects.toBe(failure);
          expect(assertion).toHaveBeenCalledTimes(1);
          expect(fetcher).not.toHaveBeenCalled();
        }
        assertion.mockReset(); fetcher.mockClear();
        assertion.mockResolvedValueOnce('fake-passkey-assertion');
        fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 2003, message: 'denied' }), { status: 403 }));
        await expect(operation.run()).rejects.toThrow('denied');
        expect(assertion).toHaveBeenCalledTimes(1);
        expect(fetcher).toHaveBeenCalledTimes(1);
      }
    } finally {
      assertion.mockReset(); assertion.mockResolvedValue('fake-passkey-assertion');
      fetcher.mockRestore();
    }
  });
});
describe('机构详情非管理员治理入口', () => {
  it('公权和私权详情把资金入口放在页头，并按原权限显示', async () => {
    vi.resetModules();
    const React = await import('react');
    const { renderToStaticMarkup } = await import('react-dom/server');
    const detail = { institution: { cidNumber: 'fixture-institution', institutionCode: 'SFGY', category: 'PUBLIC_INSTITUTION', status: 'ACTIVE', fullName: '测试机构', createdAt: '2026-01-01T00:00:00Z' }, accounts: [] };
    const cacheKey = 'cid:institution-detail:institution-detail:fixture-account:SFGY:fixture-institution:fixture-institution';
    const previous = localStorage.getItem(cacheKey);
    localStorage.setItem(cacheKey, JSON.stringify({ cacheId: 'institution-detail', data: detail }));
    vi.doMock('@citizenchain/onstate-platform/institutions/institutionLabels', async original => ({ ...await original<typeof import('@citizenchain/onstate-platform/institutions/institutionLabels')>(), useInstitutionCodeLabels: () => ({}) }));
    vi.doMock('@citizenchain/onstate-platform/qr/useChainSign', async original => ({ ...await original<typeof import('@citizenchain/onstate-platform/qr/useChainSign')>(), useChainSign: () => ({ signChain: vi.fn(), chainSignModal: null }), submitChainSign: vi.fn() }));
    try {
      const { WorkbenchLayout } = await import('../../../node/frontend/on/controls');
      const { workspaceLayout } = await import('@citizenchain/onstate-platform/controls/cardStyles');
      const renderDetail = (view: import('react').ReactNode) => renderToStaticMarkup(
        React.createElement(WorkbenchLayout.Provider, {value:workspaceLayout}, view));
      const { GovDetailPage } = await import('../frontend/orgs');
      const { PrivateDetailLayout } = await import('../frontend/orgs');
      const auth = { ...regIdentity, accessToken: 'fixture-session', accountId: 'fixture-account', institutionCidNumber: detail.institution.cidNumber, institutionCode: 'SFGY' } as never;
      const official = renderDetail(React.createElement(GovDetailPage, { auth, cidNumber: detail.institution.cidNumber, canWrite: true }));
      const privatePage = renderDetail(React.createElement(PrivateDetailLayout, { auth, detail: { ...detail, institution: { ...detail.institution, category: 'PRIVATE_INSTITUTION' } } as never, canWrite: true, loading: false, onReload: () => {} }));
      for (const html of [official, privatePage]) {
        for (const label of ['岗位管理', '任职管理', '账户管理']) expect(html).toContain(label);
        expect(html).toContain('>操作</span>');
        expect(html).not.toContain('>机构治理<');
        expect(html).toMatch(/>账户管理<.*>公民付<.*>资料库</s);
        expect(html).not.toContain('岗位操作');
        expect(html).not.toContain('岗位权限集合');
        expect(html).not.toContain('提案发起岗位码');
        expect(html).not.toContain('岗位码（改名/删除）');
      }
      expect(official).not.toContain('管理员列表');
      expect(official).not.toContain('治理管理员集合');
      for (const label of ['机构资金治理', '刷新资金状态', '首次岗位治理配置', '岗位与任职请使用对应治理页面']) expect(official).not.toContain(label);
      expect(official).not.toContain('注册局直接登记管理员');
      expect(official).not.toContain('管理员集合');
      expect(official).not.toContain('首次治理配置');
      const readOnly = renderDetail(React.createElement(GovDetailPage, { auth, cidNumber: detail.institution.cidNumber, canWrite: false }));
      for (const label of ['岗位管理', '任职管理']) expect(readOnly).toContain(label);
      expect(readOnly).not.toContain('>机构治理<');
      expect(readOnly).not.toContain('>操作</span>');
    } finally {
      if (previous == null) localStorage.removeItem(cacheKey);
      else localStorage.setItem(cacheKey, previous);
      vi.doUnmock('@citizenchain/onstate-platform/institutions/institutionLabels');
      vi.doUnmock('@citizenchain/onstate-platform/qr/useChainSign');
      vi.resetModules();
    }
  });
});



const regAccount = (n: number) => '0x' + n.toString(16).padStart(2, '0').repeat(32);
const regCid = 'NX013-CREGN-937676656-2026';
function registrationState(): GovernanceState {
  const target = (n: number) => ({ personCid: regPerson(n), termStart: 0, termEnd: 0, active: true, effective: true, sourceLabel: '机构内部治理', sourceRef: '0xff0080' });
  return { cidNumber: regCid, blockHash: '0x' + '10'.repeat(32), blockNumber: 10, currentDay: 20000, moduleTag: 'pub-mgmt', legalRoleCode: 'LR', representative: null, maxSeats: 64, minimumAdministrators: 2, proposerRoles: [{ roleCode: 'R_GOV', roleName: '机构治理岗' }],
    registrationStateHash: '0x' + 'ab'.repeat(32), governanceThreshold: 2,
    roles: [
      { seats:1,roleCode: 'LR', roleName: '法定代表人', active: true, fixed: true, assignmentLocked: true, termRequired: false, minAssignments: 0, maxAssignments: 1, permissions: [], assignments: [] },
      { seats:2,roleCode: 'R_GOV', roleName: '机构治理岗', active: true, fixed: false, assignmentLocked: false, termRequired: false, minAssignments: 0, maxAssignments: 2,
        permissions: ['PROPOSE', 'VOTE'].map(operation => ({ moduleTag: 'pub-mgmt', actionCode: 3, operation: operation as 'PROPOSE' | 'VOTE' })), assignments: [target(1), target(2)] },
      { seats:2,roleCode: 'R_BUSINESS', roleName: '公民身份办理岗', active: true, fixed: false, assignmentLocked: false, termRequired: false, minAssignments: 0, maxAssignments: 2,
        permissions: [{ moduleTag: 'cit-id', actionCode: 0, operation: 'PROPOSE' }], assignments: [target(3)] },
    ] };
}
describe('机构治理只使用本机构当前岗位', () => {
  it('岗位与机构不匹配时在验证和发请求前拒绝', async () => {
    const { prepareInstitutionGovernance } = await import('@citizenchain/onstate-platform/institutions/governance');
    const { assertPasskey } = await import('@citizenchain/onstate-platform/authentication/passkeyClient');
    vi.mocked(assertPasskey).mockClear();
    const fetcher = vi.spyOn(globalThis, 'fetch');
    const auth = { ...regIdentity, institutionCidNumber: regCid, roleCodes: ['R_GOV'] } as never;
    const input = { cidNumber: regCid, proposerRoleCode: 'R_GOV' };
    try {
      for (const bad of [{...input,cidNumber:'other'}, {...input,proposerRoleCode:'R_OTHER'}, {...input,admins:[]}]) {
        await expect(prepareInstitutionGovernance(auth, bad)).rejects.toThrow();
      }
      expect(assertPasskey).not.toHaveBeenCalled();
      expect(fetcher).not.toHaveBeenCalled();
    } finally { fetcher.mockRestore(); }
  });
});

(process.env.ONSTATE_TEST_DOM ? it : it.skip)('详情操作保留本机构原付款请求并隔离其他会话和机构',async()=>{
  vi.resetModules();
  const {createRequire}=await import('node:module');
  const {JSDOM}=createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
  const dom=new JSDOM('<div id="wallet-root"></div>',{url:'https://onstate.example.invalid/',pretendToBeVisual:true});
  const computed=dom.window.getComputedStyle.bind(dom.window);dom.window.getComputedStyle=(element:Element)=>computed(element);
  dom.window.matchMedia=()=>({matches:false,addListener(){},removeListener(){},addEventListener(){},removeEventListener(){}});
  for(const key of ['window','document','navigator','HTMLElement','Element','ShadowRoot','SVGElement','getComputedStyle','Node','MutationObserver','requestAnimationFrame','cancelAnimationFrame'])vi.stubGlobal(key,dom.window[key]);
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT',true);
  const account = regAccount(8);
  const signed = { accountId: account, signature: 'fixture-signature' };
  const signChain = vi.fn().mockResolvedValue(signed);
  const submit = vi.fn().mockRejectedValueOnce(new Error('回执暂不可用'))
    .mockResolvedValueOnce({ txHash: 'fixture-transaction', blockNumber: 2 })
    .mockRejectedValue(new Error('回执暂不可用'));
  vi.doMock('../../../node/frontend/on/signing', async original => ({
    ...await original<typeof import('../../../node/frontend/on/signing')>(),
    useChainSign: () => ({signChain, chainSignModal: null}), submitChainSign: submit,
  }));
  const {passkeyClient}=await import('../../../node/frontend/on/auth');
  const assertion=vi.spyOn(passkeyClient,'assert').mockResolvedValue('fixture-assertion');
  const React=await import('react');const {createRoot}=await import('react-dom/client');
  const {WorkbenchLayout}=await import('../../../node/frontend/on/controls');
  const {workspaceLayout}=await import('@citizenchain/onstate-platform/controls/cardStyles');
  const {InstitutionOperations}=await import('../frontend/orgs');
  const fetcher=vi.spyOn(globalThis,'fetch').mockImplementation(async (path, init) => {
    const url=String(path);
    const data=url.endsWith('/funds') ? { accounts:[], canTransfer:false }
      : url.endsWith('/funds/proposals') ? { items:[{ proposalId:'1', kind:'transfer', status:0, endBlock:100,
        sourceAccountId:account, beneficiaryAccountId:regAccount(9), amountFen:'100', remark:'', signed:0, required:2, canSign:true }],
        nextCursor:null, blockHash:'0x01' }
      : url.endsWith('/funds/sign/prepare') ? { requestId:'fixture-original-payment', signRequest:'fixture-payment-qr' }
      : null;
    if (url.endsWith('/funds/sign/prepare')) expect(JSON.parse(String(init?.body))).toEqual({ proposalId:'1' });
    if (!data) throw new Error(`Unexpected request: ${url}`);
    return new Response(JSON.stringify({code:0,data}));
  });
  const root=createRoot(document.getElementById('wallet-root')!);
  type Auth = import('../../../node/frontend/on/auth').AdminAuth;
  const actor={...regIdentity,accessToken:'wallet-form',accountId:account,setupRequired:false,institutionCode:'FRG',familyName:'',givenName:'',institutionCidNumber:'ZS001-FRG07-249474503-2026'} as Auth;
  const render=(auth:Auth,cidNumber=regCid)=>React.act(async()=>{
    root.render(React.createElement(WorkbenchLayout.Provider,{value:workspaceLayout},
      React.createElement(InstitutionOperations,{auth,cidNumber,canWrite:true})));
  });
  const button=(label:string)=>[...document.querySelectorAll<HTMLButtonElement>('button')]
    .find(item=>item.textContent?.replace(/\s/g,'')===label);
  const click=async(label:string)=>{
    const control=button(label);
    expect(control, label).toBeDefined();
    await React.act(async()=>control!.click());
  };
  try{
    await render(actor);
    expect(fetcher).not.toHaveBeenCalled();
    await click('操作');
    const buttons=[...document.querySelectorAll<HTMLButtonElement>('.ant-card-head button')];
    expect(buttons.map(button=>(button.textContent??'').replace(/\s/g,''))).toContain('转账');
    expect(document.body.textContent).not.toContain('首次治理配置');
    expect(document.body.textContent).not.toContain('登记市注册局专员');
    expect(document.querySelectorAll('[role="dialog"]')).toHaveLength(1);
    expect(buttons.find(button=>(button.textContent??'').replace(/\s/g,'')==='转账')?.disabled).toBe(true);
    expect(button('签署付款')?.disabled).toBe(true);
    await click('关闭');
    const own={...actor,institutionCidNumber:regCid};
    await render(own);
    await click('操作');
    await click('签署付款');
    expect(button('恢复原交易')).toBeDefined();
    await click('关闭');
    await click('操作');
    await click('恢复原交易');
    expect(submit.mock.calls.map(([, request, signer, signature])=>[request,signer,signature])).toEqual([
      ['fixture-original-payment',account,signed.signature], ['fixture-original-payment',account,signed.signature],
    ]);
    expect(assertion).toHaveBeenCalledTimes(1);
    expect(signChain).toHaveBeenCalledTimes(1);
    expect(button('恢复原交易')).toBeUndefined();

    await click('签署付款');
    expect(button('恢复原交易')).toBeDefined();
    await click('关闭');
    const nextSession={...own,accessToken:'wallet-form-new'};
    await render(nextSession);
    await click('操作');
    expect(button('恢复原交易')).toBeUndefined();
    await click('签署付款');
    expect(button('恢复原交易')).toBeDefined();
    await click('关闭');
    await render(nextSession,actor.institutionCidNumber);
    await click('操作');
    expect(button('恢复原交易')).toBeUndefined();
    expect(submit).toHaveBeenCalledTimes(4);
  }finally{
    await React.act(async()=>root.unmount());
    assertion.mockRestore();fetcher.mockRestore();dom.window.close();vi.unstubAllGlobals();
    vi.doUnmock('../../../node/frontend/on/signing');
  }
},15000);


describe('注册局机构浏览与读取失败', () => {
  const browserTest = process.env.ONSTATE_TEST_DOM ? it : it.skip;
  async function browser(stubCitizens = false, setupMocks?: () => () => void, realDetail = false) {
    let disposal: Promise<void> | undefined;
    let cleanup = async () => {};
    // finally 和超时钩子共享同一次清理，下一用例等该清理结束。
    const dispose = () => disposal ??= Promise.resolve().then(() => cleanup());
    const assertOpen = () => {
      if (disposal) throw new Error('机构浏览器夹具已销毁');
    };
    onTestFinished(dispose);
    vi.resetModules();
    const { createRequire } = await import('node:module');
    const { JSDOM } = createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
    assertOpen();
    const dom = new JSDOM('<div id="registry-root"></div>', { url: 'https://onstate.example.invalid/', pretendToBeVisual: true });
    const document: Document = dom.window.document;
    const window: Window & typeof globalThis = dom.window;
    let unmount: (() => Promise<void>) | undefined;
    const restores: Array<() => void> = [];
    cleanup = async () => {
      try { await unmount?.(); }
      finally {
        for (const restore of restores.reverse()) restore();
        vi.doUnmock('../frontend/orgs');
        if (stubCitizens) vi.doUnmock('../frontend/citizens');
        vi.unstubAllGlobals();
        dom.window.close();
        vi.resetModules();
      }
    };
    const track = <T extends { mockRestore(): void }>(spy: T) => {
      restores.push(() => spy.mockRestore());
      return spy;
    };
    const mockFetch = () => {
      assertOpen();
      return track(vi.spyOn(globalThis, 'fetch'));
    };
    if (setupMocks) restores.push(setupMocks());
    const computed = window.getComputedStyle.bind(window);
    window.getComputedStyle = (element: Element) => computed(element);
    window.matchMedia = () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} } as unknown as MediaQueryList);
    for (const name of ['window', 'document', 'navigator', 'HTMLElement', 'Element', 'ShadowRoot', 'SVGElement','Node','MutationObserver','requestAnimationFrame','cancelAnimationFrame'] as const) vi.stubGlobal(name, window[name]);
    vi.stubGlobal('getComputedStyle', window.getComputedStyle);
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    const React = await import('react');
    const { createRoot } = await import('react-dom/client');
    assertOpen();
    const root = createRoot(document.getElementById('registry-root')!);
    unmount = async () => { await React.act(async () => root.unmount()); };
    if (!realDetail) vi.doMock('../frontend/orgs', async original => ({
      ...await original<typeof import('../frontend/orgs')>(),
      GovDetailPage: ({ cidNumber, onBack }: { cidNumber: string; onBack?: () => void }) =>
        React.createElement('article', { 'data-cid': cidNumber }, '机构详情', onBack && React.createElement('button', { onClick: onBack }, '返回目录')),
    }));
    if (stubCitizens) vi.doMock('../frontend/citizens', () => ({ CitizensView: () => React.createElement('div', { 'data-page': 'citizens' }) }));
    const { RegistryView } = await import('../frontend/workspace');
    assertOpen();
    const auth = { ...regIdentity, accountId: regAccount(8), accessToken: 'registry-read', institutionCidNumber: 'ZS001-FRG07-249474503-2026', institutionCode: 'FRG', adminLevel: 'NATIONAL', scopeProvinceName: '贵州省' } as never;
    const act = async (action: () => unknown) => {
      assertOpen();
      await React.act(async () => { await action(); });
      assertOpen();
    };
    const flush = () => act(() => {});
    const wait = <T>(assertion: () => T) => vi.waitFor(async () => {
      await flush();
      return assertion();
    });
    const click = async (label: string) => {
      const button = await wait(() => {
        const item = [...document.querySelectorAll('button')].find(button => button.textContent?.replace(/\s/g, '') === label);
        expect(item, label).toBeDefined();
        return item!;
      });
      await act(() => button.click());
    };
    return { React, window, document, root, RegistryView, auth, act, flush, wait, click, track, mockFetch, dispose };
  }

  browserTest('受控超时后的迟到清理保留下一夹具的根节点和 matchMedia', async () => {
    const previous = await browser();
    let release!: () => void;
    const late = new Promise<void>(resolve => { release = resolve; }).finally(previous.dispose);
    try {
      const deadline = new Promise<never>((_, reject) => {
        setTimeout(() => reject(new Error('受控超时')), 25);
      });
      await expect(Promise.race([late, deadline])).rejects.toThrow('受控超时');
      const cleanup = previous.dispose();
      expect(previous.dispose()).toBe(cleanup);
      await cleanup;
      const current = await browser();
      try {
        release();
        await late;
        expect(globalThis.document).toBe(current.document);
        expect(globalThis.window.matchMedia('(min-width: 768px)').matches).toBe(false);
        const container = current.document.getElementById('registry-root');
        await current.act(() => current.root.render(current.React.createElement('p', null, '当前用例')));
        expect(container?.textContent).toBe('当前用例');
      } finally { await current.dispose(); }
    } finally {
      release();
      await late;
      await previous.dispose();
    }
  });
  browserTest('八种机构列表共用 460 px 搜索框及新增按钮', async () => {
    const c = await browser();
    const pages = await import('../frontend/orgs');
    const privateProps = {
      auth: c.auth, provinceName: '贵州省', cityName: '贵阳市',
      canWrite: true, onSelectInstitution: vi.fn(),
    };
    const views = [
      ['/api/onstate/registry/institutions/gov', '公权机构列表', c.React.createElement(pages.GovView, { auth: c.auth, cidMeta: null })],
      ['/api/onstate/registry/institutions/list', '教育机构列表', c.React.createElement(pages.EducationView, { auth: c.auth, cidMeta: null })],
      ['/api/onstate/registry/private/sole', '个体经营机构列表', c.React.createElement(pages.SolePage, privateProps)],
      ['/api/onstate/registry/private/partnership', '合伙企业机构列表', c.React.createElement(pages.PartnershipPage, privateProps)],
      ['/api/onstate/registry/private/company', '股权公司机构列表', c.React.createElement(pages.CompanyPage, privateProps)],
      ['/api/onstate/registry/private/corporation', '股份公司机构列表', c.React.createElement(pages.CorporationPage, privateProps)],
      ['/api/onstate/registry/private/welfare', '公益组织机构列表', c.React.createElement(pages.WelfarePage, privateProps)],
      ['/api/onstate/registry/private/association', '注册协会机构列表', c.React.createElement(pages.AssociationPage, privateProps)],
    ] as const;
    const calls: URL[] = [];
    const fetcher = c.mockFetch().mockImplementation(async input => {
      calls.push(new URL(String(input), c.document.location.origin));
      const row = {
        cidNumber: 'GZ018-SFGQ1-100000001-2026',
        shortName: '测试机构',
        registrarName: '归属局简称',
        hasLocalRecord: false,
        canManageRegistration: false,
        institutionCode: 'SFGQ',
        privateType: 'COMPANY',
        provinceName: '贵州省',
        cityName: '贵阳市',
      };
      return new Response(JSON.stringify({ code: 0, data: { items: [row], has_more: false, page_size: 10 } }));
    });
    const keyword = 'gZ018sfGq10000000012026';
    const fill = async (input: HTMLInputElement, value: string) => {
      await c.act(async () => {
        Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), 'value')!.set!.call(input, value);
        input.dispatchEvent(new c.window.Event('input', { bubbles: true }));
      });
    };
    const added = () => [...c.document.querySelectorAll<HTMLButtonElement>('button')]
      .find(button => button.textContent?.replace(/s/g, '') === '新增');
    try {
      for (const [path, title, view] of views) {
        await c.act(async () => c.root.render(view));
        await c.flush();
        const search = c.document.querySelector<HTMLElement>('.ant-input-search')!;
        const input = search.querySelector<HTMLInputElement>('input[aria-label="查询机构"]')!;
        expect(search.style.width).toBe('460px');
        expect(search.style.maxWidth).toContain('65vw');
        const head = search.closest<HTMLElement>('.ant-card-head')!;
        expect(head.querySelector('.ant-card-head-title')?.textContent).toBe(title);
        expect(head.style.borderLeftWidth).toBe('3px');
        expect(head.style.borderBottomWidth).toBe('1px');
        expect(head.style.fontWeight).toBe('600');
        expect(head.querySelector('.ant-card-extra')?.contains(added() ?? null)).toBe(true);
        expect(added()?.querySelector('.anticon-plus')).toBeTruthy();
        const request = calls.filter(url => url.pathname === path).at(-1);
        expect(request?.searchParams.get('pageSize')).toBe('10');
        expect(request?.searchParams.has('q')).toBe(false);
        const headers = [...c.document.querySelectorAll('thead th')];
        const registrar = headers.findIndex(header => header.textContent === '注册局');
        expect(registrar).toBeGreaterThanOrEqual(0);
        const rows = c.document.querySelectorAll<HTMLTableRowElement>('tbody tr[data-row-key]');
        expect(rows).toHaveLength(1);
        expect(rows[0].cells[registrar]?.textContent).toBe('归属局简称');
        await fill(input, keyword);
        await c.act(async () => search.querySelector<HTMLButtonElement>('.ant-input-search-button')!.click());
        await c.flush();
        expect(calls.at(-1)?.pathname).toBe(path);
        expect(calls.at(-1)?.searchParams.get('q')).toBe(keyword);
        await c.act(async () => search.querySelector<HTMLElement>('.ant-input-clear-icon')!.click());
        await c.flush();
        expect(input.value).toBe('');
        expect(calls.at(-1)?.pathname).toBe(path);
        expect(calls.at(-1)?.searchParams.get('q') ?? '').toBe('');
      }
      await c.act(async () => c.root.render(c.React.createElement(pages.SolePage, { ...privateProps, canWrite: false })));
      await c.flush();
      expect(added()).toBeUndefined();
      const input = c.document.querySelector<HTMLInputElement>('input[aria-label="查询机构"]')!;
      await fill(input, '  示例机构  ');
      await c.act(async () => input.dispatchEvent(new c.window.KeyboardEvent('keydown', {
        key: 'Enter', code: 'Enter', bubbles: true,
      })));
      await c.flush();
      expect(calls.at(-1)?.pathname).toBe('/api/onstate/registry/private/sole');
      expect(calls.at(-1)?.searchParams.get('q')).toBe('示例机构');
    } finally {
      await c.dispose();
    }
  }, 15_000);
  browserTest('注册局新增机构底部使用三组钱包卡片和扫码入口', async () => {
    const c = await browser();
    const { SolePage } = await import('../frontend/orgs');
    const { passkeyClient } = await import('../../../node/frontend/on/auth');
    const assertion = c.track(vi.spyOn(passkeyClient, 'assert').mockResolvedValue('fixture-upload-passkey'));
    const uploadPath = '/api/onstate/registry/institutions/registration/trade-name-proof';
    const fetcher = c.mockFetch().mockImplementation(async (path) => new Response(
      JSON.stringify({ code: 0, data: String(path) === uploadPath
        ? { id: 'certificate-record', fileName: 'certificate.pdf' }
        : { items: [], has_more: false, page_size: 10 } }),
    ));
    try {
      await c.act(async () => c.root.render(c.React.createElement(SolePage, {
        auth: c.auth, provinceName: '贵州省', cityName: '贵阳市', canWrite: true, onSelectInstitution: vi.fn(),
      })));
      await c.flush();
      await c.click('新增');
      const dialog = c.document.querySelector('[role="dialog"]')!;
      expect(dialog).toBeTruthy();
      const upload = () => [...dialog.querySelectorAll('button')].find(button => button.textContent?.includes('上传商标证书'));
      expect(upload()).toBeUndefined();
      const mode = dialog.querySelector('input[aria-label="商号模式"]')!.closest('.ant-select')!;
      await c.act(async () => mode.querySelector('.ant-select-selector')!.dispatchEvent(
        new c.window.MouseEvent('mousedown', { bubbles: true }),
      ));
      await c.flush();
      const registered = [...c.document.querySelectorAll('.ant-select-item-option')].find(option => option.getAttribute('title') === '注册商号');
      expect(registered).toBeTruthy();
      await c.act(async () => (registered as HTMLElement).click());
      await c.flush();
      expect(upload()?.closest('.ant-space-compact')?.querySelector('input[aria-label="商号"]')).toBeTruthy();
      const tradeName = dialog.querySelector<HTMLInputElement>('input[aria-label="商号"]')!;
      expect(tradeName).toBeTruthy();
      await c.act(async () => {
        Object.getOwnPropertyDescriptor(Object.getPrototypeOf(tradeName), 'value')!.set!.call(tradeName, '途遇科技');
        tradeName.dispatchEvent(new c.window.Event('input', { bubbles: true }));
      });
      expect(dialog.querySelector('input[aria-label="商标权利人标识"]')).toBeNull();
      expect(dialog.textContent).not.toContain('先选类型与所在地，挂靠另选所属法人');
      expect(upload()?.disabled).toBe(false);
      const file = dialog.querySelector<HTMLInputElement>('input[type="file"][accept*="application/pdf"]')!;
      Object.defineProperty(file, 'files', { configurable: true, value: [new File(['%PDF-test'], 'certificate.pdf')] });
      await c.act(async () => file.dispatchEvent(new c.window.Event('change', { bubbles: true })));
      await c.wait(() => expect(dialog.textContent).toContain('已上传 certificate.pdf'));
      expect(dialog.querySelector('[role="status"]')?.textContent).toBe('已上传 certificate.pdf');
      const uploads = fetcher.mock.calls.filter(([path]) => String(path) === uploadPath);
      expect(uploads).toHaveLength(1);
      expect(uploads[0][1]?.method).toBe('POST');
      const payload = uploads[0][1]?.body as FormData;
      expect([...payload.keys()]).toEqual(['file', 'tradeName']);
      expect(payload.get('tradeName')).toBe('途遇科技');
      expect(new Headers(uploads[0][1]?.headers).get(PASSKEY_ASSERTION_HEADER)).toBe('fixture-upload-passkey');
      expect(assertion).toHaveBeenCalledTimes(1);

      expect(dialog.querySelectorAll('input[aria-label="法定代表人签名钱包"]')).toHaveLength(1);
      expect(dialog.querySelectorAll('input[aria-label="系统管理员签名钱包"]')).toHaveLength(2);
      expect(dialog.querySelectorAll('input[aria-label="账户管理员签名钱包"]')).toHaveLength(3);
      expect(dialog.querySelectorAll('button[aria-label="扫描账户码"]')).toHaveLength(6);
      expect(dialog.querySelectorAll('input[aria-label$="身份CID号"][readonly]')).toHaveLength(6);
      expect(dialog.querySelectorAll('[data-registration-fields]')).toHaveLength(6);
      expect([...dialog.querySelectorAll('header button')].filter(button => button.textContent?.replace(/\s/gu, '') === '扫码签名')).toHaveLength(6);

      for (const retired of ['首任系统管理员', '首任账户管理员', '新增初始岗位']) {
        expect(dialog.textContent).not.toContain(retired);
      }
      await c.click('添加账户管理员');
      expect(dialog.querySelectorAll('input[aria-label="账户管理员签名钱包"]')).toHaveLength(4);
    } finally { await c.dispose(); }
  });
  browserTest('新增教育机构用教会类型登记大学和学校', async () => {
    const signatureModal = '@citizenchain/onstate-platform/qr/CitizenSignatureModal';
    const chainSign = '@citizenchain/onstate-platform/qr/useChainSign';
    const signChain = vi.fn().mockResolvedValue({ accountId: regAccount(8), signature: 'final-signature' });
    const submitChainSign = vi.fn().mockResolvedValue({});
    const mockSigning = async (original: () => Promise<object>) => {
      const React = await import('react');
      return {
        ...await original(),
        useChainSign: () => ({ signChain, chainSignModal: null }), submitChainSign,
        CitizenSignatureModal: ({ onDetected }: { onDetected(value: string): void }) =>
          React.createElement('button', { onClick: () => onDetected('approval-signature') }, '回扫签名'),
      };
    };
    const c = await browser(false, () => {
      vi.doMock(signatureModal, mockSigning);
      vi.doMock(chainSign, mockSigning);
      return () => { vi.doUnmock(signatureModal); vi.doUnmock(chainSign); };
    });
    const { EducationCreateModal, computeEducationInstitutionCode } = await import('../frontend/orgs');
    const onCreated = vi.fn();
    const walletKinds: string[] = [];
    const createRequests: Record<string, unknown>[] = [];
    const fetcher = c.mockFetch().mockImplementation(async (path, init) => {
      const url = new URL(String(path), c.document.location.origin);
      let data: unknown = { provinces: [{ provinceName: '贵州省' }], allProvinces: [{ provinceName: '贵州省' }] };
      if (url.pathname.endsWith('/cities')) data = [{ cityName: '贵阳市', cityCode: '018' }];
      if (url.pathname.endsWith('/check-cid-full-name')) data = { exists: false };
      if (url.pathname.endsWith('/registration/person')) {
        walletKinds.push(url.searchParams.get('institution')!);
        const wallet = url.searchParams.get('wallet')!;
        const person = parseInt(wallet.slice(-2), 16);
        data = {
          cidNumber: regPerson(person),
          familyName: person === 2 ? '张' : person === 6 ? '欧阳' : null,
          givenName: person === 3 ? '明' : person === 6 ? '明 安' : null,
        };
      }
      if (url.pathname.endsWith('/institutions/create')) {
        const body = JSON.parse(String(init?.body));
        createRequests.push(body);
        data = body.approvalResponse ? { state: 'signed' }
          : body.approveRepresentative || body.approvalIndex != null
            ? { signRequest: 'approval-qr', expiresAt: Math.floor(Date.now() / 1000) + 600 }
            : { requestId: 'final', cidNumber: 'test-school', institutionCreateSignRequest: 'final-qr' };
      }
      return new Response(JSON.stringify({ code: 0, data }));
    });
    const choose = async (selector: string, label: string) => {
      const input = c.document.querySelector(selector);
      expect(input).toBeTruthy();
      const select = input!.closest('.ant-select')!;
      await c.act(async () => select.querySelector('.ant-select-selector')!.dispatchEvent(
        new c.window.MouseEvent('mousedown', { bubbles: true }),
      ));
      await c.flush();
      const option = [...c.document.querySelectorAll<HTMLElement>('.ant-select-dropdown:not(.ant-select-dropdown-hidden) .ant-select-item-option')]
        .find(item => item.getAttribute('title') === label);
      expect(option).toBeTruthy();
      await c.act(async () => option!.click());
      await c.flush();
    };
    const type = (input: HTMLInputElement, value: string) => {
      Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), 'value')!.set!.call(input, value);
      input.dispatchEvent(new c.window.Event('input', { bubbles: true }));
    };
    try {
      expect(computeEducationInstitutionCode('G', 'UNIVERSITY', 'church')).toBe('GUN');
      expect(computeEducationInstitutionCode('G', 'PRIMARY_SCHOOL', 'church')).toBe('GSCH');
      expect(computeEducationInstitutionCode('S', 'UNIVERSITY')).toBe('SUN');
      expect(computeEducationInstitutionCode('S', 'PRIMARY_SCHOOL')).toBe('SFSC');
      expect(computeEducationInstitutionCode('F', 'UNIVERSITY', 'church')).toBe('UNIN');
      await c.act(async () => c.root.render(c.React.createElement(EducationCreateModal, {
        auth: c.auth, open: true, lockedProvinceName: '贵州省', lockedCityName: '贵阳市',
        onCancel: vi.fn(), onCreated,
      })));
      await c.flush();
      expect(c.document.querySelector('[aria-label="办学类型"]')).toBeNull();
      await choose('input[aria-label="主体属性"]', '私法人');
      await choose('input[aria-label="办学类型"]', '教会');
      await choose('input#p1', '非盈利');
      await c.act(async () => type(c.document.querySelector('input[aria-label="商号"]')!, '示例'));
      await c.act(async () => c.document.querySelector<HTMLButtonElement>('button[aria-label="查询商号"]')!.click());
      await c.flush();

      for (const [level, label, institution, order] of [
        ['大学', '教会大学', 'JUN', [1, 1, 2, 1, 5, 6]],
        ['小学', '教会学校', 'JSCH', [6, 6, 2, 6, 4, 5]],
      ] as const) {
        await choose('input[aria-label="教育机构类型"]', level);
        const dialog = c.document.querySelector('[role="dialog"]')!;
        expect(dialog.textContent).toContain(label);
        expect([...dialog.querySelectorAll<HTMLInputElement>('input[readonly]')].some(input => input.value === '贵州贵阳示例' + label)).toBe(true);
        const start = createRequests.length;
        await c.act(async () => {
          [...dialog.querySelectorAll<HTMLInputElement>('input[aria-label$="签名钱包"]')]
            .forEach((input, i) => type(input, regAccount(order[i])));
        });
        const signingButtons = () => [...dialog.querySelectorAll<HTMLButtonElement>('header button')]
          .filter(button => button.textContent?.replace(/\s/gu, '') === '扫码签名');
        await c.wait(() => expect(signingButtons().filter(button => !button.disabled)).toHaveLength(6));
        const systemWallets = dialog.querySelectorAll<HTMLInputElement>('input[aria-label="系统管理员签名钱包"]');
        await c.act(async () => type(systemWallets[1], regAccount(order[1])));
        await c.wait(() => expect(dialog.textContent).toContain('该人员已占用本岗位的其他席位'));
        expect(systemWallets[1].value).toBe('');
        await c.act(async () => type(systemWallets[1], regAccount(order[2])));
        await c.wait(() => expect(signingButtons().filter(button => !button.disabled)).toHaveLength(6));
        const names = [...dialog.querySelectorAll<HTMLInputElement>('input[aria-label$="姓名"]')];
        expect(names.map(input => input.value)).toEqual(order.map(person => person === 6 ? '欧阳明 安' : ''));
        expect(names.every(input => input.readOnly)).toBe(true);
        for (let i = 0; i < 6; ++i) {
          await c.act(async () => signingButtons()[i].click());
          await c.flush();
          expect(createRequests).toHaveLength(start + i * 2 + 1);
          await c.click('回扫签名');
        }
        await c.click('确认登记');
        const sent = createRequests.slice(start);
        expect(sent).toHaveLength(13);
        expect(sent.every(body => body.institution === institution && body.subjectProperty === 'S')).toBe(true);
        expect(sent.at(-1)).toMatchObject({ representativeApprovalResponse: 'approval-signature' });
        expect(sent.at(-1)).toMatchObject({
          representativeWallet: regAccount(order[0]),
          representativePersonCid: regPerson(order[0]),
          initialSystemAdministrators: order.slice(1, 3).map(regPerson),
          initialAccountAdministrators: order.slice(3).map(regPerson),
          administratorWallets: order.slice(1).map(regAccount),
        });
        expect(walletKinds.slice(-6)).toEqual(Array(6).fill(institution));
      }
      expect(onCreated).toHaveBeenCalledTimes(2);
      expect(submitChainSign).toHaveBeenCalledTimes(2);

      await choose('input[aria-label="主体属性"]', '公法人');
      await choose('input[aria-label="教育机构类型"]', '大学');
      const publicWallets = c.document.querySelectorAll<HTMLInputElement>('input[aria-label="系统管理员签名钱包"]');
      await c.act(async () => {
        type(publicWallets[0], regAccount(1));
        type(publicWallets[1], regAccount(2));
      });
      const publicNames = [...c.document.querySelectorAll<HTMLInputElement>('input[aria-label="系统管理员姓名"]')];
      await c.wait(() => expect(publicNames.map(input => [input.value, input.readOnly])).toEqual([['', false], ['张', true]]));
      await c.act(async () => type(publicNames[0], '手填姓名'));
      expect(publicNames[0].value).toBe('手填姓名');
    } finally {
      await c.dispose();
    }
  }, 45_000);
  browserTest('公益组织、股权公司和公权机构的链上详情共用只读页签', async () => {
    const c = await browser();
    const { PrivateShell, GovDetailPage } = await vi.importActual<typeof import('../frontend/orgs')>('../frontend/orgs');
    const { WorkbenchLayout } = await import('../../../node/frontend/on/controls');
    const { workspaceLayout } = await import('@citizenchain/onstate-platform/controls/cardStyles');
    const render = async (view: import('react').ReactNode) => {
      await c.act(async () => c.root.render(c.React.createElement(
        WorkbenchLayout.Provider, { value: workspaceLayout }, view,
      )));
      await c.flush();
    };
    const foundation = {
      cidNumber: 'GZ018-SFGYR-201206100-2026', fullName: '公民链技术发展基金会',
      shortName: '公民链基金会', status: 'ACTIVE', category: 'PRIVATE_INSTITUTION',
      institutionCode: 'SFGY', privateType: 'WELFARE', hasLegalPersonality: true,
      subjectProperty: 'S', p1: '0', provinceName: '贵州省', cityName: '绥阳市',
      registrarName: '联邦注册局', hasLocalRecord: false, canManageRegistration: false,
    };
    const company = { ...foundation, cidNumber: 'GZ018-SFGQ1-100000001-2026', fullName: '测试股权公司', institutionCode: 'SFGQ', privateType: 'COMPANY' };
    const government = { ...foundation, cidNumber: 'GZ018-CREG1-100000002-2026', fullName: '测试公权机构', category: 'GOV_INSTITUTION', institutionCode: 'CREG', subjectProperty: 'G' };
    const personCid = 'GZ018-100000001-2026';
    const fixture = (institution: typeof foundation) => {
      const empty = institution === government;
      return {
        publicInstitution: institution,
        chainDetail: {
          blockHash: '0x' + 'a'.repeat(64), blockNumber: 321,
          representative: empty ? null : { familyName: '张', givenName: '代表', personCid },
          roles: empty ? [] : [{
            roleCode: 'LR', roleName: '法定代表人岗位', termRequired: true, seats: 1, active: true,
            assignments: [{ personCid, termStart: 20500, termEnd: 20865, active: true, effective: true, sourceLabel: '初始登记' }],
          }, ...(institution === company ? Array.from({ length: 10 }, (_, index) => ({
            roleCode: 'FIXTURE_' + (index + 1), roleName: '分页测试岗位 ' + (index + 1), seats: 1, active: true, assignments: [],
          })) : [])],
          accounts: empty ? [] : [{
            cidNumber: institution.cidNumber, accountName: '主账户', accountId: regAccount(9),
            accountKind: 'main', balanceFen: '1200', canClose: false, canDelete: false, chainStatus: 'ACTIVE_ON_CHAIN',
          }],
        },
      };
    };
    let reads = 0;
    const fetcher = c.mockFetch().mockImplementation(async (input, init) => {
      const { pathname, searchParams } = new URL(String(input), c.document.location.origin);
      expect(init?.method ?? 'GET').toBe('GET');
      if (pathname.startsWith('/api/onstate/registry/private/')) {
        const institution = pathname.endsWith('/welfare') ? foundation : company;
        return new Response(JSON.stringify({ code: 0, data: { items: [institution], page_size: 10, has_more: false } }));
      }
      if (pathname === '/api/onstate/registry/institutions/list') {
        const institution = [foundation, company, government].find(item => item.cidNumber === searchParams.get('detailCid'));
        expect(institution).toBeDefined();
        reads++;
        if (reads === 1) return new Response(JSON.stringify({ code: 5002, message: '链上机构资料查询失败' }), { status: 502 });
        return new Response(JSON.stringify({ code: 0, data: fixture(institution!) }));
      }
      if (pathname.endsWith('/cid/labels')) return new Response(JSON.stringify({ code: 0, data: [] }));
      throw new Error('unexpected request: ' + pathname);
    });
    try {
      await render(c.React.createElement(PrivateShell, {
        auth: c.auth, cidMeta: null, privateType: 'WELFARE',
      }));
      const row = c.document.querySelector<HTMLTableRowElement>('tbody tr[data-row-key]')!;
      expect(row.textContent).toContain('有法人资格');
      await c.act(async () => row.click());
      await c.flush();
      expect(c.document.querySelector('[role="alert"]')?.textContent).toContain('链上机构资料查询失败');
      await c.click('重试');
      expect(reads).toBe(2);
      expect(c.document.body.textContent).toContain(foundation.fullName);
      expect(c.document.body.textContent).toContain('有法人资格');
      const tab = async (label: string) => {
        const button = [...c.document.querySelectorAll('button')].find(item => item.textContent?.includes(label));
        expect(button).toBeDefined();
        await c.act(async () => button!.click());
        await c.flush();
      };
      expect([...c.document.querySelectorAll('button')].some(item => item.textContent?.trim() === '法定代表人')).toBe(false);
      expect(c.document.body.textContent).toContain('张代表');
      await tab('岗位管理');
      expect(c.document.body.textContent).toContain('法定代表人岗位');
      await tab('任职管理');
      expect(c.document.body.textContent).toContain('初始登记');
      await tab('账户管理');
      expect(c.document.body.textContent).toContain('主账户');
      for (const label of ['机构治理', '资料库', '编辑', '新增账户', '关闭账户']) {
        expect(c.document.body.textContent).not.toContain(label);
      }
      const back = [...c.document.querySelectorAll('button')]
        .find(button => button.textContent?.endsWith('返回列表'));
      expect(back).toBeTruthy();
      await c.act(async () => back!.click());
      await c.flush();
      expect(c.document.body.textContent).toContain('公益组织机构列表');
      await render(c.React.createElement(PrivateShell, { key: 'company', auth: c.auth, cidMeta: null, privateType: 'COMPANY' }));
      await c.act(async () => c.document.querySelector<HTMLTableRowElement>('tbody tr[data-row-key]')!.click());
      await c.flush();
      expect(c.document.body.textContent).toContain(company.fullName);
      expect([...c.document.querySelectorAll('button')].some(item => item.textContent?.trim() === '法定代表人')).toBe(false);
      expect(c.document.body.textContent).toContain('张代表');
      await tab('岗位管理');
      const prev = c.document.querySelector<HTMLButtonElement>('.ant-pagination-prev button')!;
      const next = c.document.querySelector<HTMLButtonElement>('.ant-pagination-next button')!;
      expect(prev.disabled).toBe(true);
      expect(prev.querySelector('img[alt=""]')?.getAttribute('src')).toMatch(/left\.svg|^data:image\/svg\+xml/);
      expect(next.querySelector('img[alt=""]')?.getAttribute('src')).toMatch(/right\.svg|^data:image\/svg\+xml/);
      await c.act(() => next.click());
      expect(c.document.body.textContent).toContain('分页测试岗位 10');
      await c.act(() => prev.click());
      expect(c.document.body.textContent).toContain('法定代表人岗位');

      await render(c.React.createElement(GovDetailPage, {
        auth: c.auth, cidNumber: government.cidNumber, chainOnly: true, canWrite: false,
      }));
      expect(c.document.body.textContent).toContain(government.fullName);
      expect([...c.document.querySelectorAll('button')].some(item => item.textContent?.trim() === '法定代表人')).toBe(false);
      expect(c.document.body.textContent).toContain('暂无法定代表人');
      await tab('岗位管理');
      expect(c.document.body.textContent).toContain('链上暂无岗位');
      await tab('任职管理');
      expect(c.document.body.textContent).toContain('链上暂无任职记录');
      await tab('账户管理');
      expect(c.document.querySelector('tbody tr[data-row-key]')).toBeNull();

    } finally {
      await c.dispose();
    }
  });

  browserTest('地址库在统一卡头查询，并保留省市镇三个筛选字段', async () => {
    const c = await browser();
    const { AddressManageView } = await import('../frontend/address');
    const fetcher = c.mockFetch().mockResolvedValue(
      new Response(JSON.stringify({ code: 0, data: { items: [], pageSize: 20 } })),
    );
    try {
      await c.act(async () => c.root.render(c.React.createElement(AddressManageView, { auth: c.auth })));
      const head = c.document.querySelector<HTMLElement>('.ant-card-head')!;
      expect(head.querySelector('.ant-card-head-title')?.textContent).toBe('地址库');
      expect(head.style.borderLeftWidth).toBe('3px');
      expect(head.style.borderBottomWidth).toBe('1px');
      const form = head.querySelector<HTMLFormElement>('.ant-card-extra form')!;
      const inputs = [...form.querySelectorAll('input')];
      expect(inputs.map(input => input.placeholder)).toEqual(['省码', '市码', '镇码', '地址名称或编号']);
      await c.act(async () => {
        for (const [index, value] of ['GZ', '018', '013'].entries()) {
          const input = inputs[index];
          Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), 'value')!.set!.call(input, value);
          input.dispatchEvent(new c.window.Event('input', { bubbles: true }));
        }
        form.dispatchEvent(new c.window.Event('submit', { bubbles: true, cancelable: true }));
      });
      await c.wait(() => expect(fetcher).toHaveBeenCalled());
      const query = new URL(String(fetcher.mock.calls[0]?.[0]), c.document.location.origin);
      expect(query.pathname).toBe('/api/onstate/registry/address/items');
      expect(query.searchParams.get('provinceCode')).toBe('GZ');
      expect(query.searchParams.get('cityCode')).toBe('018');
      expect(query.searchParams.get('townCode')).toBe('013');
    } finally {
      await c.dispose();
    }
  });

  browserTest('市局地址库切换辖区清除旧结果，外市只能查询，失败后可重试', async () => {
    const c = await browser();
    const { AddressManageView } = await import('../frontend/address');
    const page = (items: unknown[]) => new Response(JSON.stringify({ code: 0, data: { items, pageSize: 20 } }));
    const row = { townCode: '013', addressCode: 1, addressName: '旧市地址', addressNumber: '', addressDetail: '', postalCode: '', recordVersion: 1 };
    let finish!: (response: Response) => void;
    const waiting = new Promise<Response>(resolve => { finish = resolve; });
    const fetcher = c.mockFetch()
      .mockImplementationOnce(async () => page([row]))
      .mockImplementationOnce(() => waiting)
      .mockImplementationOnce(async () => page([]));
    try {
      const city = { ...c.auth as object, institutionCode: 'CREG',
        institutionCidNumber: 'GZ018-CREGN-937676656-2026' } as never;
      await c.act(async () => c.root.render(c.React.createElement(AddressManageView, { auth: city, canWrite: true })));
      const form = c.document.querySelector<HTMLFormElement>('.ant-card-extra form')!;
      const inputs = [...form.querySelectorAll('input')];
      const submit = async (values: string[]) => {
        await c.act(async () => {
          values.forEach((value, index) => {
            const input = inputs[index];
            Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), 'value')!.set!.call(input, value);
            input.dispatchEvent(new c.window.Event('input', { bubbles: true }));
          });
          form.dispatchEvent(new c.window.Event('submit', { bubbles: true, cancelable: true }));
        });
        await c.flush();
      };
      await submit(['GZ', '018', '013']);
      expect(c.document.body.textContent).toContain('旧市地址');
      const hasAction = (label: string) => [...c.document.querySelectorAll('button')]
        .some(button => button.textContent?.replace(/\s/g, '') === label);
      expect(hasAction('新增')).toBe(true);
      expect(hasAction('编辑')).toBe(true);
      await submit(['GZ', '027', '019']);
      expect(c.document.body.textContent).not.toContain('旧市地址');
      expect(hasAction('新增')).toBe(false);
      expect(hasAction('编辑')).toBe(false);
      await c.act(async () => finish(new Response('{}', { status: 503 })));
      await c.click('查询失败，重试');
      expect(c.document.body.textContent).not.toContain('查询失败');
      expect(new URL(String(fetcher.mock.calls[2][0]), c.document.location.origin).searchParams.get('cityCode')).toBe('027');
    } finally {
      await c.dispose();
    }
  });

  browserTest('机构列表直接显示表头和已有记录，目录就绪后在原页补齐', async () => {
    const c = await browser();
    const { GovListTable, EducationListTable, CorporationPage } = await import('../frontend/orgs');
    const props = { auth: c.auth, provinceName: '贵州省', cityName: '贵阳市' };
    const views = [
      ['/institutions/gov', c.React.createElement(GovListTable, props)],
      ['/institutions/list', c.React.createElement(EducationListTable, props)],
      ['/private/corporation', c.React.createElement(CorporationPage, { ...props, canWrite: true, onSelectInstitution: vi.fn() })],
      ['/institutions/gov', c.React.createElement(c.RegistryView, { auth: c.auth, mode: 'city-registry' })],
    ] as const;
    const row = (cidNumber: string, fullName: string) => ({
      cidNumber, fullName, institutionCode: 'CREG', provinceName: '贵州省', cityName: '贵阳市',
    });
    const response = (ready: boolean) => new Response(JSON.stringify({ code: 0, data: {
      items: [row(regCid, '合成本局已有机构'), ...(ready ? [row('synced-cid', '合成同步完成机构')] : [])],
      page_size: 20, has_more: false, chain_unavailable: !ready,
    } }));
    const fetcher = c.mockFetch();
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    try {
      for (const [route, view] of views) {
        let finish!: (value: Response) => void;
        const first = new Promise<Response>(resolve => { finish = resolve; });
        const requests: string[] = [];
        fetcher.mockReset().mockImplementation(async input => {
          const url = new URL(String(input), c.document.location.origin);
          if (url.pathname === '/api/node/cid/labels') {
            return new Response(JSON.stringify({ code: 0, data: { institutionLabels: [] } }));
          }
          expect(url.pathname).toBe('/api/onstate/registry' + route);
          requests.push(url.href);
          return requests.length === 1 ? first : response(true);
        });
        await c.act(() => c.root.render(view));
        const table = c.document.querySelector('.onstate-directory-table');
        expect(table?.querySelector('thead')?.textContent).toContain('机构全称');
        expect(table?.textContent).not.toContain('暂无数据');
        expect(c.document.querySelector('.ant-spin-spinning')).toBeNull();
        await c.act(() => finish(response(false)));
        expect(table?.textContent).toContain('合成本局已有机构');
        expect(table?.textContent).not.toContain('合成同步完成机构');
        expect(c.document.body.textContent).not.toContain('全国链上目录暂不可用');
        await c.act(() => vi.advanceTimersByTimeAsync(2_000));
        expect(c.document.querySelector('.onstate-directory-table')).toBe(table);
        expect(table?.textContent).toContain('合成本局已有机构');
        expect(table?.textContent).toContain('合成同步完成机构');
        expect(c.document.querySelector('.ant-spin-spinning')).toBeNull();
        expect(requests).toEqual([requests[0], requests[0]]);
        await c.act(() => c.root.render(null));
        await c.act(() => vi.advanceTimersByTimeAsync(30_000));
        expect(requests).toHaveLength(2);
      }
    } finally {
      await c.dispose();
      vi.useRealTimers();
    }
  });

  browserTest('私权机构迁出后第一次列表读取使用回执高度，旧结果迟到无效', async () => {
    const c = await browser();
    const { CorporationPage } = await import('../frontend/orgs');
    const { saveRegistrationDetails } = await import('../frontend/regions');
    const movedCid = 'GZ018-SFGY2-000000017-2026';
    const reads: URL[] = [];
    const page = (items: unknown[]) => new Response(JSON.stringify({
      code: 0, data: { items, page_size: 10, has_more: false, chain_unavailable: false },
    }));
    let releaseOld!: () => void;
    const fetcher = c.mockFetch().mockImplementation(async input => {
      const url = new URL(String(input), c.document.location.origin);
      if (url.pathname.endsWith('/private/corporation')) {
        reads.push(url);
        if (reads.length === 1) return new Promise<Response>(resolve => {
          releaseOld = () => resolve(page([{ cidNumber: movedCid, fullName: '已经迁出的机构' }]));
        });
        expect(url.searchParams.get('minFinalizedBlock')).toBe('18');
        return page([]);
      }
      if (url.pathname.endsWith('/chain/submit')) {
        return new Response(JSON.stringify({ code: 0, data: { blockNumber: 18, txHash: 'finalized' } }));
      }
      if (url.pathname.endsWith('/names/prepare')) {
        return new Response(JSON.stringify({ code: 0, data: {
          requestId: 'save', signRequest: 'request', accountId: regAccount(8), expiresAt: 1800000000,
          registrarCidNumber: 'GD001-CREGB-537639153-2026',
        } }));
      }
      throw new Error('unexpected request: ' + url.pathname);
    });
    const view = () => c.React.createElement(CorporationPage, {
      auth: c.auth, provinceName: '贵州省', cityName: '贵阳市', canWrite: true, onSelectInstitution: vi.fn(),
    });
    try {
      await c.act(() => c.root.render(view()));
      expect(reads).toHaveLength(1);
      await c.act(() => c.root.render(null));
      const endpoint = '/api/onstate/registry/institutions/' + movedCid + '/names/prepare';
      const sign = vi.fn().mockResolvedValue({ accountId: regAccount(8), signature: 'fixture-signature', response: 'fixture-wallet' });
      await saveRegistrationDetails(c.auth, endpoint, endpoint, { area: 'GD001', federal: false, signer: regAccount(8) }, sign);
      await c.act(() => c.root.render(view()));
      expect(reads).toHaveLength(2);
      await c.act(releaseOld);
      expect(c.document.querySelector('tr[data-row-key="' + movedCid + '"]')).toBeNull();
      expect(fetcher.mock.calls.some(([path]) => String(path).endsWith('/chain/submit'))).toBe(true);
    } finally { await c.dispose(); }
  });

  browserTest('后台刷新沿用搜索、辖区和第二页游标，读取失败保留已有记录', async () => {
    const c = await browser();
    const { CorporationPage } = await import('../frontend/orgs');
    const urls: URL[] = [];
    let fail = false;
    const fetcher = c.mockFetch().mockImplementation(async input => {
      const url = new URL(String(input), c.document.location.origin);
      urls.push(url);
      if (fail) return new Response('unavailable', { status: 503 });
      const pageTwo = url.searchParams.has('cursor');
      return new Response(JSON.stringify({ code: 0, data: {
        items: [{ cidNumber: regCid, institutionCode: 'SFGF', fullName: pageTwo ? '第二页股份公司' : '第一页股份公司' }],
        page_size: 20, has_more: !pageTwo, next_cursor: pageTwo ? null : 'corporation-page-2',
      } }));
    });
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    try {
      await c.act(() => c.root.render(c.React.createElement(CorporationPage, {
        auth: c.auth, provinceName: '贵州省', cityName: '绥阳市', canWrite: true, onSelectInstitution: vi.fn(),
      })));
      const input = c.document.querySelector<HTMLInputElement>('input[placeholder="请输入机构名称或身份CID号查询"]')!;
      await c.act(() => {
        Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), 'value')!.set!.call(input, '合成股份');
        input.dispatchEvent(new c.window.Event('input', { bubbles: true }));
      });
      await c.act(() => input.closest('.ant-input-search')!.querySelector<HTMLButtonElement>('.ant-input-search-button')!.click());
      const next = [...c.document.querySelectorAll('button')].find(button => button.textContent?.trim() === '下一页')!;
      await c.act(() => next.click());
      expect(c.document.body.textContent).toContain('第二页股份公司');
      const current = urls.at(-1)!;
      expect(Object.fromEntries(current.searchParams)).toMatchObject({
        q: '合成股份', provinceName: '贵州省', cityName: '绥阳市', cursor: 'corporation-page-2', privateType: 'CORPORATION',
      });
      fail = true;
      await c.act(() => vi.advanceTimersByTimeAsync(30_000));
      expect(urls.at(-1)?.toString()).toBe(current.toString());
      expect(c.document.body.textContent).toContain('第二页股份公司');
      expect(c.document.body.textContent).toContain('第2页');
      expect(c.document.querySelector('.ant-spin-spinning')).toBeNull();
      await c.act(() => c.root.render(null));
      const count = fetcher.mock.calls.length;
      await c.act(() => vi.advanceTimersByTimeAsync(60_000));
      expect(fetcher).toHaveBeenCalledTimes(count);
    } finally {
      await c.dispose();
      vi.useRealTimers();
    }
  });

  browserTest('目录失败明确重试，按游标分页，准确CID进入详情，不读人员名单', async () => {
    const c = await browser(); let failed = true;
    const requests: string[] = [];
    const fetcher = c.mockFetch().mockImplementation(async path => {
      requests.push(String(path)); const url = new URL(String(path), 'https://onstate.example.invalid');
      expect(url.pathname).toBe('/api/onstate/registry/institutions/gov'); expect(url.searchParams.get('institutionCode')).toBe('CREG');
      if (failed) return new Response('unavailable', { status: 503 });
      const second = url.searchParams.get('cursor') === 'page-2';
      return new Response(JSON.stringify({ code: 0, data: { items: [{ cidNumber: second ? 'second-registry' : regCid, institutionCode: 'CREG', fullName: second ? '第二注册局' : '第一注册局', provinceName: '贵州省', cityName: '贵阳市' }], page_size: 20, has_more: !second, next_cursor: second ? null : 'page-2' } }));
    });
    try {
      await c.act(async () => c.root.render(c.React.createElement(c.RegistryView, { auth: c.auth, mode: 'city-registry' }))); await c.flush();
      expect(c.document.body.textContent).toContain('市注册局读取失败'); expect(c.document.body.textContent).not.toContain('暂无数据');
      failed = false; await c.click('重试'); expect(c.document.body.textContent).toContain('第一注册局');
      await c.click('下一页'); expect(c.document.body.textContent).toContain('第二注册局');
      const pager = c.document.querySelector('[data-directory-pager]')!;
      for (const label of ['首页', '上一页']) {
        const back = [...pager.querySelectorAll('button')].find(button => button.textContent?.trim() === label);
        expect(back?.querySelector('img[alt=""]')?.getAttribute('src')).toMatch(/left\.svg|^data:image\/svg\+xml/);
        expect(back?.disabled).toBe(false);
      }
      expect(([...c.document.querySelectorAll('button')].find(button => button.textContent?.replace(/\s/g, '') === '下一页') as HTMLButtonElement).disabled).toBe(true);
      await c.act(async () => (c.document.querySelector('tbody tr[data-row-key]') as HTMLElement).click()); await c.flush();
      expect(c.document.querySelector('[data-cid]')?.getAttribute('data-cid')).toBe('second-registry');
      expect(c.document.body.textContent).not.toContain('管理员'); expect(requests).toHaveLength(3);
    } finally { await c.dispose(); }
  });
  browserTest('市注册局列表固定七列，分页十页封顶后仍能在完整目录搜索', async () => {
    const c = await browser();
    const calls: URL[] = [];
    const fetcher = c.mockFetch().mockImplementation(async input => {
      const url = new URL(String(input), 'https://onstate.example.invalid');
      calls.push(url);
      const page = Number(url.searchParams.get('cursor') ?? 1);
      const keyword = url.searchParams.get('q');
      return new Response(JSON.stringify({ code: 0, data: {
        items: [{ cidNumber: regCid, institutionCode: 'CREG', fullName: keyword ? '后续匹配' : '市注册局',
          provinceName: '贵州省', cityName: '贵阳市', subjectProperty: 'G', hasLegalPersonality: null, accountCount: 7 }],
        has_more: !keyword, next_cursor: keyword ? null : String(page + 1),
      } }));
    });
    try {
      await c.act(async () => c.root.render(c.React.createElement(c.RegistryView, { auth: c.auth, mode: 'city-registry' })));
      await c.flush();
      expect([...c.document.querySelectorAll('thead th')].map(th => th.textContent)).toEqual([
        '序号', '身份CID号', '机构全称', '行政区', '机构类型', '法人资格', '账户数',
      ]);
      expect(c.document.querySelector('.ant-card-extra')?.textContent).not.toContain('新增');
      expect(c.document.querySelector('tbody .ant-table-row td:nth-child(6)')?.textContent).toBe('有');
      expect(c.document.querySelector<HTMLElement>('.onstate-directory-card .ant-card-body')?.style.padding).toBe('24px');
      expect(c.document.querySelector<HTMLElement>('[data-directory-pager]')?.style.paddingTop).toBe('24px');
      for (let i = 1; i < 10; i++) await c.click('下一页');
      expect(c.document.body.textContent).toContain('第10页');
      expect([...c.document.querySelectorAll('button')].find(button => button.textContent === '下一页')?.disabled).toBe(true);
      expect(calls).toHaveLength(10);
      const field = c.document.querySelector<HTMLInputElement>('input[aria-label="查询市注册局"]')!;
      await c.act(async () => {
        Object.getOwnPropertyDescriptor(Object.getPrototypeOf(field), 'value')!.set!.call(field, '匹配');
        field.dispatchEvent(new c.window.Event('input', { bubbles: true }));
      });
      await c.act(async () => c.document.querySelector<HTMLButtonElement>('.ant-input-search-button')!.click());
      await c.flush();
      expect(calls.at(-1)?.searchParams.get('q')).toBe('匹配');
      expect(calls.at(-1)?.searchParams.has('cursor')).toBe(false);
      expect(c.document.body.textContent).toContain('后续匹配');
      expect(c.document.body.textContent).toContain('第1页');
    } finally { await c.dispose(); }
  });

  browserTest('可用内容高度变化时自动重算行数并回到第一页', async () => {
    const c = await browser();
    let bottom = 900;
    const rect = (top: number, bottom: number) => ({
      top, bottom, left: 0, right: 1100, width: 1100, height: bottom - top, x: 0, y: top,
      toJSON() { return {}; },
    });
    c.track(vi.spyOn(c.window.HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function(this: HTMLElement) {
      return this.hasAttribute('data-workspace-panel') ? rect(0, bottom) : rect(200, 420);
    }));
    c.track(vi.spyOn(c.window.HTMLElement.prototype, 'getClientRects').mockImplementation(() => [rect(200, 420)] as unknown as DOMRectList));
    const calls: URL[] = [];
    const fetcher = c.mockFetch().mockImplementation(async input => {
      calls.push(new URL(String(input), 'https://onstate.example.invalid'));
      return new Response(JSON.stringify({ code: 0, data: { items: [], has_more: true, next_cursor: 'next' } }));
    });
    try {
      await c.act(async () => c.root.render(c.React.createElement('div', { 'data-workspace-panel': true },
        c.React.createElement(c.RegistryView, { auth: c.auth, mode: 'city-registry' }),
      )));
      await c.flush();
      expect(calls.at(-1)?.searchParams.get('pageSize')).toBe('14');
      await c.click('下一页');
      expect(calls.at(-1)?.searchParams.get('cursor')).toBe('next');
      bottom = 580;
      await c.act(async () => c.window.dispatchEvent(new c.window.Event('resize')));
      await c.flush();
      expect(calls.at(-1)?.searchParams.get('pageSize')).toBe('6');
      expect(calls.at(-1)?.searchParams.has('cursor')).toBe(false);
    } finally { await c.dispose(); }
  });

  browserTest('切换为市注册局会话丢弃旧目录响应，查询本市后可进入本机构详情', async () => {
    const c = await browser(); let resolve!: (response: Response) => void;
    const fetcher = c.mockFetch().mockImplementation(async (input, init) => {
      if (new Headers(init?.headers).get('authorization') === 'Bearer city-session') {
        const url = new URL(String(input), 'https://onstate.example.invalid');
        expect(url.searchParams.get('cityName')).toBe('贵阳市');
        return new Response(JSON.stringify({ code: 0, data: {
          items: [{ cidNumber: regCid, institutionCode: 'CREG', fullName: '本市登记机构' }], has_more: false,
        } }));
      }
      return new Promise<Response>(done => { resolve = done; });
    });
    try {
      await c.act(async () => c.root.render(c.React.createElement(c.RegistryView, { auth: c.auth, mode: 'city-registry' }))); await c.flush();
      const own = { ...c.auth as object, accessToken: 'city-session', institutionCode: 'CREG', institutionCidNumber: regCid, roleCodes: ['SYSTEM_ADINISTRATOR'], occupyRoles: [{code:'SYSTEM_ADINISTRATOR',province:'贵州省',city:'贵阳市'}], adminLevel: 'CITY', scopeCityName: '贵阳市' } as never;
      await c.act(async () => c.root.render(c.React.createElement(c.RegistryView, { auth: own, mode: 'city-registry' })));
      await c.act(async () => resolve(new Response(JSON.stringify({ code: 0, data: { items: [{ cidNumber: 'late-foreign', institutionCode: 'CREG' }], has_more: false } })))); await c.flush();
      expect(c.document.querySelector('.ant-card-head-title')?.textContent).toBe('市注册局列表');
      expect(c.document.body.textContent).toContain('本市登记机构');
      expect(c.document.body.textContent).not.toContain('late-foreign');
      expect(fetcher).toHaveBeenCalledTimes(2);
      await c.act(async () => (c.document.querySelector('tbody tr[data-row-key]') as HTMLElement).click());
      expect(c.document.querySelector('[data-cid]')?.getAttribute('data-cid')).toBe(regCid);
    } finally { await c.dispose(); }
  });
  browserTest('手动选中联邦标签后切到持旧能力的市局会话时，不再显示或加载联邦详情', async () => {
    const c = await browser(true);
    const { RegistryWorkspace } = await import('../frontend/workspace');
    const { EMPTY_CAPABILITIES } = await import('@citizenchain/onstate-platform/workspace/modules');
    const capabilities = { ...EMPTY_CAPABILITIES, canViewCitizens: true, canViewFederalRegistry: true };
    const fetcher = c.mockFetch().mockImplementation(async () =>
      new Response(JSON.stringify({ code: 0, data: { institution: { cidNumber: 'federal-cid' }, accounts: [] } })));
    try {
      const render = (auth: typeof c.auth) =>
        c.act(async () => c.root.render(c.React.createElement(RegistryWorkspace, { auth, capabilities })));
      await render(c.auth);
      await c.flush();
      expect(c.document.querySelector('[data-page="citizens"]')).not.toBeNull();
      expect(fetcher).not.toHaveBeenCalled();
      await c.click('联邦注册局');
      expect(c.document.querySelector('[data-cid]')?.getAttribute('data-cid')).toBe('federal-cid');
      expect(fetcher).toHaveBeenCalledTimes(1);
      for (const role of ['LR', 'SYSTEM_ADINISTRATOR', 'CITY_REGISTRY_COMMISSIONER']) {
        const city = { ...c.auth as object, institutionCode: 'CREG', institutionCidNumber: 'NX013-CREGN-937676656-2026',
          roleCodes: [role], occupyRoles: [{ code: role, province: '宁夏回族自治区', city: '吴忠市' }] } as never;
        await render(city);
        await c.flush();
        expect(c.document.body.textContent).not.toContain('联邦注册局');
        expect(c.document.querySelector('[data-cid]')).toBeNull();
        expect(c.document.querySelector('[data-page="citizens"]')).not.toBeNull();
        expect(fetcher).toHaveBeenCalledTimes(1);
      }
    } finally { await c.dispose(); }
  });

  browserTest('联邦资料读取失败可重试，正常详情不附带管理员分区', async () => {
    const c = await browser(); let failed = true;
    const fetcher = c.mockFetch().mockImplementation(async path => {
      expect(path).toBe('/api/onstate/registry/institutions/federal-registry');
      return failed ? new Response('unavailable', { status: 503 }) : new Response(JSON.stringify({ code: 0, data: { institution: { cidNumber: 'federal-cid' }, accounts: [] } }));
    });
    try {
      await c.act(async () => c.root.render(c.React.createElement(c.RegistryView, { auth: c.auth, mode: 'federal-registry' }))); await c.flush();
      expect(c.document.body.textContent).toContain('联邦注册局读取失败'); failed = false; await c.click('重试');
      expect(c.document.querySelector('[data-cid]')?.getAttribute('data-cid')).toBe('federal-cid'); expect(c.document.body.textContent).not.toContain('管理员'); expect(fetcher).toHaveBeenCalledTimes(2);
    } finally { await c.dispose(); }
  });

  browserTest('联邦工作台与市注册局详情分别读取固定机构的任职列表', async () => {
    const c = await browser(false, undefined, true);
    const { WorkbenchLayout } = await import('../../../node/frontend/on/controls');
    const { workspaceLayout } = await import('@citizenchain/onstate-platform/controls/cardStyles');
    const federalCid = regIdentity.actorInstitutionCid;
    const federal = { cidNumber: federalCid, institutionCode: 'FRG', fullName: '测试联邦注册局', status: 'ACTIVE' };
    const city = { cidNumber: regCid, institutionCode: 'CREG', fullName: '测试市注册局', status: 'ACTIVE',
      provinceName: '贵州省', cityName: '贵阳市', hasLocalRecord: true, canManageRegistration: true };
    const source = registrationState();
    let failCityRead = false;
    const fetcher = c.mockFetch().mockImplementation(async (path, init) => {
      expect(init?.method ?? 'GET').toBe('GET');
      const url = new URL(String(path), c.document.location.origin);
      let data: unknown;
      if (url.pathname.endsWith('/federal-registry')) data = { institution: federal, accounts: [] };
      else if (url.pathname.endsWith('/governance')) {
        const cid = decodeURIComponent(url.pathname.split('/').at(-2)!);
        expect([federalCid, regCid]).toContain(cid);
        data = { ...source, cidNumber: cid, registryAppointment: true,
          representative: cid === federalCid ? { familyName: '测试', givenName: '法代', personCid: regPerson(1) } : null,
          roles: cid === federalCid ? source.roles : [] };
      } else if (url.pathname.endsWith('/appointments')) {
        const cid = decodeURIComponent(url.pathname.split('/').at(-2)!);
        expect([federalCid, regCid]).toContain(cid);
        if (cid === regCid && failCityRead) return new Response('unavailable', { status: 503 });
        data = { items: [], hasMore: false, actorRoles: cid === federalCid ? ['LR'] : ['FEDERAL_REGISTRY_COMMISSIONER'] };
      } else if (url.searchParams.get('detailCid') === regCid) data = { institution: city, accounts: [] };
      else {
        expect(url.pathname).toMatch(/\/institutions\/(?:gov|list)$/);
        data = { items: [city], page_size: 20, has_more: false };
      }
      return new Response(JSON.stringify({ code: 0, data }));
    });
    const render = (mode: 'federal-registry' | 'city-registry') => c.act(() => c.root.render(
      c.React.createElement(WorkbenchLayout.Provider, { value: workspaceLayout },
        c.React.createElement(c.RegistryView, { key: mode, auth: c.auth, mode })),
    ));
    const buttons = () => [...c.document.querySelectorAll('button')].map(button => button.textContent?.replace(/\s/g, ''));
    const assertReadonly = () => {
      expect(c.document.querySelector('[aria-label="目标机构CID"]')).toBeNull();
      expect(c.document.querySelector('[aria-label="所选岗位"]')).toBeNull();
      expect(c.document.querySelector('[role="dialog"]')).toBeNull();
      for (const label of ['查询', '刷新', '解除任职', '更换', '设置', '发起任职变更', '核验居住年限']) {
        expect(buttons()).not.toContain(label);
      }
    };
    try {
      await render('federal-registry');
      await c.wait(() => expect(c.document.querySelector('[aria-label="法定代表人"]')?.textContent).toContain('测试法代'));
      assertReadonly();
      await c.click('岗位管理');
      expect(c.document.querySelector('[aria-label="目标机构CID"]')).toBeNull();
      await c.click('任职管理');
      await c.wait(() => expect(c.document.body.textContent).toContain('暂无任职记录'));
      assertReadonly();

      await render('city-registry');
      const row = await c.wait(() => {
        const current = [...c.document.querySelectorAll('tbody tr')].find(item => item.textContent?.includes(city.fullName));
        expect(current).toBeDefined();
        return current as HTMLElement;
      });
      await c.act(() => row.click());
      await c.wait(() => expect(c.document.querySelector('[aria-label="法定代表人"]')?.textContent).toContain('暂无法定代表人'));
      assertReadonly();
      failCityRead = true;
      await c.click('任职管理');
      await c.wait(() => expect(c.document.body.textContent).toContain('重试'));
      expect(c.document.body.textContent).not.toContain('暂无任职记录');
      failCityRead = false;
      await c.click('重试');
      await c.wait(() => expect(c.document.body.textContent).toContain('暂无任职记录'));
      assertReadonly();
      const reads = fetcher.mock.calls.map(([path]) => decodeURIComponent(String(path))).filter(path => path.includes('/appointments?'));
      expect(reads).toEqual([
        '/api/onstate/registry/institutions/' + federalCid + '/appointments?page=0',
        '/api/onstate/registry/institutions/' + regCid + '/appointments?page=0',
        '/api/onstate/registry/institutions/' + regCid + '/appointments?page=0',
      ]);
    } finally { await c.dispose(); }
  }, 15_000);

  browserTest('任职从详情发起，首签后可恢复，收齐原岗位签名后才提交并显示回执', async () => {
    const signChain = vi.fn().mockImplementation(async (id: string) => ({
      accountId: id === 'administrator-request' ? regAccount(3) : regAccount(8), signature: 'fixture',
    }));
    const c = await browser(false, () => {
      vi.doMock('../../../node/frontend/on/signing', async original => {
        const { createElement } = await import('react');
        return {
          ...await original<typeof import('../../../node/frontend/on/signing')>(),
          useChainSign: () => ({ signChain, chainSignModal: null }),
          ScanAccountModal: ({ onResolved }: { onResolved: (wallet: string) => void }) =>
            createElement('button', { onClick: () => onResolved(regAccount(2)) }, '模拟账户扫码'),
        };
      });
      return () => vi.doUnmock('../../../node/frontend/on/signing');
    }, true);
    const { RegistryAppointments } = await import('../frontend/appointments');
    const { passkeyClient } = await import('../../../node/frontend/on/auth');
    const assertion = c.track(vi.spyOn(passkeyClient, 'assert').mockResolvedValue('fixture-appointment-passkey'));
    const cid = regCid;
    const base = '/api/onstate/registry/institutions/' + cid + '/appointments';
    const administrator = 'SYSTEM_ADINISTRATOR';
    const commissioner = 'FEDERAL_REGISTRY_COMMISSIONER';
    const signers = [{ roleCode: commissioner, personCid: regPerson(8) }, { roleCode: administrator, personCid: regPerson(3) }];
    const expiresAt = Math.floor(Date.now() / 1000) + 300;
    const expectedStateHash = '0x' + '12'.repeat(32);
    const approvals: Array<{ roleCode: string; personCid: string; currentWallet: boolean }> = [];
    let entry: { id: string; decision: unknown; approvals: typeof approvals; txHash?: string; blockNumber?: number } | undefined;
    let finishIdentification: ((success: boolean) => void) | undefined;
    const fetcher = c.mockFetch().mockImplementation(async (input, init) => {
      const url = new URL(String(input), c.document.location.origin);
      expect(url.pathname.startsWith(base)).toBe(true);
      let data: unknown;
      if (url.pathname === base) data = {
        items: entry ? [entry] : [], hasMore: !entry && url.searchParams.get('page') === '0', actorRoles: [commissioner],
      };
      else if (url.pathname === base + '/options') data = { own: false, actorRoles: [commissioner], roles: [
        { ...registrationState().roles[1], roleCode: administrator, roleName: '系统管理员', seats: 1, maxAssignments: 1,
          assignments: registrationState().roles[1].assignments.slice(0, 1) },
      ] };
      else if (url.pathname === base + '/person') {
        const wallet = url.searchParams.get('wallet');
        if (wallet) {
          expect(wallet).toBe(regAccount(2));
          const success = await new Promise<boolean>(resolve => { finishIdentification = resolve; });
          if (!success) return new Response(JSON.stringify({ code: 1, message: '钱包没有有效的人员 CID 绑定' }), { status: 400 });
        } else expect(url.searchParams.get('personCid')).toBe(regPerson(1));
        data = wallet
          ? { personCid: regPerson(2), familyName: '扫码', givenName: '示例人员姓名' }
          : { personCid: regPerson(1), familyName: '', givenName: '' };
      }
      else if (url.pathname === base + '/sign') {
        const { id, decision, actorRoleCode, step } = JSON.parse(String(init?.body));
        expect(new Headers(init?.headers).get(PASSKEY_ASSERTION_HEADER))
          .toBe(step.phase === 'transaction' ? 'fixture-appointment-passkey' : null);
        expect(decision.cidNumber).toBe(cid);
        expect(decision.change).toEqual({ kind: 'administrator', previous: regPerson(1), person: regPerson(2) });
        expect(actorRoleCode).toBe(commissioner);
        if (step.phase === 'review') data = { signers, expiresAt, expectedStateHash };
        else {
          expect(decision.expectedStateHash).toBe(expectedStateHash);
          if (step.phase === 'approval') data = { requestId: step.roleCode === commissioner ? 'commissioner-request' : 'administrator-request', signRequest: 'fixture', expiresAt };
          else if (step.phase === 'save') {
            approvals.push({ roleCode: step.proof.roleCode, personCid: step.proof.personCid, currentWallet: step.proof.roleCode === commissioner });
            entry = { id, decision, approvals };
            data = { id };
          } else {
            expect(step.phase).toBe('transaction');
            expect(approvals).toHaveLength(2);
            data = { requestId: 'transaction-request', signRequest: 'fixture', expiresAt };
          }
        }
      } else if (url.pathname.endsWith('/submit')) {
        expect(entry).toBeDefined();
        expect(JSON.parse(String(init?.body)).requestId).toBe('transaction-request');
        expect(approvals).toHaveLength(2);
        entry = { ...entry!, txHash: '0xtest', blockNumber: 10 };
        data = { blockNumber: 10 };
      } else {
        expect(url.pathname).toBe(base + '/' + entry?.id);
        data = entry;
      }
      return new Response(JSON.stringify({ code: 0, data }));
    });
    const select = async (label: string, choice: string) => {
      const field = await c.wait(() => {
        const input = c.document.querySelector('[aria-label="' + label + '"]');
        expect(input).not.toBeNull();
        return input!.closest('.ant-select')!.querySelector('.ant-select-selector')!;
      });
      await c.act(() => field.dispatchEvent(new c.window.MouseEvent('mousedown', { bubbles: true })));
      const option = await c.wait(() => {
        const item = [...c.document.querySelectorAll<HTMLElement>('.ant-select-dropdown:not(.ant-select-dropdown-hidden) .ant-select-item-option')]
          .find(node => node.textContent?.includes(choice));
        expect(item).toBeDefined();
        return item!;
      });
      await c.act(() => option.click());
    };
    try {
      await c.act(() => c.root.render(c.React.createElement(RegistryAppointments, { auth: c.auth, cidNumber: cid, shortName: '测试注册局' })));
      await c.click('下一页');
      const pager = c.document.querySelector<HTMLElement>('[data-directory-pager]')!;
      expect(pager.textContent).toContain('首页上一页第2页下一页');
      expect(pager.style.justifyContent).toBe('flex-end');
      expect(pager.closest('.ant-card-extra')).toBeNull();
      await c.click('首页');
      await c.click('发起任职');
      await c.click('关闭');
      expect(fetcher.mock.calls.every(([, init]) => init?.method !== 'POST')).toBe(true);
      await c.click('发起任职');
      expect(c.document.querySelector('[aria-label="发起岗位"]')).toBeNull();
      expect(c.document.body.textContent).toContain('测试注册局｜' + cid);
      await select('任职岗位', '系统管理员');
      await c.wait(() => expect(c.document.body.textContent).toContain('无姓名'));
      const list = c.document.querySelector<HTMLElement>('[role="group"][aria-label="任职人员"]')!;
      const heading = list.previousElementSibling as HTMLElement;
      const add = heading.querySelector<HTMLButtonElement>('button')!;
      expect(heading.firstElementChild?.textContent).toBe('任职人员');
      expect(heading.style.justifyContent).toBe('space-between');
      expect(add.textContent).toBe('添加人员');
      expect(add.style.height).toBe('28px');
      expect(add.style.paddingInline).toBe('8px');
      expect(add.style.gap).toBe('4px');
      expect(list.textContent).not.toContain('移除此任职');
      expect(c.document.body.textContent).not.toContain('添加任职人员');
      const checkPerson = (personCid: string, name: string) => {
        const remove = list.querySelector<HTMLButtonElement>('[aria-label="移除 ' + personCid + '"]')!;
        const icon = remove.querySelector('svg')!;
        expect([icon.getAttribute('width'), icon.getAttribute('height'), icon.getAttribute('stroke-width')]).toEqual(['13', '13', '1']);
        expect(Array.from(icon.querySelectorAll('path'), path => path.getAttribute('d'))).toEqual(['M3 6.5h7', 'M3 6.5h7']);
        const row = remove.parentElement!.parentElement!;
        const [nameCell, cidCell, scanCell] = Array.from(row.children) as HTMLElement[];
        expect(nameCell.textContent).toBe(name + '｜');
        expect(cidCell.style.textAlign).toBe('center');
        expect(cidCell.querySelector('[data-identity-cid]')?.textContent).toBe(personCid);
        expect(scanCell.style.justifySelf).toBe('end');
        expect(scanCell.firstElementChild?.textContent).toBe('｜');
        expect(scanCell.querySelector('button')?.getAttribute('aria-label')).toBe('替换任职人员 ' + personCid);
        return remove;
      };
      const remove = checkPerson(regPerson(1), '无姓名');
      expect(add.disabled).toBe(true);
      await c.act(() => remove.click());
      expect(add.disabled).toBe(false);
      const reviewButton = [...c.document.querySelectorAll('button')].find(button => button.textContent === '审阅任免')!;
      const startIdentification = async () => {
        finishIdentification = undefined;
        await c.click('添加人员');
        await c.click('模拟账户扫码');
        await c.wait(() => expect(finishIdentification).toBeDefined());
        expect(reviewButton.disabled).toBe(true);
        return finishIdentification!;
      };
      const cancelled = await startIdentification();
      await c.click('取消本次识别');
      await c.act(() => cancelled(true));
      expect(list.querySelector('[data-identity-cid]')).toBeNull();
      const rejected = await startIdentification();
      await c.act(() => rejected(false));
      await c.wait(() => expect(c.document.body.textContent).toContain('钱包没有有效的人员 CID 绑定'));
      expect(reviewButton.disabled).toBe(true);
      const succeed = await startIdentification();
      await c.act(() => reviewButton.click());
      expect(fetcher.mock.calls.every(([, init]) => init?.method !== 'POST')).toBe(true);
      await c.act(() => succeed(true));
      await c.wait(() => checkPerson(regPerson(2), '扫码示例人员姓名'));
      expect(add.disabled).toBe(true);
      expect(reviewButton.disabled).toBe(false);
      expect(signChain).not.toHaveBeenCalled();
      await c.click('审阅任免');
      await select('签署岗位和人员', '联邦注册局专员');
      await c.click('扫码签署并保存');
      await c.wait(() => expect(c.document.body.textContent).toContain('待继续签署'));
      expect(approvals).toHaveLength(1);
      expect(assertion).not.toHaveBeenCalled();
      await c.click('返回列表');
      await c.click('更换系统管理员');
      await c.click('继续签署');
      await c.click('审阅任免');
      await select('签署岗位和人员', '系统管理员');
      await c.click('扫码签署并保存');
      await c.wait(() => expect(approvals).toHaveLength(2));
      await c.click('继续签署');
      await c.click('审阅任免');
      await c.click('签名提交任职');
      await c.wait(() => expect(c.document.body.textContent).toContain('已生效'));
      expect(c.document.body.textContent).toContain('0xtest');
      expect(assertion).toHaveBeenCalledTimes(1);
      expect(signChain.mock.calls.map(([id]) => id)).toEqual(['commissioner-request', 'administrator-request', 'transaction-request']);
    } finally { await c.dispose(); }
  }, 15_000);
});


describe('机构直接登记请求', () => {
  it('按名称字段查重，并按钱包查询任职 CID 和姓名', async () => {
    const { checkFullName, lookupRegistrationPerson } = await import('../frontend/orgs');
    const cid = regPerson(1);
    const auth = { accessToken: 'fixture-session' } as never;
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (input) => {
      const url = new URL(String(input), 'https://registry.test');
      const data = url.pathname.endsWith('/person')
        ? { cidNumber: cid, familyName: '李', givenName: '明' }
        : { exists: url.searchParams.get('field') === 'fullNameEn' };
      return new Response(JSON.stringify({ code: 0, data }));
    });
    try {
      await expect(checkFullName(auth, '示例', 'G', '贵阳市', 'fullNameZh')).resolves.toEqual({ exists: false });
      await expect(checkFullName(auth, 'Example', 'S', undefined, 'fullNameEn')).resolves.toEqual({ exists: true });
      const wallet = regAccount(8);
      await expect(lookupRegistrationPerson(auth, {
        wallet, administrator: true, institution: 'CGOV', provinceName: '贵州省', cityName: '贵阳市',
      }, new AbortController().signal)).resolves.toEqual({ cidNumber: cid, familyName: '李', givenName: '明' });
      const request = new URL(String(fetcher.mock.calls[2][0]), 'https://registry.test');
      expect(request.searchParams.get('wallet')).toBe(wallet);
      expect(request.searchParams.get('administrator')).toBe('true');
      expect(request.searchParams.get('institution')).toBe('CGOV');
    } finally {
      fetcher.mockRestore();
    }
  });

  it('新增机构弹窗显示真实提交入口和所在地标签', () => {
    const form = readFileSync(join(process.cwd(), 'orgs.tsx'), 'utf8');
    expect(form).toContain('确认登记');
    expect(form).toContain('label="所在省"');
    expect(form).toContain('label="所在市"');
    expect(form).not.toMatch(/创建入口已关闭|机构创建业务模块尚未接入/);
  });

  it('公权、教育和私权请求提交完整代表人资料且各验证一次 Passkey', async () => {
    const { createInstitution: gov } = await import('../frontend/orgs');
    const { createEducationInstitution: education } = await import('../frontend/orgs');
    const { createPrivateInstitution: privateInstitution } = await import('../frontend/orgs');
    const { passkeyClient } = await import('../../../node/frontend/on/auth');
    const assertion = vi.spyOn(passkeyClient, 'assert').mockResolvedValue('fixture-enrollment-passkey');
    const auth = { accessToken: 'fixture-session' } as never;
    const representative = regPerson(8);
    const input = {
      subjectProperty: 'G', provinceName: '贵州省', cityName: '贵阳市', institution: 'CGOV',
      representativeWallet: regAccount(8), representativePersonCid: representative,
      representativeApprovalResponse: 'fixture-representative-approval',
      initialSystemAdministrators: [regPerson(1), regPerson(2)],
      initialAccountAdministrators: [regPerson(3), regPerson(4), regPerson(5)],
    };
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async () =>
      new Response(JSON.stringify({ code: 0, data: {
        requestId: 'registry-create', cidNumber: 'fixture-cid', institutionCreateSignRequest: 'fixture-qr',
      } })),
    );
    try {
      for (const run of [() => gov(auth, input), () => education(auth, input),
        () => privateInstitution(auth, 'company', input)]) {
        await expect(run()).resolves.toMatchObject({ requestId: 'registry-create' });
      }
      expect(assertion).toHaveBeenCalledTimes(3);
      expect(fetcher).toHaveBeenCalledTimes(3);
      for (const [, init] of fetcher.mock.calls) {
        const body = JSON.parse(String(init?.body));
        expect(body.representativeApprovalResponse).toBe('fixture-representative-approval');
        expect(body).toMatchObject({
          provinceName: '贵州省', cityName: '贵阳市',
          representativeWallet: regAccount(8),
          representativePersonCid: representative,
        });
        expect(body).not.toHaveProperty('registrarCidNumber');
        expect(new Headers(init?.headers).get(PASSKEY_ASSERTION_HEADER)).toBe('fixture-enrollment-passkey');
      }
    } finally {
      assertion.mockRestore();
      fetcher.mockRestore();
    }
  });
});
