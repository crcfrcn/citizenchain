// 验证机构岗位、任职和代表人治理的载荷、身份及真实DOM交互。 / Verify the load, identity and real DOM interaction of institutional positions, positions and representative governance.

import { describe, expect, it, vi } from 'vitest';
import { configurationCanSubmit, dateFromDay, dayFromDate, governanceProposers, buildGovernance, representativeChanges, validateAssignments, getGovernanceState, type GovernanceState, type GovernancePermission, type GovernanceDraft } from '../../../node/frontend/on/orgs';
const anchor = 'CN220-CTZN2-198805200-2026', signer = '0x' + '22'.repeat(32);
const role = { roleCode: 'GOV', roleName: '财务岗位', active: true, fixed: false, assignmentLocked: false, termRequired: false, seats: 2, minAssignments: 0, maxAssignments: 2,
    permissions: [{ moduleTag: 'pri-mgmt', actionCode: 3, operation: 'PROPOSE' as const }],
    assignments: [{ personCid: anchor, termStart: 0, termEnd: 0, active: true, effective: true, sourceLabel: '机构内部治理', sourceRef: '0x01' }] };
const state: GovernanceState = { cidNumber: 'fixture-institution', blockHash: '0x01', blockNumber: 1, currentDay: 20000, moduleTag: 'pri-mgmt', legalRoleCode: 'LR',maxSeats: 64, minimumAdministrators: 2,
    proposerRoles:[{roleCode:'GOV',roleName:'财务岗位'}],registrationStateHash:'0x'+'ab'.repeat(32),governanceThreshold:2,
    roles: [role, { ...role, roleCode: 'LR', roleName: '法定代表人', fixed: true, assignmentLocked: true, seats:1,maxAssignments: 1 }],
    representative: { familyName: '测', givenName: '试', personCid: anchor } };
const auth = { walletEpoch:'1', personCid:anchor,roleCodes:['GOV'],scopeProvinceNames:['贵州省'],setupRequired: false, accessToken: 'fixture-session', accountId: signer, institutionCidNumber: state.cidNumber, institutionCode: 'SFGY', familyName: '测', givenName: '试' };
const administrator = 'SYSTEM_ADINISTRATOR';
const configurationSigners = [
    { roleCode: 'LR', personCid: anchor },
    { roleCode: administrator, personCid: anchor },
    { roleCode: administrator, personCid: 'CN951-CTZN1-539598435-2026' },
    { roleCode: administrator, personCid: 'CN951-CTZN1-539598436-2026' },
    { roleCode: administrator, personCid: 'CN951-CTZN1-539598437-2026' },
];
const configurationState = { ...state, configurationReview: { stateHash: state.registrationStateHash, signers: configurationSigners } };
const configurationAuth = { ...auth, roleCodes: [...auth.roleCodes, 'LR', administrator] };

it('配置允许法代与总名册过半或管理员全签，提交岗位必签且任职不重复', () => {
    const [legal, admin, other] = configurationSigners;
    const canSubmit = (signers: typeof configurationSigners, approvals: typeof configurationSigners,
        actor: (typeof configurationSigners)[number], mode?: 0 | 1) =>
        configurationCanSubmit(signers, approvals, actor, state.minimumAdministrators, mode);
    const minimum = [legal, admin, other];
    expect(canSubmit(minimum, [legal, admin], legal, 0)).toBe(true);
    expect(canSubmit(minimum, [admin, other], admin, 1)).toBe(true);
    expect(canSubmit([admin, other], [admin, other], admin, 1)).toBe(true);
    expect(canSubmit([legal, admin], [legal, admin], legal, 0)).toBe(false);
    expect(canSubmit([legal, admin, admin], [legal, admin], legal, 0)).toBe(false);
    expect(canSubmit(configurationSigners, [legal, admin], legal)).toBe(false);
    expect(canSubmit(configurationSigners, [legal, admin, other], legal)).toBe(true);
    expect(canSubmit(configurationSigners.slice(0, 4), [legal, admin, other], legal)).toBe(true);
    const five = [...configurationSigners, { roleCode: administrator, personCid: 'CN951-CTZN1-539598438-2026' }];
    expect(canSubmit(five, [legal, admin, other], legal)).toBe(false);
    expect(canSubmit(five, [legal, admin, other, configurationSigners[3]], legal)).toBe(true);
    expect(canSubmit(configurationSigners, [admin, other], admin)).toBe(false);
    expect(canSubmit(configurationSigners, [legal], legal)).toBe(false);
    expect(canSubmit(configurationSigners, [legal, legal], legal)).toBe(false);
    expect(canSubmit(configurationSigners, [legal, admin], other)).toBe(false);
    const allAdministrators = configurationSigners.slice(1);
    expect(canSubmit(configurationSigners, allAdministrators, admin)).toBe(true);
    expect(canSubmit(allAdministrators, allAdministrators, admin)).toBe(true);
    expect(canSubmit(configurationSigners, allAdministrators.slice(0, 3), admin)).toBe(false);
    expect(canSubmit(configurationSigners, allAdministrators, admin, 0)).toBe(false);
    expect(canSubmit(configurationSigners, [legal, admin, other], legal, 1)).toBe(false);
    expect(canSubmit(configurationSigners, [legal, admin, other], legal, 0)).toBe(true);
    expect(canSubmit(allAdministrators, allAdministrators, admin, 1)).toBe(true);
    expect(canSubmit(configurationSigners, configurationSigners, admin, 1)).toBe(false);
});

describe('独立治理页载荷及身份边界', () => {
    it('发起岗位限定本次所选，任职直接使用人员CID，其他机构只读', () => {
        expect(governanceProposers(auth, state).map(r => r.roleCode)).toEqual(['GOV']);
        expect(governanceProposers({ ...auth, institutionCidNumber: 'another' } as never, state)).toEqual([]);
        expect(governanceProposers({ ...auth, roleCodes: ['OTHER'] } as never, state)).toEqual([]);
        const input = buildGovernance(state, { assignmentChanges: [{ roleCode: 'GOV', assignments: [{ personCid: anchor, termStart: 0, termEnd: 0 }] }] }, 'GOV');
        expect(input.assignmentChanges?.[0].assignments[0].personCid).toBe(anchor);
        expect(input).not.toHaveProperty('admins');
    });
    it('岗位创建、改名和删除不夹带其他功能，固定岗位及既有权限不可改写', () => {
        const create = buildGovernance(state, { roleMutations: [{ mutation: 'CREATE', roleName: '新岗位', seats:2, permissions: role.permissions, assignments: [] }] }, 'GOV');
        expect(create.roleMutations?.[0]).not.toHaveProperty('roleCode');
        expect(create).not.toHaveProperty('admins');
        expect(create.assignmentChanges).toBeUndefined();
        expect(create.representativeCid).toBeUndefined();
        expect(() => buildGovernance(state, { roleMutations: [{ mutation: 'RENAME', roleCode: 'GOV', roleName: '' }] }, 'GOV')).toThrow('名称');
        expect(() => buildGovernance(state, { roleMutations: [{ mutation: 'RENAME', roleCode: 'LR', roleName: '新名称' }] }, 'GOV')).toThrow('不可');
        expect(() => buildGovernance(state, { roleMutations: [{ mutation: 'RENAME', roleCode: 'GOV', roleName: '新名称', permissions: role.permissions }] }, 'GOV')).toThrow('只允许');
        expect(() => buildGovernance(state, { admins: [] } as never, 'GOV')).toThrow('名单');
        expect(() => buildGovernance(state, {}, 'GOV')).toThrow('没有');
        expect(buildGovernance(state, { roleMutations: [{ mutation: 'DELETE', roleCode: 'GOV' }] }, 'GOV').roleMutations?.[0].mutation).toBe('DELETE');
    });
    it('任职接受有效人员CID，人数和任期规则不能绕过，FRG等专属岗位不走独立入口', () => {
        expect(() => validateAssignments(state, role, [{ personCid: 'outsider', termStart: 0, termEnd: 0 }])).toThrow('CID');
        expect(() => validateAssignments(state, role, [{ personCid: anchor, termStart: 1, termEnd: 2 }])).toThrow('任期');
        expect(() => validateAssignments(state, { ...role, termRequired: true }, [{ personCid: anchor, termStart: 2, termEnd: 1 }])).toThrow('任期');
        expect(() => validateAssignments(state, { ...role, minAssignments: 1 }, [])).toThrow('人数');
        const locked = { ...state, roles: [{ ...role, assignmentLocked: true }] };
        expect(() => buildGovernance(locked, { assignmentChanges: [{ roleCode: 'GOV', assignments: [] }] }, 'GOV')).toThrow('专属');
    });
    it('法定代表人更换和解除同步LR任职，不产生管理员名单变更', () => {
        const set = representativeChanges(state, anchor,'测','试');
        expect(set.representativeCid).toBe(anchor);
        expect(set.assignmentChanges?.[0]).toEqual({ roleCode: 'LR', assignments: [{ personCid: anchor, termStart: 0, termEnd: 0 }] });
        expect(buildGovernance(state, set, 'GOV')).not.toHaveProperty('admins');
        const clear = representativeChanges(state, null);
        expect(clear.clearLegalRepresentative).toBe(true);
        expect(clear.assignmentChanges?.[0].assignments).toEqual([]);
        expect(() => representativeChanges(state, 'outsider')).toThrow('CID');
        expect(() => representativeChanges({ ...state, roles: [role] }, anchor)).toThrow('未配置');
        expect(() => representativeChanges({ ...state, roles: [role, { ...state.roles[1], minAssignments: 1 }] }, null)).toThrow('人数');
    });
    it('UTC日序跨时区不漂移、拒绝不存在的日期', () => {
        for (const date of ['2024-02-29', '2026-11-13', '2027-01-01'])
            expect(dateFromDay(dayFromDate(date))).toBe(date);
        expect(() => dayFromDate('2026-02-29')).toThrow('不存在');
        expect(() => dayFromDate('2026-13-01')).toThrow();
        expect(dateFromDay(0)).toBe('');
    });
    it('同会话读取合并在途请求且只有登录态，不长期缓存', async () => {
        let finish!: (r: Response) => void;
        const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(() => new Promise(resolve => { finish = resolve; }));
        try {
            const first = getGovernanceState(auth, state.cidNumber), second = getGovernanceState(auth, state.cidNumber);
            expect(fetcher).toHaveBeenCalledTimes(1);
            const headers = new Headers(fetcher.mock.calls[0][1]?.headers);
            expect(headers.get('authorization')).toBe('Bearer fixture-session');
            expect(headers.has('x-passkey-assertion')).toBe(false);
            finish(new Response(JSON.stringify({ code: 0, data: state })));
            await Promise.all([first, second]);
            const third = getGovernanceState(auth, state.cidNumber);
            expect(fetcher).toHaveBeenCalledTimes(2);
            finish(new Response(JSON.stringify({ code: 0, data: state })));
            await third;
        }
        finally {
            fetcher.mockRestore();
        }
    });
});
describe('治理独立页面真实DOM交互', () => {
    const browserTest = process.env.ONSTATE_TEST_DOM ? it : it.skip;
    const representativeDraft: GovernanceDraft = {
        title: '确认更换法定代表人', changes: {},
        appointment: { kind: 'representative', personCid: configurationSigners[2].personCid, familyName: '张', givenName: '三' },
        rows: [{ label: '法定代表人', before: anchor, after: configurationSigners[2].personCid }],
    };
    async function mount(options: {
        state?: GovernanceState;
        readonly?: boolean;
        failedRead?: boolean;
        delayedPasskey?: boolean;
        view?: 'roles' | 'assignments' | 'representative' | 'funds' | 'generic';
        appointment?: GovernanceDraft;
        funds?: import('../../../node/frontend/on/accounts').FundsState;
        fundsProposals?: import('../../../node/frontend/on/accounts').FundsProposal[];
        uncertainSubmit?: boolean;
        delayFinalization?: boolean;
        permissionWidths?: { container: number; text: number };
        photo?: { path: string; personCid?: string };
        failedPhoto?: boolean;
        passkeyRegistered?: boolean;
        failedPhotoMetadata?: boolean;
        asAdministrator?: boolean;
        commissioner?: boolean;
        cityCommissioner?: boolean;
        presidential?: boolean;
    } = {}) {
        vi.doUnmock('../../../node/frontend/on/controls');
        vi.resetModules();
        const { createRequire } = await import('node:module');
        const { JSDOM } = createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
        const dom = new JSDOM('<div id="root"></div>', { url: 'https://onstate.example.invalid/', pretendToBeVisual: true });
        // jsdom不实现伪元素布局，本组只验证业务交互，不以模拟值验收视觉尺寸。 / Jsdom does not realize the pseudo-element layout. This group only verifies the business interaction and does not accept the visual size by analog values.
        const computedStyle = dom.window.getComputedStyle.bind(dom.window);
        dom.window.getComputedStyle = (element: Element) => computedStyle(element);
        for (const key of ['window', 'document', 'navigator', 'sessionStorage', 'HTMLElement', 'HTMLBodyElement', 'Element', 'ShadowRoot', 'SVGElement', 'Node', 'MutationObserver', 'getComputedStyle'])
            vi.stubGlobal(key, dom.window[key]);
        dom.window.matchMedia = () => ({ matches: false, addListener() { }, removeListener() { }, addEventListener() { }, removeEventListener() { }, dispatchEvent() { return false; } });
        vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
        const measurements: { mockRestore: () => void }[] = [];
        if (options.permissionWidths) {
            const widths = options.permissionWidths;
            const client = Object.getOwnPropertyDescriptor(dom.window.Element.prototype, 'clientWidth')!.get!;
            const scroll = Object.getOwnPropertyDescriptor(dom.window.Element.prototype, 'scrollWidth')!.get!;
            measurements.push(vi.spyOn(dom.window.Element.prototype, 'clientWidth', 'get').mockImplementation(function(this: Element) {
                return this.classList.contains('permission-summary') ? widths.container : client.call(this);
            }));
            measurements.push(vi.spyOn(dom.window.Element.prototype, 'scrollWidth', 'get').mockImplementation(function(this: Element) {
                return this.classList.contains('permission-summary-text') ? widths.text : scroll.call(this);
            }));
        }
        let releaseKey!: (value: string) => void;
        const commissionerRole = options.cityCommissioner ? 'CITY_REGISTRY_COMMISSIONER'
            : options.commissioner ? 'FEDERAL_REGISTRY_COMMISSIONER' : undefined;
        const assertion = vi.fn(() => options.delayedPasskey ? new Promise<string>(resolve => { releaseKey = resolve; }) : Promise.resolve('fixture-assertion'));
        const signChain = vi.fn(async () => ({ accountId: signer, signature: 'fixture-signature' }));
        let configurationApplied = false;
        let releaseFinalization: (() => void) | undefined;
        const submit = vi.fn(async () => {
            if (options.delayFinalization) await new Promise<void>(resolve => { releaseFinalization = resolve; });
            configurationApplied = true;
            return { txHash: 'fixture-transaction', blockNumber: 2 };
        });
        if (options.uncertainSubmit) submit.mockRejectedValueOnce(new Error('network response lost'));
        const registerPasskey = vi.fn(async () => {});
        const { passkeyClient } = await import('../../../node/frontend/on/auth');
        const passkey = vi.spyOn(passkeyClient, 'assert').mockImplementation(assertion);
        vi.doMock('../../../node/frontend/on/auth', async original => ({ ...await original<typeof import('../../../node/frontend/on/auth')>(),
            usePasskeyRegistration: () => ({ registered: options.passkeyRegistered ?? null, busy: false, register: registerPasskey }),
        }));
        const scannedCid = 'CN220-CTZN2-198805201-2026';
        vi.doMock('../../../node/frontend/on/signing', async original => ({
            ...await original<typeof import('../../../node/frontend/on/signing')>(),
            useChainSign: () => ({ signChain, chainSignModal: null }),
            submitChainSign: submit,
            ScanAccountModal: (props: { onResolved: (wallet: string) => void }) =>
                <button onClick={() => props.onResolved(signer)}>模拟扫描人员账户码</button>,
        }));
        vi.doMock('../../../node/frontend/on/controls', async original => ({ ...await original<typeof import('../../../node/frontend/on/controls')>(), notice: { success: vi.fn(), error: vi.fn() } }));
        let fail = options.failedRead;
        let failPhoto = options.failedPhoto;
        let failMetadata = options.failedPhotoMetadata;
        let chainState = options.state ?? (options.view ? state : configurationState);
        const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (path, init) => {
            const url = new URL(String(path), 'https://onstate.test');
            if (url.pathname.endsWith('/appointment/person')) {
                expect(url.pathname).toBe('/api/node/institutions/' + state.cidNumber + '/appointment/person');
                expect(init?.method ?? 'GET').toBe('GET');
                const wallet = url.searchParams.get('wallet');
                if (wallet) expect(wallet).toBe(signer);
                const personCid = wallet ? scannedCid : url.searchParams.get('personCid');
                return new Response(JSON.stringify({ code: 0, data: { personCid,
                    familyName: personCid === anchor ? '原' : '扫码', givenName: '人员' } }));
            }
            if (String(path).endsWith('/accounts')) return new Response(JSON.stringify({code:0,data:[]}));
            if (String(path).endsWith('/funds')) return new Response(JSON.stringify({code:0,data: options.funds}));
            if (String(path).includes('/funds/proposals')) return new Response(JSON.stringify({code:0,data:{items:options.fundsProposals??[],nextCursor:null,blockHash:'0x01'}}));
            if (String(path).endsWith('/funds/quote')) return new Response(JSON.stringify({code:0,data:{executionFeeFen:'10',operationFeeFen:'10',sourceBalanceFen:'10000',minimumBalanceFen:'1',beneficiaryAccountId:signer,blockHash:'0x01'}}));
            if (String(path).endsWith('/governance')) {
                if (fail) {
                    fail = false;
                    return new Response('unavailable', { status: 503 });
                }
                const current = commissionerRole ? { registryAppointment: true, ...chainState } : chainState;
                const data = configurationApplied
                    ? { ...current, blockNumber: 2,
                        configurationReview: current.configurationReview && { ...current.configurationReview, stateHash: '0x' + 'cd'.repeat(32) },
                        presidentialReview: current.presidentialReview && { ...current.presidentialReview, stateHash: '0x' + 'cd'.repeat(32) } }
                    : current;
                return new Response(JSON.stringify({ code: 0, data }));
            }
            if (String(path).endsWith('/appointment/prepare')) {
                const body = JSON.parse(String(init?.body));
                const signers = commissionerRole ? [
                    { roleCode: commissionerRole, personCid: anchor },
                    configurationSigners[2],
                ] : [];
                return new Response(JSON.stringify({code:0,data:body.signing?.phase === 'verify' ? { verified: true }
                    : body.signing ? {requestId:'fixture-appointment',signRequest:'fixture-appointment-qr'}
                    : {expectedStateHash:chainState.registrationStateHash,signers,blockNumber:chainState.blockNumber}}));
            }
            if ((String(path).endsWith('/configuration/prepare') || String(path).endsWith('/presidential-configuration/prepare')) &&
                JSON.parse(String(init?.body)).signing.phase === 'verify')
                return new Response(JSON.stringify({ code: 0, data: { verified: true } }));
            if (String(path).endsWith('/prepare'))
                return new Response(JSON.stringify({ code: 0, data: { requestId: 'fixture-request', signRequest: 'fixture-request-code' } }));
            if (options.photo && String(path) === options.photo.path) {
                if (failPhoto) { failPhoto = false; return new Response('unavailable', { status: 503 }); }
                return new Response('synthetic-image', { headers: { 'content-type': 'image/png' } });
            }
            if (String(path) === '/api/node/institutions/own') {
                if (failMetadata) { failMetadata = false; return new Response('unavailable', { status: 503 }); }
                return new Response(JSON.stringify({ code: 0, data: { institution: { cidNumber: state.cidNumber,
                    legalRepresentative: { cid_number: options.photo?.personCid ?? (options.state ?? state).representative?.personCid },
                    photoPath: options.photo?.path } } }));
            }
            throw new Error('unexpected request');
        });
        const React = await import('react');
        const { createRoot } = await import('react-dom/client');
        const { WorkbenchLayout } = await import('../../../node/frontend/on/controls');
        const { workspaceLayout } = await import('../frontend/cards');
        const withLayout = (view: import('react').ReactNode) => React.createElement(WorkbenchLayout.Provider,{value:workspaceLayout},view);
        const { RolesView } = await import('../frontend/workspace');
        const { AssignmentsView, GovernanceReview } = await import('../../../node/frontend/on/orgs');
        const { InstitutionFundsPanel } = await import('../../../node/frontend/on/accounts');
        const { GenericWorkspace } = await import('../frontend/workspace');
        const View = (options.view === 'generic' || options.view === 'representative' ? GenericWorkspace
            : options.view === 'funds' ? InstitutionFundsPanel : options.view === 'assignments' ? AssignmentsView : RolesView) as
            import('react').ComponentType<{ auth: typeof auth; cidNumber: string }>;
        const root = createRoot(document.getElementById('root')!);
        const flush = () => React.act(async () => { await new Promise(resolve => setTimeout(resolve, 35)); });
        const actor = options.presidential
            ? { ...auth, institutionCode: 'PRS', institutionCidNumber: 'ZS001-PRS0W-803866330-2026', roleCodes: ['PRESIDENT'] }
            : options.view === 'generic' ? {...auth,workspace:{workspace_title:'测试机构',workspace_sections:[]}} as never
            : options.view === 'representative' ? { ...configurationAuth, workspace: { workspace_title: '测试机构',
                workspace_sections: [{ workspace_section: 'display', workspace_section_title: '显示', workspace_actions: [] }] } } as never
            : options.readonly ? { ...auth, institutionCidNumber: 'other' }
            : options.cityCommissioner ? { ...auth, institutionCode: 'CREG', institutionCidNumber: 'NX013-CREGN-937676656-2026', roleCodes: ['CITY_REGISTRY_COMMISSIONER'] }
            : options.commissioner ? { ...auth, institutionCode: 'FRG', institutionCidNumber: 'ZS001-FRG07-249474503-2026', roleCodes: ['FEDERAL_REGISTRY_COMMISSIONER'] }
            : !options.view || options.asAdministrator ? configurationAuth : auth;
        const view = options.appointment
            ? React.createElement(GovernanceReview, { auth: actor as never,
                state: { registryAppointment: true, ...state, ...options.state }, draft: options.appointment,
                onClose: () => {}, onSubmitted: () => {} })
            : React.createElement(View, { auth: actor, cidNumber: state.cidNumber });
        const element = options.commissioner || options.cityCommissioner
            ? React.createElement((await import('../../registry/frontend/orgs')).RegistryGovernance, { children: view })
            : React.createElement((await import('../frontend/workspace')).OnstateGovernance, { children: view });
        await React.act(async () => { root.render(withLayout(element)); });
        await flush();
        const button = (text: string) => [...document.querySelectorAll('button')].find(b => (b.textContent || '').replace(/\s/g, '') === text) as HTMLButtonElement;
        const click = async (text: string) => { expect(button(text), text).toBeTruthy(); await React.act(async () => button(text).click()); await flush(); };
        const fill = async (label: string, value: string) => {
            const input = document.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
            expect(input).toBeTruthy();
            await React.act(async () => {
                Object.getOwnPropertyDescriptor(dom.window.HTMLInputElement.prototype, 'value')!.set!.call(input, value);
                input.dispatchEvent(new dom.window.Event('input', { bubbles: true }));
            });
            await flush();
        };
        const collect = async (value: string) => {
            const selector = document.querySelector('[aria-label="选择签署岗位和人员"]')!.closest('.ant-select')!.querySelector('.ant-select-selector')!;
            await React.act(async () => selector.dispatchEvent(new dom.window.MouseEvent('mousedown', { bubbles: true })));
            await flush();
            const [code, person] = value.split(' · ');
            const { roleOption } = await import('../../../node/frontend/on/controls');
            const label = roleOption(code, (options.state ?? state).roles.find(role => role.roleCode === code)?.roleName).label;
            const option = [...document.querySelectorAll<HTMLElement>('.ant-select-item-option')].find(element => element.title === `${label} · ${person}`);
            expect(option).toBeTruthy();
            await React.act(async () => option!.click());
            await flush();
            await click('扫码签署所选岗位');
        };
        const confirm = async () => {
            await click('删除');
            expect(button('签名提交配置').disabled).toBe(true);
            await collect(`LR · ${anchor}`);
            expect(button('签名提交配置').disabled).toBe(true);
            await collect(`${administrator} · ${anchor}`);
            expect(button('签名提交配置').disabled).toBe(true);
            await collect(`${administrator} · ${configurationSigners[2].personCid}`);
            expect(button('签名提交配置').disabled).toBe(false);
            await click('签名提交配置');
        };
        const unmount = () => React.act(async () => root.unmount());
        const changeSession = () => React.act(async () => root.render(withLayout(React.createElement(View, { auth: { ...auth, accessToken: 'another-session' }, cidNumber: state.cidNumber }))));
        const changeRole = () => React.act(async () => root.render(withLayout(React.createElement(View, { auth: {...auth,roleCodes:["OTHER"]},cidNumber:state.cidNumber }))));
        const finalize = async () => { expect(releaseFinalization).toBeDefined(); releaseFinalization!(); await flush(); };
        return { finalize, changeRole, changeSession, registerPasskey, assertion, signChain, submit, fetcher, click, fill, collect, confirm, button, flush, unmount,
            setChainState: (next: GovernanceState) => { chainState = next; },
            releaseKey: () => releaseKey('fixture-assertion'), dispose: async () => { await unmount(); fetcher.mockRestore(); passkey.mockRestore(); for (const measurement of measurements) measurement.mockRestore(); vi.doUnmock('../../../node/frontend/on/auth'); vi.doUnmock('../../../node/frontend/on/signing'); vi.doUnmock('../../../node/frontend/on/controls'); dom.window.close(); vi.unstubAllGlobals(); } };
    }

    const fundsAccount=(accountKind:string,index:number)=>({cidNumber:state.cidNumber,accountName:({main:'主账户',pay:'公民付账户',named:'经营账户',stake:'永久质押账户',clearing:'清算账户',safety_fund:'安全基金',he:'和基金',federal_citizen_security_fund:'联邦安全基金'} as Record<string,string>)[accountKind],accountKind:accountKind as import('../../../node/frontend/on/accounts').InstitutionAccount['accountKind'],accountId:'0x'+index.toString(16).padStart(2,'0').repeat(32),balanceFen:'10000',canClose:accountKind==='named',canDelete:accountKind==='named',chainStatus:'ACTIVE_ON_CHAIN' as const,chainTxHash:null,chainBlockNumber:null,creatorAccountId:null,createdAt:null,txHash:null,blockNumber:null});
    const fundsModel={cidNumber:state.cidNumber,accounts:['main','pay','named','stake','clearing'].map(fundsAccount),canTransfer:true,canSafety:true,minimumBalanceFen:'1',blockHash:'0x01'} as import('../../../node/frontend/on/accounts').FundsState;

    for (const registered of [true, false]) {
        browserTest(`任职密钥仅本人行显示${registered ? '更新' : '未设置'}`, async () => {
            const other = 'CN264-CTZN1-298953200-2026';
            const assignments = [...role.assignments, { ...role.assignments[0], personCid: other }];
            const label = registered ? '更新' : '未设置';
            const c = await mount({ view: 'assignments', passkeyRegistered: registered,
                state: { ...state, roles: [{ ...role, assignments }, state.roles[1]] } });
            try {
                const rows = [...document.querySelectorAll('tbody tr[data-row-key]')];
                expect(rows.find(row => row.getAttribute('data-row-key') === anchor)?.querySelector('button')?.textContent?.replace(/\s/g, '')).toBe(label);
                expect(rows.find(row => row.getAttribute('data-row-key') === other)?.querySelector('button')).toBeNull();
                await c.click(label);
                expect(c.registerPasskey).toHaveBeenCalledTimes(1);
                await c.changeRole();
                await c.flush();
                expect(c.button(label)).toBeUndefined();
            } finally { await c.dispose(); }
        }, 15000);
    }

    browserTest('通用机构在工作台操作中办理资金业务',async()=>{
        const c=await mount({view:'generic',funds:fundsModel});
        try {
            expect(document.body.textContent).not.toContain('机构资金治理');
            expect(c.button('机构治理')).toBeUndefined();
            await c.click('工作台');
            for (const label of ['机构资金治理', '刷新资金状态', '提案列表', '新建账户']) {
                expect(document.body.textContent).not.toContain(label);
            }
            expect(c.button('转账')).toBeUndefined();
            await c.click('操作');
            const transfer = c.button('转账');
            expect(transfer.disabled).toBe(false);
            expect(transfer.querySelector('svg')).not.toBeNull();
            expect(transfer.style.width).toBe(transfer.style.height);
            expect(transfer.style.borderRadius).toBe('12px');
            const card = transfer.closest('.ant-card')!;
            expect([...card.querySelector('thead tr')!.querySelectorAll('th')].map(cell => cell.textContent)).toEqual(
                ['付款编号', '类型', '金额', '状态', '签署进度', '操作'],
            );
        }finally{await c.dispose();}
    });
    browserTest('清算行提款固定本机构清算账户，普通转账入口保持隔离',async()=>{
        const c=await mount({view:'funds',funds:fundsModel});
        try{
            await c.click('清算行提款');
            await c.fill('收款账户',signer);await c.fill('资金金额','12.34');await c.click('估算费用');
            const req=c.fetcher.mock.calls.find(([p])=>String(p).endsWith('/funds/quote'))!;
            expect(JSON.parse(String(req[1]?.body))).toMatchObject({kind:'withdrawal',amountFen:'1234',sourceAccountId:fundsModel.accounts[4].accountId});
        }finally{await c.dispose();}
    });
    browserTest('普通转账排除费用和基金，质押及清算不可选；任意已登记自定义账户可选',async()=>{
        const c=await mount({view:'funds',funds:fundsModel});
        try {
            await c.click('转账');
            const selector=document.querySelector('.ant-select-selector')!;
            await (await import('react')).act(async()=>selector.dispatchEvent(new window.MouseEvent('mousedown',{bubbles:true})));await c.flush();
            const choices=[...document.querySelectorAll<HTMLElement>('.ant-select-item-option')];
            expect(choices.some(e=>e.title==='公民付账户')).toBe(false);
            for(const name of ['永久质押账户','清算账户'])expect(choices.find(e=>e.title.startsWith(name))?.className).toContain('disabled');
            const named=choices.find(e=>e.title==='经营账户')!;
            await (await import('react')).act(async()=>named.click());await c.flush();
            await c.fill('收款账户',signer);await c.fill('资金金额','12.34');await c.click('估算费用');
            const request=c.fetcher.mock.calls.find(([p])=>String(p).endsWith('/funds/quote'))!;
            expect(JSON.parse(String(request[1]?.body))).toMatchObject({sourceAccountId:fundsModel.accounts[2].accountId,amountFen:'1234'});
            expect(new Headers(request[1]?.headers).has('x-passkey-assertion')).toBe(false);
            expect(document.body.textContent).not.toContain('公民付账户余额');
            for (const label of ['执行手续费', '转出账户余额', '签名操作费', '最低保留余额']) {
                expect(document.body.textContent).toContain(label);
            }
            expect(c.assertion).not.toHaveBeenCalled();expect(c.signChain).not.toHaveBeenCalled();
        } finally {await c.dispose();}
    });
    browserTest('签名前操作费变化时保留资金表单并阻止签名', async () => {
        const c = await mount({ view: 'funds', funds: fundsModel });
        try {
            await c.click('转账');
            await c.fill('收款账户', signer);
            await c.fill('资金金额', '1');
            await c.click('估算费用');
            c.fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ code: 0, data: {
                executionFeeFen: '10', operationFeeFen: '11', sourceBalanceFen: '10000',
                minimumBalanceFen: '1', beneficiaryAccountId: signer, blockHash: '0x02',
            } })));
            await c.click('签名发起付款');
            expect(c.fetcher.mock.calls.filter(([path]) => String(path).endsWith('/funds/quote'))).toHaveLength(2);
            expect(c.fetcher.mock.calls.some(([path]) => String(path).endsWith('/prepare'))).toBe(false);
            expect(c.assertion).not.toHaveBeenCalled();
            expect(c.signChain).not.toHaveBeenCalled();
            expect(document.querySelector<HTMLInputElement>('[aria-label="资金金额"]')?.value).toBe('1');
        } finally { await c.dispose(); }
    });
    browserTest('离开资金页后迟到的Passkey不创建冷签会话，也不提交或打开钱包',async()=>{
        const c=await mount({view:'funds',funds:fundsModel,delayedPasskey:true});
        try {
            await c.click('转账');await c.fill('收款账户',signer);await c.fill('资金金额','1');await c.click('估算费用');await c.click('签名发起付款');
            expect(c.assertion).toHaveBeenCalledTimes(1);await c.unmount();
            c.releaseKey();await c.flush();
            expect(c.fetcher.mock.calls.some(([path])=>String(path).endsWith('/prepare'))).toBe(false);
            expect(c.signChain).not.toHaveBeenCalled();expect(c.submit).not.toHaveBeenCalled();
        }finally{await c.dispose();}
    });
    browserTest('基金入口由真实账户决定；其他机构只读且不扩大任何当前岗位权限',async()=>{
        for(const kinds of [[],['safety_fund','he'],['federal_citizen_security_fund']]) {
            const c=await mount({view:'funds',funds:{...fundsModel,accounts:[...fundsModel.accounts,...kinds.map((k,i)=>fundsAccount(k,i+10))]}});
            try {for(const label of ['安全基金转账','和基金转账','联邦安全基金转账'])expect(!!c.button(label)).toBe(kinds.map(k=>fundsAccount(k,0).accountName+'转账').includes(label));}finally{await c.dispose();}
        }
        const c=await mount({view:'funds',funds:fundsModel,readonly:true});
        try {expect(c.button('转账').disabled).toBe(true);}finally{await c.dispose();}
    });
    browserTest('资金请求显示真实执行状态与逐笔签署资格',async()=>{
        const proposal={proposalId:'340282366920938463463374607431768211455',kind:'transfer',status:0,endBlock:100,sourceAccountId:signer,beneficiaryAccountId:signer,amountFen:'900719925474099301',remark:'',signed:1,required:2,canSign:true};
        const c=await mount({view:'generic',funds:{...fundsModel,canTransfer:false},fundsProposals:[proposal,{...proposal,proposalId:'2',status:3,canSign:false},{...proposal,proposalId:'3',status:2,canSign:false}]});
        try {
            await c.click('工作台');
            await c.click('操作');
            expect(c.button('转账').disabled).toBe(true);expect(document.body.textContent).toContain('9007199254740993.01');
            const details = c.button('详情');
            expect(details.closest('td')?.cellIndex).toBe(5);
            expect(details.getAttribute('aria-expanded')).toBe('false');
            await c.click('详情');
            expect(details.getAttribute('aria-expanded')).toBe('true');
            expect(document.querySelector('.ant-table-expanded-row')?.textContent).toContain('付款账户');
            await c.click('详情');
            expect(details.getAttribute('aria-expanded')).toBe('false');
            expect(document.body.textContent).toContain('已执行');expect(document.body.textContent).toContain('已过期');
            await c.click('签署付款');
            const request=c.fetcher.mock.calls.find(([p])=>String(p).endsWith('/funds/sign/prepare'))!;
            expect(JSON.parse(String(request[1]?.body))).toEqual({proposalId:proposal.proposalId});
            expect(c.assertion).toHaveBeenCalledTimes(1);expect(c.signChain).toHaveBeenCalledTimes(1);
        }finally{await c.dispose();}
    });
    browserTest('原生权限入口复用治理审阅，核对前不发链请求', async () => {
        const c = await mount({ state: { ...configurationState, roles: [...state.roles, { ...role, roleCode: 'R_POLICY', roleName: '业务岗位' }] } });
        try {
            await c.click('权限');
            expect(document.body.textContent).toContain('原生权限政策');
            await c.click('核对变更');
            expect(document.body.textContent).toContain('确认岗位原生权限政策');
            expect(c.signChain).not.toHaveBeenCalled();
            expect(c.fetcher.mock.calls.some(([path]) => String(path).endsWith('/prepare'))).toBe(false);
        } finally { await c.dispose(); }
    });
    browserTest('其它机构可读岗位，但没有写入口，读取不触发密钥认证', async () => {
        const c = await mount({ readonly: true });
        try {
            expect(document.body.textContent).toContain('财务岗位');
            expect(c.button('新增岗位').disabled).toBe(true);
            expect(c.button('删除')).toBeUndefined();
            expect(c.assertion).not.toHaveBeenCalled();
        }
        finally {
            await c.dispose();
        }
    }, 15000);
    browserTest('总统府跨机构只显示链上岗位配置，由链上审阅决定能否写入', async () => {
        const actor = { personCid: configurationSigners[0].personCid, roleCode: 'PRESIDENT' };
        const c = await mount({ view: 'roles', presidential: true, state: {
            ...state, presidentialReview: { stateHash: state.registrationStateHash,
                signers: [actor, { personCid: configurationSigners[1].personCid, roleCode: 'LR' }] },
        } });
        try {
            expect(c.button('新增岗位').disabled).toBe(false);
            expect(c.button('治理阈值')).toBeUndefined();
            await c.click('新增岗位');
            expect(document.body.textContent).toContain('创建岗位');
            expect(document.body.textContent).not.toContain('可选初始任职');
            expect(c.button('链下岗位')).toBeUndefined();
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('总统府跨机构配置须两个岗位都签署后才能提交', async () => {
        const c = await mount({ view: 'roles', presidential: true, state: {
            ...state, presidentialReview: { stateHash: state.registrationStateHash,
                signers: [{ personCid: anchor, roleCode: 'PRESIDENT' }, { personCid: anchor, roleCode: 'LR' }] },
        } });
        try {
            await c.click('删除');
            await c.collect(`PRESIDENT · ${anchor}`);
            expect(c.button('签名提交配置').disabled).toBe(true);
            await c.collect(`LR · ${anchor}`);
            expect(c.button('签名提交配置').disabled).toBe(false);
            await c.click('签名提交配置');
            const inputs = c.fetcher.mock.calls.filter(([path]) => String(path).endsWith('/presidential-configuration/prepare'))
                .map(([, init]) => JSON.parse(String(init?.body)));
            expect(inputs.map(input => input.signing.phase)).toEqual(['approval', 'verify', 'approval', 'verify', 'transaction']);
            expect(inputs.every(input => input.expectedStateHash === state.registrationStateHash)).toBe(true);
            expect(inputs.at(-1).signing.approvals.map((proof: { roleCode: string }) => proof.roleCode))
                .toEqual(['PRESIDENT', 'LR']);
            expect(c.submit).toHaveBeenCalledTimes(1);
        } finally { await c.dispose(); }
    }, 15000);

    browserTest('本机构法代空缺时四名管理员仍可逐岗扫码并提交', async () => {
        const administrators = configurationSigners.slice(1);
        const c = await mount({ state: { ...configurationState, representative: null,
            configurationReview: { stateHash: state.registrationStateHash, signers: administrators } } });
        try {
            await c.click('删除');
            for (const [index, member] of administrators.entries()) {
                await c.collect(`${administrator} · ${member.personCid}`);
                expect(c.button('签名提交配置').disabled).toBe(index < administrators.length - 1);
            }
            await c.click('签名提交配置');
            expect(c.submit).toHaveBeenCalledTimes(1);
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('取消创建不发提案、不认证、不弹钱包', async () => {
        const c = await mount();
        try {
            await c.click('新增岗位');
            await c.click('链上岗位');
            await c.click('取消');
            expect(c.assertion).not.toHaveBeenCalled();
            expect(c.signChain).not.toHaveBeenCalled();
            expect(c.fetcher.mock.calls.some(([path]) => String(path).endsWith('/prepare'))).toBe(false);
        }
        finally {
            await c.dispose();
        }
    }, 15000);
    browserTest('逐岗收签后只认证一次，双方签的是同一份配置，最终确认后更新', async () => {
        const c = await mount({ delayFinalization: true });
        try {
            await c.confirm();
            expect(c.assertion).toHaveBeenCalledTimes(1);
            expect(c.signChain).toHaveBeenCalledTimes(4);
            expect(c.submit).toHaveBeenCalledTimes(1);
            const posts = c.fetcher.mock.calls.filter(([path]) => String(path).endsWith('/configuration/prepare'));
            const inputs = posts.map(([, init]) => JSON.parse(String(init?.body)));
            expect(inputs.map(input => input.signing.phase)).toEqual(['approval', 'verify', 'approval', 'verify', 'approval', 'verify', 'transaction']);
            const configurations = inputs.map(({ signing: _, ...input }) => input);
            expect(configurations.every(input => JSON.stringify(input) === JSON.stringify(configurations[0]))).toBe(true);
            expect(configurations[0].roleMutations).toEqual([{ mutation: 'DELETE', roleCode: 'GOV' }]);
            expect(c.button('签名提交配置')).toBeTruthy();
            await c.finalize();
            expect(c.button('签名提交配置')).toBeUndefined();
        }
        finally {
            await c.dispose();
        }
    }, 15000);
    browserTest('离开页面后迟到的Passkey认证不能发送治理请求', async () => {
        const c = await mount({ delayedPasskey: true });
        try {
            await c.confirm();
            expect(c.assertion).toHaveBeenCalledTimes(1);
            await c.unmount();
            c.releaseKey();
            await c.flush();
            expect(c.signChain).toHaveBeenCalledTimes(3);
            expect(c.submit).not.toHaveBeenCalled();
            expect(c.fetcher.mock.calls.filter(([path]) => String(path).endsWith('/configuration/prepare'))).toHaveLength(6);
        }
        finally {
            await c.dispose();
        }
    }, 15000);
    browserTest('同令牌切换岗位也销毁草稿并拒绝迟到认证', async()=>{
        const c=await mount({delayedPasskey:true});
        try {await c.confirm();expect(c.assertion).toHaveBeenCalledTimes(1);await c.changeRole();await c.flush();c.releaseKey();await c.flush();expect(c.signChain).toHaveBeenCalledTimes(3);expect(c.fetcher.mock.calls.filter(([path])=>String(path).endsWith('/configuration/prepare'))).toHaveLength(6);}
        finally {await c.dispose();}
    },15000);
    browserTest('读取失败显示错误并可重试，不伪装为空岗位', async () => {
        const c = await mount({ failedRead: true });
        try {
            expect(document.body.textContent).toContain('治理数据读取失败');
            await c.click('重试');
            expect(document.body.textContent).toContain('财务岗位');
            expect(c.assertion).not.toHaveBeenCalled();
        }
        finally {
            await c.dispose();
        }
    }, 15000);
    browserTest('通用任职弹窗共用人员行，扫码录入和取消不触发签名', async () => {
        const c = await mount({ view: 'assignments' });
        try {
            expect(document.body.textContent).toContain('任职管理');
            expect(document.body.textContent).toContain('机构内部治理');
            const pager = document.querySelector<HTMLElement>('[data-directory-pager]')!;
            expect(pager.previousElementSibling?.querySelector('table')).not.toBeNull();
            expect(pager.style.justifyContent).toBe('flex-end');
            expect(pager.textContent).toContain('首页上一页第1页下一页');
            expect(c.button('新增岗位')).toBeUndefined();
            expect(c.button('刷新')).toBeUndefined();
            expect(document.querySelector('[aria-label="任职岗位"], [aria-label="所选岗位"]')).toBeNull();
            await c.click('任职变更');
            expect(document.querySelector('[role="dialog"]')?.textContent).toContain('任职岗位：财务岗位');
            expect(document.body.textContent).not.toContain('完整目标任职集合');
            const list = document.querySelector<HTMLElement>('[role="group"][aria-label="任职人员"]')!;
            const add = list.previousElementSibling!.querySelector<HTMLButtonElement>('button')!;
            expect([add.textContent, add.style.height, add.style.paddingInline, add.style.gap])
                .toEqual(['添加人员', '28px', '8px', '4px']);
            expect(list.querySelector('input[placeholder="完整人员CID"]')).toBeNull();
            expect(list.textContent).not.toContain('移除此任职');
            expect(list.querySelector('svg[width="13"][height="13"]')).not.toBeNull();
            await c.click('添加人员');
            await c.click('模拟扫描人员账户码');
            expect(list.textContent).toContain('扫码人员｜CN220-CTZN2-198805201-2026');
            expect(add.disabled).toBe(true);
            await c.click('取消');
            expect(c.assertion).not.toHaveBeenCalled();
            expect(c.fetcher.mock.calls.every(([, init]) => (init?.method ?? 'GET') === 'GET')).toBe(true);
        }
        finally {
            await c.dispose();
        }
    }, 15000);
    browserTest('目录固定空岗在总统府任职页可读且不开放旧任免入口', async () => {
        const c = await mount({
            view: 'assignments',
            presidential: true,
            state: { ...state, moduleTag: 'pub-mgmt', roles: [{
                ...role, roleCode: 'SECRETARY', roleName: '部长', fixed: true,
                assignmentLocked: true, catalogOnly: true, permissions: [], assignments: [],
            }] },
        });
        try {
            expect(document.body.textContent).toContain('部长');
            expect(c.button('任职变更').disabled).toBe(true);
            expect(c.assertion).not.toHaveBeenCalled();
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('共用任免审阅核对联邦专员的法代签名和最终确认', async () => {
        const c = await mount({ appointment: representativeDraft, commissioner: true });
        try {
            await c.click('审阅任免');
            await c.collect(`FEDERAL_REGISTRY_COMMISSIONER · ${anchor}`);
            expect(c.button('签名提交任免').disabled).toBe(true);
            await c.collect(`${administrator} · ${configurationSigners[2].personCid}`);
            await c.click('签名提交任免');
            const inputs = c.fetcher.mock.calls.filter(([url]) => String(url).endsWith('/appointment/prepare'))
                .map(([, init]) => JSON.parse(String(init?.body)));
            expect(inputs).toHaveLength(6);
            expect(inputs[0].actorRoleCode).toBe('FEDERAL_REGISTRY_COMMISSIONER');
            expect(inputs[0].change).toEqual({kind:'representative',personCid:configurationSigners[2].personCid,familyName:'张',givenName:'三'});
            expect(inputs.at(-1).signing.roleCode).toBe('FEDERAL_REGISTRY_COMMISSIONER');
            expect(inputs.at(-1).signing.approvals.map((proof: { roleCode: string }) => proof.roleCode))
                .toEqual(['FEDERAL_REGISTRY_COMMISSIONER', administrator]);
            expect(inputs.slice(1).every(input => input.expectedStateHash === state.registrationStateHash)).toBe(true);
            expect(c.submit).toHaveBeenCalledTimes(1);
        } finally { await c.dispose(); }
    },15000);
    browserTest('市注册局只有在本局有权时才能办理，并须等两岗签署', async () => {
        const c = await mount({ appointment: representativeDraft, cityCommissioner: true });
        try {
            await c.click('审阅任免');
            await c.collect(`CITY_REGISTRY_COMMISSIONER · ${anchor}`);
            expect(c.button('签名提交任免').disabled).toBe(true);
            await c.collect(`${administrator} · ${configurationSigners[2].personCid}`);
            expect(c.button('签名提交任免').disabled).toBe(false);
            await c.click('签名提交任免');
            const requests = c.fetcher.mock.calls.filter(([url]) => String(url).endsWith('/appointment/prepare'))
                .map(([, init]) => JSON.parse(String(init?.body)));
            expect(requests.at(-1).signing.approvals.map((proof: { roleCode: string }) => proof.roleCode))
                .toEqual(['CITY_REGISTRY_COMMISSIONER', administrator]);
            expect(c.submit).toHaveBeenCalledTimes(1);
        } finally { await c.dispose(); }

        const outside = await mount({ appointment: representativeDraft, cityCommissioner: true, state: {
            ...state, registryAppointment: false,
        } });
        try {
            expect(outside.button('审阅任免').disabled).toBe(true);
            expect(outside.signChain).not.toHaveBeenCalled();
        } finally { await outside.dispose(); }
    }, 15000);
    browserTest('机构管理的法代只展示资料', async () => {
        const c = await mount({ view: 'representative' });
        try {
            expect(document.querySelector('[data-identity-cid="'+anchor+'"]')).not.toBeNull();
            expect(c.button('新增岗位')).toBeUndefined();
            for (const label of ['刷新', '解除任职', '更换', '设置']) expect(c.button(label)).toBeUndefined();
            expect(document.querySelector('.ant-alert')).toBeNull();
            expect(document.body.textContent).not.toContain('签名钱包由identity');
            const columns = [...document.querySelectorAll('[aria-label="法定代表人"] .ant-descriptions')];
            expect(columns).toHaveLength(1);
            expect(columns.map(column => [...column.querySelectorAll('.ant-descriptions-item-label')].map(cell => cell.textContent))).toEqual([
                ['姓名', '身份CID号'],
            ]);
            expect(document.body.textContent).not.toContain('席位容量');
            expect(document.body.textContent).not.toContain('岗位名称');
            expect(document.querySelector<HTMLElement>('.representative-portrait')!.style.width).toBe('120px');
            expect(document.querySelector<HTMLElement>('.representative-portrait')!.style.height).toBe('160px');
            expect(document.body.textContent).toContain('暂无照片');
            for (const label of columns[0].querySelectorAll<HTMLElement>('.ant-descriptions-item-label')) expect(label.style.width).toBe('120px');
            expect(document.querySelector('[role="dialog"]')).toBeNull();
            expect(c.assertion).not.toHaveBeenCalled();
            expect(c.signChain).not.toHaveBeenCalled();
            expect(c.submit).not.toHaveBeenCalled();
            expect(c.fetcher.mock.calls.every(([, init]) => (init?.method ?? 'GET') === 'GET')).toBe(true);
        }
        finally {
            await c.dispose();
        }
    }, 15000);
    browserTest('空缺及只读法代状态如实展示，只读不能更换', async () => {
        const c = await mount({ view: 'representative', state: { ...state, representative: null } });
        try {
            expect(c.button('设置')).toBeUndefined();
            expect(c.button('更换')).toBeUndefined();
            expect(c.button('发起解除')).toBeUndefined();
            expect(document.querySelector('.ant-alert')).toBeNull();
            const content = document.querySelectorAll('[aria-label="法定代表人"] .ant-descriptions-item-content');
            expect(content[0].textContent).toBe('暂无法定代表人');
            expect(content[1].textContent).toBe('-');
            expect(c.assertion).not.toHaveBeenCalled(); expect(c.submit).not.toHaveBeenCalled();
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('权限摘要按实际宽度单行显示，溢出才显示蓝色更多，弹窗完整只读', async () => {
        const widths = { container: 400, text: 250 };
        const permissions: GovernancePermission[] = [role.permissions[0],
            { moduleTag: 'pri-mgmt', actionCode: 3, operation: 'VOTE' },
            { moduleTag: 'unknown', actionCode: 5, operation: 'PROPOSE' }];
        const c = await mount({ readonly: true, permissionWidths: widths, state: { ...state, roles: [{ ...role, permissions }] } });
        try {
            expect([...document.querySelectorAll('thead th')].map(cell => cell.textContent)).toEqual(['岗位名称', '席位容量', '岗位类型', '权限摘要', '有效任职', '任期规则', '操作']);
            expect(c.button('更多')).toBeUndefined();
            const summary = document.querySelector<HTMLElement>('.permission-summary-text')!;
            expect(summary.style.whiteSpace).toBe('nowrap'); expect(summary.style.textOverflow).toBe('ellipsis');
            widths.container = 160;
            const React = await import('react');
            await React.act(async () => window.dispatchEvent(new window.Event('resize'))); await c.flush();
            expect(c.button('更多').style.color).toBe('rgb(22, 119, 255)');
            await c.click('更多');
            expect(document.body.textContent).toContain('全部权限');
            expect([...document.querySelectorAll('.ant-modal li')].map(item => item.textContent)).toEqual(['机构治理 · 发起', '机构治理 · 表决', 'unknown / 5 · 发起']);
            await c.click('关闭');
            widths.container = 400;
            await React.act(async () => window.dispatchEvent(new window.Event('resize'))); await c.flush();
            expect(c.button('更多')).toBeUndefined();
            expect(c.assertion).not.toHaveBeenCalled(); expect(c.signChain).not.toHaveBeenCalled();
            expect(c.fetcher.mock.calls.every(([path]) => String(path).endsWith('/governance'))).toBe(true);
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('当前法代照片复用原接口，缩略图可放大，失败可重试', async () => {
        const path = '/api/node/institutions/legal-representative/photo/e46f0324-1275-42b4-916a-78824e66d320';
        const { URL: NodeURL } = await import('node:url');
        vi.stubGlobal('URL', NodeURL);
        const objectUrl = vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:synthetic-photo');
        const revoke = vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});
        const c = await mount({ view: 'representative', photo: { path }, failedPhoto: true });
        try {
            expect(document.body.textContent).toContain('读取失败，点击重试');
            const React = await import('react');
            await React.act(async () => document.querySelector<HTMLButtonElement>('.representative-portrait')!.click()); await c.flush();
            expect(document.querySelector<HTMLImageElement>('.representative-portrait img')!.src).toBe('blob:synthetic-photo');
            await React.act(async () => document.querySelector<HTMLButtonElement>('.representative-portrait')!.click()); await c.flush();
            expect(document.querySelector('[data-operation-title]')!.textContent).toBe('法定代表人证件照');
            expect(c.fetcher.mock.calls.filter(([url]) => String(url) === path)).toHaveLength(2);
            expect(c.assertion).not.toHaveBeenCalled(); expect(c.submit).not.toHaveBeenCalled();
        } finally { await c.dispose(); objectUrl.mockRestore(); revoke.mockRestore(); }
    }, 15000);
    browserTest('原资料法代CID与当前任职不一致时不展示原照片', async () => {
        const path = '/api/node/institutions/legal-representative/photo/e46f0324-1275-42b4-916a-78824e66d320';
        const c = await mount({ view: 'representative', photo: { path, personCid: 'another-person' } });
        try {
            expect(document.body.textContent).toContain('暂无照片');
            expect(c.fetcher.mock.calls.some(([url]) => String(url) === path)).toBe(false);
            expect(c.button('更换')).toBeUndefined();
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('机构资料读取失败时，链上法代仍只读展示', async () => {
        const c = await mount({ view: 'representative', failedPhotoMetadata: true });
        try {
            expect(document.body.textContent).toContain('暂无法读取机构信息');
            expect(document.querySelector('[data-identity-cid="'+anchor+'"]')).not.toBeNull();
            expect(document.body.textContent).toContain('暂无照片');
            expect(c.fetcher.mock.calls.filter(([url]) => String(url) === '/api/node/institutions/own')).toHaveLength(1);
            expect(c.assertion).not.toHaveBeenCalled(); expect(c.submit).not.toHaveBeenCalled();
        } finally { await c.dispose(); }
    }, 15000);
    for (const changed of [false, true]) browserTest(changed ? '法代审阅遇到链上变化后重读并允许重新审阅'
        : '法定代表人复用扫码人员行，移除候选不会解除任职', async () => {
        const c = await mount({ view: 'assignments', asAdministrator: true });
        const open = async () => {
            await c.click('任职变更');
            expect(c.button('核对变更').disabled).toBe(true);
            const select = document.querySelector<HTMLSelectElement>('select[aria-label="任职岗位"]')!;
            const { act } = await import('react');
            await act(async () => {
                select.value = 'LR';
                select.dispatchEvent(new window.Event('change', { bubbles: true }));
            });
        };
        const scan = async () => {
            await c.click('添加人员');
            expect(c.button('核对变更').disabled).toBe(true);
            await c.click('模拟扫描人员账户码');
            const request = c.fetcher.mock.calls.find(([url]) => String(url).includes('wallet='));
            expect(String(request?.[0])).toContain('roleCode=LR');
            expect(document.querySelector('[role="group"][aria-label="任职人员"]')?.textContent)
                .toContain('扫码人员｜CN220-CTZN2-198805201-2026');
        };
        try {
            expect(document.querySelector('select[aria-label="任职岗位"]')).toBeNull();
            await open();
            expect(document.querySelector('[aria-label="新法定代表人身份CID号"]')).toBeNull();
            await scan();
            if (!changed) {
                const remove = document.querySelector<HTMLButtonElement>('[role="group"][aria-label="任职人员"] button')!;
                await (await import('react')).act(async () => remove.click());
                await c.click('核对变更');
                expect(document.body.textContent).not.toContain('确认解除法定代表人');
                await scan();
            }
            await c.click('核对变更');
            expect(document.body.textContent).toContain('确认法定代表人任职变更');
            expect(document.body.textContent).toContain('唯一LR任职');
            expect(document.body.textContent).toContain('扫码人员');
            if (changed) {
                c.setChainState({ ...state, blockNumber: 2, registrationStateHash: '0x' + 'cd'.repeat(32),
                    representative: { ...state.representative!, familyName: '当前', givenName: '法代' } });
                await c.click('审阅任免');
                expect(c.fetcher.mock.calls.filter(([url]) => String(url).endsWith('/governance'))).toHaveLength(3);
                expect(c.fetcher.mock.calls.every(([, init]) => (init?.method ?? 'GET') === 'GET')).toBe(true);
                await open();
                await scan();
                await c.click('核对变更');
                expect(document.body.textContent).toContain('当前法代');
                await c.click('审阅任免');
                const prepared = c.fetcher.mock.calls.filter(([url]) => String(url).endsWith('/appointment/prepare'));
                expect(prepared).toHaveLength(1);
                expect(JSON.parse(String(prepared[0][1]?.body)).change).toMatchObject({
                    kind: 'representative', personCid: 'CN220-CTZN2-198805201-2026', familyName: '扫码', givenName: '人员',
                });
            }
            await c.click('取消');
            expect(c.assertion).not.toHaveBeenCalled(); expect(c.signChain).not.toHaveBeenCalled();
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('切换登录会话销毁旧草稿，迟到认证不能提交', async () => {
        const c = await mount({ delayedPasskey: true });
        try {
            await c.confirm();
            expect(c.assertion).toHaveBeenCalledTimes(1);
            await c.changeSession();
            await c.flush();
            c.releaseKey();
            await c.flush();
            expect(document.body.textContent).not.toContain('确认岗位删除');
            expect(c.signChain).toHaveBeenCalledTimes(3);
            expect(c.fetcher.mock.calls.filter(([path]) => String(path).endsWith('/configuration/prepare'))).toHaveLength(6);
        }
        finally {
            await c.dispose();
        }
    }, 15000);
});




it('旧名单字段在认证与签名前拒绝，不自动转换为纯岗位动作', async () => {
  const {prepareInstitutionGovernance}=await import('../../../node/frontend/on/orgs');
  const client=await import('../../../node/frontend/on/auth');
  const passkey=vi.spyOn(client,'assertPasskey').mockResolvedValue('not-consumed');
  const fetcher=vi.spyOn(globalThis,'fetch');
  try{
    passkey.mockClear();
    for (const retired of [{ admins: [] }, { walletChanges: {} }, { mode: 'SELF', newWallet: signer }]) {
      await expect(prepareInstitutionGovernance(auth,{cidNumber:state.cidNumber,proposerRoleCode:'GOV',...retired} as never)).rejects.toThrow('停用');
      expect(() => buildGovernance(state,{assignmentChanges:[{roleCode:'GOV',assignments:[]}],...retired} as never,'GOV')).toThrow();
    }
    expect(passkey).not.toHaveBeenCalled();expect(fetcher).not.toHaveBeenCalled();
  }finally{fetcher.mockRestore();passkey.mockRestore();}
});

it('人员CID年份接受规范u32边界，拒绝溢出、多余前导零和空白',()=>{
  for(const year of ['0000','2026','10000','4294967295']) {
    expect(()=>validateAssignments(state,role,[{personCid:`CN220-CTZN2-198805200-${year}`,termStart:0,termEnd:0}])).not.toThrow();
  }
  for(const year of ['202','02026','00000','4294967296','10000000000','2026 ']) {
    expect(()=>validateAssignments(state,role,[{personCid:`CN220-CTZN2-198805200-${year}`,termStart:0,termEnd:0}])).toThrow('CID');
  }
  expect(()=>validateAssignments({...state,moduleTag:'pub-mgmt'},role,[{personCid:'CN220-NATP2-198805200-10000',termStart:0,termEnd:0}])).toThrow('CID');
});

describe('原生政策和岗位属性接线', () => {
    const dynamic = { ...role, roleCode: 'R_POLICY' };
    const current: GovernanceState = { ...state, configurationReview: { stateHash: state.registrationStateHash, signers: [] }, roles: [dynamic, state.roles[1]] };
    it('配置属性与目标任职同案，停用必须显式清空，固定岗位拒绝', () => {
        const configuration = { mutation: 'CONFIGURE' as const, roleCode: dynamic.roleCode, termRequired: false, seats: 2, active: false };
        expect(() => buildGovernance(current, { roleMutations: [configuration] }, 'GOV')).toThrow('清空');
        expect(buildGovernance(current, { roleMutations: [configuration], assignmentChanges: [{ roleCode: dynamic.roleCode, assignments: [] }] }, 'GOV').roleMutations?.[0].active).toBe(false);
        expect(() => buildGovernance(current, { roleMutations: [{ ...configuration, roleCode: 'LR' }] }, 'GOV')).toThrow('固定');
        expect(() => buildGovernance({ ...current, configurationReview: null }, { roleMutations: [{ ...configuration, active: true }] }, 'GOV')).toThrow('配置无效');
    });
    it('政策完整替换非空权限，可与普通岗位任职一并审阅', () => {
        const policy = { permissionChanges: [{ roleCode: dynamic.roleCode, permissions: dynamic.permissions }], threshold: 3 };
        expect(buildGovernance(current, { policy }, 'GOV').policy).toEqual(policy);
        expect(() => buildGovernance(current, { policy: { ...policy, permissionChanges: [{ roleCode: dynamic.roleCode, permissions: [] }] } }, 'GOV')).toThrow('不能为空');
        expect(buildGovernance(current, { policy, assignmentChanges: [{ roleCode: dynamic.roleCode, assignments: [] }] }, 'GOV').policy).toEqual(policy);
        expect(() => buildGovernance(current, { policy: { ...policy, threshold: 1 } }, 'GOV')).toThrow('阈值');
    });
});
