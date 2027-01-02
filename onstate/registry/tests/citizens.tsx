import '@citizenchain/onstate-platform/testing';
import { describe, expect, it, onTestFinished, vi } from 'vitest';
import { SECURITY_GRANT_HEADER, PASSKEY_ASSERTION_HEADER, passkeySubmitHeaders, securityGrantSubmitHeaders, commitAdminAction, rustConst } from '@citizenchain/onstate-platform/testing';

// 验证公民办理API请求及签名准备的认证边界。 / Verify the authentication boundary for citizens to handle API requests and signature preparation.


describe('实际业务认证', () => {
const auth = { accessToken: 'test-session', accountId: '0x' + '11'.repeat(32) } as never;
it.each([
  ['/api/onstate/registry/citizens/example/onchain/prepare', '/api/onstate/registry/citizens/example/onchain/complete'],
  ['/api/onstate/registry/institutions/example/names/prepare', '/api/onstate/registry/institutions/example/names/prepare'],
])('详情保存经统一扫码一次收用户回签，再由经办人提交 %s', async (prepare, complete) => {
  const { saveRegistrationDetails } = await import('../frontend/regions');
  const signer = '0x' + '22'.repeat(32);
  const draft = { signer: 'public-cc58-fixture', area: 'GD001', federal: false };
  const expiresAt = Math.floor(Date.now() / 1000) + 240;
  const registrarCidNumber = 'GD001-CREGB-537639153-2026';
  const sign = vi.fn()
    .mockResolvedValueOnce({ accountId: signer, signature: 'holder', response: 'wallet-qr' })
    .mockResolvedValueOnce({ accountId: 'officer', signature: 'officer-signature' });
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async () => {
    const index = fetcher.mock.calls.length;
    return new Response(JSON.stringify({ code: 0, data: index < 3
      ? { requestId: 'detail-save', signRequest: index === 1 ? 'user-request' : 'officer-request',
          accountId: index === 1 ? signer : 'officer', expiresAt, registrarCidNumber }
      : { txHash: 'finalized' } }));
  });
  try {
    await expect(saveRegistrationDetails(auth, prepare, complete, draft, sign)).resolves.toBe(registrarCidNumber);
    expect(sign.mock.calls).toEqual([
      ['detail-save', 'user-request', { expectedAccountId: signer, captureResponse: true, expiresAt, title: '资料变更签名', qrHint: '请使用本次选定的绑定钱包扫码签名' }],
      ['detail-save', 'officer-request', { expectedAccountId: 'officer', expiresAt }],
    ]);
    expect(fetcher.mock.calls.map(([path]) => String(path))).toEqual([
      prepare, complete, expect.stringContaining('/chain/submit'),
    ]);
    expect(fetcher.mock.calls.map(([, init]) => JSON.parse(String(init?.body)))).toEqual([
      draft, { signResponse: 'wallet-qr' },
      { requestId: 'detail-save', accountId: 'officer', signature: 'officer-signature' },
    ]);
    expect(new Headers(fetcher.mock.calls[0][1]?.headers).has(PASSKEY_ASSERTION_HEADER)).toBe(true);
    expect(new Headers(fetcher.mock.calls[1][1]?.headers).has(PASSKEY_ASSERTION_HEADER)).toBe(false);
  } finally { fetcher.mockRestore(); }
});

it('资料保存扫码取消或回执缺失时不准备经办交易', async () => {
  const { saveRegistrationDetails } = await import('../frontend/regions');
  const sign = vi.fn().mockRejectedValueOnce(new Error('已取消扫码签名'))
    .mockResolvedValueOnce({ accountId: 'bound', signature: 'incomplete' });
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async () =>
    new Response(JSON.stringify({ code: 0, data: { requestId: 'detail-save', signRequest: 'qr' } })));
  const draft = { signer: 'bound', area: 'GD001', federal: true };
  try {
    await expect(saveRegistrationDetails(auth, '/prepare', '/complete', draft, sign)).rejects.toThrow('已取消扫码签名');
    await expect(saveRegistrationDetails(auth, '/prepare', '/complete', draft, sign)).rejects.toThrow('未收到钱包签名');
    expect(fetcher.mock.calls.map(([path]) => path)).toEqual(['/prepare', '/prepare']);
  } finally { fetcher.mockRestore(); }
});

it('相同省份查询共用请求，取消一方仍可返回另一方的城市列表', async () => {
    const { listCidCities } = await import('../frontend/regions');
    let respond!: (response: Response) => void;
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(() => new Promise(resolve => { respond = resolve; }));
    try {
      const first = new AbortController();
      const second = new AbortController();
      const canceled = listCidCities(auth, '河南省', first.signal);
      const remaining = listCidCities(auth, '河南省', second.signal);
      const rejected = expect(canceled).rejects.toMatchObject({ name: 'AbortError' });
      first.abort();
      await rejected;
      expect(fetcher).toHaveBeenCalledTimes(1);
      expect(fetcher.mock.calls[0][1]?.signal?.aborted).toBe(false);
      const cities = [{ cityCode: '018', cityName: '卫滨市' }];
      respond(new Response(JSON.stringify({ code: 0, data: cities })));
      await expect(remaining).resolves.toEqual(cities);

      const last = new AbortController();
      const pending = listCidCities(auth, '河南省', last.signal);
      const closed = expect(pending).rejects.toMatchObject({ name: 'AbortError' });
      last.abort();
      await closed;
      expect(fetcher.mock.calls[1][1]?.signal?.aborted).toBe(true);
    } finally { fetcher.mockRestore(); }
  });
  it('钱包绑定查询保留取消和超时类型、服务端追踪号与授权状态', async () => {
    const { fetchFinalizedCitizenBinding } = await import('../frontend/citizens');
    const deadline = new AbortController();
    const timer = vi.spyOn(AbortSignal, 'timeout').mockReturnValue(deadline.signal);
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation((_path, init) => new Promise((_, reject) => {
      const signal = init!.signal!;
      signal.addEventListener('abort', () => reject(signal.reason), { once: true });
    }));
    try {
      const navigation = new AbortController();
      const cancel = expect(fetchFinalizedCitizenBinding(auth, 'citizen', navigation.signal)).rejects.toMatchObject({ name: 'AbortError' });
      navigation.abort();
      await cancel;
      const timeout = expect(fetchFinalizedCitizenBinding(auth, 'citizen')).rejects.toMatchObject({ name: 'RequestTimeoutError' });
      deadline.abort(new DOMException('expired', 'TimeoutError'));
      await timeout;
      timer.mockRestore();
      fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 1502, errorCode: 'ONSTATE_REGISTRY_READ_TIMEOUT', traceId: 'fixture-trace' }), { status: 504 }));
      await expect(fetchFinalizedCitizenBinding(auth, 'citizen')).rejects.toMatchObject({ status: 504, traceId: 'fixture-trace' });
      fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 1002 }), { status: 401 }));
      await expect(fetchFinalizedCitizenBinding(auth, 'citizen')).rejects.toMatchObject({ name: 'AuthExpiredError', status: 401 });
      expect(fetcher.mock.calls.every(([, init]) => (init?.method ?? 'GET') === 'GET')).toBe(true);
    } finally { timer.mockRestore(); fetcher.mockRestore(); }
  });
it('公民编辑和资料上传删除均携带一次性断言', async () => {
    const api = await import('../frontend/citizens');
    const { assertPasskey } = await import('@citizenchain/onstate-platform/authentication/passkeyClient');
    const fetcher = vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response(JSON.stringify({ code: 0, data: {} })));
    try {
      for (const operation of [
        () => api.editCitizen(auth, 'citizen', {} as never),
        () => api.uploadCitizenDocument(auth, 'citizen', new File(['file'], 'sample.bin'), '其他材料'),
        () => api.deleteCitizenDocument(auth, 'citizen', 1),
      ]) {
        vi.mocked(assertPasskey).mockClear();
        fetcher.mockClear();
        fetcher.mockResolvedValue(new Response(JSON.stringify({ code: 0, data: {} })));
        await operation();
        expect(assertPasskey).toHaveBeenCalledTimes(1);
        const headers = new Headers(fetcher.mock.calls[0][1]?.headers);
        expect(headers.get('authorization')).toBe('Bearer test-session');
        expect(headers.get(PASSKEY_ASSERTION_HEADER)).toBe('fake-passkey-assertion');
      }
    } finally { fetcher.mockRestore(); }
  });
  it('公民照片上传使用注册局的资料类型字段', async () => {
    const { uploadCitizenDocument } = await import('../frontend/citizens');
    const photo = new File(['fixture'], 'photo.jpg', { type: 'image/jpeg' });
    const fetcher = vi.spyOn(globalThis, 'fetch')
      .mockResolvedValue(new Response(JSON.stringify({ code: 0, data: {} })));
    try {
      await uploadCitizenDocument(auth, 'citizen', photo, '护照相片');
      expect(fetcher).toHaveBeenCalledTimes(1);
      const body = fetcher.mock.calls[0][1]?.body as FormData;
      expect(body.get('file')).toEqual(photo);
      expect(body.get('document_type')).toBe('护照相片');
      expect(body.has('documentType')).toBe(false);
    } finally { fetcher.mockRestore(); }
  });
});
describe('实际业务认证', () => {
const auth = { accessToken: 'test-session', accountId: '0x' + '11'.repeat(32) } as never;
it('公民编辑保留原URL、JSON字段及一次认证，取消时不发送写请求', async () => {
    const { editCitizen } = await import('../frontend/citizens');
    const { assertPasskey } = await import('@citizenchain/onstate-platform/authentication/passkeyClient');
    const fetcher = vi.spyOn(globalThis, 'fetch');
    const payload = { familyName: '测', givenName: '试', cityCode: '001' } as never;
    try {
      vi.mocked(assertPasskey).mockClear();
      fetcher.mockResolvedValue(new Response(JSON.stringify({ code: 0, data: {} })));
      await editCitizen(auth, 'citizen', payload);
      expect(assertPasskey).toHaveBeenCalledTimes(1);
      expect(fetcher).toHaveBeenCalledTimes(1);
      expect(fetcher.mock.calls[0][0]).toBe('/api/onstate/registry/citizens/citizen/edit');
      expect(fetcher.mock.calls[0][1]?.method).toBe('POST');
      expect(JSON.parse(String(fetcher.mock.calls[0][1]?.body))).toEqual(payload);
      expect(new Headers(fetcher.mock.calls[0][1]?.headers).get('content-type')).toBe('application/json');
      fetcher.mockClear();
      vi.mocked(assertPasskey).mockRejectedValueOnce(new Error('cancelled'));
      await expect(editCitizen(auth, 'citizen', payload)).rejects.toThrow('cancelled');
      expect(fetcher).not.toHaveBeenCalled();
    } finally { fetcher.mockRestore(); }
  });
});


// 真实页面与AntD交互；只替换设备扫码/签名边界，业务请求使用原API。 / The real page interacts with AntD; only replace the device scanning/signature boundary, and the business request uses the original API.
describe('公民身份行、绑定钱包与不可逆升级', () => {
  const browserTest = process.env.ONSTATE_TEST_DOM ? it : it.skip;
  type Level = 'none' | 'real_name' | 'voting' | 'candidate';
  const account = (byte: string) => '0x' + byte.repeat(32);
  async function mount(options: {
    identity?: Level; failedBinding?: boolean; inactiveBinding?: boolean;
    initialFailure?: boolean; delayedFirst?: boolean; stableWallet?: boolean; missingBackups?: boolean;
    canWrite?: boolean; listView?: boolean; underAge?: boolean; rejectAdmin?: boolean; conflictAt?: 'prepare' | 'complete';
    supportsRealName?: boolean; cidNumber?: string; documentTypes?: string[]; chainOnly?: boolean;
    registrationTarget?: string;
    listResponse?: (cursor: string | null, cid: string | null) => unknown;
  } = {}) {
    let disposal: Promise<void> | undefined;
    let cleanup = async () => {};
    // finally 和超时钩子共享同一次清理，下一用例等该清理结束。
    const dispose = () => disposal ??= Promise.resolve().then(() => cleanup());
    const assertOpen = () => {
      if (disposal) throw new Error('公民浏览器夹具已销毁');
    };
    onTestFinished(dispose);
    vi.resetModules();
    const { createRequire } = await import('node:module');
    const { JSDOM } = createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
    assertOpen();
    const dom = new JSDOM('<div id="root"></div>', { url: 'https://onstate.example.invalid/', pretendToBeVisual: true });
    const document: Document = dom.window.document;
    const window: Window & typeof globalThis = dom.window;
    let unmount: (() => Promise<void>) | undefined;
    let restoreFetch: (() => void) | undefined;
    cleanup = async () => {
      try { await unmount?.(); }
      finally {
        restoreFetch?.();
        for (const path of [
          '@citizenchain/protocol', '@citizenchain/onstate-platform/authentication/passkeyClient',
          '@citizenchain/onstate-platform/qr/useChainSign', '@citizenchain/onstate-platform/controls/notice',
          '@citizenchain/onstate-platform/authentication/useAuth', '../frontend/citizens',
          '@citizenchain/onstate-platform/qr/CitizenSignatureModal',
        ]) vi.doUnmock(path);
        vi.unstubAllGlobals();
        dom.window.close();
        vi.resetModules();
      }
    };
    const computed = dom.window.getComputedStyle.bind(dom.window);
    // jsdom不计算伪元素尺寸，本组验证DOM结构、状态和真实交互，不伪造视觉测量。 / Jsdom does not calculate the size of pseudo-elements. This group verifies the structure, state and real interaction of DOM, and does not forge visual measurements.
    dom.window.getComputedStyle = (element: Element) => computed(element);
    dom.window.matchMedia = () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} });
    for (const name of ['window', 'document', 'navigator', 'HTMLElement', 'HTMLBodyElement', 'Element', 'ShadowRoot', 'SVGElement', 'getComputedStyle','Node','MutationObserver','requestAnimationFrame','cancelAnimationFrame']) vi.stubGlobal(name, dom.window[name]);
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    const React = await import('react');
    assertOpen();
    const act = async (action: () => unknown) => {
      assertOpen();
      await React.act(async () => { await action(); });
      assertOpen();
    };
    const camera: { detect?: (raw: string) => unknown } = {};
    vi.doMock('@citizenchain/protocol', async original => ({
      ...await original<typeof import('@citizenchain/protocol')>(),
      ScannerView: ({ onRawValue }: { onRawValue: (raw: string) => unknown }) => {
        camera.detect = onRawValue;
        return null;
      },
    }));
    const assertion = vi.fn(async () => 'fixture-assertion');
    const adminSign = vi.fn(async (_requestId?: string, _qr?: string) => {
      if (options.rejectAdmin) throw new Error('fixture-admin-cancelled');
      return { accountId: account('44'), signature: 'fixture-admin-signature', response: 'fixture-holder-response' };
    });
    const walletSign = vi.fn(async () => ({ accountId: account('55'), signature: 'fixture-wallet-signature' }));
    let actual: Level = options.identity ?? 'none';
    let realName = actual === 'real_name';
    let preparedLevel: Exclude<Level, 'none'> | undefined;
    const wallets = [account('22'), account('66'), account('77')];
    let rebind: { slot: number; newAccountId: string } | null = null;
    let rebound = false;
    let moved = false;
    const submit = vi.fn(async (): Promise<{ txHash: string; blockNumber?: number }> => {
      if (preparedLevel === 'real_name') realName = true;
      else if (preparedLevel) actual = preparedLevel;
      if (rebind) { wallets[rebind.slot] = rebind.newAccountId; rebound = true; }
      moved = !!options.registrationTarget && options.registrationTarget !== 'fixture-registry';
      return { txHash: 'fixture-transaction', ...(moved ? { blockNumber: 18 } : {}) };
    });
    const error = vi.fn();
    vi.doMock('@citizenchain/onstate-platform/authentication/passkeyClient', async original => {
      const actual = await original<typeof import('@citizenchain/onstate-platform/authentication/passkeyClient')>();
      actual.passkeyClient.assert = assertion;
      return { ...actual, assertPasskey: assertion };
    });
    vi.doMock('@citizenchain/onstate-platform/qr/useChainSign', async original => ({
      ...await original<typeof import('@citizenchain/onstate-platform/qr/useChainSign')>(),
      useChainSign: (title: string) => ({ signChain: title.startsWith('请新钱包') ? walletSign : adminSign, chainSignModal: null }),
      submitChainSign: submit,
      CitizenSignatureModal: (props: { open: boolean; onDetected: (value: string) => void; onCancel: () => void }) => props.open ? React.createElement('div', null,
        React.createElement('button', { onClick: () => props.onDetected('fixture-citizen-response') }, '模拟公民回签'),
        React.createElement('button', { onClick: props.onCancel }, '取消公民授权')) : null,
    }));
    vi.doMock('@citizenchain/onstate-platform/controls/notice', async original => ({
      ...await original<Record<string, unknown>>(),
      notice: { success: vi.fn(), warning: vi.fn(), error },
    }));
    let reads = 0;
    let initialFailure = options.initialFailure;
    let release!: (level: Level) => void;
    const response = (data: unknown) => new Response(JSON.stringify({ code: 0, data }));
    const binding = (cid: string, level: Level) => ({ cidNumber: cid, cidStatus: 'ACTIVE',
      bindingActive: !(reads > 1 && options.inactiveBinding), accountId: rebound ? wallets[0] : reads === 1 || options.stableWallet ? account('22') : account('33'),
      backups: options.missingBackups ? null : [wallets[1], wallets[2]],
      supportsRealName: options.supportsRealName, chainNowSeconds: 1800000000,
      registrarCidNumber: options.chainOnly ? 'SELF' : 'fixture-registry',
      profile: options.registrationTarget ? {
        provinceCode: 'GZ', provinceName: '贵州省', cityCode: '018', cityName: '初始市',
      } : undefined,
      realNameIdentity: realName || level === 'real_name', votingIdentity: level === 'voting' || level === 'candidate',
      candidateIdentity: level === 'candidate',
      finalizedBlockNumber: reads, finalizedBlockHash: 'fixture-block', genesisHash: 'fixture-genesis' });
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (url, init) => {
      const path = String(url);
      if (options.listView && path.startsWith('/api/onstate/registry/citizens?')) {
        if (options.listResponse) {
          const params = new URL(path, 'https://test.invalid').searchParams;
          return response(await options.listResponse(params.get('cursor'), params.get('cidNumber')));
        }
        if (moved) {
          expect(new URL(path, 'https://test.invalid').searchParams.get('minFinalizedBlock')).toBe('18');
          return response({ items: [], registrars: {}, chainLookup: null, chainUnavailable: false });
        }
        if (options.chainOnly) {
          const cid = new URL(path, 'https://test.invalid').searchParams.get('cidNumber');
          return response({
            items: cid ? [{ id: null, cidNumber: cid }] : [], registrars: {}, chainUnavailable: false,
            chainLookup: cid ? { cidNumber: cid, status: 'ACTIVE', identityLevel: 'ANONYMOUS' } : null,
          });
        }
        return response({ items: [{
          id: 1, cidNumber: options.cidNumber ?? 'GZ018-CTZN1-100000000-2026',
          familyName: '测试', givenName: '档案', voteStatus: 'NORMAL',
        }], registrars: {}, chainLookup: null, chainUnavailable: false });
      }
      if (path.endsWith('/binding')) {
        reads++;
        const cid = decodeURIComponent(path.split('/citizens/')[1].split('/binding')[0]);
        if (options.delayedFirst && reads === 1) return new Promise<Response>(resolve => { release = level => resolve(response(binding(cid, level))); });
        if (initialFailure || reads > 1 && options.failedBinding) { initialFailure = false; return new Response('unavailable', { status: 503 }); }
        return response(binding(cid, actual));
      }
      if (path.endsWith('/documents')) return response((options.documentTypes ?? []).map((documentType, id) => ({
        id, documentType, fileName: documentType + '.jpg', fileSize: 2, uploadedAt: '2026-12-10',
      })));
      if (options.registrationTarget && path.endsWith('/cid/meta')) {
        return response({ allProvinces: [{ provinceCode: 'GZ', provinceName: '贵州省' }], provinces: [] });
      }
      if (options.registrationTarget && path.includes('/cid/china/cities')) {
        return response([{ cityCode: '018', cityName: '初始市' }, { cityCode: '019', cityName: '新居住市' }]);
      }
      if (options.registrationTarget && (path.endsWith('/onchain/prepare') || path.endsWith('/onchain/complete'))) {
        const complete = path.endsWith('/complete');
        return response({
          requestId: 'registration-edit', signRequest: complete ? 'officer-qr' : 'holder-qr',
          accountId: complete ? account('44') : account('22'),
          expiresAt: Math.floor(Date.now() / 1000) + 120, registrarCidNumber: options.registrationTarget,
        });
      }
      if (options.registrationTarget && path.includes('/cid/china/towns')) return response([]);
      if (path.endsWith('/onchain/prepare')) {
        const body = JSON.parse(String(init?.body)); preparedLevel = body.identityLevel;
        if (options.conflictAt === 'prepare') { actual = 'candidate'; return new Response(JSON.stringify({ code: 1005, message: '已是竞选身份，不能再次更换或签名' }), { status: 409 }); }
        return response({ ...body, signRequest: 'fixture-citizen-request', actionLabelZh: '公民授权' });
      }
      if (path.endsWith('/onchain/complete')) {
        if (options.conflictAt === 'complete') { actual = 'candidate'; return new Response(JSON.stringify({ code: 1005, message: '已是竞选身份，不能再次更换或签名' }), { status: 409 }); }
        return response({ requestId: 'fixture-admin-request', identitySignRequest: 'fixture-admin-code' });
      }
      if (path.endsWith('/rebind/prepare')) {
        rebind = JSON.parse(String(init?.body));
        return response({ requestId: 'fixture-rebind-request', walletSignRequest: 'fixture-new-wallet-code' });
      }
      if (path.endsWith('/rebind/submit')) return response({ requestId: 'fixture-rebind-admin', signRequest: 'fixture-rebind-admin-code' });
      throw new Error('unexpected request: ' + path);
    });
    const auth = { setupRequired: false, accessToken: 'fixture-session', accountId: account('44'), institutionCidNumber: 'fixture-registry', institutionCode: 'FRG' };
    const citizen = { id: 1, cidNumber: options.cidNumber ?? 'fixture-citizen', accountId: account('22'), citizenBirthDate: options.underAge ? '2015-01-01' : '1990-01-01', citizenStatus: 'NORMAL', identityStatus: 'NORMAL', votingEligible: !options.registrationTarget };
    restoreFetch = () => fetcher.mockRestore();
    const onUpdated = vi.fn();
    const onBack = vi.fn();
    const { createRoot } = await import('react-dom/client');
    assertOpen();
    const role = 'FEDERAL_REGISTRY_COMMISSIONER';
    const listAuth = { ...auth, roleCodes: [role], scopeProvinceNames: [],
      occupyRoles: [{ code: role, province: '' }] };
    if (options.listView) vi.doMock('@citizenchain/onstate-platform/authentication/useAuth', async original => {
      const actual = await original<typeof import('../../../node/frontend/on/auth')>();
      actual.passkeyClient.assert = assertion;
      return { ...actual, useAuth: () => ({ auth: listAuth, capabilities: { canBusinessWrite: options.canWrite !== false } }) };
    });
    const { CitizenDetailPage, CitizensView } = await import('../frontend/citizens');
    assertOpen();
    const root = createRoot(document.getElementById('root')!);
    unmount = async () => { await React.act(async () => root.unmount()); };
    const render = (cid = citizen.cidNumber) => act(() => root.render(
      options.listView ? React.createElement(CitizensView) : React.createElement(CitizenDetailPage, {
        auth: auth as never, citizen: { ...citizen, cidNumber: cid } as never,
        canWrite: options.canWrite !== false, onBack, onUpdated,
      }),
    ));
    const flush = () => act(() => {});
    await render(); await flush();
    const row = (label: string, index = 0) => [...document.querySelectorAll('.ant-descriptions-item-label')].filter(node => node.textContent === label)[index]!.closest('tr')!;
    const button = (text: string, label?: string, index = 0) => [...(label ? row(label, index) : document).querySelectorAll('button')].find(node => node.textContent?.replace(/\s/g, '') === text) as HTMLButtonElement | undefined;
    const click = async (text: string, label?: string, index = 0) => { expect(button(text, label, index), text).toBeTruthy(); await act(async () => button(text, label, index)!.click()); await flush(); };
    const signIdentity = async (slot: 0 | 1 | 2 = 0) => {
      await click('签名', '身份上链');
      const option = document.querySelectorAll<HTMLButtonElement>('[role="dialog"] .ant-modal-body button')[slot];
      if (option) {
        await act(async () => option.click());
        await flush();
      }
    };
    const enterAddress = async (value: string) => {
      const input = document.querySelector<HTMLInputElement>('#citizen-rebind-address')!;
      await act(async () => {
        Object.getOwnPropertyDescriptor(dom.window.HTMLInputElement.prototype, 'value')!.set!.call(input, value);
        input.dispatchEvent(new dom.window.Event('input', { bubbles: true }));
      });
      await flush();
    };
    const openSelect = async () => {
      await act(async () => row('身份上链').querySelector('.ant-select-selector')!.dispatchEvent(new dom.window.MouseEvent('mousedown', { bubbles: true })));
      await flush();
    };
    const choose = async (text: '投票身份' | '竞选身份' | '实名认证') => {
      await openSelect();
      const option = document.querySelector(`.ant-select-dropdown:not(.ant-select-dropdown-hidden) .ant-select-item-option[title="${text}"]`) as HTMLElement;
      expect(option).toBeTruthy(); expect(option.className).not.toContain('ant-select-item-option-disabled');
      await act(async () => option.click()); await flush();
    };
    const input = () => row('身份上链').querySelector('input') as HTMLInputElement;
    const writes = () => fetcher.mock.calls.filter(([, init]) => init?.method === 'POST');
    const action = () => row('身份上链').querySelector('button') as HTMLButtonElement;
    return { document, window, act, assertion, adminSign, walletSign, submit, fetcher, error, button, click, enterAddress, row, input, action, writes, choose, signIdentity, openSelect, flush, render, onUpdated, onBack,
      openAccountScanner: async () => {
        const scan = document.querySelector<HTMLButtonElement>('button[aria-label="扫描账户码"]')!;
        await act(async () => scan.click());
        await flush();
      },
      scanAccount: async (raw: string) => {
        expect(camera.detect).toBeTypeOf('function');
        await act(async () => { await camera.detect!(raw); });
        await flush();
      },
      setIdentity: (level: Level) => { actual = level; },
      changeSecondBackup: (signer: string) => { wallets[2] = signer; }, release: (level: Level) => release(level),
      dispose };
  }

  for (const [cid, crossesRegistry] of [
    ['CN220-CTZN2-198805200-2026', false],
    ['CN220-NATP1-100000001-2026', true],
  ] as const) {
    browserTest(`详情保存最终确认后才${crossesRegistry ? '返回迁出局列表' : '刷新公民资料'}`, async () => {
      const c = await mount({
        cidNumber: cid, identity: 'real_name', stableWallet: true,
        registrationTarget: crossesRegistry ? 'GZ019-CREG0-000000001-2026' : 'fixture-registry',
      });
      try {
        let finish!: () => void;
        c.submit.mockImplementationOnce(() => new Promise(resolve => {
          finish = () => resolve({ txHash: 'finalized' });
        }));
        await c.click('编辑资料');
        const label = crossesRegistry ? '所属注册局' : '居住市';
        const field = [...c.document.querySelectorAll('.ant-form-item')]
          .find(item => item.querySelector('label')?.textContent === label)!;
        await c.act(() => field.querySelector('.ant-select-selector')!.dispatchEvent(
          new c.window.MouseEvent('mousedown', { bubbles: true }),
        ));
        const choice = crossesRegistry ? '属地市注册局' : '新居住市';
        const option = c.document.querySelector<HTMLElement>(
          `.ant-select-dropdown:not(.ant-select-dropdown-hidden) .ant-select-item-option[title="${choice}"]`,
        );
        expect(option).toBeTruthy();
        await c.act(() => option!.click());
        const reads = () => c.fetcher.mock.calls.filter(([path]) => String(path).endsWith('/binding')).length;
        const initial = reads();
        await c.click('保存');
        expect(c.adminSign.mock.calls.map(([, qr]) => qr)).toEqual(['holder-qr', 'officer-qr']);
        expect(c.submit).toHaveBeenCalledTimes(1);
        expect(c.onBack).not.toHaveBeenCalled();
        expect(reads()).toBe(initial);
        await c.act(() => finish());
        await c.flush();
        expect(c.onBack).toHaveBeenCalledTimes(crossesRegistry ? 1 : 0);
        expect(reads()).toBe(initial + (crossesRegistry ? 0 : 1));
      } finally { await c.dispose(); }
    });
  }

  browserTest('居民迁出成功后首次列表请求带最终块高度且旧档案行消失', async () => {
    const cid = 'CN220-NATP1-100000001-2026';
    const c = await mount({ listView: true, cidNumber: cid, identity: 'real_name',
      stableWallet: true, registrationTarget: 'GZ019-CREG0-000000001-2026' });
    try {
      const row = c.document.querySelector<HTMLTableRowElement>('tbody tr[data-row-key]')!;
      expect(row.dataset.rowKey).toBe(cid);
      await c.act(() => row.click());
      await c.flush();
      await c.click('编辑资料');
      const field = [...c.document.querySelectorAll('.ant-form-item')]
        .find(item => item.querySelector('label')?.textContent === '所属注册局')!;
      await c.act(() => field.querySelector('.ant-select-selector')!.dispatchEvent(
        new c.window.MouseEvent('mousedown', { bubbles: true }),
      ));
      const option = c.document.querySelector<HTMLElement>('.ant-select-dropdown:not(.ant-select-dropdown-hidden) .ant-select-item-option[title="属地市注册局"]')!;
      await c.act(() => option.click());
      await c.click('保存');
      await c.flush();
      expect(c.error.mock.calls.map(([error]) => String(error))).toEqual([]);
      const requests = c.fetcher.mock.calls.map(([path]) => String(path))
        .filter(path => path.startsWith('/api/onstate/registry/citizens?'));
      expect(requests).toHaveLength(2);
      expect(requests[1]).toContain('minFinalizedBlock=18');
      expect(c.document.querySelector(`tr[data-row-key="${cid}"]`)).toBeNull();
    } finally { await c.dispose(); }
  });

  browserTest('人员翻页期间补建档案仍沿用原链上游标和CID位置', async () => {
    const ids = ['CN220-CTZN2-198805200-2026', 'CN220-NATP1-100000001-2026', 'GZ018-CTZN1-100000000-2026'];
    const anchors = [null, `42:${ids[0]}`, `41:${ids[1]}`];
    const archived = new Set<string>();
    let delayLastPage = false;
    let releaseLatePage: (() => void) | undefined;
    const c = await mount({ listView: true, listResponse: async (cursor, searchCid) => {
      if (searchCid) {
        return { items: [{ id: 1, cidNumber: searchCid, familyName: '新建', givenName: '档案' }],
          hasMore: false, registrars: {}, chainLookup: null, chainUnavailable: false };
      }
      if (delayLastPage && cursor === anchors[2]) {
        await new Promise<void>(resolve => { releaseLatePage = resolve; });
      }
      const page = anchors.indexOf(cursor);
      expect(page).toBeGreaterThanOrEqual(0);
      const cidNumber = ids[page];
      const row = archived.has(cidNumber) ? { id: page + 1, cidNumber, familyName: '新建', givenName: '档案' } : { id: null, cidNumber };
      return { items: [row], nextCursor: anchors[page + 1] ?? null, hasMore: page < 2,
        registrars: {}, identityLevels: {}, chainLookup: null, chainUnavailable: false };
    } });
    try {
      const current = () => Array.from(c.document.querySelectorAll<HTMLTableRowElement>('tbody tr[data-row-key]'), row => row.dataset.rowKey);
      const visited = [...current()];
      expect(visited).toEqual([ids[0]]);
      archived.add(ids[1]);
      await c.click('下一页');
      expect(current()).toEqual([ids[1]]);
      expect(c.document.body.textContent).toContain('新建档案');
      visited.push(...current());
      await c.click('下一页');
      expect(current()).toEqual([ids[2]]);
      visited.push(...current());
      expect(visited).toEqual(ids);
      await c.click('上一页');
      expect(current()).toEqual([ids[1]]);
      archived.add(ids[0]);
      await c.click('首页');
      expect(current()).toEqual([ids[0]]);
      expect(c.document.body.textContent).toContain('新建档案');
      await c.click('下一页');
      expect(current()).toEqual([ids[1]]);
      const cursors = c.fetcher.mock.calls.map(([path]) => String(path))
        .filter(path => path.startsWith('/api/onstate/registry/citizens?'))
        .map(path => new URL(path, 'https://test.invalid').searchParams.get('cursor'));
      expect(cursors).toEqual([null, anchors[1], anchors[2], anchors[1], null, anchors[1]]);

      // 改查完整 CID 后，旧页即使先发出也不能覆盖现在的查询结果。
      delayLastPage = true;
      await c.click('下一页');
      expect(releaseLatePage).toBeDefined();
      const search = c.document.querySelector('.ant-input-search')!;
      const input = search.querySelector('input')!;
      await c.act(() => {
        Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), 'value')!.set!.call(input, ids[0]);
        input.dispatchEvent(new c.window.Event('input', { bubbles: true }));
      });
      await c.act(() => search.querySelector<HTMLButtonElement>('.ant-input-search-button')!.click());
      await c.flush();
      expect(current()).toEqual([ids[0]]);
      await c.act(() => releaseLatePage?.());
      await c.flush();
      expect(current()).toEqual([ids[0]]);
    } finally {
      releaseLatePage?.();
      await c.dispose();
    }
  });

  browserTest('公民目录显示已有档案，并使用标准卡头、搜索框和新增按钮', async () => {
    const c = await mount({ listView: true });
    try {
      const head = c.document.querySelector<HTMLElement>('.ant-card-head')!;
      expect(head.querySelector('.ant-card-head-title')?.textContent).toBe('公民 / 居民列表');
      expect(head.style.borderLeftWidth).toBe('3px');
      expect(head.style.borderBottomWidth).toBe('1px');
      expect(head.style.fontWeight).toBe('600');
      const search = head.querySelector<HTMLElement>('.ant-input-search')!;
      const input = search.querySelector<HTMLInputElement>('input[aria-label="查询公民或居民"]')!;
      expect(search.style.width).toBe('460px');
      expect(input).toBeTruthy();
      const create = head.querySelector('.ant-card-extra button:has(.anticon-plus)');
      expect(create?.textContent?.replace(/\s/g, '')).toBe('新增');
      expect(c.document.querySelector('tbody')?.textContent).toContain('测试档案');
      expect(c.error).not.toHaveBeenCalled();

      const cid = 'GZ018-CTZN1-100000000-2026';
      const { act } = c;
      const find = async (inputValue: string, expected: string) => {
        const count = c.fetcher.mock.calls.length;
        await act(async () => {
          Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), 'value')!.set!.call(input, inputValue);
          input.dispatchEvent(new c.window.Event('input', { bubbles: true }));
        });
        await act(async () => search.querySelector<HTMLButtonElement>('.ant-input-search-button')!.click());
        await c.flush();
        expect(c.fetcher.mock.calls.length).toBe(count + 1);
        expect(String(c.fetcher.mock.calls.at(-1)?.[0])).toContain('cidNumber=' + expected);
      };
      await find(cid, cid);
      await find(cid.toLowerCase(), cid);
      await find(cid.replaceAll('-', ''), cid);
      await find(cid.replaceAll('-', '').toLowerCase(), cid);
      const resident = cid.replace('CTZN', 'NATP');
      await find(resident.replaceAll('-', '').toLowerCase(), resident);
      await act(async () => search.querySelector<HTMLElement>('.ant-input-clear-icon')!.click());
      await c.flush();
      expect(String(c.fetcher.mock.calls.at(-1)?.[0])).toBe('/api/onstate/registry/citizens?pageSize=10');
    } finally { await c.dispose(); }
  });

  for (const [label, cid] of [
    ['公民', 'CN583-CTZN2-763721825-2026'],
    ['居民', 'CN220-NATP1-100000001-2026'],
  ]) {
    browserTest(label + '档案行可点击进入统一详情', async () => {
      const c = await mount({ listView: true, cidNumber: cid, stableWallet: true });
      try {
        const { act } = c;
        const row = c.document.querySelector<HTMLTableRowElement>('tbody tr[data-row-key]')!;
        expect(row.dataset.rowKey).toBe(cid);
        expect(row.textContent).toContain(label);
        await act(async () => row.click());
        await c.flush();
        expect(c.row('身份CID号').textContent).toContain(cid);
        expect(c.fetcher.mock.calls.some(([url]) => String(url).endsWith('/' + cid + '/binding'))).toBe(true);
        expect(c.writes()).toHaveLength(0);
      } finally { await c.dispose(); }
    });
  }

  for (const [slot, byte] of ['22', '66', '77'].entries()) {
    browserTest(`居民证件照片齐备后可用位置${slot}的钱包实名`, async () => {
      const c = await mount({ supportsRealName: true, cidNumber: 'CN220-NATP1-100000001-2026',
        documentTypes: ['证件照片'], stableWallet: true });
      try {
        expect(c.button('保存并实名')).toBeUndefined();
        await c.choose('实名认证');
        await c.click('签名', '身份上链');
        expect(c.writes()).toHaveLength(0);
        const options = c.document.querySelectorAll<HTMLButtonElement>('[role="dialog"] .ant-modal-body button');
        expect(options).toHaveLength(3);
        const { act } = c;
        await act(async () => options[slot].click());
        await vi.waitFor(() => expect(c.button('模拟公民回签')).toBeTruthy());
        const [, prepared] = c.writes().find(([path]) => String(path).endsWith('/onchain/prepare'))!;
        expect(JSON.parse(String(prepared?.body))).toEqual({
          accountId: account(byte), identityLevel: 'real_name',
        });
        await c.click('模拟公民回签');
        const [, completed] = c.writes().find(([path]) => String(path).endsWith('/onchain/complete'))!;
        expect(JSON.parse(String(completed?.body)).accountId).toBe(account(byte));
        expect(c.submit).toHaveBeenCalledTimes(1);
        await vi.waitFor(() => expect([...c.document.querySelectorAll('.ant-tag')].some(tag => tag.textContent === '实名')).toBe(true));
      } finally { await c.dispose(); }
    });
  }

  for (const [label, cid] of [
    ['公民', 'CN583-CTZN2-763721825-2026'],
    ['居民', 'CN220-NATP1-100000001-2026'],
  ]) browserTest('仅链上' + label + '可用键盘进入统一详情，读取不建档', async () => {
    const c = await mount({ listView: true, chainOnly: true, stableWallet: true, supportsRealName: true, cidNumber: cid });
    try {
      const { act } = c;
      const search = c.document.querySelector<HTMLInputElement>('.ant-input-search input')!;
      await act(async () => {
        Object.getOwnPropertyDescriptor(c.window.HTMLInputElement.prototype, 'value')!.set!.call(search, cid);
        search.dispatchEvent(new c.window.Event('input', { bubbles: true }));
      });
      await act(async () => c.document.querySelector<HTMLButtonElement>('.ant-input-search-button')!.click());
      await c.flush();
      const result = c.document.querySelector<HTMLElement>('tr.ant-table-row')!;
      expect(result.dataset.rowKey).toBe(cid);
      expect(c.document.body.textContent).not.toContain('本局未建档');
      expect(c.button('建立实名档案')).toBeUndefined();
      await act(async () => result.dispatchEvent(new c.window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true })));
      await c.flush();
      expect(c.row('姓名').querySelector('.ant-descriptions-item-content')?.textContent).toBe('');
      expect(c.row('身份CID号').textContent).toContain(cid);
      expect(c.button('编辑资料')?.disabled).toBe(false);
      expect(c.fetcher.mock.calls.some(([url]) => String(url).endsWith(`/${cid}/binding`))).toBe(true);
      expect(c.fetcher.mock.calls.some(([url]) => String(url).endsWith('/documents'))).toBe(false);
      expect(c.assertion).not.toHaveBeenCalled();
      expect(c.writes()).toHaveLength(0);
      await c.choose('实名认证');
      expect(c.action().disabled).toBe(true);
    } finally { await c.dispose(); }
  });

  browserTest('已有竞选身份即锁定，即使没有单独的实名认证记录', async () => {
    const c = await mount({ identity: 'candidate', supportsRealName: true, stableWallet: true,
      documentTypes: ['护照相片', '出生证明'] });
    try {
      expect(c.row('身份上链').textContent).toContain('竞选身份');
      expect(c.row('身份上链').textContent).not.toContain('实名认证');
      expect(c.input().disabled).toBe(true);
      expect(c.action().disabled).toBe(true);
      await c.signIdentity();
      expect(c.writes()).toHaveLength(0);
    } finally { await c.dispose(); }
  });

  browserTest('已实名公民只可选择投票或竞选', async () => {
    const c = await mount({ identity: 'real_name', supportsRealName: true, stableWallet: true });
    try {
      await c.openSelect();
      expect(c.document.querySelector('.ant-select-item-option[title="实名认证"]')).toBeNull();
      expect(c.document.querySelector('.ant-select-item-option[title="投票身份"]')).not.toBeNull();
      expect(c.document.querySelector('.ant-select-item-option[title="竞选身份"]')).not.toBeNull();
    } finally { await c.dispose(); }
  });

  browserTest('未成年人公民缺监护人护照时不能提交实名', async () => {
    const c = await mount({ supportsRealName: true, cidNumber: 'CN220-CTZN1-100000001-2026',
      documentTypes: ['护照相片', '出生证明'], underAge: true });
    try {
      await c.choose('实名认证');
      expect(c.action().disabled).toBe(true);
      expect(c.document.body.textContent).toContain('实名必交：监护人护照');
      expect(c.writes()).toHaveLength(0);
    } finally { await c.dispose(); }
  });

  browserTest('主副账户三行顺序固定，删除两行哈希展示且保留原尺寸和身份入口', async () => {
    const c = await mount();
    try {
      expect(c.row('主账户').nextElementSibling).toBe(c.row('副账户', 0));
      expect(c.row('副账户', 0).nextElementSibling).toBe(c.row('副账户', 1));
      expect(c.row('副账户', 1).nextElementSibling).toBe(c.row('身份上链'));
      const { encodeCc58 } = await import('@citizenchain/onstate-platform/codes/cc58');
      for (const [label, index, byte] of [['主账户', 0, '22'], ['副账户', 0, '66'], ['副账户', 1, '77']] as const) {
        expect(c.row(label, index).textContent).toContain(encodeCc58(account(byte)));
      }
      expect(c.document.body.textContent).not.toContain('档案哈希');
      expect(c.document.body.textContent).not.toContain('链上交易');
      expect(c.document.querySelectorAll('.ant-descriptions table')).toHaveLength(2);
      for (const label of c.document.querySelectorAll<HTMLElement>('.ant-descriptions-item-label')) expect(label.style.width).toBe('120px');
      // 检查布局合同；jsdom不进行像素排版，不将DOM样式断言冒充实屏测量。 / Check the layout contract; jsdom does not carry out pixel typesetting, and does not measure the DOM style assertions to fill the screen.
      expect(c.document.querySelectorAll('.citizen-details .ant-descriptions-row')).toHaveLength(17);
      expect(c.document.body.textContent).not.toContain('绑定版本');
      for (const cell of c.document.querySelectorAll<HTMLElement>('.citizen-details th, .citizen-details td')) {
        expect(cell.style.height).toBe('40px'); expect(cell.style.boxSizing).toBe('border-box');
        expect(cell.style.lineHeight).toBe('20px'); expect(cell.style.padding).toBe('8px 16px');
      }
      const select = c.row('身份上链').querySelector<HTMLElement>('.ant-select')!;
      expect(select.style.height).toBe('20px'); expect(select.style.width).toBe('100px');
      expect(select.className).toContain('ant-select-borderless');
      for (const [label, index] of [['主账户', 0], ['副账户', 0], ['副账户', 1], ['身份上链', 0]] as const) {
        const action = c.row(label, index).querySelector<HTMLButtonElement>('button')!;
        expect(action.style.height).toBe('20px'); expect(action.style.padding).toBe('0px');
        expect(action.style.borderWidth).toBe('0px'); expect(action.querySelector('svg')).toBeNull();
      }
      const address = c.row('主账户').querySelector<HTMLElement>('[title]')!;
      expect(address.title).toBe(address.textContent);
      expect(address.style.whiteSpace).toBe('nowrap'); expect(address.style.textOverflow).toBe('ellipsis');

      expect(c.row('身份上链').textContent).toContain('选择身份');
      expect(c.input().disabled).toBe(false); expect(c.action().disabled).toBe(true); expect(c.action().textContent).toContain('签名');
      expect([...c.document.querySelectorAll('.ant-card-head-title button')].map(node => node.textContent?.replace(/\s/g, ''))).toEqual(['返回', '吊销身份', '编辑资料']);
      expect(c.document.body.textContent).not.toContain('链上身份上链');
      expect(c.document.body.textContent).not.toContain('生成签名二维码');
      expect(c.document.body.textContent).not.toContain('办理岗位');
      expect(c.button('扫描钱包')).toBeUndefined();
      expect(c.fetcher.mock.calls.filter(([url]) => String(url).includes('/operation-roles'))).toHaveLength(0);
      expect(c.writes()).toHaveLength(0);
    } finally { await c.dispose(); }
  }, 15000);
  for (const [slot, label, index, name] of [[0, '主账户', 0, '主账户'], [1, '副账户', 0, '第一个副账户'], [2, '副账户', 1, '第二个副账户']] as const) {
    browserTest(`${name}扫码拒绝错码并回填 CC58，取消时不提交`, async () => {
      const c = await mount({ identity: 'voting' });
      try {
        const replacement = account('55');
        const { encodeCc58 } = await import('@citizenchain/onstate-platform/codes/cc58');
        await c.click('更换', label, index);
        const input = c.document.querySelector<HTMLInputElement>('#citizen-rebind-address')!;
        await c.openAccountScanner();
        await c.scanAccount('wrong-code');
        expect(input.value).toBe('');
        expect(c.button('确认更换')!.disabled).toBe(true);
        await c.scanAccount(JSON.stringify({p:'QR_V1', k:5, b:{n:replacement}}));
        expect(input.value).toBe(encodeCc58(replacement));
        expect(c.button('确认更换')!.disabled).toBe(false);
        const cancel = input.closest('[role="dialog"]')?.querySelector<HTMLButtonElement>('.ant-modal-header button');
        expect(cancel).toBeTruthy();
        await c.click('取消');
        expect(c.writes()).toHaveLength(0);
        expect(c.assertion).not.toHaveBeenCalled();
      } finally { await c.dispose(); }
    }, 15000);
    browserTest(`${name}更换取消不触发认证或写入`, async () => {
      const c = await mount({ identity: 'voting' });
      try {
        await c.click('更换', label, index);
        expect(c.document.body.textContent).toContain(`确认更换${name}`);
        expect(c.document.querySelector('.ant-modal .ant-select')).toBeNull();
        expect(c.button('确认更换')!.disabled).toBe(true);
        const scan = c.document.querySelector<HTMLButtonElement>('button[aria-label="扫描账户码"]')!;
        expect(c.document.querySelector('#citizen-rebind-address')?.nextElementSibling).toBe(scan);
        expect(scan.querySelector('.anticon-scan')).not.toBeNull();
        await c.enterAddress(account('55')); await c.click('取消');
        expect(c.writes()).toHaveLength(0); expect(c.assertion).not.toHaveBeenCalled(); expect(c.walletSign).not.toHaveBeenCalled();
        expect(c.adminSign).not.toHaveBeenCalled(); expect(c.submit).not.toHaveBeenCalled();
      } finally { await c.dispose(); }
    }, 15000);
    browserTest(`${name}更换只提交对应位置，另外两账户不变并重读链上结果`, async () => {
    const c = await mount({ identity: 'candidate' });
    try {
      await c.click('更换', label, index); await c.enterAddress(account('55')); await c.click('确认更换');
      expect(c.assertion).toHaveBeenCalledTimes(1); expect(c.walletSign).toHaveBeenCalledTimes(1); expect(c.adminSign).toHaveBeenCalledTimes(1); expect(c.submit).toHaveBeenCalledTimes(1);
      expect(c.writes().map(([url]) => url)).toEqual(['/api/onstate/registry/citizens/rebind/prepare', '/api/onstate/registry/citizens/rebind/submit']);
      expect(JSON.parse(String(c.writes()[0][1]?.body))).toEqual({ cidNumber: 'fixture-citizen', slot, newAccountId: account('55') });
      const { encodeCc58 } = await import('@citizenchain/onstate-platform/codes/cc58');
      for (const [position, rowLabel, rowIndex, byte] of [[0, '主账户', 0, '22'], [1, '副账户', 0, '66'], [2, '副账户', 1, '77']] as const) {
        expect(c.row(rowLabel, rowIndex).textContent).toContain(encodeCc58(account(position === slot ? '55' : byte)));
      }
      expect(c.fetcher.mock.calls.filter(([url]) => String(url).endsWith('/binding'))).toHaveLength(2);
      expect(c.action().disabled).toBe(true); expect(c.input().disabled).toBe(true);
    } finally { await c.dispose(); }
    }, 15000);
  }
  browserTest('自助登记账户绑齐后，注册局可以更换三个位置', async () => {
    const c = await mount({ chainOnly: true, stableWallet: true });
    try {
      expect(c.button('更换', '主账户')!.disabled).toBe(false);
      for (const index of [0, 1]) {
        expect(c.button('更换', '副账户', index)!.disabled).toBe(false);
      }
    } finally { await c.dispose(); }
  }, 15000);

  browserTest('主副账户须全部绑定才能更换，未绑定副账户保持空值', async () => {
    const c = await mount({ missingBackups: true });
    try {
      expect(c.button('更换', '主账户')!.disabled).toBe(true);
      for (const index of [0, 1]) {
        expect(c.row('副账户', index).querySelector('[title]')!.textContent).toBe('');
        expect(c.button('更换', '副账户', index)!.disabled).toBe(true);
      }
      expect(c.writes()).toHaveLength(0);
    } finally { await c.dispose(); }
  }, 15000);
  for (const target of ['投票身份', '竞选身份'] as const) {
    browserTest(`未上链选择${target}后蓝签名，沿用最新账户、公民授权、一次密钥和管理员冷签`, async () => {
      const c = await mount({ stableWallet: true });
      try {
        await c.choose(target);
        expect(c.action().disabled).toBe(false); expect(c.action().style.color).toBe('rgb(22, 119, 255)');
        await c.signIdentity();
        const level = target === '投票身份' ? 'voting' : 'candidate';
        expect(JSON.parse(String(c.writes()[0][1]?.body))).toEqual({ accountId: account('22'), identityLevel: level });
        expect(c.assertion).not.toHaveBeenCalled(); expect(c.action().disabled).toBe(true);
        await c.click('模拟公民回签');
        expect(c.assertion).toHaveBeenCalledTimes(1); expect(c.adminSign).toHaveBeenCalledTimes(1); expect(c.submit).toHaveBeenCalledTimes(1);
        expect(c.walletSign).not.toHaveBeenCalled();
        expect(JSON.parse(String(c.writes()[1][1]?.body))).toEqual({ accountId: account('22'), identityLevel: level, signResponse: 'fixture-citizen-response' });
        expect(c.row('身份上链').textContent).toContain(target);
        expect(c.input().disabled).toBe(true);
        expect(c.action().textContent).toContain(level === 'candidate' ? '签名' : '更换');
        expect(c.action().disabled).toBe(level === 'candidate');
        expect(c.document.body.textContent).not.toContain('绑定版本');
        expect(c.error).not.toHaveBeenCalled();
      } finally { await c.dispose(); }
    }, 15000);
  }
  browserTest('签名钱包卡片同宽同高且只使用主账户、副账户两种标签', async () => {
    const c = await mount({ stableWallet: true });
    try {
      await c.choose('投票身份');
      await c.click('签名', '身份上链');
      const { encodeCc58 } = await import('@citizenchain/onstate-platform/codes/cc58');
      const buttons = [...c.document.querySelectorAll<HTMLButtonElement>('[role="dialog"] .ant-modal-body button')];
      expect(buttons.map(button => button.textContent)).toEqual(
        ['22', '66', '77'].map((byte, index) => (index === 0 ? '主账户' : '副账户') + '｜' + encodeCc58(account(byte))),
      );
      expect(buttons.map(button => button.style.height)).toEqual(['56px', '56px', '56px']);
      expect(buttons.map(button => button.style.width)).toEqual(['100%', '100%', '100%']);
      const header = c.document.querySelector<HTMLElement>('[role="dialog"] .ant-modal-header');
      expect(header?.querySelector('[data-operation-title]')?.textContent).toBe('选择签名钱包');
      expect(c.document.querySelector('[role="dialog"] .ant-modal-footer')).toBeNull();
      expect(header?.style.borderBottomWidth).toBe('1px');
      expect(c.document.querySelector<HTMLElement>('[role="dialog"] .ant-modal-content')?.style.minHeight).toBe('300px');
      expect(c.writes()).toHaveLength(0);
    } finally { await c.dispose(); }
  }, 15000);

  for (const [slot, signer] of [[1, account('66')], [2, account('77')]] as const) {
    browserTest(`位置${slot}的钱包可签名，准备和回签均提交所选账户`, async () => {
      const c = await mount();
      try {
        await c.choose('竞选身份');
        await c.signIdentity(slot);
        expect(JSON.parse(String(c.writes()[0][1]?.body))).toEqual({ accountId: signer, identityLevel: 'candidate' });
        await c.click('模拟公民回签');
        expect(JSON.parse(String(c.writes()[1][1]?.body)).accountId).toBe(signer);
        expect(c.submit).toHaveBeenCalledTimes(1);
      } finally { await c.dispose(); }
    }, 15000);
  }
  browserTest('自行换绑后重新读取副账户，无需公民档案投影', async () => {
    const c = await mount();
    try {
      await c.choose('投票身份');
      const newBackup = account('99');
      c.changeSecondBackup(newBackup);
      await c.signIdentity(2);
      expect(JSON.parse(String(c.writes()[0][1]?.body)).accountId).toBe(newBackup);
    } finally { await c.dispose(); }
  }, 15000);
  browserTest('投票身份红更换只解锁，选竞选后才蓝签名，完成后永久锁定该控件', async () => {
    const c = await mount({ identity: 'voting', supportsRealName: true, stableWallet: true });
    try {
      expect(c.input().disabled).toBe(true); expect(c.action().className).toContain('ant-btn-dangerous');
      const reads = c.fetcher.mock.calls.length;
      await c.click('更换', '身份上链');
      expect(c.fetcher).toHaveBeenCalledTimes(reads); expect(c.assertion).not.toHaveBeenCalled();
      expect(c.input().disabled).toBe(false); expect(c.action().disabled).toBe(true);
      expect(c.row('身份上链').textContent).toContain('投票身份');
      await c.openSelect();
      expect(c.document.querySelector('.ant-select-item-option[title="投票身份"]')).toBeNull();
      expect(c.document.querySelector('.ant-select-item-option[title="实名认证"]')).toBeNull();
      const option = c.document.querySelector('.ant-select-item-option[title="竞选身份"]') as HTMLElement;
      await c.act(async () => option.click()); await c.flush();
      expect(c.action().disabled).toBe(false);
      await c.signIdentity(); await c.click('模拟公民回签');
      expect(c.row('身份上链').textContent).toContain('竞选身份');
      expect(c.input().disabled).toBe(true); expect(c.action().disabled).toBe(true);
      expect(c.document.body.textContent).not.toContain('绑定版本');
      const count = c.writes().length; await c.signIdentity();
      expect(c.writes()).toHaveLength(count); expect(c.assertion).toHaveBeenCalledTimes(1);
    } finally { await c.dispose(); }
  }, 15000);
  browserTest('同时有投票和竞选记录时优先竞选，进入即锁，不能签名', async () => {
    const c = await mount({ identity: 'candidate' });
    try {
      expect(c.row('身份上链').textContent).toContain('竞选身份');
      expect(c.input().disabled).toBe(true); expect(c.action().disabled).toBe(true);
      expect(c.action().textContent).toContain('签名');
      await c.signIdentity();
      expect(c.writes()).toHaveLength(0); expect(c.assertion).not.toHaveBeenCalled();
    } finally { await c.dispose(); }
  }, 15000);
  browserTest('取消公民授权不变更投票身份，保持可重试的竞选草稿', async () => {
    const c = await mount({ identity: 'voting' });
    try {
      await c.click('更换', '身份上链'); await c.choose('竞选身份'); await c.signIdentity(); await c.click('取消公民授权');
      expect(c.input().disabled).toBe(false); expect(c.action().disabled).toBe(false);
      expect(c.assertion).not.toHaveBeenCalled(); expect(c.submit).not.toHaveBeenCalled();
      await c.render('next-citizen'); await c.flush();
      expect(c.row('身份上链').textContent).toContain('投票身份'); expect(c.action().textContent).toContain('更换'); expect(c.input().disabled).toBe(true);
    } finally { await c.dispose(); }
  }, 15000);
  browserTest('管理员取消冷签不伪造竞选上链完成', async () => {
    const c = await mount({ identity: 'voting', rejectAdmin: true });
    try {
      await c.click('更换', '身份上链'); await c.choose('竞选身份'); await c.signIdentity(); await c.click('模拟公民回签');
      expect(c.submit).not.toHaveBeenCalled(); expect(c.error).toHaveBeenCalledTimes(1);
      expect(c.input().disabled).toBe(false); expect(c.action().disabled).toBe(false);
    } finally { await c.dispose(); }
  }, 15000);
  for (const options of [{ failedBinding: true }, { inactiveBinding: true }]) {
    browserTest(`签名前最新绑定${options.failedBinding ? '读取失败' : '失效'}不能回退旧账户生成二维码`, async () => {
      const c = await mount(options);
      try {
        await c.choose('投票身份'); await c.signIdentity();
        expect(c.writes()).toHaveLength(0); expect(c.assertion).not.toHaveBeenCalled(); expect(c.error).toHaveBeenCalledTimes(1);
        expect(c.action().disabled).toBe(true);
      } finally { await c.dispose(); }
    }, 15000);
  }
  browserTest('首次读取失败时禁用，重试恢复空选，不误认已登记或默认选投票', async () => {
    const c = await mount({ initialFailure: true });
    try {
      expect(c.action().disabled).toBe(true); expect(c.input().disabled).toBe(true);
      expect(c.document.body.textContent).toContain('读取失败');
      expect(c.row('身份上链').textContent).not.toContain('读取失败');
      expect(c.button('重试')!.closest('.citizen-details')).toBeNull();
      await c.click('重试');
      expect(c.input().disabled).toBe(false); expect(c.action().disabled).toBe(true); expect(c.row('身份上链').textContent).toContain('选择身份');
    } finally { await c.dispose(); }
  }, 15000);
  browserTest('读取未完成及切换公民后的迟到结果均不能开放或覆盖身份控件', async () => {
    const c = await mount({ delayedFirst: true });
    try {
      expect(c.input().disabled).toBe(true); expect(c.action().disabled).toBe(true);
      await c.render('next-citizen'); await c.flush();
      c.release('candidate'); await c.flush();
      expect(c.row('身份上链').textContent).toContain('选择身份'); expect(c.input().disabled).toBe(false); expect(c.action().disabled).toBe(true);
      expect(c.row('身份上链').textContent).not.toContain('竞选身份');
      expect(c.error).not.toHaveBeenCalled();
    } finally { await c.dispose(); }
  }, 15000);
  browserTest('并发已升级竞选时签名前刷新直接锁定，不发旧投票登记请求', async () => {
    const c = await mount();
    try {
      await c.choose('投票身份'); c.setIdentity('candidate'); await c.signIdentity();
      expect(c.writes()).toHaveLength(0); expect(c.assertion).not.toHaveBeenCalled();
      expect(c.row('身份上链').textContent).toContain('竞选身份'); expect(c.input().disabled).toBe(true); expect(c.action().disabled).toBe(true);
    } finally { await c.dispose(); }
  }, 15000);
  for (const phase of ['prepare', 'complete'] as const) {
    browserTest(`${phase}期间他人先完成竞选升级时，冲突后重读并锁定选择和签名`, async () => {
      const c = await mount({ identity: 'voting', conflictAt: phase });
      try {
        await c.click('更换', '身份上链'); await c.choose('竞选身份'); await c.signIdentity();
        if (phase === 'complete') await c.click('模拟公民回签');
        expect(c.row('身份上链').textContent).toContain('竞选身份');
        expect(c.input().disabled).toBe(true); expect(c.action().disabled).toBe(true);
        expect(c.adminSign).not.toHaveBeenCalled(); expect(c.submit).not.toHaveBeenCalled();
        expect(c.assertion).toHaveBeenCalledTimes(phase === 'complete' ? 1 : 0);
        expect(c.error).toHaveBeenCalledTimes(1);
      } finally { await c.dispose(); }
    }, 15000);
  }
  for (const options of [{ canWrite: false }, { underAge: true }]) {
    browserTest(`${options.underAge ? '未满16岁' : '没有写权限'}时不因空选身份控件开放而获得签名能力`, async () => {
      const c = await mount(options);
      try {
        expect(c.input().disabled).toBe(true); expect(c.action().disabled).toBe(true); expect(c.writes()).toHaveLength(0);
        expect(c.document.querySelector('.ant-alert')!.closest('.citizen-details')).toBeNull();
      }
      finally { await c.dispose(); }
    }, 15000);
  }
});

// 验证公民办理界面仅消费后端确定的业务岗位授权。 / Verify that the citizen processing interface only consumes the business position authorization determined by the back-end.


// 设备认证只替换浏览器边界；公民API请求、头部和错误传播使用真实实现。 / Device authentication only replaces the browser boundary; citizen API requests, headers and error dissemination use real implementation.
describe('公民业务后端自动授权的前端契约', () => {
  it('五项办理不读取候选、不发送岗位，原Passkey时点和次数保持', async () => {
    const passkeyClient = await import('@citizenchain/onstate-platform/authentication/passkeyClient');
    const { PASSKEY_ASSERTION_HEADER } = passkeyClient;
    const assertion = vi.spyOn(passkeyClient, 'assertPasskey').mockResolvedValue('fixture-assertion');
    const api = await import('../frontend/citizens');
    const auth = { accessToken: 'fixture-session' } as never;
    const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async () => new Response(JSON.stringify({ code: 0, data: {} })));
    try {
      for (const item of [
        { run: () => api.prepareCitizenOnchainSignature(auth, 'cid', 'wallet', 'voting'), path: '/api/onstate/registry/citizens/cid/onchain/prepare', body: { accountId: 'wallet', identityLevel: 'voting' }, passkey: false },
        { run: () => api.prepareCitizenOnchainSignature(auth, 'cid', 'wallet', 'candidate'), path: '/api/onstate/registry/citizens/cid/onchain/prepare', body: { accountId: 'wallet', identityLevel: 'candidate' }, passkey: false },
        { run: () => api.completeCitizenOnchainSignature(auth, 'cid', 'wallet', 'voting', 'response'), path: '/api/onstate/registry/citizens/cid/onchain/complete', body: { accountId: 'wallet', identityLevel: 'voting', signResponse: 'response' }, passkey: true },
        { run: () => api.prepareCitizenOccupy(auth, { cidType: 'CTZN', accountIds: ['main','first','second'] }), path: '/api/onstate/registry/citizens', body: { cidType: 'CTZN', accountIds: ['main','first','second'] }, passkey: true },
        { run: () => api.prepareCitizenRebind(auth, 'cid', 1, 'target'), path: '/api/onstate/registry/citizens/rebind/prepare', body: { cidNumber: 'cid', slot: 1, newAccountId: 'target' }, passkey: true },
        { run: () => api.prepareCitizenRevoke(auth, 'cid'), path: '/api/onstate/registry/citizens/cid/onchain/revoke/prepare', body: {}, passkey: true },
      ]) {
        fetcher.mockClear(); assertion.mockClear();
        await item.run();
        expect(fetcher).toHaveBeenCalledTimes(1);
        const [path, init] = fetcher.mock.calls[0];
        expect(path).toBe(item.path);
        expect(init?.method).toBe('POST');
        const payload = JSON.parse(String(init?.body));
        expect(payload).toEqual(item.body);
        expect(payload).not.toHaveProperty('actorRoleCode');
        const headers = new Headers(init?.headers);
        expect(headers.get('authorization')).toBe('Bearer fixture-session');
        expect(headers.has(PASSKEY_ASSERTION_HEADER)).toBe(item.passkey);
        expect(assertion).toHaveBeenCalledTimes(item.passkey ? 1 : 0);
      }
    } finally { fetcher.mockRestore(); assertion.mockRestore(); }
  });
  it('后端拒绝权限时不重试或另查岗位，认证取消不发业务请求', async () => {
    const passkeyClient = await import('@citizenchain/onstate-platform/authentication/passkeyClient');
    const assertion = vi.spyOn(passkeyClient, 'assertPasskey').mockResolvedValue('fixture-assertion');
    const api = await import('../frontend/citizens');
    const auth = { accessToken: 'fixture-session' } as never;
    const fetcher = vi.spyOn(globalThis, 'fetch');
    try {
      fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 1003, message: '当前管理员无此业务办理权限' }), { status: 403 }));
      await expect(api.prepareCitizenRebind(auth, 'cid', 1, 'target')).rejects.toThrow('当前管理员无此业务办理权限');
      expect(fetcher).toHaveBeenCalledTimes(1);
      expect(fetcher.mock.calls[0][0]).not.toContain('operation-roles');
      fetcher.mockClear();
      assertion.mockRejectedValueOnce(new Error('cancelled'));
      await expect(api.prepareCitizenRevoke(auth, 'cid')).rejects.toThrow('cancelled');
      expect(fetcher).not.toHaveBeenCalled();
    } finally { fetcher.mockRestore(); assertion.mockRestore(); }
  });
});

const browserTest = process.env.ONSTATE_TEST_DOM ? it : it.skip;
browserTest.each([
  { description: '单岗位自动选岗', multiple: false, code: 'SYSTEM_ADINISTRATOR' },
  { description: '兼岗须显式选择法定代表人', multiple: true, code: 'LR' },
])('新增公民：$description，保留公民签名及管理员冷签', async ({ multiple, code }) => {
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
  const { createRoot } = await import('react-dom/client');
  const assertion = vi.fn(async () => 'fixture-assertion');
  const citizenSign = vi.fn(async () => ({ accountId: 'fixture-citizen-account', signature: 'fixture-citizen-signature' }));
  const adminSign = vi.fn(async () => ({ accountId: 'fixture-admin-account', signature: 'fixture-admin-signature' }));
  const submit = vi.fn(async () => ({ txHash: 'fixture-transaction', citizen: { cidNumber: 'fixture-cid' } }));
  const onClose = vi.fn(), onCreated = vi.fn(), error = vi.fn();
  vi.doMock('@citizenchain/onstate-platform/authentication/passkeyClient', async original => {
      const actual = await original<typeof import('@citizenchain/onstate-platform/authentication/passkeyClient')>();
      actual.passkeyClient.assert = assertion;
      return { ...actual, assertPasskey: assertion };
    });
  vi.doMock('@citizenchain/onstate-platform/qr/useChainSign', async original => ({ ...await original<typeof import('@citizenchain/onstate-platform/qr/useChainSign')>(), useChainSign: (title: string) => ({ signChain: title.startsWith('请公民本人') ? citizenSign : adminSign, chainSignModal: null }), submitChainSign: submit }));
  vi.doMock('@citizenchain/onstate-platform/controls/notice', async original => ({
    ...await original<Record<string, unknown>>(),
    notice: { success: vi.fn(), warning: vi.fn(), error },
  }));
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (url) => {
    if (String(url) === '/api/onstate/registry/citizens') return new Response(JSON.stringify({ code: 0, data: { requestId: 'fixture-occupy', citizenSignRequests: ['main-code', 'first-code', 'second-code'] } }));
    if (String(url) === '/api/onstate/registry/citizens/occupy/submit') return new Response(JSON.stringify({ code: 0, data: { requestId: 'fixture-admin', signRequest: 'fixture-admin-code' } }));
    throw new Error('unexpected request: ' + url);
  });
  const root = createRoot(document.getElementById('root')!);
  try {
    const { CitizenCreateModal } = await import('../frontend/citizens');
    const area = { province: '宁夏回族自治区', city: '吴忠市' };
    const auth = { accessToken: 'fixture-session', accountId: 'fixture-admin',
      institutionCode: 'CREG', institutionCidNumber: 'NX013-CREGN-937676656-2026',
      occupyRoles: [{ code: 'SYSTEM_ADINISTRATOR', ...area }, ...(multiple ? [{ code: 'LR', ...area }] : [])] } as never;
    await React.act(async () => root.render(React.createElement(CitizenCreateModal, { auth, open: true, onClose, onCreated })));
    const click = async (text: string) => { const button = [...document.querySelectorAll('button')].find(node => node.textContent?.replace(/\s/g, '') === text); expect(button).toBeTruthy(); await React.act(async () => button!.click()); };
    const submitButton = () => [...document.querySelectorAll('button')]
      .find(button => button.textContent?.replace(/\s/g, '') === '发起占号')!;
    if (multiple) {
      expect(submitButton().disabled).toBe(true);
      await click('发起占号');
      expect(assertion).not.toHaveBeenCalled();
      expect(fetcher).not.toHaveBeenCalled();
      const roleInput = document.getElementById('actorRoleCode')!;
      const selector = roleInput.closest('.ant-select')!.querySelector('.ant-select-selector')!;
      await React.act(async () => selector.dispatchEvent(new dom.window.MouseEvent('mousedown', { bubbles: true })));
      const option = document.querySelector<HTMLElement>('.ant-select-item-option[title^="法定代表人"]');
      expect(option).not.toBeNull();
      await React.act(async () => option!.click());
      expect(submitButton().disabled).toBe(false);
    } else {
      expect(document.getElementById('actorRoleCode')).toBeNull();
      expect(document.querySelector('[role="dialog"]')?.textContent).toContain('系统管理员');
    }
    expect(fetcher).not.toHaveBeenCalled();
    await click('取消');
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(assertion).not.toHaveBeenCalled();
    expect(fetcher).not.toHaveBeenCalled();
    for (const [id, value] of [['mainAccount','main'], ['firstBackup','first'], ['secondBackup','second']]) {
      const input = document.getElementById(id) as HTMLInputElement;
      expect(input).toBeTruthy();
      await React.act(async () => {
        Object.getOwnPropertyDescriptor(dom.window.HTMLInputElement.prototype, 'value')!.set!.call(input, value);
        input.dispatchEvent(new dom.window.Event('input', { bubbles: true }));
      });
    }
    await click('发起占号');
    await vi.waitFor(() => expect(onCreated).toHaveBeenCalledWith('fixture-cid'));
    expect(assertion).toHaveBeenCalledTimes(1);
    expect(citizenSign).toHaveBeenCalledTimes(3);
    expect(adminSign).toHaveBeenCalledTimes(1);
    expect(submit).toHaveBeenCalledTimes(1);
    expect(onCreated).toHaveBeenCalledWith('fixture-cid');
    expect(JSON.parse(String(fetcher.mock.calls[0][1]?.body))).toEqual({ cidType: 'CTZN', actorRoleCode: code, accountIds: ['main', 'first', 'second'] });
    expect(error).not.toHaveBeenCalled();
  } finally {
    await React.act(async () => root.unmount());
    fetcher.mockRestore();
    for (const path of ['@citizenchain/onstate-platform/authentication/passkeyClient', '@citizenchain/onstate-platform/qr/useChainSign', '@citizenchain/onstate-platform/controls/notice']) vi.doUnmock(path);
    vi.unstubAllGlobals(); dom.window.close(); vi.resetModules();
  }
}, 15000);
