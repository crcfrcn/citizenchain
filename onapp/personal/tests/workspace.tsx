import { describe, expect, it, vi } from 'vitest';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { renderToStaticMarkup } from 'react-dom/server';
import { PersonalApplication, PersonalWorkspace } from '../frontend/workspace';
import { encodeCc58 } from '../../../node/frontend/on/codes';

const { loadPanel, scanSign } = vi.hoisted(() => ({ loadPanel: vi.fn(), scanSign: vi.fn() }));
const FixturePanel = ({ personalView }: { personalView: string }) => <div data-view={personalView}>{personalView}</div>;

vi.mock('../../../node/frontend/on/login', async original => ({
  ...await original<typeof import('../../../node/frontend/on/login')>(),
  LoginView: ({ onPersonalLogin }: { onPersonalLogin: (auth: {
    cid: string; wallet: string; mainWallet: string; genesisHash: string; accessToken: string;
  }) => void }) => <>{['first', 'second'].map(token => (
    <button type="button" key={token} onClick={() => onPersonalLogin({
      cid: 'fixture-cid', wallet: 'fixture-wallet', mainWallet: 'fixture-main',
      genesisHash: 'fixture-chain', accessToken: token,
    })}>{token}</button>
  ))}</>,
}));

vi.mock('../../../node/frontend/on/signing', async original => ({
  ...await original<typeof import('../../../node/frontend/on/signing')>(),
  useChainSign: () => ({ signChain: scanSign, chainSignModal: null }),
}));

it('个人注册等待两副和主账户验签，只在确认后提交', async () => {
  loadPanel.mockResolvedValue(FixturePanel);
  scanSign.mockReset().mockImplementation(async (id: string) => ({ response: `receipt-${id}` }));
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  sessionStorage.clear();
  const host = document.createElement('div');
  document.body.appendChild(host);
  const root = createRoot(host);
  const accounts = ['11', '22', '33'].map(byte => `0x${byte.repeat(32)}`);
  const draft = { id: 'cid.plan', kind: 'NATP', cid: 'cid', wallets: accounts, expiresAt: Math.floor(Date.now() / 1000) + 120 };
  const calls: string[] = [];
  const payload = (id: string) => ({ requestId: id, signRequest: `qr-${id}` });
  let deny = true;
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (url, init) => {
    const step = String(url).split('/').at(-1)!;
    calls.push(step);
    const input = JSON.parse(init?.body as string);
    let data: unknown = null;
    if (step === 'prepare') {
      expect(input).toEqual({ kind: 'NATP', wallets: accounts });
      if (deny) return new Response(JSON.stringify({ errorCode: 'wallet_bound', message: '副账户 1已绑定身份' }), { status: 409 });
      data = { draft, backups: [payload('first'), payload('second')] };
    } else if (step === 'main') {
      expect(input.backups).toEqual(['receipt-first', 'receipt-second']);
      data = { nonce: 4, requestId: 'main', signingHash: 'hash', sign: payload('main') };
    } else if (step === 'review' || step === 'submit') {
      expect(input.response).toBe('receipt-main');
      expect(input.material).toEqual({ nonce: 4, requestId: 'main', signingHash: 'hash' });
      if (step === 'submit') data = { state: 'finalized', cid: 'CID-RESULT' };
    }
    return new Response(JSON.stringify({ code: 0, data }));
  });
  const button = (label: string) => [...document.querySelectorAll('button')].find(item =>
    item.textContent?.replace(/\s+/g, '') === label)!;
  const signButtons = () => [...document.querySelectorAll('button')].filter(item => item.textContent?.trim() === '扫码签名');
  const click = (element: HTMLElement) => act(async () => { element.click(); });
  try {
    await act(async () => root.render(<PersonalApplication loadCitizenPay={loadPanel} />));
    await click(button('注册'));
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain('链上居民/公民注册');
    expect(document.querySelectorAll('input[type="radio"]:checked')).toHaveLength(0);
    expect(button('确认注册').disabled).toBe(true);
    expect(signButtons()[0].disabled).toBe(true);
    await click(signButtons()[1]);
    expect(document.body.textContent).toContain('请选择居民或公民');
    expect(calls).toEqual([]);
    await click(document.querySelector<HTMLInputElement>('input[type="radio"][value="NATP"]')!);
    for (const [slot, label] of ['主账户', '副账户 1', '副账户 2'].entries()) {
      const input = document.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
      await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, encodeCc58(accounts[slot]));
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
    }
    await click(signButtons()[1]);
    expect(document.body.textContent).toContain('副账户 1已绑定身份');
    expect(calls).toEqual(['prepare']);
    deny = false;
    await click(signButtons()[1]);
    expect(signButtons()[0].disabled).toBe(true);
    await click(signButtons()[1]);
    expect(signButtons()[0].disabled).toBe(false);
    expect(button('确认注册').disabled).toBe(true);
    await click(signButtons()[0]);
    expect(calls).toEqual(['prepare', 'prepare', 'approve', 'approve', 'main', 'review']);
    expect(scanSign.mock.calls.map(([id]) => id)).toEqual(['first', 'second', 'main']);
    expect(button('确认注册').disabled).toBe(false);
    await click(button('确认注册'));
    expect(calls.at(-1)).toBe('submit');
    expect(document.body.textContent).toContain('CID-RESULT');
  } finally {
    await act(async () => root.unmount());
    fetcher.mockRestore();
    host.remove();
    vi.unstubAllGlobals();
  }
});


describe('个人工作台', () => {
  it('链上应用独立渲染横向导航，首页默认选中', () => {
    const wallet = '0x' + '11'.repeat(32);
    const mainWallet = '0x' + '22'.repeat(32);
    const html = renderToStaticMarkup(<PersonalWorkspace loadCitizenPay={loadPanel} auth={{
      cid: 'CN-PERSON', wallet, mainWallet, genesisHash: '0x03', accessToken: 'session',
    }} />);
    expect([...html.matchAll(/role="tab"[^>]*>([^<]+)<\/button>/g)].map(tab => tab[1]))
      .toEqual(['首页', '公民付']);
    expect(html.match(/aria-selected="true"[^>]*>首页/)).toBeTruthy();
    expect(html).toContain('linear-gradient(135deg, #0d9488, #0f766e)');
    expect(html).toContain('正在加载公民付');
    for (const removed of ['个人 CID', '登录钱包', '绑定主账户', mainWallet]) {
      expect(html).not.toContain(removed);
    }
  });
});

it('个人应用显示本人姓名，退出后丢弃旧会话迟到的姓名', async () => {
  loadPanel.mockReset().mockResolvedValue(FixturePanel);
  sessionStorage.clear();
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.createElement('div');
  document.body.appendChild(host);
  const root = createRoot(host);
  const reply = (data: object) => new Response(JSON.stringify({ code: 0, data }));
  let finishFirst!: (response: Response) => void;
  let firstSignal: AbortSignal | null | undefined;
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (path, init) => {
    if (path === '/api/onapp/personal/auth/logout') return reply({});
    expect(path).toBe('/api/onapp/personal/auth/check');
    if (new Headers(init?.headers).get('authorization') === 'Bearer first') {
      firstSignal = init?.signal;
      return new Promise(resolve => { finishFirst = resolve; });
    }
    return reply({ familyName: '李', givenName: '四' });
  });
  const click = (label: string) => act(async () => {
    const button = [...host.querySelectorAll('button')].find(item => item.textContent?.replace(/\s+/g, '') === label);
    expect(button).toBeTruthy();
    button!.click();
  });
  try {
    await act(async () => root.render(<PersonalApplication loadCitizenPay={loadPanel} />));
    expect(host.querySelector('.citizen-login-page [data-platform-country]')?.textContent).toBe('中华民族联邦共和国');
    expect(host.querySelector('.citizen-login-page [data-platform-module]')?.textContent).toBe('个人应用');
    expect(host.querySelector('a[href="/register"]')).toBeNull();
    await click('first');
    expect(host.querySelector('.citizen-login-page')).toBeNull();
    const workspace = host.querySelector<HTMLElement>('.onapp-personal-workspace');
    const header = workspace?.querySelector('header');
    expect(workspace?.style.background).toContain('linear-gradient');
    expect(header?.querySelector('[data-platform-country]')?.textContent).toBe('中华民族联邦共和国');
    expect(header?.querySelector('[data-platform-name]')?.textContent).toBe('链上应用平台');
    expect(header?.querySelector('[data-platform-module]')?.textContent).toBe('个人应用');
    expect(header?.querySelector('[data-platform-flag] canvas[data-national-flag]')?.getAttribute('data-flag-source')).toMatch(/constitution\.png/u);
    expect(header?.textContent).toContain('匿名用户');
    expect(header?.querySelector('button')?.textContent?.replace(/\s+/g, '')).toBe('退出');
    const tabs = workspace?.querySelector('[role="tablist"]');
    expect(tabs).toBeTruthy();
    expect(header!.compareDocumentPosition(tabs!)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    await click('退出');
    expect(host.querySelector('.citizen-login-page [data-platform-country]')?.textContent).toBe('中华民族联邦共和国');
    expect(host.querySelector('.citizen-login-page [data-platform-module]')?.textContent).toBe('个人应用');
    expect(firstSignal?.aborted).toBe(true);
    await click('second');
    expect(host.querySelector('header')?.textContent).toContain('个人·李四');
    expect(host.querySelector('header button')?.classList.contains('ant-btn-dangerous')).toBe(true);
    await act(async () => finishFirst(reply({ familyName: '旧', givenName: '用户' })));
    expect(host.querySelector('header')?.textContent).not.toContain('旧用户');
    expect(sessionStorage.getItem('onapp_personal_auth')).not.toContain('李');
  } finally {
    await act(async () => root.unmount());
    host.remove();
    fetcher.mockRestore();
    vi.unstubAllGlobals();
    sessionStorage.clear();
  }
});

it('装载失败和重试留在内容区，两个 Tab 使用各自的公民付视图', async () => {
  let fail!: (error: Error) => void;
  const pending = new Promise((_resolve, reject) => { fail = reject; });
  loadPanel.mockReset()
    .mockReturnValueOnce(pending)
    .mockReturnValueOnce(pending)
    .mockResolvedValueOnce(FixturePanel);
  sessionStorage.clear();
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.createElement('div');
  document.body.appendChild(host);
  const root = createRoot(host);
  const fetcher = vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response(JSON.stringify({
    code: 0, data: { familyName: '张', givenName: '三' },
  })));
  const log = vi.spyOn(console, 'error').mockImplementation(() => {});
  const click = (label: string) => act(async () => {
    const button = [...host.querySelectorAll('button')].find(item => item.textContent?.replace(/\s+/g, '') === label);
    expect(button).toBeTruthy();
    button!.click();
  });
  const current = () => host.querySelector('[role="tabpanel"]:not([hidden])');
  try {
    await act(async () => root.render(<PersonalApplication loadCitizenPay={loadPanel} />));
    await click('first');
    expect(host.querySelector('header')?.textContent).toContain('个人·张三');
    expect(host.querySelectorAll('[role="tab"]')).toHaveLength(2);
    expect(current()?.querySelector('[role="status"], .ant-skeleton')).toBeTruthy();
    await click('公民付');
    expect(current()?.querySelector('[role="status"], .ant-skeleton')).toBeTruthy();
    await act(async () => fail(new Error('fixture HTTP 404')));
    expect(current()?.textContent).toContain('公民付暂不可用');
    expect(host.querySelector('header')).toBeTruthy();
    expect(host.querySelectorAll('[role="tab"]')).toHaveLength(2);
    await click('重试');
    expect(loadPanel).toHaveBeenLastCalledWith(true);
    expect(current()?.querySelector('[data-view="account"]')).toBeTruthy();
    await click('首页');
    expect(current()?.querySelector('[data-view="receipts"]')).toBeTruthy();
  } finally {
    await act(async () => root.unmount());
    host.remove();
    log.mockRestore();
    fetcher.mockRestore();
    vi.unstubAllGlobals();
    sessionStorage.clear();
  }
});

it('个人首页显示收款记录，公民付账户与复制只使用 CC58', async () => {
  const { CitizenPayPanel } = await import('../../../onstate/citizenpay/frontend/panel');
  const { encodeCc58 } = await import('../../../node/frontend/on/codes');
  const shared = await vi.importActual<typeof import('../../../node/frontend/on/http')>('../../../node/frontend/on/http');
  const cid = 'CN220-CTZN2-198805200-2026';
  const chainId = '0x' + '11'.repeat(32);
  const account = '0x' + 'cf51eed165f4de34e5145665c0ad6542fa23ae3c9f0ffe26a73aab09a387f6f9';
  const mainWallet = '0x' + '22'.repeat(32);
  const backups = ['0x' + '33'.repeat(32), '0x' + '44'.repeat(32)];
  const payer = '0x' + '55'.repeat(32);
  const qr = JSON.stringify({ p: 'QR_V1', k: 8, b: { g: chainId, c: cid, n: account, s: 1 } });
  const identity = { cid, genesisHash: chainId, wallet: backups[0]!, mainWallet };
  const context = { cid, kind: 'personal', account, mainWallet, backupWallets: backups, qr, compatible: false };
  const balances = { [account]: '12345', [mainWallet]: '0', [backups[0]!]: '40', [backups[1]!]: '900719925474099301' };
  const data: Record<string, unknown> = {
    '/api/onstate/citizenpay/context': context,
    '/api/onstate/citizenpay/receipts': {
      items: [
        { paymentId: '0x' + 'ab'.repeat(32), source: 'payment', eventIndex: 3, payer, recipient: account, amount: '500', status: 'paid' },
        { paymentId: '0x' + 'cd'.repeat(32), source: 'settlement', eventIndex: 5,
          payer: '0x' + '66'.repeat(32), recipient: account, amount: '900719925474099301', fee: null, status: 'paid' },
      ],
      state: 'ready', cursor: null, anchor: null,
    },
  };
  const manifestPath = '/api/onapp/host/citizenpay-manifest';
  loadPanel.mockReset().mockImplementation((retry?: boolean) =>
    shared.loadModuleView(manifestPath, 'citizenpay', 'CitizenPayPanel', retry));
  const module = { id: 'citizenpay', version: '1.0.0', interface_version: 3 };
  const assets = {
    ...module, exports: ['CitizenPayPanel'], institution_codes: [], workspace: null,
    script: '/modules/citizenpay/module.js', stylesheet: '/modules/citizenpay/module.css',
  };
  const appended: Element[] = [];
  const append = document.head.append.bind(document.head);
  const loadAssets = vi.spyOn(document.head, 'append').mockImplementation((...nodes) => {
    append(...nodes);
    for (const node of nodes) {
      if ((node instanceof HTMLLinkElement && node.href.endsWith(assets.stylesheet))
          || (node instanceof HTMLScriptElement && node.src.endsWith(assets.script))) {
        appended.push(node);
        queueMicrotask(() => node.dispatchEvent(new Event('load')));
      }
    }
  });
  const fetcher = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const { pathname: path, search } = new URL(String(input), 'https://onstate.example');
    if (path === manifestPath) return new Response(JSON.stringify({ code: 0, data: { modules: [assets] } }));
    if (path === '/api/onstate/citizenpay/context' && search === '?view=account') {
      const anonymous = new Headers(init?.headers).get('Authorization') === 'Bearer anonymous-session';
      const accountData = anonymous ? { userName: null, balances: {} } : { userName: '测试用户', balances };
      return new Response(JSON.stringify({ code: 0, data: { ...context, ...accountData } }));
    }
    if (!(path in data)) throw new Error(`未预期的读取 ${path}`);
    return new Response(JSON.stringify({ code: 0, data: data[path] }));
  });
  const copy = vi.fn(() => true);
  const exec = Object.getOwnPropertyDescriptor(document, 'execCommand');
  Object.defineProperty(document, 'execCommand', { configurable: true, value: copy });
  let copied = '';
  copy.mockImplementation(() => { copied = document.getSelection()?.toString() ?? ''; return true; });
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('matchMedia', () => ({
    matches: false,
    addListener() {},
    removeListener() {},
    addEventListener() {},
    removeEventListener() {},
  }));
  vi.stubGlobal('OnStateModules', { citizenpay: { CitizenPayPanel, __onstate: module } });
  vi.stubGlobal('fetch', fetcher);
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const tab = (name: string) => [...element.querySelectorAll<HTMLElement>('[role="tab"]')]
    .find(item => item.textContent === name)!;
  const open = async (name: string) => {
    await act(async () => tab(name).click());
    await act(async () => {});
  };
  const visible = () => element.querySelector('[role="tabpanel"]:not([aria-hidden="true"])')!;
  try {
    await act(async () => root.render(<PersonalWorkspace loadCitizenPay={loadPanel} auth={{ ...identity, accessToken: 'personal-session' }} />));
    expect([...element.querySelectorAll('[role="tab"]')].map(item => item.textContent))
      .toEqual(['首页', '公民付']);
    expect(visible().querySelector('.ant-card-head-title')?.textContent).toBe('收款记录');
    expect(visible().textContent).toContain(encodeCc58(payer));
    expect(visible().textContent).not.toContain(payer);
    expect(visible().textContent).toContain('单笔付款');
    expect(visible().textContent).toContain('结算到账');
    expect(visible().textContent).toContain('900719925474099301 分');
    expect(visible().querySelectorAll('tr[data-row-key]')).toHaveLength(2);
    expect(fetcher.mock.calls.map(([url]) => String(url))).toEqual([manifestPath, '/api/onstate/citizenpay/receipts?pageSize=10']);
    for (const removed of ['个人 CID', '登录钱包', '绑定主账户']) {
      expect(visible().textContent).not.toContain(removed);
    }
    await open('公民付');
    expect(visible().querySelector('.ant-card-head-title')?.textContent).toBe('公民付');
    const accountRows = [...visible().querySelectorAll('tr')];
    expect(accountRows.map(row => row.querySelector('th')?.textContent)).toEqual([
      '用户姓名', '身份CID号', '公民付账户（收款账户）', '公民付收款码', '绑定主账户（签名账户）',
      '绑定副账户（签名账户）', '绑定副账户（签名账户）',
    ]);
    expect(accountRows[0]?.querySelector('td')?.textContent).toBe('测试用户');
    expect(accountRows[1]?.querySelector('td')?.textContent).toBe(cid);
    expect(accountRows.filter(row => row.querySelector('[aria-label="链上余额"]')).map(row => row.querySelector('[aria-label="链上余额"]')?.textContent))
      .toEqual(['123.45元', '0.00元', '0.40元', '9007199254740993.01元']);
    expect(visible().textContent).not.toContain('收款地址');
    for (const [index, value] of [account, mainWallet, ...backups].entries()) {
      expect(accountRows[index === 0 ? 2 : index + 3]?.textContent).toContain(encodeCc58(value));
      expect(accountRows[index === 0 ? 2 : index + 3]?.textContent).not.toContain(value);
    }
    await act(async () => visible().querySelector<HTMLElement>('.ant-typography-copy')!.click());
    expect(copied).toBe(encodeCc58(account));
    const showCode = [...visible().querySelectorAll('button')].find(button => button.getAttribute('aria-label') === '公民付收款码')!;
    const requestsBeforeCode = fetcher.mock.calls.length;
    await act(async () => showCode.click());
    await vi.waitFor(async () => {
      await act(async () => {});
      expect(document.querySelector('.citizen-qr-image')).not.toBeNull();
    });
    expect(visible().querySelector('button[aria-label="公民付收款码"]')?.getAttribute('style')).toContain('margin-left: auto');
    const modal = document.querySelector<HTMLElement>('.ant-modal-body')!;
    expect(modal.querySelector('.citizenpay-code-modal')?.getAttribute('style')).toContain('align-items: center');
    const download = [...modal.querySelectorAll('button')].find(button => button.textContent === '下载二维码')!;
    await vi.waitFor(async () => { await act(async () => {}); expect(download.disabled).toBe(false); });
    const oldCreate = URL.createObjectURL, oldRevoke = URL.revokeObjectURL;
    const create = vi.fn((_blob: Blob) => 'blob:citizenpay-test');
    URL.createObjectURL = create;
    URL.revokeObjectURL = vi.fn();
    const save = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    try {
      await act(async () => download.click());
      expect(create).toHaveBeenCalledOnce();
      const blob = create.mock.calls[0]![0] as Blob;
      expect(blob.type).toContain('image/svg+xml');
      expect(blob.size).toBeGreaterThan(0);
      expect((save.mock.instances[0] as unknown as HTMLAnchorElement)?.download).toBe('公民付收款码.svg');
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 10)); });
      expect(URL.revokeObjectURL).toHaveBeenCalledWith('blob:citizenpay-test');
    } finally { save.mockRestore(); URL.createObjectURL = oldCreate; URL.revokeObjectURL = oldRevoke; }
    expect(fetcher.mock.calls).toHaveLength(requestsBeforeCode);
    const dialog = modal.closest('[role="dialog"]')!;
    const close = [...dialog.querySelectorAll('button')]
      .find(button => button.textContent === '关闭');
    expect(close).toBeDefined();
    const wrapper = dialog.parentElement!;
    expect(getComputedStyle(wrapper).display).not.toBe('none');
    await act(async () => close!.click());
    await vi.waitFor(() => expect(getComputedStyle(wrapper).display).toBe('none'));
    await open('首页');
    expect(visible().textContent).toContain(encodeCc58(payer));
    expect(fetcher.mock.calls.filter(([url]) => String(url).startsWith('/api/onstate/citizenpay/receipts?'))).toHaveLength(1);
    expect(visible().querySelector('[role="tablist"]')).toBeNull();
    expect(fetcher.mock.calls.filter(([url]) => String(url).endsWith('/context?view=account'))).toHaveLength(1);

    await act(async () => root.render(<PersonalWorkspace loadCitizenPay={loadPanel} key="anonymous" auth={{ ...identity, accessToken: 'anonymous-session' }} />));
    await open('公民付');
    const anonymousRows = [...visible().querySelectorAll('tr')];
    expect(anonymousRows[0]?.querySelector('td')?.textContent).toBe('匿名用户');
    expect(anonymousRows.filter(row => row.querySelector('[aria-label="链上余额"]')).map(row => row.querySelector('[aria-label="链上余额"]')?.textContent))
      .toEqual(['—', '—', '—', '—']);
  } finally {
    await act(async () => root.unmount());
    element.remove();
    loadAssets.mockRestore();
    appended.forEach(node => node.remove());
    if (exec) Object.defineProperty(document, 'execCommand', exec);
    else Reflect.deleteProperty(document, 'execCommand');
    vi.unstubAllGlobals();
  }
});

it('页面读取有超时且保留调用方取消，资金提交不套用读取超时', async () => {
  const { request } = await import('../../../node/frontend/on/http');
  const deadline = new AbortController();
  const timeout = vi.spyOn(AbortSignal, 'timeout').mockReturnValue(deadline.signal);
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation((_path, init) => new Promise((_resolve, reject) => {
    init?.signal?.addEventListener('abort', () => reject(new Error('读取已终止')), { once: true });
  }));
  try {
    const first = request('/api/onstate/citizenpay/context');
    const rejection = expect(first).rejects.toThrow('读取已终止');
    expect(timeout).toHaveBeenLastCalledWith(15000);
    deadline.abort();
    await rejection;
    const caller = new AbortController();
    timeout.mockReturnValue(new AbortController().signal);
    const second = request('/api/onstate/citizenpay/receipts', { signal: caller.signal });
    const cancelled = expect(second).rejects.toThrow('读取已终止');
    caller.abort();
    await cancelled;
    timeout.mockClear();
    fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 0, data: {} })));
    await request('/api/onstate/citizenpay/payout/submit', { method: 'POST' });
    expect(timeout).not.toHaveBeenCalled();
  } finally { fetcher.mockRestore(); timeout.mockRestore(); }
});
