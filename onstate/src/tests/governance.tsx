// 回执按请求归档，旧版单条记录也能继续核对。
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { pendingGovernanceRecords, removeGovernanceRecord, GovernanceBallot, useGovernanceFlow } from '../frontend/workspace';

const { scan } = vi.hoisted(() => ({ scan: vi.fn() }));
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


it('历史票据界面只有原提案表决，不请求治理列表及机构资料', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const container = document.createElement('div');
  const root = createRoot(container);
  const fetcher = vi.spyOn(globalThis, 'fetch');
  const auth = {
    accessToken: 'ballot.fixture', institutionCidNumber: 'fixture', personCid: 'person',
    walletEpoch: 'epoch', roleCodes: [], scopeProvinceNames: [], accountId: 'wallet', institutionCode: 'NRC',
    setupRequired: false, familyName: '', givenName: '',
  };
  try {
    await act(async () => root.render(<GovernanceBallot auth={auth} base="/api/onstate/nrc/governance"
      historicalBallot={{ institutionCid: 'fixture', proposalId: '7', role: 'COMMITTEE_MEMBER' }} />));
    expect(container.querySelector('h2')?.textContent).toBe('历史提案 7');
    expect(Array.from(container.querySelectorAll('button'), node => node.textContent)).toEqual(['赞成', '反对']);
    expect(fetcher).not.toHaveBeenCalled();
  } finally {
    await act(async () => root.unmount());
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
