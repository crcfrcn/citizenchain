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

it('个人四个顶级标签复用原收款视图，页面及复制只使用 CC58', async () => {
  const cid = 'CN220-CTZN2-198805200-2026';
  const chainId = '0x' + '11'.repeat(32);
  const account = '0x' + 'cf51eed165f4de34e5145665c0ad6542fa23ae3c9f0ffe26a73aab09a387f6f9';
  const mainWallet = '0x' + '22'.repeat(32);
  const backups = ['0x' + '33'.repeat(32), '0x' + '44'.repeat(32)];
  const payer = '0x' + '55'.repeat(32);
  const identity = { cid, genesisHash: chainId, wallet: backups[0]!, mainWallet };
  const data: Record<string, unknown> = {
    '/api/personal/profile': identity,
    '/api/citizenpay/context': { cid, kind: 'personal', account, mainWallet, backupWallets: backups, compatible: false },
    '/api/citizenpay/receipts': {
      items: [{ paymentId: 'receipt', payer, recipient: account, period: '0', amount: '500', status: 'paid' }],
      state: 'ready', cursor: null, anchor: null,
    },
    '/api/citizenpay/projects': [{ id: 'project', name: '测试收款', amount: '500', mode: 'once', revision: 1 }],
  };
  const fetcher = vi.fn(async (input: RequestInfo | URL) => {
    const path = new URL(String(input), 'https://onchina.example').pathname;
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
      .toEqual(['首页', '公民付', '收款记录', '收款项目']);
    expect(visible().textContent).toContain(encodeCc58(mainWallet));
    expect(visible().textContent).not.toContain(mainWallet);
    await open('公民付');
    expect(visible().textContent).toContain(cid);
    for (const value of [account, mainWallet, ...backups]) {
      expect(visible().textContent).toContain(encodeCc58(value));
      expect(visible().textContent).not.toContain(value);
    }
    await act(async () => visible().querySelector<HTMLElement>('.ant-typography-copy')!.click());
    expect(copied).toBe(encodeCc58(account));
    await open('收款记录');
    expect(visible().textContent).toContain(encodeCc58(payer));
    expect(visible().textContent).not.toContain(payer);
    await open('收款项目');
    expect(visible().textContent).toContain('测试收款');
    expect(visible().querySelector('[role="tablist"]')).toBeNull();
    expect(fetcher.mock.calls.some(([url]) => String(url).endsWith('/api/citizenpay/agreements'))).toBe(false);
  } finally {
    await act(async () => root.unmount());
    element.remove();
    if (exec) Object.defineProperty(document, 'execCommand', exec);
    else Reflect.deleteProperty(document, 'execCommand');
    vi.unstubAllGlobals();
  }
});
