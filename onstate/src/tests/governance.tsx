// 回执按请求归档，旧版单条记录也能继续核对。
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { pendingGovernanceRecords, removeGovernanceRecord, ReserveGovernance } from '../../../node/frontend/on/governance';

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
    await act(async () => root.render(<ReserveGovernance auth={auth} module="nrc"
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
