import { expect, it, vi } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { encodeCc58 } from '@gmb/onchina-platform/codes/cc58';
import { PersonalWorkspace } from '../../personal/frontend/workspace';
import { CitizenPayPanel } from './panel';

// 两个生产模块由宿主提供同一份 Ant Design；跨模块测试也复用宿主组件。 / Both production modules use the host's Ant Design. The cross-module test shares that runtime.
vi.mock('../../personal/frontend/node_modules/antd/lib/index.js', async () => import('antd'));

it('等待服务端校验主体后再展示收款操作', () => {
  const html = renderToStaticMarkup(<CitizenPayPanel accessToken="recipient-session" />);
  expect(html).not.toContain('创建收款项目');
  expect(html).not.toContain('终止此合约');
});

it('个人首页显示收款记录，公民付账户与复制只使用 CC58', async () => {
  const cid = 'CN220-CTZN2-198805200-2026';
  const chainId = '0x' + '11'.repeat(32);
  const account = '0x' + 'cf51eed165f4de34e5145665c0ad6542fa23ae3c9f0ffe26a73aab09a387f6f9';
  const mainWallet = '0x' + '22'.repeat(32);
  const backups = ['0x' + '33'.repeat(32), '0x' + '44'.repeat(32)];
  const payer = '0x' + '55'.repeat(32);
  const identity = { cid, genesisHash: chainId, wallet: backups[0]!, mainWallet };
  const context = { cid, kind: 'personal', account, mainWallet, backupWallets: backups, compatible: false };
  const balances = { [account]: '12345', [mainWallet]: '0', [backups[0]!]: '40', [backups[1]!]: '900719925474099301' };
  const data: Record<string, unknown> = {
    '/api/citizenpay/context': context,
    '/api/citizenpay/receipts': {
      items: [{ paymentId: 'receipt', payer, recipient: account, period: '0', amount: '500', status: 'paid' }],
      state: 'ready', cursor: null, anchor: null,
    },
    '/api/citizenpay/projects': [{ id: 'project', name: '测试收款', amount: '500', mode: 'once', revision: 1 }],
  };
  const fetcher = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const { pathname: path, search } = new URL(String(input), 'https://onchina.example');
    if (path === '/api/citizenpay/context' && search === '?view=account') {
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
  vi.stubGlobal('OnChinaModules', { citizenpay: { CitizenPayPanel } });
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
    await act(async () => root.render(<PersonalWorkspace auth={{ ...identity, accessToken: 'personal-session' }} />));
    expect([...element.querySelectorAll('[role="tab"]')].map(item => item.textContent))
      .toEqual(['首页', '公民付', '收款项目']);
    expect(visible().querySelector('.ant-card-head-title')?.textContent).toBe('收款记录');
    expect(visible().textContent).toContain(encodeCc58(payer));
    expect(visible().textContent).not.toContain(payer);
    expect(fetcher.mock.calls.map(([url]) => String(url))).toEqual(['/api/citizenpay/receipts?pageSize=10']);
    for (const removed of ['个人 CID', '登录钱包', '绑定主账户']) {
      expect(visible().textContent).not.toContain(removed);
    }
    await open('公民付');
    expect(visible().querySelector('.ant-card-head-title')?.textContent).toBe('公民付');
    const accountRows = [...visible().querySelectorAll('tr')];
    expect(accountRows.map(row => row.querySelector('th')?.textContent)).toEqual([
      '用户姓名', '身份CID号', '公民付账户（收款账户）', '绑定主账户（签名账户）',
      '绑定副账户（签名账户）', '绑定副账户（签名账户）',
    ]);
    expect(accountRows[0]?.querySelector('td')?.textContent).toBe('测试用户');
    expect(accountRows[1]?.querySelector('td')?.textContent).toBe(cid);
    expect(accountRows.slice(2).map(row => row.querySelector('[aria-label="链上余额"]')?.textContent))
      .toEqual(['123.45元', '0.00元', '0.40元', '9007199254740993.01元']);
    expect(visible().textContent).not.toContain('收款地址');
    for (const [index, value] of [account, mainWallet, ...backups].entries()) {
      expect(accountRows[index + 2]?.textContent).toContain(encodeCc58(value));
      expect(accountRows[index + 2]?.textContent).not.toContain(value);
    }
    await act(async () => visible().querySelector<HTMLElement>('.ant-typography-copy')!.click());
    expect(copied).toBe(encodeCc58(account));
    await open('首页');
    expect(visible().textContent).toContain(encodeCc58(payer));
    expect(fetcher.mock.calls.filter(([url]) => String(url).startsWith('/api/citizenpay/receipts?'))).toHaveLength(1);
    await open('收款项目');
    expect(visible().querySelector('.ant-card-head-title')?.textContent).toBe('收款项目');
    expect(visible().textContent).toContain('测试收款');
    expect(visible().querySelector('[role="tablist"]')).toBeNull();
    expect(fetcher.mock.calls.some(([url]) => String(url).endsWith('/api/citizenpay/agreements'))).toBe(false);
    expect(fetcher.mock.calls.filter(([url]) => String(url).endsWith('/context?view=account'))).toHaveLength(1);

    await act(async () => root.render(<PersonalWorkspace key="anonymous" auth={{ ...identity, accessToken: 'anonymous-session' }} />));
    await open('公民付');
    const anonymousRows = [...visible().querySelectorAll('tr')];
    expect(anonymousRows[0]?.querySelector('td')?.textContent).toBe('匿名用户');
    expect(anonymousRows.slice(2).map(row => row.querySelector('[aria-label="链上余额"]')?.textContent))
      .toEqual(['—', '—', '—', '—']);
  } finally {
    await act(async () => root.unmount());
    element.remove();
    if (exec) Object.defineProperty(document, 'execCommand', exec);
    else Reflect.deleteProperty(document, 'execCommand');
    vi.unstubAllGlobals();
  }
});


it('本机构普通成员可查看收款项目、到账记录和续费合约', async () => {
  const cid = 'fixture-institution';
  const account = '0x' + '32'.repeat(32);
  const anchor = { genesisHash: 'fixture-chain', blockHash: 'fixture-block', blockHeight: 1 };
  const reads: Record<string, unknown> = {
    '/api/citizenpay/context': { kind: 'institution', cid, account, compatible: true, canOperate: false, anchor },
    '/api/citizenpay/projects': [{ id: 'p', name: '只读项目', amount: '100', mode: 'once', revision: 1 }],
    '/api/citizenpay/receipts': { items: [{ paymentId: 'receipt', payer: account, recipient: account,
      period: '0', amount: '101', status: 'paid' }], state: 'ready', cursor: null, anchor },
    '/api/citizenpay/agreements': { items: [{ id: '只读合约', payer: account, recipient: account,
      amount: '102', mode: 'monthly', state: 'active' }], state: 'ready', cursor: null, anchor },
  };
  const fetcher = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const path = new URL(String(input), 'https://onchina.example').pathname;
    expect(init?.method ?? 'GET').toBe('GET');
    if (!(path in reads)) throw new Error('未预期的请求 ' + path);
    return new Response(JSON.stringify({ code: 0, data: reads[path] }));
  });
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('matchMedia', () => ({ matches: false, addListener() {}, removeListener() {},
    addEventListener() {}, removeEventListener() {} }));
  vi.stubGlobal('fetch', fetcher);
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const open = async (name: string) => await act(async () => {
    [...element.querySelectorAll<HTMLElement>('[role="tab"]')].find(tab => tab.textContent === name)!.click();
  });
  try {
    await act(async () => root.render(<CitizenPayPanel accessToken="institution-member"
      institutionAuth={{ institutionCidNumber: cid, roleCodes: [] } as never} />));
    expect(element.textContent).toContain('只读项目');
    expect(element.textContent).not.toContain('生成付款请求');
    expect([...element.querySelectorAll('button')].some(button => button.textContent === '新增')).toBe(false);
    await open('到账记录');
    expect(element.textContent).toContain('101 分');
    await open('续费合约');
    expect(element.textContent).toContain('只读合约');
    expect(element.textContent).not.toContain('终止此合约');
  } finally {
    await act(async () => root.unmount());
    element.remove();
    vi.unstubAllGlobals();
  }
});

it('个人绑定钱包变化后仍查询已提交出款的原哈希', async () => {
  const account = '0x' + '22'.repeat(32);
  const genesisHash = '0x' + '11'.repeat(32);
  const txHash = '0x' + 'aa'.repeat(32);
  const from = { height: 18, hash: '0x' + 'bb'.repeat(32) };
  const attempt = { txHash, from, payoutId: '0x' + 'dd'.repeat(32) };
  const key = `citizenpay:payout:${genesisHash}:${account}`;
  localStorage.setItem(key, JSON.stringify(attempt));
  const result = {
    kind: 'personal', account, cid: 'CN220-CTZN2-198805200-2026',
    mainWallet: '0x' + '33'.repeat(32),
    backupWallets: ['0x' + '44'.repeat(32), '0x' + '55'.repeat(32)],
    anchor: { genesisHash, blockHash: from.hash, blockHeight: 29 },
    compatible: false,
  };
  const fetcher = vi.fn(async (path: RequestInfo | URL, init?: RequestInit) => {
    if (String(path).endsWith('context?view=account')) {
      return new Response(JSON.stringify({code: 0, data: result}));
    }
    expect(String(path)).toBe('/api/citizenpay/payout/status');
    expect(JSON.parse(String(init?.body))).toEqual(attempt);
    return new Response(JSON.stringify({code: 0, data: {status: 'finalized'}}));
  });
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('fetch', fetcher);
  vi.stubGlobal('matchMedia', () => ({
    matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {},
  }));
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  function button(label: string) {
    return [...document.querySelectorAll('button')].find(item => item.textContent === label)!;
  }
  try {
    await act(async () => root.render(<CitizenPayPanel accessToken="current-wallet" personalView="account" />));
    await act(async () => button('查看出款').click());
    await act(async () => button('查询原交易').click());
    expect(document.body.textContent).toContain('已最终确认');
    expect(document.body.textContent).toContain(txHash);
    expect(fetcher.mock.calls).toHaveLength(2);
  } finally {
    await act(async () => root.unmount());
    element.remove();
    localStorage.removeItem(key);
    vi.unstubAllGlobals();
  }
});

it('机构出款按原哈希找回请求编号，并用同一编号读取签名进度和回执', async () => {
  const cid = 'LN001-NRC0G-944805165-2026';
  const account = '0x' + '22'.repeat(32);
  const signer = '0x' + '44'.repeat(32);
  const personCid = 'CN220-CTZN2-198805200-2026';
  const from = { height: 18, hash: '0x' + 'bb'.repeat(32) };
  const genesisHash = '0x' + '11'.repeat(32);
  const txHash = '0x' + 'aa'.repeat(32);
  const proposalId = '340282366920938463463374607431768211455';
  const key = `citizenpay:orgout:${genesisHash}:${cid}:${personCid}`;
  localStorage.setItem(key, JSON.stringify({txHash, from, op: 'propose'}));
  const fetched = vi.fn(async (url: RequestInfo | URL, init?: RequestInit) => {
    const {pathname} = new URL(String(url), 'https://onchina.example');
    const data = pathname.endsWith('/context') ? {
      kind: 'institution', account, cid, compatible: false,
      anchor: {genesisHash, blockHash: from.hash, blockHeight: from.height},
    } : pathname.endsWith('/orgout/status') ? {
      status: 'finalized', proposalId,
    } : pathname.endsWith('/orgout/proposal') ? {
      proposalId, state: 3, signed: 2, required: 2, endBlock: 50, canSign: false,
      source: account, recipient: signer, amount: '1000', maxFee: '10',
      validUntilMs: Date.now() + 10000, receipt: {amount: '1000', fee: '10', blockNumber: 29},
    } : [];
    if (pathname.endsWith('/orgout/status')) expect(JSON.parse(String(init?.body))).toEqual({txHash, from});
    if (pathname.endsWith('/orgout/proposal')) expect(JSON.parse(String(init?.body))).toEqual({proposalId});
    return new Response(JSON.stringify({code: 0, data}));
  });
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('fetch', fetched);
  vi.stubGlobal('matchMedia', () => ({
    matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {},
  }));
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const click = (label: string) => act(async () => {
    [...document.querySelectorAll('button')].find(button => button.textContent === label)!.click();
  });
  try {
    await act(async () => root.render(<CitizenPayPanel accessToken="institution-member"
      institutionAuth={{ institutionCidNumber: cid, accountId: signer, personCid, roleCodes: ['ACCOUNT_ADMINISTRATOR'] } as never} />));
    await click('机构公民付出款');
    await click('查询原交易');
    expect(document.body.textContent).toContain('已执行');
    expect(document.body.textContent).toContain('到账 10.00 元');
    expect(document.querySelector<HTMLInputElement>('[aria-label="出款请求编号"]')?.value).toBe(proposalId);
    expect(localStorage.getItem(key)).toBeNull();
    expect(fetched.mock.calls.some(([url]) => String(url).includes('/payout/prepare'))).toBe(false);
  } finally {
    await act(async () => root.unmount());
    localStorage.removeItem(key);
    element.remove();
    vi.unstubAllGlobals();
  }
});
