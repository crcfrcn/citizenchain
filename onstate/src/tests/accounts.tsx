// 验证账户余额零值和大额精度，以及余额列与地址和链状态的排列。 / Verify the zero value and large amount accuracy of the account balance, as well as the arrangement of the balance column with the address and chain status.

import { expect, it, vi } from 'vitest';
import { createRequire } from 'node:module';
import { renderToStaticMarkup } from 'react-dom/server';
import { AccountList, createAccount, InstitutionAccounts, InstitutionCitizenPay } from '../../../node/frontend/on/accounts';
import * as session from '../../../node/frontend/on/auth';
import { WorkbenchLayout } from '../../../node/frontend/on/controls';
import { workspaceLayout } from '../frontend/cards';
import type { ReactNode } from 'react';
import type { InstitutionAccount } from '../../../node/frontend/on/orgs';

function withLayout(children:ReactNode) {
  return <WorkbenchLayout.Provider value={workspaceLayout}>{children}</WorkbenchLayout.Provider>;
}

const account = (name: string, balanceFen?: string | null): InstitutionAccount => ({
  cidNumber: 'GZ018-CREGM-159197206-2026', accountName: name,
  accountId: '0x' + '11'.repeat(32), accountKind: 'main', canClose: false,
  canDelete: false, chainStatus: 'ACTIVE_ON_CHAIN', chainTxHash: null,
  chainBlockNumber: null, createdAt: null, balanceFen,
});

it('shared account list preserves zero, decimal precision and unavailable balances', () => {
  const html = renderToStaticMarkup(withLayout(<AccountList accounts={[
    account('零余额', '0'), account('普通余额', '123456789'),
    account('大额余额', '340282366920938463463374607431768211455'),
    account('余额未读取', null), account('旧响应兼容'),
  ]} loading={false} canDelete={false} />));
  expect(html).toContain('0.00 元');
  expect(html).toContain('1,234,567.89 元');
  expect(html).toContain('3,402,823,669,209,384,634,633,746,074,317,682,114.55 元');
  expect(html).toContain('已上链');
});

it('新增自定义账户提案使用现有 Passkey 断言', async () => {
  const auth = { accessToken: 'mock-account-session' } as session.AdminAuth;
  const passkey = vi.spyOn(session, 'passkeySubmitHeaders').mockResolvedValue({ 'x-passkey-assertion': 'mock-proof' });
  const request = vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response(JSON.stringify({ code: 0, data: { requestId: 'mock-request' } })));
  try {
    await createAccount(auth, account('主账户').cidNumber, '测试账户', '7');
    expect(passkey).toHaveBeenCalledWith(auth, { 'content-type': 'application/json' });
    expect(request).toHaveBeenCalledOnce();
    expect(JSON.parse(String(request.mock.calls[0][1]?.body))).toEqual({ accountName: '测试账户', requestId: '7' });
    expect(new Headers(request.mock.calls[0][1]?.headers).get('x-passkey-assertion')).toBe('mock-proof');
  } finally { passkey.mockRestore(); request.mockRestore(); }
});

const browserTest = process.env.ONSTATE_TEST_DOM ? it : it.skip;
browserTest('balance column is between the complete account address and chain status', async () => {
  const { JSDOM } = createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
  const dom = new JSDOM('<div id="root"></div>', { url: 'https://onstate.example.invalid/', pretendToBeVisual: true });
  const computed = dom.window.getComputedStyle.bind(dom.window);
  dom.window.getComputedStyle = (element: Element) => computed(element);
  dom.window.matchMedia = () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} });
  for (const name of ['window', 'document', 'navigator', 'HTMLElement', 'Element', 'Node', 'MutationObserver', 'ShadowRoot', 'SVGElement', 'getComputedStyle']) vi.stubGlobal(name, dom.window[name]);
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const { act } = await import('react');
  const { createRoot } = await import('react-dom/client');
  const root = createRoot(document.getElementById('root')!);
  const rows = [account('主账户', '0'), account('公民付账户', null)];
  try {
    await act(async () => root.render(withLayout(<AccountList accounts={rows} loading={false} canDelete={false} />)));
    expect([...document.querySelectorAll('thead th')].map(cell => cell.textContent)).toEqual([
      '序号', '账户名称', '账户地址', '账户余额', '链上状态', '创建时间',
    ]);
    const actual = [...document.querySelectorAll('tbody tr')].filter(row => !row.classList.contains('ant-table-measure-row'));
    const first = actual[0].querySelectorAll('td');
    expect(first[2].textContent!.length).toBeGreaterThan(40);
    expect(first[2].textContent).not.toContain('…');
    expect(first[3].textContent).toBe('0.00 元');
    expect(first[4].textContent).toBe('已上链');
    expect(actual[1].querySelectorAll('td')[3].textContent).toBe('-');
    expect(rows[0].balanceFen).toBe('0');
    expect(rows[0].accountId).toBe('0x' + '11'.repeat(32));

    const pay = { ...rows[1], accountKind: 'pay' as const };
    const auth = { institutionCidNumber: 'another-institution', accessToken: 'session', roleCodes: [] } as never;
    const fetcher = vi.spyOn(globalThis, 'fetch');
    try {
      await act(async () => root.render(<InstitutionCitizenPay auth={auth} cidNumber={pay.cidNumber} accounts={[pay]} />));
      expect(document.querySelector('[role="tablist"]')).toBeNull();
      expect(document.body.textContent).toContain('机构公民付账户');
      expect(document.body.textContent).not.toContain('到账记录');
      expect(fetcher).not.toHaveBeenCalled();
    } finally { fetcher.mockRestore(); }

    const extra = () => document.querySelector('.ant-card-extra')!;
    const create = () => [...extra().querySelectorAll('button')].find(button => button.textContent === '新增')!;
    await act(async () => root.render(withLayout(<InstitutionAccounts auth={auth} cidNumber={pay.cidNumber} fullName="机构"
      accounts={rows} loading={false} onReload={() => {}} />)));
    expect(document.querySelector('.ant-card-head-title')?.textContent).toBe('账户列表(2)');
    expect(extra().querySelector('input[aria-label="查询账户"]')).not.toBeNull();
    expect(create().disabled).toBe(true);
    expect(document.querySelector('[role="tablist"]')).toBeNull();

    const own = { ...auth as object, accessToken: 'own-session', institutionCidNumber: pay.cidNumber, personCid: 'PERSON_1', roleCodes: ['ACCOUNT_ADMINISTRATOR'] } as never;
    const lookup = vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response(JSON.stringify({ code: 0, data: {
      cidNumber: pay.cidNumber, moduleTag: 'pub-mgmt', roles: [
        { active: true, roleCode: 'ACCOUNT_ADMINISTRATOR', roleName: '账户管理员', assignments: ['PERSON_1', 'PERSON_2', 'PERSON_3'].map(personCid => ({personCid, effective: true})) },
      ],
    } })));
    try {
      await act(async () => root.render(withLayout(<InstitutionAccounts auth={own} cidNumber={pay.cidNumber} fullName="机构"
        accounts={rows} loading={false} onReload={() => {}} />)));
      expect(create().disabled).toBe(false);
      await act(async () => create().click());
      expect(document.querySelector('[role="dialog"]')?.textContent).toContain('新建账户');
      expect(document.querySelector('[role="dialog"]')?.textContent).not.toContain('办理岗位');
    } finally { lookup.mockRestore(); }

  } finally { await act(async () => root.unmount()); dom.window.close(); vi.unstubAllGlobals(); }
});
