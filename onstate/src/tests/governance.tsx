// 回执按请求归档，旧版单条记录也能继续核对。
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { pendingGovernanceRecords, removeGovernanceRecord, PublicGovernanceWorkbench, useGovernanceFlow } from '../frontend/workspace';

const { scan, authorize } = vi.hoisted(() => ({ scan: vi.fn(), authorize: vi.fn() }));
vi.mock('../../../node/frontend/on/login', async original => {
  const react = await import('react');
  return {
    ...await original<typeof import('../../../node/frontend/on/login')>(),
    LoginView: (props: { historicalBallot?: unknown; onAdminLogin: (auth: unknown) => void }) =>
      react.createElement('button', { onClick: () => props.onAdminLogin(authorize(props.historicalBallot)) }, '模拟钱包扫码'),
  };
});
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
    const data = view === 'institutions' ? [{ cid: 'fixture' }]
      : view === 'proposals' ? { items: [{ proposalId: '7', displayId: '提案7', summary: '公开摘要' }] }
      : view === 'proposal' ? { meta: { proposalId: '7' }, voteRoles: ['COMMITTEE_MEMBER'] }
      : url.pathname.endsWith('/prepare') ? { requestId: 'request-vote', signRequest: '{}' } : { txHash: 'fixture-tx' };
    return new Response(JSON.stringify({ code: 0, data }));
  });
  async function click(name: string) {
    const button = [...document.querySelectorAll('button')].find(button => button.textContent === name);
    expect(button).toBeDefined();
    await act(async () => button!.click());
  }
  try {
    await act(async () => root.render(<PublicGovernanceWorkbench module="nrc" title="国家储委会" actions={[]} render={() => null} />));
    await click('提案7');
    expect(container.querySelector('[aria-label="提案详情"]')?.textContent).toContain('公开摘要');
    expect(authorize).not.toHaveBeenCalled();
    expect(fetcher.mock.calls.every(([url]) => String(url).includes('/public?'))).toBe(true);
    await click('反对');
    expect(authorize).not.toHaveBeenCalled();
    authorize.mockReturnValueOnce({ ...auth, institutionCidNumber: 'other-province' });
    await click('模拟钱包扫码');
    expect(document.body.textContent).toContain('本次操作需要当前机构对应的身份或原提案票据');
    expect(fetcher.mock.calls.every(([url]) => String(url).includes('/public?'))).toBe(true);
    await click('模拟钱包扫码');
    expect(authorize).toHaveBeenCalledWith({ institutionCid: 'fixture', proposalId: '7', role: 'COMMITTEE_MEMBER', approve: false });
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

it('发起提案只在操作弹窗收到本机构的常规身份后显示表单', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const container = document.createElement('div');
  document.body.append(container);
  const root = createRoot(container);
  const render = vi.fn(() => <p>本机构提案表单</p>);
  const auth = {
    accessToken: 'fixture-session', institutionCidNumber: 'fixture', personCid: 'person',
    walletEpoch: 'epoch', roleCodes: ['COMMITTEE_MEMBER'], scopeProvinceNames: [],
    accountId: 'wallet', institutionCode: 'NRC', setupRequired: false, familyName: '', givenName: '',
  };
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async input => {
    const data = String(input).includes('view=institutions') ? [{ cid: 'fixture' }] : { items: [] };
    return new Response(JSON.stringify({ code: 0, data }));
  });
  async function click(name: string) {
    const button = [...document.querySelectorAll('button')].find(button => button.textContent === name);
    expect(button).toBeDefined();
    await act(async () => button!.click());
  }
  try {
    await act(async () => root.render(<PublicGovernanceWorkbench module="nrc" title="国家储委会"
      actions={[{ key: 'issuance', title: '决议发行' }]} render={render} />));
    await click('决议发行');
    expect(render).not.toHaveBeenCalled();
    authorize.mockReturnValueOnce({ ...auth, institutionCidNumber: 'other' });
    await click('模拟钱包扫码');
    expect(render).not.toHaveBeenCalled();
    authorize.mockReturnValueOnce(auth);
    await click('模拟钱包扫码');
    expect(render).toHaveBeenLastCalledWith('issuance', auth);
    expect(document.body.textContent).toContain('本机构提案表单');
    expect(fetcher.mock.calls.some(([url]) => String(url).endsWith('/prepare'))).toBe(false);
  } finally {
    await act(async () => root.unmount());
    container.remove();
    fetcher.mockRestore();
    authorize.mockReset();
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
