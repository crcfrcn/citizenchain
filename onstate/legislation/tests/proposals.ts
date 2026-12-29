import { describe, expect, it, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { dirname, join, normalize } from 'node:path';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/Context';
import { SECURITY_GRANT_HEADER, PASSKEY_ASSERTION_HEADER, passkeySubmitHeaders, securityGrantSubmitHeaders, commitAdminAction, rustConst } from '@citizenchain/onstate-platform/testing';
import { EMPTY_CAPABILITIES } from '@citizenchain/onstate-platform/workspace/modules';

// 验证法律提案真实请求及一次Passkey准备失败不自动重试。 / Verify the real request of the legal proposal and a password preparation failure will not be automatically retryed.


describe('立法提案真实请求', () => {
const auth = { accessToken: 'test-session', accountId: '0x' + '11'.repeat(32) } as never;
it('立法提案准备等待一次Passkey，保留请求且失败不重试', async () => {
    const { assertPasskey } = await import('@citizenchain/onstate-platform/authentication/passkeyClient');
    const { prepareInstitutionGovernance } = await import('@citizenchain/onstate-platform/institutions/governance');
    const { proposeLegislation, castRepresentativeVote } = await import('../frontend/proposals');
    const governance = { cidNumber: 'fixture-institution', proposerRoleCode: 'REPRESENTATIVE' };
    const legislation: import('../frontend/proposals').ProposeLawInput = {
      lawAction: 'enact', proposerRoleCode: 'REPRESENTATIVE', tier: 1,
      voteType: 2, title: '测试法律', chapters: [], effectiveAt: 1000, lawId: null,
    };
    const operations = [{ path: '/api/onstate/legislation/propose', payload: legislation, run: () => proposeLegislation(auth, legislation) }];
    const assertion = vi.mocked(assertPasskey);
    const fetcher = vi.spyOn(globalThis, 'fetch');
    const prepared = { requestId: 'fixture-request', signRequest: 'fixture-sign-request' };
    try {
      for (const operation of operations) {
        assertion.mockReset(); fetcher.mockReset();
        let complete!: (value: string) => void;
        assertion.mockReturnValueOnce(new Promise<string>(resolve => { complete = resolve; }));
        fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 0, data: prepared })));
        const pending = operation.run();
        expect(assertion).toHaveBeenCalledTimes(1);
        expect(assertion).toHaveBeenCalledWith(auth);
        expect(fetcher).not.toHaveBeenCalled();
        complete('fake-passkey-assertion');
        await expect(pending).resolves.toEqual(prepared);
        expect(fetcher).toHaveBeenCalledTimes(1);
        const [path, init] = fetcher.mock.calls[0];
        const headers = new Headers(init?.headers);
        expect(path).toBe(operation.path);
        expect(init?.method).toBe('POST');
        expect(headers.get('authorization')).toBe('Bearer test-session');
        expect(headers.get('content-type')).toBe('application/json');
        expect(headers.get(PASSKEY_ASSERTION_HEADER)).toBe('fake-passkey-assertion');
        expect(headers.has(SECURITY_GRANT_HEADER)).toBe(false);
        expect(JSON.parse(String(init?.body))).toEqual(operation.payload);

        for (const failure of [new Error('cancelled'), new Error('verification failed')]) {
          assertion.mockReset(); fetcher.mockClear();
          assertion.mockRejectedValueOnce(failure);
          await expect(operation.run()).rejects.toBe(failure);
          expect(assertion).toHaveBeenCalledTimes(1);
          expect(fetcher).not.toHaveBeenCalled();
        }
        assertion.mockReset(); fetcher.mockClear();
        assertion.mockResolvedValueOnce('fake-passkey-assertion');
        fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 2003, message: 'denied' }), { status: 403 }));
        await expect(operation.run()).rejects.toThrow('denied');
        expect(assertion).toHaveBeenCalledTimes(1);
        expect(fetcher).toHaveBeenCalledTimes(1);
      }
    } finally {
      assertion.mockReset(); assertion.mockResolvedValue('fake-passkey-assertion');
      fetcher.mockRestore();
    }
  });
});


describe('机构资金治理沿用原岗位权限',()=>{
  const browserTest=process.env.ONSTATE_TEST_DOM?it:it.skip;
  browserTest('立法页面的发起立法权限不会开启资金转账',async()=>{
    const {createRequire}=await import('node:module');const {JSDOM}=createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
    const dom=new JSDOM('<div id="funds-legislation"></div>',{url:'https://onstate.example.invalid/',pretendToBeVisual:true});
    const style=dom.window.getComputedStyle.bind(dom.window);dom.window.getComputedStyle=(element:Element)=>style(element);
    for(const key of ['window','document','navigator','sessionStorage','HTMLElement','HTMLBodyElement','Element','ShadowRoot','SVGElement','getComputedStyle','Node','MutationObserver','requestAnimationFrame','cancelAnimationFrame'])vi.stubGlobal(key,dom.window[key]);
    dom.window.matchMedia=()=>({matches:false,addListener(){},removeListener(){},addEventListener(){},removeEventListener(){},dispatchEvent(){return false;}});vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT',true);
    const React=await import('react'),{createRoot}=await import('react-dom/client'),{LegislationView}=await import('../frontend/proposals');
    const {WorkbenchLayout}=await import('../../../node/frontend/on/controls');
    const {workspaceLayout}=await import('@citizenchain/onstate-platform/controls/cardStyles');
    const cid='fixture-legislative-institution';
    const fetcher=vi.spyOn(globalThis,'fetch').mockImplementation(async(path)=>new Response(JSON.stringify({code:0,data:String(path).endsWith('/funds')?{cidNumber:cid,accounts:[],canTransfer:false,canSafety:false,minimumBalanceFen:'1',blockHash:'0x01'}:String(path).includes('/funds/proposals')?{items:[],nextCursor:null,blockHash:'0x01'}:[]})));
    const root=createRoot(document.getElementById('funds-legislation')!);
    try {
      const auth: AdminAuth = {
        accessToken: 'fixture', accountId: '0x' + '11'.repeat(32),
        institutionCidNumber: cid, institutionCode: 'NPC', roleCodes: ['REPRESENTATIVE'],
        personCid: 'fixture-person', walletEpoch: '1', scopeProvinceNames: [],
        setupRequired: false, familyName: '合成', givenName: '人员',
        capabilities: { ...EMPTY_CAPABILITIES, canProposeLegislation: true },
      };
      await React.act(async()=>{root.render(React.createElement(WorkbenchLayout.Provider,{value:workspaceLayout},React.createElement(LegislationView,{auth})));await new Promise(r=>setTimeout(r,35));});
      await React.act(async()=>{await new Promise(r=>setTimeout(r,35));});
      for(const label of ['转账'])expect([...document.querySelectorAll<HTMLButtonElement>('button')].find(button=>(button.textContent??'').replace(/\s/g,'')===label)?.disabled).toBe(true);
      expect(fetcher.mock.calls.some(([path])=>String(path).endsWith('/funds'))).toBe(true);
      expect(fetcher.mock.calls.every(([path])=>!String(path).endsWith('/prepare'))).toBe(true);
    }finally{await React.act(async()=>root.unmount());fetcher.mockRestore();dom.window.close();vi.unstubAllGlobals();}
  });
});

// 验证代表表决请求、Passkey等待及u128提案编号完整传递。 / Verify the complete delivery of the representative voting request, Passkey waiting and u128 proposal number.


describe('代表表决真实请求', () => {
const auth = { accessToken: 'test-session', accountId: '0x' + '11'.repeat(32) } as never;
it('代表表决准备等待一次Passkey，保留请求且失败不重试', async () => {
    const { assertPasskey } = await import('@citizenchain/onstate-platform/authentication/passkeyClient');
    const { prepareInstitutionGovernance } = await import('@citizenchain/onstate-platform/institutions/governance');
    const { proposeLegislation, castRepresentativeVote } = await import('../frontend/proposals');
    const governance = { cidNumber: 'fixture-institution', proposerRoleCode: 'REPRESENTATIVE' };
    const legislation: import('../frontend/proposals').ProposeLawInput = {
      lawAction: 'enact', proposerRoleCode: 'REPRESENTATIVE', tier: 1,
      voteType: 2, title: '测试法律', chapters: [], effectiveAt: 1000, lawId: null,
    };
    const operations = ['0', '7', '9007199254740993', '18446744073709551616', '340282366920938463463374607431768211455'].map(proposalId => ({
      path: '/api/onstate/legislation/representative-vote',
      payload: { proposalId, voterRoleCode: 'REPRESENTATIVE', approve: true },
      run: () => castRepresentativeVote(auth, proposalId, 'REPRESENTATIVE', true),
    }));
    const assertion = vi.mocked(assertPasskey);
    const fetcher = vi.spyOn(globalThis, 'fetch');
    const prepared = { requestId: 'fixture-request', signRequest: 'fixture-sign-request' };
    try {
      for (const operation of operations) {
        assertion.mockReset(); fetcher.mockReset();
        let complete!: (value: string) => void;
        assertion.mockReturnValueOnce(new Promise<string>(resolve => { complete = resolve; }));
        fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 0, data: prepared })));
        const pending = operation.run();
        expect(assertion).toHaveBeenCalledTimes(1);
        expect(assertion).toHaveBeenCalledWith(auth);
        expect(fetcher).not.toHaveBeenCalled();
        complete('fake-passkey-assertion');
        await expect(pending).resolves.toEqual(prepared);
        expect(fetcher).toHaveBeenCalledTimes(1);
        const [path, init] = fetcher.mock.calls[0];
        const headers = new Headers(init?.headers);
        expect(path).toBe(operation.path);
        expect(init?.method).toBe('POST');
        expect(headers.get('authorization')).toBe('Bearer test-session');
        expect(headers.get('content-type')).toBe('application/json');
        expect(headers.get(PASSKEY_ASSERTION_HEADER)).toBe('fake-passkey-assertion');
        expect(headers.has(SECURITY_GRANT_HEADER)).toBe(false);
        expect(JSON.parse(String(init?.body))).toEqual(operation.payload);

        for (const failure of [new Error('cancelled'), new Error('verification failed')]) {
          assertion.mockReset(); fetcher.mockClear();
          assertion.mockRejectedValueOnce(failure);
          await expect(operation.run()).rejects.toBe(failure);
          expect(assertion).toHaveBeenCalledTimes(1);
          expect(fetcher).not.toHaveBeenCalled();
        }
        assertion.mockReset(); fetcher.mockClear();
        assertion.mockResolvedValueOnce('fake-passkey-assertion');
        fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 2003, message: 'denied' }), { status: 403 }));
        await expect(operation.run()).rejects.toThrow('denied');
        expect(assertion).toHaveBeenCalledTimes(1);
        expect(fetcher).toHaveBeenCalledTimes(1);
      }
    } finally {
      assertion.mockReset(); assertion.mockResolvedValue('fake-passkey-assertion');
      fetcher.mockRestore();
    }
  });
});


it('提案进度URL完整保留十进制u128字符串', async () => {
  const { getProposalState } = await import('../frontend/proposals');
  const auth = { accessToken: 'test-session' } as never;
  const fetcher = vi.spyOn(globalThis, 'fetch');
  try {
    for (const proposalId of ['0', '9007199254740993', '18446744073709551616', '340282366920938463463374607431768211455']) {
      fetcher.mockReset();
      fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 0, data: { proposalId } })));
      expect((await getProposalState(auth, proposalId)).proposalId).toBe(proposalId);
      expect(fetcher.mock.calls[0][0]).toBe(`/api/onstate/legislation/proposals/${proposalId}`);
    }
  } finally { fetcher.mockRestore(); }
});

it('立法进度查询保留公告到期的 410 状态', async () => {
  const { getProposalState } = await import('../frontend/proposals');
  const auth = { accessToken: 'test-session' } as never;
  const fetcher = vi.spyOn(globalThis, 'fetch').mockResolvedValueOnce(new Response(
    JSON.stringify({ code: 1005, message: '提案公告期已结束' }),
    { status: 410 },
  ));
  try {
    await expect(getProposalState(auth, '0')).rejects.toMatchObject({
      status: 410,
      code: 1005,
      message: '提案公告期已结束',
    });
  } finally {
    fetcher.mockRestore();
  }
});

it('已打开的立法公告详情暂时读取失败后自动恢复，到期后停止刷新', async () => {
  const React = await import('react');
  const { createRoot } = await import('react-dom/client');
  const { ProposalProgressView } = await import('../frontend/laws');
  const container = document.createElement('div');
  document.body.appendChild(container);
  const root = createRoot(container);
  const auth = { accessToken: 'test-session' } as AdminAuth;
  const state = {
    proposalId: '0', kind: 2, stage: 10, status: 3, representativeRule: 0,
    currentBody: 0, voteProcedure: 0, needsGuard: false, representativeBodies: [],
    startBlock: 1, endBlock: 7201, announcementEnd: 21703,
    representativeTally: { yes: 1, no: 0 }, referendumTally: { yes: 0, no: 0 },
  };
  const response = () => new Response(JSON.stringify({ code: 0, data: state }));
  const fetcher = vi.spyOn(globalThis, 'fetch')
    .mockResolvedValueOnce(response())
    .mockRejectedValueOnce(new Error('合成连接中断'))
    .mockResolvedValueOnce(response())
    .mockResolvedValueOnce(new Response(JSON.stringify({ code: 1005, message: '提案公告期已结束' }), { status: 410 }));
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('matchMedia', (media: string) => ({
    media, matches: false, addListener() {}, removeListener() {},
    addEventListener() {}, removeEventListener() {}, dispatchEvent() { return false; },
  }));
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
  try {
    await React.act(async () => root.render(React.createElement(ProposalProgressView, { auth })));
    const input = container.querySelector('input')!;
    await React.act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, '0');
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    const query = [...container.querySelectorAll('button')].find(button => button.textContent?.includes('查询进度'))!;
    expect(query.disabled).toBe(false);
    await React.act(async () => query.click());
    expect(container.textContent).toContain('公告截止区块 21703');

    const advance = () => React.act(async () => { await vi.advanceTimersByTimeAsync(5000); });
    await advance();
    expect(container.textContent).toContain('合成连接中断');
    expect(container.textContent).not.toContain('公告截止区块 21703');
    await advance();
    expect(container.textContent).toContain('公告截止区块 21703');
    expect(container.textContent).not.toContain('合成连接中断');
    await advance();
    expect(container.textContent).toContain('提案公告期已结束');
    expect(container.textContent).not.toContain('公告截止区块 21703');
    await advance();
    expect(fetcher).toHaveBeenCalledTimes(4);
  } finally {
    await React.act(async () => root.unmount());
    container.remove();
    fetcher.mockRestore();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  }
});

it('立法弹窗仅显示可以发起本操作的岗位名称，第二个有效岗位才显示选择', async () => {
  const React = await import('react');
  const { createRoot } = await import('react-dom/client');
  const { LawEditorModal } = await import('../frontend/laws');
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('matchMedia', () => ({ matches: false, addListener() {}, removeListener() {},
    addEventListener() {}, removeEventListener() {} }));
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const auth = {
    institutionCidNumber: 'fixture-institution', personCid: 'fixture-person', roleCodes: ['ROLE_A', 'ROLE_B', 'ROLE_C'],
    accessToken: 'fixture-session',
  } as AdminAuth;
  const role = (roleCode: string, roleName: string, actionCode: number) => ({
    roleCode, roleName, active: true, assignments: [{ effective: true, personCid: auth.personCid }],
    permissions: [{ moduleTag: 'leg-yuan', actionCode, operation: 'PROPOSE' }],
  });
  const roles = [role('ROLE_A', '立法经办人员', 0), role('ROLE_B', '立法审议人员', 0), role('ROLE_C', '修法经办人员', 1)];
  let multiple = false;
  const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async () => new Response(JSON.stringify({
    code: 0, data: { cidNumber: auth.institutionCidNumber, roles: multiple ? roles : [roles[0], roles[2]] },
  })));
  const render = (key: string) => React.act(async () => root.render(React.createElement(LawEditorModal, {
    key, auth, open: true, lawAction: 'enact', tier: 1, voteType: 2, onClose: vi.fn(),
  })));
  const dialog = () => document.querySelector('[role="dialog"]')!;
  const confirm = () => [...dialog().querySelectorAll<HTMLButtonElement>('.ant-modal-header button')].at(-1)!;
  try {
    await render('single');
    expect(dialog().querySelector('select[aria-label="发起岗位"]')).toBeNull();
    expect(dialog().textContent).toContain('发起岗位：立法经办人员');
    expect(confirm().disabled).toBe(false);
    expect(dialog().querySelector('.ant-modal-footer')).toBeNull();
    multiple = true;
    await render('multiple');
    const choice = dialog().querySelector<HTMLSelectElement>('select[aria-label="发起岗位"]')!;
    expect([...choice.options].map(option => option.text)).toEqual(['选择岗位', '立法经办人员', '立法审议人员']);
    expect(dialog().textContent).not.toMatch(/ROLE_[ABC]/);
    expect(confirm().disabled).toBe(true);
    await React.act(async () => {
      choice.value = 'ROLE_B';
      choice.dispatchEvent(new Event('change', { bubbles: true }));
    });
    expect(confirm().disabled).toBe(false);
    expect(fetcher.mock.calls).toHaveLength(2);
  } finally {
    await React.act(async () => root.unmount());
    fetcher.mockRestore();
    element.remove();
    vi.unstubAllGlobals();
  }
});
