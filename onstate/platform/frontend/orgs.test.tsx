// 验证机构岗位、任职和代表人治理的载荷、身份及真实DOM交互。 / Verify the load, identity and real DOM interaction of institutional positions, positions and representative governance.

import { describe, expect, it, vi } from 'vitest';
import { configurationCanSubmit, dateFromDay, dayFromDate, governanceProposers, buildGovernance, representativeChanges, validateAssignments, getGovernanceState, type GovernanceState, type GovernancePermission } from './orgs';
declare const __SIGNING_QR_LIFETIME_SECONDS__: number;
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
    async function mount(options: {
        state?: GovernanceState;
        readonly?: boolean;
        failedRead?: boolean;
        delayedPasskey?: boolean;
        view?: 'roles' | 'assignments' | 'representative' | 'funds' | 'generic';
        funds?: import('./accounts').FundsState;
        fundsProposals?: import('./accounts').FundsProposal[];
        uncertainSubmit?: boolean;
        delayFinalization?: boolean;
        permissionWidths?: { container: number; text: number };
        photo?: { path: string; personCid?: string };
        failedPhoto?: boolean;
        photoMetadata?: boolean;
        passkeyRegistered?: boolean;
        failedPhotoMetadata?: boolean;
        commissioner?: boolean;
        cityCommissioner?: boolean;
        presidential?: boolean;
    } = {}) {
        vi.doUnmock('./controls');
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
        const { passkeyClient } = await import('./auth');
        const passkey = vi.spyOn(passkeyClient, 'assert').mockImplementation(assertion);
        vi.doMock('./auth', async original => ({ ...await original<typeof import('./auth')>(),
            usePasskeyRegistration: () => ({ registered: options.passkeyRegistered ?? null, busy: false, register: registerPasskey }),
        }));
        vi.doMock('./qr', async original => ({ ...await original<typeof import('./qr')>(), useChainSign: () => ({ signChain, chainSignModal: null }), submitChainSign: submit }));
        vi.doMock('./controls', async original => ({ ...await original<typeof import('./controls')>(), notice: { success: vi.fn(), error: vi.fn() } }));
        let fail = options.failedRead;
        let failPhoto = options.failedPhoto;
        let failMetadata = options.failedPhotoMetadata;
        const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async (path, init) => {
            if (String(path).endsWith('/accounts')) return new Response(JSON.stringify({code:0,data:[]}));
            if (String(path).endsWith('/funds')) return new Response(JSON.stringify({code:0,data: options.funds}));
            if (String(path).includes('/funds/proposals')) return new Response(JSON.stringify({code:0,data:{items:options.fundsProposals??[],nextCursor:null,blockHash:'0x01'}}));
            if (String(path).endsWith('/funds/quote')) return new Response(JSON.stringify({code:0,data:{executionFeeFen:'10',operationFeeFen:'10',sourceBalanceFen:'10000',minimumBalanceFen:'1',beneficiaryAccountId:signer,blockHash:'0x01'}}));
            if (String(path).endsWith('/governance')) {
                if (fail) {
                    fail = false;
                    return new Response('unavailable', { status: 503 });
                }
                const base = options.state ?? (options.view ? state : configurationState);
                const current = commissionerRole ? { registryAppointment: true, ...base } : base;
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
                    : {expectedStateHash:state.registrationStateHash,signers,blockNumber:1}}));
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
            if (String(path) === '/api/institutions/fixture-institution') {
                if (failMetadata) { failMetadata = false; return new Response('unavailable', { status: 503 }); }
                return new Response(JSON.stringify({ code: 0, data: { institution: { cidNumber: state.cidNumber,
                    legalRepresentative: { cid_number: (options.state ?? state).representative?.personCid }, photoPath: null } } }));
            }
            throw new Error('unexpected request');
        });
        const React = await import('react');
        const { createRoot } = await import('react-dom/client');
        const { RolesView } = await import('./orgs');
        const { AssignmentsView } = await import('./orgs');
        const { RepresentativeView } = await import('./orgs');
        const { InstitutionFundsPanel } = await import('./accounts');
        const { GenericWorkspace } = await import('./workspace');
        const View = (options.view === 'generic' ? GenericWorkspace : options.view === 'funds' ? InstitutionFundsPanel : options.view === 'assignments' ? AssignmentsView : options.view === 'representative' ? RepresentativeView : RolesView) as import('react').ComponentType<{ auth: typeof auth; cidNumber: string; institution?: never }>;
        const representativeProps = options.view === 'representative' && !options.photoMetadata ? { institution: {
            cidNumber: state.cidNumber,
            legalRepresentative: { cid_number: options.photo?.personCid ?? (options.state ?? state).representative?.personCid },
            photoPath: options.photo?.path,
        } as never } : {};
        const root = createRoot(document.getElementById('root')!);
        const flush = () => React.act(async () => { await new Promise(resolve => setTimeout(resolve, 35)); });
        const actor = options.presidential
            ? { ...auth, institutionCode: 'PRS', institutionCidNumber: 'ZS001-PRS0W-803866330-2026', roleCodes: ['PRESIDENT'] }
            : options.view === 'generic' ? {...auth,workspace:{workspace_title:'测试机构',workspace_sections:[]}} as never
            : options.readonly ? { ...auth, institutionCidNumber: 'other' }
            : options.cityCommissioner ? { ...auth, institutionCode: 'CREG', institutionCidNumber: 'NX013-CREGN-937676656-2026', roleCodes: ['CITY_REGISTRY_COMMISSIONER'] }
            : options.commissioner ? { ...auth, institutionCode: 'FRG', institutionCidNumber: 'ZS001-FRG07-249474503-2026', roleCodes: ['FEDERAL_REGISTRY_COMMISSIONER'] }
            : options.view ? auth : configurationAuth;
        await React.act(async () => { root.render(React.createElement(View, { auth: actor, cidNumber: state.cidNumber, ...representativeProps })); });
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
            const option = [...document.querySelectorAll<HTMLElement>('.ant-select-item-option')].find(element => element.title === value);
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
        const changeSession = () => React.act(async () => root.render(React.createElement(View, { auth: { ...auth, accessToken: 'another-session' }, cidNumber: state.cidNumber, ...representativeProps })));
        const changeRole = () => React.act(async () => root.render(React.createElement(View, { auth: {...auth,roleCodes:["OTHER"]},cidNumber:state.cidNumber, ...representativeProps })));
        const finalize = async () => { expect(releaseFinalization).toBeDefined(); releaseFinalization!(); await flush(); };
        return { finalize, changeRole, changeSession, registerPasskey, assertion, signChain, submit, fetcher, click, fill, collect, confirm, button, flush, unmount, releaseKey: () => releaseKey('fixture-assertion'), dispose: async () => { await unmount(); fetcher.mockRestore(); passkey.mockRestore(); for (const measurement of measurements) measurement.mockRestore(); vi.doUnmock('./auth'); vi.doUnmock('./qr'); vi.doUnmock('./controls'); dom.window.close(); vi.unstubAllGlobals(); } };
    }

    const fundsAccount=(accountKind:string,index:number)=>({cidNumber:state.cidNumber,accountName:({main:'主账户',pay:'公民付账户',named:'经营账户',stake:'永久质押账户',clearing:'清算账户',safety_fund:'安全基金',he:'和基金',federal_citizen_security_fund:'联邦安全基金'} as Record<string,string>)[accountKind],accountKind:accountKind as import('./accounts').InstitutionAccount['accountKind'],accountId:'0x'+index.toString(16).padStart(2,'0').repeat(32),balanceFen:'10000',canClose:accountKind==='named',canDelete:accountKind==='named',chainStatus:'ACTIVE_ON_CHAIN' as const,chainTxHash:null,chainBlockNumber:null,creatorAccountId:null,createdAt:null,txHash:null,blockNumber:null});
    const fundsModel={cidNumber:state.cidNumber,accounts:['main','pay','named','stake','clearing'].map(fundsAccount),canTransfer:true,canSafety:true,minimumBalanceFen:'1',blockHash:'0x01'} as import('./accounts').FundsState;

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

    browserTest('通用机构把资金入口放在独立机构治理页，账户管理保持原用途',async()=>{
        const c=await mount({view:'generic',funds:fundsModel});
        try {
            expect(document.body.textContent).not.toContain('机构资金治理');
            await c.click('机构治理');
            for (const label of ['机构资金治理', '刷新资金状态', '提案列表', '新建账户']) {
                expect(document.body.textContent).not.toContain(label);
            }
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
            await c.click('机构治理');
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
    browserTest('任职页独立展示当前任职，取消完整集合调整不认证', async () => {
        const c = await mount({ view: 'assignments' });
        try {
            expect(document.body.textContent).toContain('任职管理');
            expect(document.body.textContent).toContain('机构内部治理');
            expect(c.button('新增岗位')).toBeUndefined();
            await c.click('发起任职变更');
            expect(document.body.textContent).toContain('完整目标任职集合');
            await c.click('取消');
            expect(c.assertion).not.toHaveBeenCalled();
            expect(c.fetcher.mock.calls.every(([path]) => String(path).endsWith('/governance'))).toBe(true);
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
            expect(c.button('发起任职变更').disabled).toBe(true);
            expect(c.assertion).not.toHaveBeenCalled();
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('联邦专员的法代变更走受保护任免签名和最终确认', async () => {
        const c = await mount({view:'representative', commissioner:true});
        try {
            await c.click('更换');
            await c.fill('新法定代表人身份CID号', configurationSigners[2].personCid);
            await c.fill('法定代表人姓', '张');
            await c.fill('法定代表人名', '三');
            await c.click('核对变更');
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
        const c = await mount({ view: 'representative', cityCommissioner: true });
        try {
            await c.click('更换');
            await c.fill('新法定代表人身份CID号', configurationSigners[2].personCid);
            await c.fill('法定代表人姓', '张');
            await c.fill('法定代表人名', '三');
            await c.click('核对变更');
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

        const outside = await mount({ view: 'representative', cityCommissioner: true, state: {
            ...state, registryAppointment: false,
        } });
        try {
            expect(outside.button('更换').disabled).toBe(true);
            expect(outside.button('解除任职')).toBeUndefined();
            expect(outside.signChain).not.toHaveBeenCalled();
        } finally { await outside.dispose(); }
    }, 15000);
    browserTest('授权专员可从法代页面办理任免，更换取消不认证', async () => {
        const c = await mount({ view: 'representative', commissioner: true });
        try {
            expect(document.querySelector('[data-identity-cid="'+anchor+'"]')).not.toBeNull();
            expect(c.button('新增岗位')).toBeUndefined();
            expect(c.button('解除任职')).toBeTruthy();
            expect(c.button('更换法定代表人')).toBeUndefined();
            expect(document.querySelector('.ant-alert')).toBeNull();
            expect(document.body.textContent).not.toContain('签名钱包由identity');
            const columns = [...document.querySelectorAll('.representative-details')];
            expect(columns).toHaveLength(1);
            expect(columns.map(column => [...column.querySelectorAll('th')].map(cell => cell.textContent))).toEqual([
                ['姓名', '身份CID号'],
            ]);
            expect(document.body.textContent).not.toContain('席位容量');
            expect(document.body.textContent).not.toContain('岗位名称');
            expect(document.querySelector<HTMLElement>('.representative-portrait')!.style.width).toBe('120px');
            expect(document.querySelector<HTMLElement>('.representative-portrait')!.style.height).toBe('160px');
            expect(document.body.textContent).toContain('暂无照片');
            for (const cell of document.querySelectorAll<HTMLElement>('.representative-details th, .representative-details td')) {
                expect(cell.style.height).toBe('40px'); expect(cell.style.lineHeight).toBe('20px');
            }
            for (const label of document.querySelectorAll<HTMLElement>('.representative-details th')) expect(label.style.width).toBe('120px');
            await c.click('更换');
            expect(document.body.textContent).toContain('选择新的法定代表人');
            await c.click('取消');
            expect(c.assertion).not.toHaveBeenCalled();
            expect(c.signChain).not.toHaveBeenCalled();
            expect(c.submit).not.toHaveBeenCalled();
            expect(c.fetcher.mock.calls.every(([path]) => String(path).endsWith('/governance'))).toBe(true);
        }
        finally {
            await c.dispose();
        }
    }, 15000);
    browserTest('空缺及只读法代状态如实展示，只读不能更换', async () => {
        const c = await mount({ view: 'representative', readonly: true, state: { ...state, representative: null } });
        try {
            expect(c.button('设置').disabled).toBe(true);
            expect(c.button('更换')).toBeUndefined();
            expect(c.button('发起解除')).toBeUndefined();
            expect(document.querySelector('.ant-alert')).toBeNull();
            expect(document.querySelectorAll('.representative-details td')[0].textContent).toBe('暂无法定代表人');
            expect(document.querySelectorAll('.representative-details td')[1].textContent).toBe('-');
            expect(c.assertion).not.toHaveBeenCalled(); expect(c.submit).not.toHaveBeenCalled();
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('权限摘要按实际宽度单行显示，溢出才显示蓝色更多，弹窗完整只读', async () => {
        const widths = { container: 400, text: 250 };
        const permissions: GovernancePermission[] = [role.permissions[0],
            { moduleTag: 'pri-mgmt', actionCode: 3, operation: 'VOTE' },
            { moduleTag: 'sqr-sub', actionCode: 5, operation: 'PROPOSE' }];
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
            expect([...document.querySelectorAll('.ant-modal li')].map(item => item.textContent)).toEqual(['机构治理 · 发起', '机构治理 · 表决', 'sqr-sub / 5 · 发起']);
            await c.click('关闭');
            widths.container = 400;
            await React.act(async () => window.dispatchEvent(new window.Event('resize'))); await c.flush();
            expect(c.button('更多')).toBeUndefined();
            expect(c.assertion).not.toHaveBeenCalled(); expect(c.signChain).not.toHaveBeenCalled();
            expect(c.fetcher.mock.calls.every(([path]) => String(path).endsWith('/governance'))).toBe(true);
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('当前法代照片复用原接口，缩略图可放大，失败可重试', async () => {
        const path = '/api/institutions/legal-representative/photo/e46f0324-1275-42b4-916a-78824e66d320';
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
            expect(document.querySelector('.ant-modal-title')!.textContent).toBe('法定代表人证件照');
            expect(c.fetcher.mock.calls.filter(([url]) => String(url) === path)).toHaveLength(2);
            expect(c.assertion).not.toHaveBeenCalled(); expect(c.submit).not.toHaveBeenCalled();
        } finally { await c.dispose(); objectUrl.mockRestore(); revoke.mockRestore(); }
    }, 15000);
    browserTest('原资料法代CID与当前任职不一致时不展示原照片', async () => {
        const path = '/api/institutions/legal-representative/photo/e46f0324-1275-42b4-916a-78824e66d320';
        const c = await mount({ view: 'representative', photo: { path, personCid: 'another-person' } });
        try {
            expect(document.body.textContent).toContain('暂无照片');
            expect(c.fetcher.mock.calls.some(([url]) => String(url) === path)).toBe(false);
            expect(c.button('更换')).toBeTruthy();
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('独立工作台照片资料读取失败明确重试，沿用原机构只读接口', async () => {
        const c = await mount({ view: 'representative', photoMetadata: true, failedPhotoMetadata: true });
        try {
            expect(document.body.textContent).toContain('照片资料读取失败');
            expect(document.querySelector('[data-identity-cid="'+anchor+'"]')).not.toBeNull();
            await c.click('重试');
            expect(document.body.textContent).not.toContain('照片资料读取失败');
            expect(document.body.textContent).toContain('暂无照片');
            expect(c.fetcher.mock.calls.filter(([url]) => String(url) === '/api/institutions/fixture-institution')).toHaveLength(2);
            expect(c.assertion).not.toHaveBeenCalled(); expect(c.submit).not.toHaveBeenCalled();
        } finally { await c.dispose(); }
    }, 15000);
    browserTest('更换必须指定人员，空输入不转为解除；有效输入进入任免审阅', async () => {
        const c = await mount({ view: 'representative', commissioner: true });
        try {
            await c.click('更换'); await c.click('核对变更');
            expect(document.body.textContent).toContain('选择新的法定代表人');
            expect(document.body.textContent).not.toContain('确认解除法定代表人');
            expect(document.body.textContent).not.toContain('确认更换法定代表人');
            expect(c.assertion).not.toHaveBeenCalled();
            await c.fill('新法定代表人身份CID号', anchor);
            await c.fill('法定代表人姓', '合成'); await c.fill('法定代表人名', '人员');
            await c.click('核对变更');
            expect(document.body.textContent).toContain('确认更换法定代表人');
            expect(document.body.textContent).toContain('唯一LR任职');
            expect(document.body.textContent).toContain('合成人员');
            expect(document.body.textContent).not.toContain('解除并清空链上记录');
            await c.click('取消');
            expect(c.assertion).not.toHaveBeenCalled(); expect(c.signChain).not.toHaveBeenCalled();
            expect(c.fetcher.mock.calls.every(([path]) => String(path).endsWith('/governance'))).toBe(true);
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


// 合成二维码只用于前端协议与并发边界回归；真实密码学由Runtime/冷钱包测试覆盖。 / Synthetic QR code is only used for front-end protocol and concurrent boundary regression testing; real cryptography is covered by Runtime/cold wallet testing.
describe('通用链签名二维码传输回归', () => {
    const account = (n: number) => '0x' + n.toString(16).padStart(2, '0').repeat(32);
    const bytes = (hex: string) => Uint8Array.from(Buffer.from(hex.slice(2), 'hex'));
    const encode = (value: ArrayLike<number>) => Buffer.from(value).toString('base64url');
    const browserTest = process.env.ONSTATE_TEST_DOM ? it : it.skip;
    async function signaturePage(mockNotice = false) {
        vi.doUnmock('./controls');
        vi.resetModules();
        const { createRequire } = await import('node:module');
        const { JSDOM } = createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
        const dom = new JSDOM('<div id="root"></div>', { url: 'https://onstate.example.invalid/', pretendToBeVisual: true });
        const computed = dom.window.getComputedStyle.bind(dom.window);
        dom.window.getComputedStyle = (element: Element) => computed(element);
        dom.window.matchMedia = () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} });
        for (const key of ['window', 'document', 'navigator', 'HTMLElement', 'HTMLBodyElement', 'HTMLInputElement', 'Element', 'ShadowRoot', 'SVGElement', 'Node', 'MutationObserver', 'getComputedStyle']) vi.stubGlobal(key, dom.window[key]);
        vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
        const React = await import('react');
        const proof = '0x' + 'ab'.repeat(64), calls: string[] = [];
        const fetcher = vi.spyOn(globalThis, 'fetch').mockImplementation(async path => { calls.push(String(path)); throw new Error('unexpected request'); });
        const camera:{active:boolean;detect?: (raw:string)=>void|false|Promise<void|false>}={active:false};
        vi.doMock('@gmb/protocol', async importOriginal => ({...await importOriginal<typeof import('@gmb/protocol')>(), ScannerView: (props:{active?:boolean;onRawValue:(raw:string)=>void|false|Promise<void|false>}) => {camera.active=props.active!==false;camera.detect=props.onRawValue;return null;}}));
        if (mockNotice) {
            vi.doMock('./controls', async original => ({
                ...await original<typeof import('./controls')>(),
                notice: { success: vi.fn(), error: vi.fn(), warning: vi.fn() },
            }));
        }
        const { passkeyClient } = await import('./auth');
        const passkey = vi.spyOn(passkeyClient, 'assert').mockResolvedValue('unused');
        const { createRoot } = await import('react-dom/client');
        const root = createRoot(document.getElementById('root')!);
        const flush = () => React.act(async () => { await new Promise(resolve => setTimeout(resolve, 30)); });
        const click = async (text: string) => { const item = [...document.querySelectorAll('button')].find(b => b.textContent?.replace(/\s/g, '') === text); expect(item, text).toBeTruthy(); await React.act(async () => item!.click()); await flush(); };
        return { React, root, proof, camera, calls, fetcher, passkey, flush, click, disposePage: async () => {
            await React.act(async () => root.unmount()); fetcher.mockRestore(); passkey.mockRestore();
            vi.doUnmock('@gmb/protocol'); vi.doUnmock('./qr'); dom.window.close(); vi.unstubAllGlobals(); vi.resetModules();
        } };
    }
    async function transportFrames(text: string): Promise<string[]> {
        const {QrSession}=await import('@gmb/protocol');const encoder=await QrSession.open('encode',text);
        const first=encoder.next().text;const count=first.split('/').length===3?Number(first.split('/')[1]!.split('-')[1]):1;
        const frames=[first,...Array.from({length:count-1},()=>encoder.next().text)];encoder.close();return frames;
    }
    for (const walletIndex of [4, 3, 6] as const) browserTest(`钱包${walletIndex}扫码登录使用本人会话和链上返回的主钱包（个人应用）`, async () => {
        const c = await signaturePage(true);
        const wallet = account(walletIndex);
        const expiresAt = Math.floor(Date.now() / 1000) + __SIGNING_QR_LIFETIME_SECONDS__;
        const challengeId = 'personal-login-test';
        const identity = {
            cid: 'CN-PERSON', wallet, mainWallet: account(4),
            genesisHash: account(5),
        };
        const enterPersonal = vi.fn();
        c.fetcher.mockImplementation(async (path, init) => {
            const body = JSON.parse(String(init?.body));
            if (String(path).endsWith('/sign-request')) {
                return new Response(JSON.stringify({code:0,data:{
                    challengeId, sessionId: body.sessionId, loginQrPayload: 'PERSONAL_LOGIN_REQUEST', expiresAt,
                    candidates: [{cid: identity.cid,kind:'personal'}],
                }}));
            }
            expect(String(path)).toMatch(/qr\/complete$/);
            expect(body).not.toHaveProperty('personal');
            expect(body.accountId).toBe(wallet);
            expect(body.candidateCid).toBe(identity.cid);
            return new Response(JSON.stringify({code:0,data:{status:'SUCCESS',accessToken:'personal-test-token',personal:identity}}));
        });
        try {
            const { AuthProvider, LoginView } = await import('./auth');
            await c.React.act(async () => c.root.render(
                <AuthProvider personalOnly><LoginView onPersonalLogin={enterPersonal} /></AuthProvider>,
            ));
            expect(document.querySelector('[aria-label="登录身份"]')).toBeNull();
            await c.click('识别账户码');
            await c.React.act(async () => { await c.camera.detect!(JSON.stringify({p:'QR_V1',k:5,b:{n:wallet}})); });
            await c.flush();
            expect(c.fetcher).toHaveBeenCalledTimes(1);
            expect(JSON.parse(String(c.fetcher.mock.calls[0][1]?.body))).not.toHaveProperty('personal');
            const choices = [...document.querySelectorAll<HTMLElement>('.ant-modal .ant-radio-wrapper')];
            expect(choices).toHaveLength(0);
            expect(document.body.textContent).not.toContain('选择登录身份');
            await c.click('扫描签名响应');
            await c.React.act(async () => { await c.camera.detect!(JSON.stringify({
                p:'QR_V1',k:2,i:challengeId,e:expiresAt,b:{u:encode(bytes(wallet)),s:encode(bytes(c.proof))},
            })); });
            await c.flush();
            expect(enterPersonal).toHaveBeenCalledWith({ ...identity, accessToken: 'personal-test-token' });
        } finally { vi.doUnmock('./controls'); await c.disposePage(); }
    }, 15000);

    browserTest('登录先识别账户码，模糊二维码只作占位，生成及重试不锁死入口',async()=>{
        const c=await signaturePage(true);


        try{
            const {LoginView, AuthProvider}=await import('./auth');
            await c.React.act(async()=>c.root.render(c.React.createElement(AuthProvider, null, c.React.createElement(LoginView))));await c.flush();await c.flush();
            for(const text of ['统一扫码登录','请使用「公民钱包」中的账户码生成挑战码，再由同一钱包签名登录。','登录用户','生成的登录挑战码，仅该钱包账户可以签名。','扫描身份CID号绑定的钱包账户码'])expect(document.body.textContent).toContain(text);
            const placeholder=()=>document.querySelector<SVGElement>('[aria-hidden="true"] svg');
            expect(placeholder()).not.toBeNull();const placeholderSize=Number(placeholder()!.getAttribute('width'));expect(placeholderSize).toBeGreaterThanOrEqual(280);expect(placeholderSize).toBeLessThanOrEqual(320);expect(placeholder()!.closest('.citizen-qr')).not.toBeNull();expect(placeholder()!.querySelector('path[fill="#007A74"]')).not.toBeNull();expect(placeholder()!.closest<HTMLElement>('[aria-hidden]')!.style.filter).toContain('blur(3px)');expect(c.calls).toEqual([]);
            const scan=()=>[...document.querySelectorAll('button')].find(button=>button.textContent==='识别账户码')!;
            expect(scan().disabled).toBe(false);await c.click('识别账户码');expect(c.camera.active).toBe(true);
            await c.React.act(async()=>{await c.camera.detect!('ONSTATE_QR_PLACEHOLDER');});await c.flush();expect(c.calls).toEqual([]);expect(scan().disabled).toBe(false);
            let release!:(value:Response)=>void;const response=new Promise<Response>(resolve=>{release=resolve;});
            c.fetcher.mockImplementation(async path=>{c.calls.push(String(path));return response;});
            await c.click('识别账户码');const raw=JSON.stringify({p:'QR_V1',k:5,b:{n:account(3)}});
            await c.React.act(async()=>{await c.camera.detect!(raw);});await c.flush();
            expect(scan().disabled).toBe(true);expect(c.camera.active).toBe(false);expect(c.calls).toHaveLength(1);expect(c.calls[0]).toContain('/api/admin/auth/qr/sign-request');
            expect(JSON.parse(String(c.fetcher.mock.calls[0]![1]?.body)).identityQr).toBe(raw);
            const loginTime = Date.now();
            const clock = vi.spyOn(Date, 'now').mockReturnValue(loginTime);
            await c.React.act(async()=>release(new Response(JSON.stringify({code:0,data:{challengeId:'login-ui-test',candidates:[{cid:'federal-test',kind:'institution'}],challengePayload:'synthetic-challenge',loginQrPayload:'SYNTHETIC_LOGIN_REQUEST',origin:'https://onstate.example.invalid',domain:'onstate.example.invalid',sessionId:'synthetic-session',expiresAt:Math.floor(loginTime/1000)+__SIGNING_QR_LIFETIME_SECONDS__}}),{headers:{'content-type':'application/json'}})));await c.flush();await c.flush();
            await c.click('确认选择');await c.flush();
            const challengeSvg=document.querySelector('.citizen-qr svg')!;const challengeSize=Number(challengeSvg.getAttribute('width'));expect(challengeSize).toBeGreaterThanOrEqual(280);expect(challengeSize).toBeLessThanOrEqual(320);expect(challengeSvg.getAttribute('height')).toBe(String(challengeSize));
            // 同一320px空间内按整模块对齐，内容不同只允许不足一模块的取整差。 / In the same 320px space, the whole module is aligned, and only the whole difference of less than one module is allowed for different contents.
            expect(Math.abs(challengeSize-placeholderSize)).toBeLessThan(41);
            expect(document.body.textContent).toContain(`${__SIGNING_QR_LIFETIME_SECONDS__}秒`);expect(document.body.textContent).not.toContain('有效期至');expect(document.body.textContent).not.toContain(account(3).slice(0,8));
            clock.mockReturnValue(loginTime + 2000);await new Promise(resolve=>setTimeout(resolve,1050));await c.flush();expect(document.body.textContent).toContain(`${__SIGNING_QR_LIFETIME_SECONDS__ - 2}秒`);clock.mockRestore();
            expect(placeholder()).toBeNull();expect([...document.querySelectorAll('button')].find(button=>button.textContent==='扫描签名响应')!.disabled).toBe(false);
            await c.click('重新扫描账户码');await c.flush();expect(placeholder()).not.toBeNull();expect(scan().disabled).toBe(false);
            c.fetcher.mockRejectedValueOnce(Error('合成挑战创建失败'));await c.click('识别账户码');await c.React.act(async()=>{await c.camera.detect!(raw);});await c.flush();
            expect(placeholder()).not.toBeNull();expect(scan().disabled).toBe(false);expect(c.fetcher).toHaveBeenCalledTimes(2);
            // 进入签名阶段后仍必须有真实可展示请求，第一步的放行不能延续到签名响应。 / After entering the signature stage, there must still be a real displayable request, and the release of the first step cannot continue to the signature response.
            c.fetcher.mockResolvedValueOnce(new Response(JSON.stringify({code:0,data:{challengeId:'missing-qr-test',candidates:[{cid:'federal-test',kind:'institution'}],loginQrPayload:'',sessionId:'synthetic-session',expiresAt:Math.floor(Date.now()/1000)+__SIGNING_QR_LIFETIME_SECONDS__}}),{headers:{'content-type':'application/json'}}));
            await c.click('识别账户码');await c.React.act(async()=>{await c.camera.detect!(raw);});await c.flush();
            await c.click('确认选择');
            expect([...document.querySelectorAll('button')].find(button=>button.textContent==='扫描签名响应')!.disabled).toBe(true);
            await c.click('重新扫描账户码');expect(scan().disabled).toBe(false);
        }finally{vi.doUnmock('./auth');vi.doUnmock('./controls');await c.disposePage();}
    },15000);
    browserTest('无链上用户的真实提示可见且自动消失，恢复账户码入口',async()=>{
        const c=await signaturePage();

        vi.doUnmock('./controls');
        let notice: typeof import('./controls')['notice'] | undefined;
        try {
            notice=(await import('./controls')).notice;
            const {LoginView, AuthProvider}=await import('./auth');
            await c.React.act(async()=>c.root.render(c.React.createElement(AuthProvider, null, c.React.createElement(LoginView))));await c.flush();
            c.fetcher.mockResolvedValueOnce(new Response(JSON.stringify({code:2002,errorCode:'ONSTATE_LOGIN_USER_NOT_ONCHAIN',message:'该二维码没有链上用户，请更换账户后重试。'}),{status:403,headers:{'content-type':'application/json'}}));
            await c.click('识别账户码');
            await c.React.act(async()=>{await c.camera.detect!(JSON.stringify({p:'QR_V1',k:5,b:{n:account(4)}}));});await c.flush();await c.flush();
            expect(document.querySelector('.ant-message-notice-content')?.textContent).toBe('该二维码没有链上用户，请更换账户后重试。');
            expect(document.querySelector('[aria-hidden="true"] svg')).not.toBeNull();
            expect([...document.querySelectorAll('button')].find(b=>b.textContent==='识别账户码')!.disabled).toBe(false);
            expect(c.calls).toEqual([]);expect(c.fetcher).toHaveBeenCalledTimes(1);
            await new Promise(resolve=>setTimeout(resolve,2800));await c.flush();
            expect(document.querySelector('.ant-message-notice-content')).toBeNull();
        } finally {
            notice?.destroy();await c.flush();vi.doUnmock('./auth');await c.disposePage();
        }
    },15000);
    browserTest('普通签名未有请求仍禁用，登录的无请求扫描配置也不能越过忙碌禁用',async()=>{
        const c=await signaturePage();
        try{
            const {CitizenSignaturePanel}=await import('./qr');
            await c.React.act(async()=>c.root.render(c.React.createElement(CitizenSignaturePanel,{onDetected:vi.fn()})));await c.flush();
            const button=()=>[...document.querySelectorAll('button')].find(button=>button.textContent==='开启扫码')!;
            expect(button().disabled).toBe(true);
            await c.React.act(async()=>c.root.render(c.React.createElement(CitizenSignaturePanel,{scannerRequiresQr:false,scannerDisabled:true,onDetected:vi.fn()})));await c.flush();
            expect(button().disabled).toBe(true);expect(c.calls).toEqual([]);
        }finally{await c.disposePage();}
    },15000);
    it('PQ长请求由公共UR恢复原文，拒绝混帧和篡改，丢帧重复不提前完成',async()=>{
        const {QrSession}=await import('@gmb/protocol');const text='完整链签名请求'.repeat(600),frames=await transportFrames(text);
        const receiver=await QrSession.open('decode');
        try{
            expect(receiver.next(frames[0]!).complete).toBe(false);expect(receiver.next(frames[0]!).complete).toBe(false);
            const other=await transportFrames(text+'tamper');expect(()=>receiver.next(other[0]!)).toThrow();
            expect(()=>receiver.next(frames[1]!.slice(0,-1)+'!')).toThrow();
            let complete='';for(const frame of frames.slice(1).reverse()){const value=receiver.next(frame);if(value.complete)complete=value.text;}
            expect(complete).toBe(text);
        }finally{receiver.close();}
    });
    browserTest('PQ长二维码自动轮播，切换请求不展示旧帧，且不逐帧请求后端',async()=>{
        const c=await signaturePage();const {QrSession}=await import('@gmb/protocol');
        const next=vi.spyOn(QrSession.prototype,'next');
        try{
            const {CitizenSignaturePanel}=await import('./qr');
            const text='signed-chain-request-'.repeat(220),props={qrValue:text,onDetected:vi.fn()};
            await c.React.act(async()=>c.root.render(c.React.createElement(CitizenSignaturePanel,props)));await c.flush();await c.flush();
            expect(document.querySelector('svg path[fill="#007A74"]')).not.toBeNull();
            const frame = document.querySelector('[data-qr-frame]')!;
            expect(frame.textContent).toBe('');
            expect(frame.querySelector('svg')).not.toBeNull();
            expect(document.querySelector('.citizen-qr-controls')).toBeNull();
            expect(document.body.textContent).not.toContain('请持续扫码');
            const first=next.mock.results.filter(value=>value.type==='return').slice(-1)[0]!.value.text;
            expect(first.startsWith('UR:CITIZEN/')).toBe(true);
            await c.React.act(async () => { await vi.waitFor(() => expect(next.mock.calls.length).toBeGreaterThan(1)); });
            const second=next.mock.results.filter(value=>value.type==='return').slice(-1)[0]!.value.text;
            expect(second).not.toBe(first);
            await c.React.act(async()=>c.root.render(c.React.createElement(CitizenSignaturePanel,{...props,qrValue:'short-new-request'})));await c.flush();
            const latest=next.mock.results.filter(value=>value.type==='return').slice(-1)[0]!.value.text;
            const receiver=await QrSession.open('decode');try{expect(receiver.next(latest).text).toBe('short-new-request')}finally{receiver.close()}
            expect(c.calls).toEqual([]);
            expect(next.mock.results.filter(value=>value.type==='return').every(value=>new TextEncoder().encode(value.value.text).length<=2048)).toBe(true);
        }finally{next.mockRestore();await c.disposePage();}
    },15000);

    browserTest('原签名调用未启用机构选项时保持旧返回形状，不夹带响应原文', async () => {
        const c=await signaturePage();
        try {
            const {useChainSign}=await import('./qr');
            let flow!: ReturnType<typeof useChainSign>;
            function ExistingConsumer(){ flow=useChainSign();return flow.chainSignModal; }
            await c.React.act(async()=>c.root.render(c.React.createElement(ExistingConsumer)));
            const request=JSON.stringify({p:'QR_V1',k:1,i:'original-sign-request-test',e:Math.floor(Date.now()/1000)+60,b:{a:1,g:0,u:encode(bytes(account(3))),d:encode([1,2,3])}});
            let signed!: Promise<import('./qr').ChainSignResult>;
            await c.React.act(async()=>{signed=flow.signChain('original-sign-request-test',request); void signed.catch(() => {});});
            const scan = [...document.querySelectorAll('button')].find(button => button.textContent?.includes('开启扫码'));
            expect(scan).toBeTruthy();
            await c.React.act(async () => scan!.click()); await c.flush();
            expect(c.camera.active).toBe(true);
            await c.React.act(async () => {
                await c.camera.detect!(JSON.stringify({p:'QR_V1',k:2,i:'original-sign-request-test',
                    e:JSON.parse(request).e,b:{u:JSON.parse(request).b.u,s:encode(bytes(c.proof))}}));
            });
            const result=await signed;
            expect(result.accountId).toBe(account(3));expect(result.signature).toBe(c.proof);expect(result).not.toHaveProperty('response');
            expect(c.passkey).not.toHaveBeenCalled();expect(c.calls).not.toContain('submit');
        } finally {await c.disposePage();}
    },15000);

});

it('旧名单字段在认证与签名前拒绝，不自动转换为纯岗位动作', async () => {
  const {prepareInstitutionGovernance}=await import('./orgs');
  const client=await import('./auth');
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
