import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterAll, describe, expect, it, vi } from 'vitest';
declare const __SIGNING_QR_LIFETIME_SECONDS__: number;

// Ant Design 的 CommonJS 入口在工作台目录，和节点测试渲染器共用同一份 React。
const nodeRequire = createRequire(import.meta.url);
const browserRequire = createRequire(resolve(dirname(fileURLToPath(import.meta.url)), '../../../onstate/platform/frontend/package.json'));
const reactCopies = new Map<string, NodeModule | undefined>();
for (const dependency of ['react', 'react-dom']) {
    try {
        const browserEntry = browserRequire.resolve(dependency);
        const nodeEntry = nodeRequire.resolve(dependency);
        if (browserEntry === nodeEntry) continue;
        nodeRequire(dependency);
        reactCopies.set(browserEntry, nodeRequire.cache[browserEntry]);
        nodeRequire.cache[browserEntry] = nodeRequire.cache[nodeEntry];
    } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== 'MODULE_NOT_FOUND') throw error;
    }
}
afterAll(() => {
    for (const [entry, previous] of reactCopies) {
        if (previous) nodeRequire.cache[entry] = previous;
        else delete nodeRequire.cache[entry];
    }
});

// 合成二维码只用于前端协议与并发边界回归；真实密码学由Runtime/冷钱包测试覆盖。 / Synthetic QR code is only used for front-end protocol and concurrent boundary regression testing; real cryptography is covered by Runtime/cold wallet testing.
describe('节点统一扫码登录与二维码传输', () => {
    const account = (n: number) => '0x' + n.toString(16).padStart(2, '0').repeat(32);
    const bytes = (hex: string) => Uint8Array.from(Buffer.from(hex.slice(2), 'hex'));
    const encode = (value: ArrayLike<number>) => Buffer.from(value).toString('base64url');
    // 登录组件随两个浏览器宿主编译，纯节点前端独立运行时可能没有工作台依赖。
    const browserDependencies = resolve(dirname(fileURLToPath(import.meta.url)), '../../../onstate/platform/frontend/node_modules/antd/package.json');
    const browserTest = process.env.ONSTATE_TEST_DOM && existsSync(browserDependencies) ? it : it.skip;
    async function signaturePage(mockNotice = false) {
        vi.doUnmock('../../../onstate/platform/frontend/controls');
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
        vi.doMock('@citizenchain/protocol', async importOriginal => ({...await importOriginal<typeof import('@citizenchain/protocol')>(), ScannerView: (props:{active?:boolean;onRawValue:(raw:string)=>void|false|Promise<void|false>}) => {camera.active=props.active!==false;camera.detect=props.onRawValue;return null;}}));
        if (mockNotice) {
            vi.doMock('../../../onstate/platform/frontend/controls', async original => ({
                ...await original<typeof import('../../../onstate/platform/frontend/controls')>(),
                notice: { success: vi.fn(), error: vi.fn(), warning: vi.fn() },
            }));
        }
        const { passkeyClient } = await import('../../../onstate/platform/frontend/auth');
        const passkey = vi.spyOn(passkeyClient, 'assert').mockResolvedValue('unused');
        const { createRoot } = await import('react-dom/client');
        const root = createRoot(document.getElementById('root')!);
        const flush = () => React.act(async () => { await new Promise(resolve => setTimeout(resolve, 30)); });
        const click = async (text: string) => { const item = [...document.querySelectorAll('button')].find(b => b.textContent?.replace(/\s/g, '') === text); expect(item, text).toBeTruthy(); await React.act(async () => item!.click()); await flush(); };
        return { React, root, proof, camera, calls, fetcher, passkey, flush, click, disposePage: async () => {
            await React.act(async () => root.unmount()); fetcher.mockRestore(); passkey.mockRestore();
            vi.doUnmock('@citizenchain/protocol'); vi.doUnmock('../desktop/qr'); dom.window.close(); vi.unstubAllGlobals(); vi.resetModules();
        } };
    }
    async function transportFrames(text: string): Promise<string[]> {
        const {QrSession}=await import('@citizenchain/protocol');const encoder=await QrSession.open('encode',text);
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
            const { LoginView } = await import('../desktop/login');
            await c.React.act(async () => c.root.render(
                <LoginView onPersonalLogin={enterPersonal} />,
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
        } finally { vi.doUnmock('../../../onstate/platform/frontend/controls'); await c.disposePage(); }
    }, 15000);

    for (const moduleName of ['途遇餐饮', '途遇酒店', '途遇票务', '途遇活动', '途遇厂家']) browserTest(`${moduleName}只用账户扫码、挑战签名和回扫登录`, async () => {
        const c = await signaturePage(true);
        const { LoginPage, LoginView } = await import('../desktop/login');
        const origin = window.location.origin;
        const wallet = account(4);
        const cid = 'NX013-SFGY1-937676656-2026';
        const expiresAt = Math.floor(Date.now() / 1000) + 120;
        const receipt = vi.fn();
        const { notice: report } = await import('../../../onstate/platform/frontend/controls');
        let sessionId = '';
        c.fetcher.mockImplementation(async (path, init) => {
            const body = JSON.parse(String(init?.body));
            if (path === '/api/admin/auth/qr/sign-request') {
                expect(Object.keys(body).sort()).toEqual(['identityQr', 'origin', 'sessionId']);
                expect(body).toMatchObject({ origin });
                sessionId = body.sessionId;
                return new Response(JSON.stringify({code:0,data:{
                    challengeId:'merchant-fixture',sessionId,expiresAt,
                    loginQrPayload:'MERCHANT_REQUEST',candidates:[{cid,kind:'institution'}],
                }}));
            }
            expect(path).toBe('/api/admin/auth/qr/complete');
            expect(body).toMatchObject({
                challengeId:'merchant-fixture', candidateCid:cid, sessionId, accountId:wallet,
                signature:c.proof, response:expect.any(String),
            });
            return new Response(JSON.stringify({code:0,data:{status:'SUCCESS',path:'/workbench'}}));
        });
        try {
            await c.React.act(async () => c.root.render(
                <LoginPage title={moduleName}>
                    <LoginView onMerchantLogin={receipt} report={report} />
                </LoginPage>,
            ));
            expect(document.querySelector('.citizen-login-stage > [data-citizen-login-card]')).toBeTruthy();
            expect(document.querySelector('.citizen-login-header h1')?.textContent).toBe(moduleName);
            expect(document.querySelector('[data-citizen-login-card] input, [data-citizen-login-card] textarea')).toBeNull();
            expect(document.body.textContent).not.toContain('生成登录挑战码');
            await c.click('识别账户码');
            await c.React.act(async () => { await c.camera.detect!(JSON.stringify({p:'QR_V1',k:5,b:{n:wallet}})); });
            await c.flush();
            expect(document.body.textContent).not.toContain('选择登录身份');
            expect(document.body.textContent).not.toContain('签名回执');
            await c.click('扫描签名响应');
            await c.React.act(async () => { await c.camera.detect!(JSON.stringify({
                p:'QR_V1',k:2,i:'merchant-fixture',e:expiresAt,b:{u:encode(bytes(wallet)),s:encode(bytes(c.proof))},
            })); });
            await c.flush();
            expect(receipt).toHaveBeenCalledExactlyOnceWith('/workbench');
        } finally { vi.doUnmock('../../../onstate/platform/frontend/controls'); await c.disposePage(); }
    }, 15000);

    browserTest('经营账户管理多个机构时，必须确认链上候选才会生成挑战', async () => {
        const c = await signaturePage(true);
        const { LoginView } = await import('../desktop/login');
        const { notice: report } = await import('../../../onstate/platform/frontend/controls');
        const candidates = ['institution-a', 'institution-b'].map(cid => ({ cid, kind: 'institution' }));
        const raw = JSON.stringify({ p: 'QR_V1', k: 5, b: { n: account(4) } });
        const reply = (data: object) => new Response(JSON.stringify({ code: 0, data }));
        let sessionId: string;
        c.fetcher.mockImplementation(async (path, init) => {
            expect(path).toBe('/api/admin/auth/qr/sign-request');
            const body = JSON.parse(String(init?.body));
            expect(body.identityQr).toBe(raw);
            if (!body.candidateCid) {
                sessionId = body.sessionId;
                return reply({ candidates });
            }
            expect(body.candidateCid).toBe('institution-b');
            expect(body.sessionId).toBe(sessionId);
            return reply({ candidates: [candidates[1]], challengeId: 'merchant-choice-fixture',
                sessionId, expiresAt: Math.floor(Date.now() / 1000) + 120, loginQrPayload: 'MERCHANT_REQUEST' });
        });
        try {
            await c.React.act(async () => c.root.render(<LoginView onMerchantLogin={vi.fn()} report={report} />));
            await c.click('识别账户码');
            await c.React.act(async () => { await c.camera.detect!(raw); });
            await c.flush();
            expect(document.body.textContent).toContain('选择登录身份');
            expect(document.body.textContent).not.toContain('扫描签名响应');
            expect([...document.querySelectorAll('button')].find(button => button.textContent === '确认选择')?.disabled).toBe(true);
            const candidate = document.querySelector<HTMLInputElement>('input[value="institution-b"]');
            expect(candidate).not.toBeNull();
            await c.React.act(async () => candidate!.click());
            await c.click('确认选择');
            expect(c.fetcher).toHaveBeenCalledTimes(2);
            expect(document.body.textContent).toContain('扫描签名响应');
        } finally { await c.disposePage(); }
    }, 15000);

    browserTest('登录先识别账户码，模糊二维码只作占位，生成及重试不锁死入口',async()=>{
        const c=await signaturePage(true);


        try{
            const {LoginView}=await import('../desktop/login');
            const {notice: report}=await import('../../../onstate/platform/frontend/controls');
            await c.React.act(async()=>c.root.render(c.React.createElement(LoginView, { report })));await c.flush();await c.flush();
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
        }finally{vi.doUnmock('../../../onstate/platform/frontend/auth');vi.doUnmock('../../../onstate/platform/frontend/controls');await c.disposePage();}
    },15000);
    browserTest('无链上用户的真实提示可见且自动消失，恢复账户码入口',async()=>{
        const c=await signaturePage();

        vi.doUnmock('../../../onstate/platform/frontend/controls');
        let notice: typeof import('../../../onstate/platform/frontend/controls')['notice'] | undefined;
        try {
            notice=(await import('../../../onstate/platform/frontend/controls')).notice;
            const {LoginView}=await import('../desktop/login');
            const {notice: report}=await import('../../../onstate/platform/frontend/controls');
            await c.React.act(async()=>c.root.render(c.React.createElement(LoginView, { report })));await c.flush();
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
            notice?.destroy();await c.flush();vi.doUnmock('../../../onstate/platform/frontend/auth');await c.disposePage();
        }
    },15000);
    browserTest('普通签名未有请求仍禁用，登录的无请求扫描配置也不能越过忙碌禁用',async()=>{
        const c=await signaturePage();
        try{
            const {CitizenSignaturePanel}=await import('../desktop/qr');
            await c.React.act(async()=>c.root.render(c.React.createElement(CitizenSignaturePanel,{onDetected:vi.fn()})));await c.flush();
            const button=()=>[...document.querySelectorAll('button')].find(button=>button.textContent==='开启扫码')!;
            expect(button().disabled).toBe(true);
            await c.React.act(async()=>c.root.render(c.React.createElement(CitizenSignaturePanel,{scannerRequiresQr:false,scannerDisabled:true,onDetected:vi.fn()})));await c.flush();
            expect(button().disabled).toBe(true);expect(c.calls).toEqual([]);
        }finally{await c.disposePage();}
    },15000);
    it('PQ长请求由公共UR恢复原文，拒绝混帧和篡改，丢帧重复不提前完成',async()=>{
        const {QrSession}=await import('@citizenchain/protocol');const text='完整链签名请求'.repeat(600),frames=await transportFrames(text);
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
        const c=await signaturePage();const {QrSession}=await import('@citizenchain/protocol');
        const next=vi.spyOn(QrSession.prototype,'next');
        try{
            const {CitizenSignaturePanel}=await import('../desktop/qr');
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
            const {useChainSign}=await import('../../../onstate/platform/frontend/qr');
            let flow!: ReturnType<typeof useChainSign>;
            function ExistingConsumer(){ flow=useChainSign();return flow.chainSignModal; }
            await c.React.act(async()=>c.root.render(c.React.createElement(ExistingConsumer)));
            const request=JSON.stringify({p:'QR_V1',k:1,i:'original-sign-request-test',e:Math.floor(Date.now()/1000)+60,b:{a:1,g:0,u:encode(bytes(account(3))),d:encode([1,2,3])}});
            let signed!: Promise<import('../../../onstate/platform/frontend/qr').ChainSignResult>;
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
