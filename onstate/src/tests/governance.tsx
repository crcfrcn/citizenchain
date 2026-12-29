// 回执按请求归档，旧版单条记录也能继续核对。
import { act, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { pendingGovernanceRecords, removeGovernanceRecord, useGovernanceFlow } from '../frontend/workspace';
import { OperationAction, OperationModal, RoleSelect, roleOption } from '../../../node/frontend/on/controls';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { NrcPublicWorkspace } from '../../nrc/frontend/workspace';

vi.mock('../../nrc/frontend/node_modules/@citizenchain/onstate-platform/index.ts', () => import('../frontend/index'));

const { scan, authorize } = vi.hoisted(() => ({ scan: vi.fn(), authorize: vi.fn() }));
vi.mock('../../../node/frontend/client/qr', async original => ({
  ...await original<typeof import('../../../node/frontend/client/qr')>(),
  parseQrEnvelope: () => ({ kind: 'account_id_code' }),
}));
vi.mock('../../../node/frontend/on/qr', async original => {
  const react = await import('react');
  return {
    ...await original<typeof import('../../../node/frontend/on/qr')>(),
    parseSignedLoginPayload: () => ({ challengeId: 'challenge', accountId: 'wallet', signature: 'fixture-wallet-proof' }),
    CitizenSignaturePanel: (props: { scannerButtonText: string; onDetected: (raw: string) => void }) =>
      react.createElement('button', { onClick: () => props.onDetected('fixture-wallet-code') }, props.scannerButtonText),
  };
});

function walletResponse(path: string) {
  if (path.endsWith('/auth/qr/sign-request')) {
    return { candidates: [{ cid: 'fixture', kind: 'institution' }], challengeId: 'challenge',
      loginQrPayload: 'fixture-wire', sessionId: 'request', expiresAt: Math.floor(Date.now() / 1000) + 60 };
  }
  if (path.endsWith('/auth/qr/complete')) {
    const receipt = authorize();
    return { status: 'SUCCESS', accessToken: receipt.accessToken, admin: receipt };
  }
}

vi.mock('../../../node/frontend/on/auth', async original => ({
  ...await original<typeof import('../../../node/frontend/on/auth')>(),
  assertPasskey: vi.fn(async () => 'fixture-passkey'),
}));
vi.mock('../../../node/frontend/on/signing', async original => ({
  ...await original<typeof import('../../../node/frontend/on/signing')>(),
  useChainSign: () => ({ signChain: scan, chainSignModal: null }),
}));

afterEach(() => localStorage.clear());

describe('治理签名记录恢复', () => {
  const scope = 'reserve-chain:institution:person:epoch';
  const record = (id: string) => ({ requestId: id, accountId: 'wallet', signature: 'test-signature' });

  it('两个窗口保存的原请求互不覆盖，确认一个只释放该请求', () => {
    localStorage.setItem(scope + ':first', JSON.stringify(record('first')));
    localStorage.setItem(scope + ':second', JSON.stringify(record('second')));
    expect(pendingGovernanceRecords(localStorage, scope, 'wallet').map(item => item.requestId)).toEqual(['first', 'second']);
    removeGovernanceRecord(localStorage, scope, 'first');
    expect(pendingGovernanceRecords(localStorage, scope, 'wallet')).toEqual([record('second')]);
    expect(pendingGovernanceRecords(localStorage, scope, 'another-wallet')).toEqual([]);
  });

  it('单条损坏记录留在原位，其他窗口仍能核对各自的请求', () => {
    localStorage.setItem(scope, '{');
    localStorage.setItem(scope + ':second', JSON.stringify(record('second')));
    expect(pendingGovernanceRecords(localStorage, scope, 'wallet')).toEqual([record('second')]);
    removeGovernanceRecord(localStorage, scope, 'second');
    expect(localStorage.getItem(scope)).toBe('{');
  });

  it('旧单条记录继续按原请求识别，与新记录去重', () => {
    localStorage.setItem(scope, JSON.stringify(record('first')));
    localStorage.setItem(scope + ':first', JSON.stringify(record('first')));
    localStorage.setItem(scope + ':second', JSON.stringify(record('second')));
    expect(pendingGovernanceRecords(localStorage, scope, 'wallet')).toHaveLength(2);
    removeGovernanceRecord(localStorage, scope, 'first');
    expect(localStorage.getItem(scope)).toBeNull();
    expect(pendingGovernanceRecords(localStorage, scope, 'wallet')).toEqual([record('second')]);
  });
});


it('访客打开原提案，点击表决后才按原机构、提案、岗位和选择核验并提交', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const container = document.createElement('div');
  document.body.append(container);
  const root = createRoot(container);
  const auth = {
    accessToken: 'ballot.fixture', institutionCidNumber: 'fixture', personCid: 'person',
    walletEpoch: 'epoch', roleCodes: [], scopeProvinceNames: [], accountId: 'wallet', institutionCode: 'NRC',
    setupRequired: false, familyName: '', givenName: '',
  };
  authorize.mockReturnValue(auth);
  scan.mockResolvedValue({ accountId: 'wallet', signature: 'fixture-signature' });
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (input) => {
    const url = new URL(String(input), 'https://fixture.test');
    const view = url.searchParams.get('view');
    const data = walletResponse(url.pathname) ?? (view === 'institutions' ? [{ cid: 'fixture' }]
      : view === 'proposals' ? { items: [{ proposalId: '7', displayId: '提案7', summary: '公开摘要' }] }
      : view === 'proposal' ? { meta: { proposalId: '7' }, voteRoles: ['COMMITTEE_MEMBER'],
          frozenVoteView: { scopeError: null, profileError: null, roles: [
            { cidNumber: 'fixture', roleCode: 'COMMITTEE_MEMBER', roleName: '委员', historicalWallets: false, error: null,
              voters: [{ personCid: 'CN220-CTZN2-198805200-2026', accountId: '0x' + '22'.repeat(32), vote: null,
                voteError: null, balanceFen: '123456', profile: { familyName: '原', givenName: '持票人',
                  source: '创世', termRequired: false, termStart: 0, termEnd: 0 } }] },
            { cidNumber: 'fixture', roleCode: 'LR', roleName: null, historicalWallets: true, error: null,
              voters: [{ personCid: null, accountId: '0x' + '33'.repeat(32), vote: true,
                voteError: null, balanceFen: null, profile: null }] },
          ] } }
      : url.pathname.endsWith('/prepare') ? { requestId: 'request-vote', signRequest: '{}' } : { txHash: 'fixture-tx' });
    return new Response(JSON.stringify({ code: 0, data }));
  });
  async function click(name: string) {
    const button = [...document.querySelectorAll('button')].find(button => button.textContent === name || button.getAttribute('aria-label') === name);
    expect(button).toBeDefined();
    await act(async () => button!.click());
  }
  try {
    await act(async () => root.render(<NrcPublicWorkspace />));
    await click('查看提案 提案7');
    expect(container.querySelector('[aria-label="提案详情"]')?.textContent).toContain('公开摘要');
    expect(authorize).not.toHaveBeenCalled();
    expect(container.textContent).not.toContain('管理员投票状态');
    const voters = container.querySelector('[aria-label="提案人员"]')!;
    const cards = [...voters.querySelectorAll('article')];
    expect(cards).toHaveLength(2);
    expect(cards[0].textContent).toContain('原持票人');
    expect(cards[0].textContent).toContain('绑定主账户');
    expect(cards[0].textContent).toContain('1,234.56');
    expect(cards[0].textContent).toContain('未投票');
    expect(cards[1].textContent).toContain('历史账户');
    expect(cards[1].textContent).toContain('赞成');
    expect(fetcher.mock.calls.every(([url]) => String(url).includes('/public?'))).toBe(true);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    await click('反对');
    expect(document.body.textContent).not.toContain('统一扫码登录');
    expect(authorize).not.toHaveBeenCalled();
    await click('核对并签名');
    await click('扫描签名钱包账户码');
    const challenge = fetcher.mock.calls.find(([path]) => String(path).endsWith('/auth/qr/sign-request'));
    expect(JSON.parse(String(challenge?.[1]?.body)).historicalBallot).toEqual({
      institutionCid: 'fixture', proposalId: '7', role: 'COMMITTEE_MEMBER', approve: false,
    });
    authorize.mockReturnValueOnce({ ...auth, institutionCidNumber: 'other-province' });
    await click('扫描验证响应');
    expect(document.body.textContent).toContain('本次签名需要当前机构对应的钱包或原提案票据');
    expect(fetcher.mock.calls.some(([url]) => String(url).endsWith('/prepare'))).toBe(false);
    await click('扫描验证响应');
    await click('签名并投反对票');
    const prepared = fetcher.mock.calls.find(([url]) => String(url).endsWith('/prepare'));
    expect(JSON.parse(String(prepared?.[1]?.body))).toEqual({ kind: 'vote', role: 'COMMITTEE_MEMBER', input: { id: '7', approve: false } });
    expect(fetcher.mock.calls.some(([url]) => String(url).endsWith('/api/node/chain/submit'))).toBe(true);
  } finally {
    await act(async () => root.unmount());
    container.remove();
    fetcher.mockRestore();
    authorize.mockReset();
    scan.mockReset();
    vi.unstubAllGlobals();
  }
});

it('发起提案先填写公开表单，核对后才验证本机构签名钱包', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const container = document.createElement('div');
  document.body.append(container);
  const root = createRoot(container);
  const auth = {
    accessToken: 'fixture-session', institutionCidNumber: 'fixture', personCid: 'person',
    walletEpoch: 'epoch', roleCodes: ['COMMITTEE_MEMBER'], scopeProvinceNames: [],
    accountId: 'wallet', institutionCode: 'NRC', setupRequired: false, familyName: '', givenName: '',
  };
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async input => {
    const path = String(input);
    const data = walletResponse(path) ?? (path.includes('view=institutions') ? [{ cid: 'fixture' }]
      : path.includes('view=options') ? { recipients: [
        { shortName: '中枢省储委会', cidNumber: 'ZS001-PRC0E-016974075-2026', accountId: '0x54bad80b12cedbf7a1569fb96d18d90c4793949a356eb16c6304841af81001dd' },
        { shortName: '岭南省储委会', cidNumber: 'LN001-PRC05-773405642-2026', accountId: '0x' + '22'.repeat(32) },
        { shortName: '广东省储委会', cidNumber: 'GD001-PRC0V-067440774-2026', accountId: '0x' + '33'.repeat(32) },
        { shortName: '广西省储委会', cidNumber: 'GX001-PRC0N-100000000-2026', accountId: '0x' + '44'.repeat(32) },
      ] } : { items: [] });
    return new Response(JSON.stringify({ code: 0, data }));
  });
  async function click(name: string) {
    const button = [...document.querySelectorAll('button')].find(button => button.textContent === name || button.getAttribute('aria-label') === name);
    expect(button).toBeDefined();
    await act(async () => button!.click());
  }
  try {
    await act(async () => root.render(<NrcPublicWorkspace />));
    await click('决议发行');
    const form = document.querySelector<HTMLFormElement>('form[aria-label="决议发行"]')!;
    expect(form.closest<HTMLElement>('.ant-modal')?.style.width).toBe('min(960px, 96vw)');
    expect(form.querySelectorAll('.nrc-issuance-grid article')).toHaveLength(4);
    expect([...form.querySelectorAll('.nrc-issuance-grid article strong')].map(node => node.textContent))
      .toEqual(['中枢省储委会', '岭南省储委会', '广东省储委会', '广西省储委会']);
    expect(document.head.textContent + container.textContent).toContain('repeat(3, minmax(0, 1fr))');
    expect(form.textContent).toContain('中枢省储委会');
    expect(form.textContent).toContain('w5DVtx393TEGb3WVvzMxm2HaFWoRxvb6KoRncav5RH97FMYcv');
    expect(form.textContent).not.toContain('0x54bad80b');
    expect(document.body.textContent).not.toContain('统一扫码登录');
    expect(document.body.textContent).not.toContain('扫描签名钱包账户码');
    expect(fetcher.mock.calls.every(([url]) => String(url).includes('/public?'))).toBe(true);
    (form.elements.namedItem('reason') as HTMLTextAreaElement).value = '测试原因';
    const amount = form.querySelector<HTMLInputElement>('.nrc-issuance-grid input')!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(amount, '1234');
      amount.dispatchEvent(new Event('input', { bubbles: true }));
    });
    expect(amount.value).toBe('1,234');
    await act(async () => form.dispatchEvent(new Event('submit', {bubbles: true, cancelable: true})));
    await click('扫描签名钱包账户码');
    authorize.mockReturnValueOnce({ ...auth, institutionCidNumber: 'other' });
    await click('扫描验证响应');
    expect(document.body.textContent).toContain('本次签名需要当前机构对应的钱包或原提案票据');
    authorize.mockReturnValueOnce(auth);
    await click('扫描验证响应');
    expect(document.body.textContent).toContain('确认交易并签名');
    expect(document.querySelector('[data-citizen-login-card]')).toBeNull();
    expect(fetcher.mock.calls.some(([url]) => String(url).endsWith('/prepare'))).toBe(false);
  } finally {
    await act(async () => root.unmount());
    container.remove();
    fetcher.mockRestore();
    authorize.mockReset();
    vi.unstubAllGlobals();
  }
});

it('公开任职卡片只在点击激活后请求挑战，收到对应回执才显示已激活', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const container = document.createElement('div');
  document.body.append(container);
  const root = createRoot(container);
  let activated = false;
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (path, init) => {
    const url = new URL(String(path), 'https://fixture.test');
    expect(new Headers(init?.headers).has('authorization')).toBe(false);
    const view = url.searchParams.get('view');
    let data: unknown;
    if (view === 'institutions') data = [{ cid: 'fixture' }];
    else if (view === 'proposals') data = { items: [] };
    else if (view === 'roster') data = { cid: 'fixture', roleCode: 'COMMITTEE_MEMBER',
      roleActive: true, seats: 2, termRequired: true, assignments: [{
        personCid: 'person', familyName: '测试', givenName: '人员', accountId: 'wallet', balanceFen: '0',
        effective: true, activated, termStart: 1, termEnd: 2,
      }] };
    else {
      expect(url.pathname).toBe('/api/onstate/nrc/governance/activation');
      expect(url.searchParams.get('cid')).toBe('fixture');
      const payload = JSON.parse(String(init?.body));
      if (payload.action === 'begin') {
        expect(payload).toEqual({ action: 'begin', person: 'person' });
        data = { requestId: 'activation', requestJson: JSON.stringify({ i: 'activation', e: Math.floor(Date.now() / 1000) + 60 }) };
      } else {
        expect(payload).toEqual({ action: 'verify', person: 'person', request_id: 'activation', response: 'fixture-wallet-code' });
        activated = true;
        data = { activated };
      }
    }
    return new Response(JSON.stringify({ code: 0, data }));
  });
  async function click(label: string) {
    const button = [...document.querySelectorAll('button')].find(item => item.textContent === label);
    expect(button).toBeDefined();
    await act(async () => button!.click());
  }
  try {
    await act(async () => root.render(<NrcPublicWorkspace />));
    await click('任职管理');
    const seats = container.querySelectorAll('article');
    expect(seats).toHaveLength(2);
    expect(seats[1].querySelector('button')).toBeNull();
    expect(fetcher.mock.calls.every(([path]) => !String(path).includes('/activation?'))).toBe(true);
    await click('激活');
    expect(container.textContent).not.toContain('已激活');
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain('激活 · 委员');
    await click('扫描激活签名');
    expect(container.textContent).toContain('已激活');
    expect(document.querySelector('[data-citizen-login-card]')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    container.remove();
    fetcher.mockRestore();
    vi.unstubAllGlobals();
  }
});

it('取消回扫不提交，网络中断后仅续办浏览器保存的原请求', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const container = document.createElement('div');
  const root = createRoot(container);
  const auth = {
    accessToken: 'fixture', institutionCidNumber: 'fixture', personCid: 'person', walletEpoch: 'epoch',
    roleCodes: ['DIRECTOR'], scopeProvinceNames: [], accountId: 'wallet', institutionCode: 'PRB',
    setupRequired: false, familyName: '', givenName: '',
  };
  const base = '/api/onstate/prb/governance';
  const key = `onstate-governance:${JSON.stringify(['fixture', 'person', 'wallet', 'epoch'])}:original`;
  const submissions: unknown[] = [];
  let status = 'unknown';
  scan.mockReset();
  scan.mockRejectedValueOnce(new Error('关闭测试扫码')).mockResolvedValueOnce({ accountId: 'wallet', signature: 'fixture-signature' });
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (input, init) => {
    const url = new URL(String(input), 'https://onstate.example');
    if (url.pathname === base + '/prepare') {
      expect(init?.method).toBe('POST');
      expect(JSON.parse(String(init?.body))).toEqual({ kind: 'destroy', role: 'DIRECTOR', input: { amount: '1' } });
      return new Response(JSON.stringify({ code: 0, data: { requestId: 'original', signRequest: '{}' } }));
    }
    if (url.pathname === '/api/node/chain/submit') {
      submissions.push(JSON.parse(String(init?.body)));
      if (submissions.length === 1) throw new TypeError('测试断线');
      return new Response(JSON.stringify({ code: 0, data: { txHash: 'fixture-tx' } }));
    }
    if (url.pathname === base + '/receipt') {
      expect(url.searchParams.get('requestId')).toBe('original');
      expect(url.searchParams.get('accountId')).toBe('wallet');
      return new Response(JSON.stringify({ code: 0, data: { status } }));
    }
    expect(url.pathname).toBe(base + '/proposals');
    return new Response(JSON.stringify({ code: 0, data: {
      proposals: { items: [], nextStartId: null }, payments: { items: [], nextCursor: null },
    } }));
  });
  function Fixture() {
    const flow = useGovernanceFlow(auth, base);
    return <>{flow.feedback}{flow.pendingRecords}<button disabled={flow.blocked}
      onClick={() => void flow.act(() => flow.prepare('destroy', 'DIRECTOR', { amount: '1' }))}>准备</button></>;
  }
  async function click(text: string) {
    const button = Array.from(container.querySelectorAll('button')).find(candidate => candidate.textContent === text)!;
    await act(async () => button.click());
  }
  try {
    await act(async () => root.render(<Fixture />));
    await click('准备');
    expect(container.textContent).toContain('关闭测试扫码');
    expect(submissions).toHaveLength(0);
    expect(localStorage.getItem(key)).toBeNull();

    await click('准备');
    expect(container.textContent).toContain('结果未知');
    expect(submissions).toHaveLength(1);
    expect(localStorage.getItem(key)).not.toBeNull();
    await click('恢复原交易');
    expect(submissions).toHaveLength(1);

    status = 'pending';
    await click('恢复原交易');
    expect(submissions).toEqual(Array.from({ length: 2 }, () => ({
      requestId: 'original', accountId: 'wallet', signature: 'fixture-signature',
    })));
    expect(localStorage.getItem(key)).toBeNull();
    expect(container.textContent).toContain('链上已确认');
  } finally {
    await act(async () => root.unmount());
    fetcher.mockRestore();
    scan.mockReset();
    vi.unstubAllGlobals();
  }
});

const operationLayout = JSON.parse(readFileSync(join(import.meta.dirname, 'layout.json'), 'utf8')).operationDialog;

it.each([true, false])('标题栏操作、遮罩关闭与草稿保护（简单=%s）', async (dismissible) => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const container = document.createElement('div');
  document.body.append(container);
  const root = createRoot(container);
  const close = vi.fn();
  const submit = vi.fn();
  function Dialog() {
    const [open, setOpen] = useState(true);
    return <OperationModal open={open} title="测试操作" directCancel dismissible={dismissible}
      onCancel={() => { close(); setOpen(false); }}>
      <form id="operation-test" onSubmit={event => { event.preventDefault(); submit(); }}>
        <input aria-label="金额" />
        <OperationAction><button form="operation-test" type="submit">确认</button></OperationAction>
      </form>
    </OperationModal>;
  }
  const dialog = () => document.querySelector('[role="dialog"]')!;
  const action = (label: string) => [...dialog().querySelectorAll('button')].find(button => button.textContent === label)!;
  try {
    await act(async () => root.render(<Dialog />));
    const title = dialog().querySelector('[data-operation-title]')!;
    expect([...title.parentElement!.children].map(cell => cell.textContent)).toEqual(operationLayout.header);
    expect((title as HTMLElement).style.textAlign).toBe('center');
    expect(dialog().querySelector<HTMLElement>('.ant-modal-header')?.style.borderBottomWidth).toBe('1px');
    expect(dialog().querySelector('.ant-modal-footer')).toBeNull();
    expect(dialog().querySelector('.ant-modal-body button')).toBeNull();
    await act(async () => action('确认').click());
    expect(submit).toHaveBeenCalledOnce();
    const input = dialog().querySelector('input')!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, '150');
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    const overlay = dialog().closest('.ant-modal-wrap')!;
    await act(async () => (overlay as HTMLElement).click());
    expect(close).toHaveBeenCalledTimes(dismissible ? 1 : 0);
    if (!dismissible) {
      await act(async () => overlay.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', keyCode: 27, bubbles: true })));
      expect(close).not.toHaveBeenCalled();
      await act(async () => action('取消').click());
      expect(close).toHaveBeenCalledOnce();
    }
  } finally {
    await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
  }
});

it('只有多岗位显示选择器，请求值与可见岗位名称分别核对', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const container = document.createElement('div');
  const root = createRoot(container);
  const options = [roleOption('COMMITTEE_MEMBER'), roleOption('DIRECTOR')];
  try {
    await act(async () => root.render(<RoleSelect label="岗位" name="role" options={[]} />));
    expect(container.querySelector('select')).toBeNull();
    expect(container.textContent).toContain('无可用岗位');
    await act(async () => root.render(<RoleSelect label="岗位" name="role" options={options.slice(0, 1)} />));
    expect(container.querySelector('select')).toBeNull();
    expect(container.textContent).toBe('岗位：委员');
    expect(container.querySelector('input')?.value).toBe('COMMITTEE_MEMBER');
    await act(async () => root.render(<RoleSelect label="岗位" name="role" options={options} />));
    expect([...container.querySelectorAll('option')].map(option => option.text)).toEqual(operationLayout.roleOptions);
    expect(container.textContent).not.toMatch(/COMMITTEE_MEMBER|DIRECTOR/);
  } finally {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  }
});
