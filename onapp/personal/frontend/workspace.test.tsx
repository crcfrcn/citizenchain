import { describe, expect, it, vi } from 'vitest';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { renderToStaticMarkup } from 'react-dom/server';
import { PersonalApplication, PersonalWorkspace } from './workspace';

vi.mock('../../../onstate/platform/frontend/modules', async importOriginal => ({
  ...await importOriginal<typeof import('../../../onstate/platform/frontend/modules')>(),
  ApplicationCitizenPayPanel: ({ personalView }: { personalView: string }) =>
    <div data-view={personalView}>收款记录内容</div>,
}));

vi.mock('../../../node/frontend/desktop/login', async original => ({
  ...await original<typeof import('../../../node/frontend/desktop/login')>(),
  LoginView: ({ onPersonalLogin }: { onPersonalLogin: (auth: {
    cid: string; wallet: string; mainWallet: string; genesisHash: string; accessToken: string;
  }) => void }) => <>{['first', 'second'].map(token => (
    <button type="button" key={token} onClick={() => onPersonalLogin({
      cid: 'fixture-cid', wallet: 'fixture-wallet', mainWallet: 'fixture-main',
      genesisHash: 'fixture-chain', accessToken: token,
    })}>{token}</button>
  ))}</>,
}));


describe('个人工作台', () => {
  it('链上应用独立渲染横向导航，首页直接显示收款记录', () => {
    const wallet = '0x' + '11'.repeat(32);
    const mainWallet = '0x' + '22'.repeat(32);
    const html = renderToStaticMarkup(<PersonalWorkspace auth={{
      cid: 'CN-PERSON', wallet, mainWallet, genesisHash: '0x03', accessToken: 'session',
    }} />);
    expect([...html.matchAll(/role="tab"[^>]*>([^<]+)<\/button>/g)].map(tab => tab[1]))
      .toEqual(['首页', '公民付', '收款项目']);
    expect(html.match(/aria-selected="true"[^>]*>首页/)).toBeTruthy();
    expect(html).toContain('linear-gradient(135deg, #0d9488, #0f766e)');
    expect(html).toContain('data-view="receipts"');
    for (const removed of ['个人 CID', '登录钱包', '绑定主账户', mainWallet]) {
      expect(html).not.toContain(removed);
    }
  });
});

it('个人应用显示本人姓名，退出后丢弃旧会话迟到的姓名', async () => {
  sessionStorage.clear();
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.createElement('div');
  document.body.appendChild(host);
  const root = createRoot(host);
  const reply = (data: object) => new Response(JSON.stringify({ code: 0, data }));
  let finishFirst!: (response: Response) => void;
  let firstSignal: AbortSignal | null | undefined;
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (path, init) => {
    if (path === '/api/personal/auth/logout') return reply({});
    expect(path).toBe('/api/personal/auth/check');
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
    await act(async () => root.render(<PersonalApplication />));
    expect(host.querySelector('.citizen-login-page h1')?.textContent).toBe('个人应用');
    expect(host.querySelector('a[href="/register"]')).toBeNull();
    await click('first');
    expect(host.querySelector('.citizen-login-page')).toBeNull();
    const workspace = host.querySelector<HTMLElement>('.onapp-personal-workspace');
    const header = workspace?.querySelector('header');
    expect(workspace?.style.background).toContain('linear-gradient');
    expect(header?.querySelector('h1')?.textContent).toBe('个人应用');
    expect(header?.textContent).toContain('匿名用户');
    expect(header?.querySelector('button')?.textContent?.replace(/\s+/g, '')).toBe('退出');
    const tabs = workspace?.querySelector('[role="tablist"]');
    expect(tabs).toBeTruthy();
    expect(header!.compareDocumentPosition(tabs!)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    await click('退出');
    expect(host.querySelector('.citizen-login-page h1')?.textContent).toBe('个人应用');
    expect(firstSignal?.aborted).toBe(true);
    await click('second');
    expect(host.querySelector('header')?.textContent).toContain('李四');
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
