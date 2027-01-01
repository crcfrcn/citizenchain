// 私权机构工作台、独立顶栏及七个顶级页签。
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { renderToStaticMarkup } from "react-dom/server";
import { act, Fragment } from "react";
import { createRoot } from "react-dom/client";
import { PrivateApplication, PrivateInstitutionWorkspace } from "../frontend/workspace";
import leftArrow from '../../../assets/icons/left.svg?url';

const passkey = vi.hoisted(() => ({
  auth: {
    setupRequired: true, workspace: { workspace_kind: 'private' },
    institutionCidNumber: 'GZ018-SFGYR-201206100-2026', shortName: '示例机构',
    familyName: '李', givenName: '四', accessToken: 'fixture',
  } as import('../../../node/frontend/on/auth').AdminAuth | null,
  register: vi.fn(),
  logout: vi.fn(),
  acceptLogin: vi.fn(),
  loadPay: vi.fn(),
  ownInstitution: vi.fn(),
}));

type Frame = typeof import('../../src/frontend/cards').DirectoryCard;

vi.mock('../../../node/frontend/on/auth', async original => ({
  ...await original<typeof import('../../../node/frontend/on/auth')>(),
  AuthProvider: Fragment,
  useAuth: () => ({ auth: passkey.auth }),
  useAuthContext: () => ({ logout: passkey.logout }),
  useAdminLoginSession: () => passkey.acceptLogin,
  usePasskeyRegistration: () => ({ busy: false, register: passkey.register }),
}));

vi.mock('../../../node/frontend/on/accounts', async original => ({
  ...await original<typeof import('../../../node/frontend/on/accounts')>(),
  AccountManageSection: ({frame: Frame}: {frame:Frame}) => <Frame title="账户列表"><span>账户视图</span></Frame>,
  InstitutionFundsPanel: ({frame: Frame}: {frame:Frame}) => <Frame title="机构治理"><span>治理视图</span></Frame>,
}));
vi.mock('../../../node/frontend/on/orgs', async original => ({
  ...await original<typeof import('../../../node/frontend/on/orgs')>(),
  getOwnInstitution: passkey.ownInstitution,
  useInstitutionCodeLabels: () => ({SFGY:'公益组织'}),
  RepresentativeView: ({embedded}: {embedded?:boolean}) => embedded ? <section aria-label="法定代表人">法定代表人视图</section> : <div>法定代表人视图</div>,
  RolesView: ({frame: Frame}: {frame:Frame}) => <Frame title="链上岗位"><span>岗位视图</span></Frame>,
  AssignmentsView: ({frame: Frame}: {frame:Frame}) => <Frame title="任职管理"><span>任职视图</span></Frame>,
}));

const auth = (kind: string) => ({ workspace: { workspace_kind: kind, workspace_modules: [] } }) as never;
beforeEach(() => {
  passkey.ownInstitution.mockResolvedValue({ institution: {
    cidNumber:'GZ018-SFGYR-201206100-2026',institutionCode:'SFGY',category:'PRIVATE_INSTITUTION',
    fullName:'示例机构全称',fullNameEn:'Example Foundation',privateType:'WELFARE',hasLegalPersonality:true,
  }});
  vi.stubGlobal('matchMedia', (media: string) => ({
    media, matches: false, addListener: vi.fn(), removeListener: vi.fn(),
    addEventListener: vi.fn(), removeEventListener: vi.fn(),
  }));
});
afterEach(() => vi.unstubAllGlobals());

describe('私权本机构工作台', () => {
  it('登录复用统一扫码卡片并保留私权机构注册入口', () => {
    const previous = passkey.auth;
    try {
      passkey.auth = null;
      const html = renderToStaticMarkup(<PrivateApplication loadCitizenPay={passkey.loadPay} />);
      expect(html).toContain('data-platform-country="true">中华民族联邦共和国');
      expect(html).toContain('data-platform-name="true">链上应用平台');
      expect(html).toContain('data-platform-module="true">私权机构');
      expect(html).toMatch(/constitution\.png/u);
      expect(html).toContain('data-national-flag="true"');
      expect(html).toContain('href="/register"');
      expect(html).toMatch(/class="citizen-login-stage"><div data-citizen-login-card/);
      expect(html).toContain('统一扫码登录');
    } finally { passkey.auth = previous; }
  });
  it('首次设置失败保留会话，成功后进入私权工作台', async () => {
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    const host = document.createElement('div');
    const root = createRoot(host);
    const render = () => act(async () => root.render(<PrivateApplication loadCitizenPay={passkey.loadPay} />));
    const button = () => Array.from(host.querySelectorAll('button')).find(item => item.textContent === '设置密钥');
    try {
      passkey.auth!.setupRequired = true;
      passkey.register.mockResolvedValueOnce(undefined);
      await render();
      await act(async () => button()?.click());
      expect(passkey.register).toHaveBeenCalledTimes(1);
      expect(button()).toBeTruthy();
      expect(passkey.logout).not.toHaveBeenCalled();
      expect(passkey.acceptLogin).not.toHaveBeenCalled();
      expect(host.querySelector('[role=tablist]')).toBeNull();
      expect(host.querySelector('header')?.textContent).toContain('示例机构·李四');
      passkey.register.mockImplementationOnce(async () => {
        passkey.auth!.setupRequired = false;
        await render();
      });
      await act(async () => button()?.click());
      expect(button()).toBeUndefined();
      expect(host.querySelector('[role=tab][aria-selected=true]')?.textContent).toBe('首页');
    } finally {
      await act(async () => root.unmount());
      vi.unstubAllGlobals();
    }
  });
  it('缺少工作台和其他机构工作台均不渲染', () => {
    expect(renderToStaticMarkup(<PrivateInstitutionWorkspace loadCitizenPay={passkey.loadPay} auth={{} as never} />)).toBe('');
    for (const kind of ['registry', 'judicial', 'legislation']) expect(renderToStaticMarkup(<PrivateInstitutionWorkspace loadCitizenPay={passkey.loadPay} auth={auth(kind)} />)).toBe('');
  });
  it('私权机构仅展示已登记的七个页签', () => {
    const normal = renderToStaticMarkup(<PrivateInstitutionWorkspace loadCitizenPay={passkey.loadPay} auth={auth('private')} />);
    expect(normal).toContain('机构 CID'); expect(normal).not.toContain('管理员'); expect(normal).not.toContain('ant-spin');
    const tabs = [...new DOMParser().parseFromString(normal, 'text/html').querySelectorAll('[role="tab"]')];
    expect(tabs.map(tab => tab.textContent))
      .toEqual(['首页', '公民付', '账户管理', '机构治理', '岗位管理', '任职管理', '机构信息']);
    expect(tabs[0].querySelector('img[alt=""]')?.getAttribute('src')).toBe(leftArrow);
    expect(normal).not.toContain('暂无操作记录');
  });
  it('私权工作台激活宿主的零外边距样式', () => {
    const shell = readFileSync(resolve(import.meta.dirname, '../../src/frontend/index.html'), 'utf8');
    const css = new DOMParser().parseFromString(shell, 'text/html').querySelector('style')!.textContent;
    const style = document.createElement('style');
    style.textContent = css;
    const panel = document.createElement('section');
    panel.className = 'onapp-private-workspace';
    document.head.append(style);
    document.body.append(panel);
    try {
      expect(window.getComputedStyle(document.body).margin).toBe('0px');
    } finally {
      panel.remove();
      style.remove();
    }
  });
});


it('七个页签分别打开自己的内容，顶栏与退出在公民付失败时仍可用', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.createElement('div');
  const root = createRoot(host);
  const consoleError = vi.spyOn(console, 'error').mockImplementation(() => {});
  passkey.auth!.setupRequired = false;
  let fail!: (error: Error) => void;
  passkey.loadPay.mockReset()
    .mockReturnValueOnce(new Promise((_resolve, reject) => { fail = reject; }))
    .mockResolvedValueOnce(({frame: Frame}: {frame:Frame}) => <Frame title="公民付"><span>共用公民付</span></Frame>);
  const click = (label: string) => act(async () => {
    const button = [...host.querySelectorAll('button')].find(item => item.textContent?.replace(/\s+/g, '') === label);
    expect(button).toBeTruthy();
    button!.click();
  });
  const panel = () => host.querySelector('[role="tabpanel"]:not([hidden])');
  function expectFrame() {
    expect(panel()?.hasAttribute('data-workspace-panel')).toBe(true);
    expect(panel()?.querySelectorAll('.onapp-directory-card')).toHaveLength(1);
    const body = panel()?.querySelector<HTMLElement>('.ant-card-body');
    expect([body?.style.paddingLeft,body?.style.paddingRight,body?.style.paddingBottom]).toEqual(['24px','24px','24px']);
  }
  try {
    await act(async () => root.render(<PrivateApplication loadCitizenPay={passkey.loadPay}/>));
    const header = host.querySelector('header');
    expect(header?.querySelector('[data-platform-country]')?.textContent).toBe('中华民族联邦共和国');
    expect(header?.querySelector('[data-platform-name]')?.textContent).toBe('链上应用平台');
    expect(header?.querySelector('[data-platform-module]')?.textContent).toBe('私权机构');
    expect(header?.querySelector('[data-platform-flag] canvas[data-national-flag]')?.getAttribute('data-flag-source')).toMatch(/constitution\.png/u);
    expect(header?.textContent).toContain('示例机构·李四');
    expect(header?.querySelector('button')?.classList.contains('ant-btn-dangerous')).toBe(true);
    expect(panel()?.textContent).toContain('机构 CID');
    expectFrame();
    await click('公民付');
    expect(panel()?.querySelector('[role=status]')).toBeTruthy();
    await act(async () => fail(new Error('fixture')));
    expect(panel()?.textContent).toContain('公民付暂不可用');
    expectFrame();
    expect(host.querySelector('header')).toBe(header);
    expect(host.querySelectorAll('[role=tab]')).toHaveLength(7);
    await click('重试');
    expect(passkey.loadPay).toHaveBeenLastCalledWith(true);
    expect(panel()?.textContent).toContain('共用公民付');
    expectFrame();

    for (const [tab, text] of [
      ['账户管理', '账户视图'], ['机构治理', '治理视图'], ['岗位管理', '岗位视图'],
      ['任职管理', '任职视图'], ['机构信息', '本机构信息'], ['首页', '机构 CID'],
    ]) {
      await click(tab);
      expect(panel()?.textContent).toContain(text);
      expectFrame();
      if (tab === '机构信息') {
        const grid = panel()?.querySelector('.ant-descriptions');
        const label = grid?.querySelector('.ant-descriptions-item-label');
        expect(label?.nextElementSibling?.matches('.ant-descriptions-item-content')).toBe(true);
        expect(grid?.textContent).toContain('公益组织');
        expect(grid?.textContent).toContain('具有法人资格');
        expect(grid?.textContent).not.toContain('主账户');
        expect(grid?.textContent).not.toContain('创建时间');
        const representative=panel()?.querySelector('[aria-label="法定代表人"]');
        expect(representative).toBeTruthy();
        expect(grid!.compareDocumentPosition(representative!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      }
    }
    await click('退出');
    expect(passkey.logout).toHaveBeenCalledOnce();
  } finally {
    await act(async () => root.unmount());
    consoleError.mockRestore();
    vi.unstubAllGlobals();
  }
});
