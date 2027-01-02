// 机构管理工作台、独立顶栏及链上、链下人员入口。
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { renderToStaticMarkup } from "react-dom/server";
import { act, Fragment } from "react";
import { createRoot } from "react-dom/client";
import { PrivateApplication, PrivateInstitutionWorkspace } from "../frontend/workspace";
import { StaffPeople } from "../frontend/staff";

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
  staffRequest: vi.fn(),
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
  InstitutionFundsPanel: ({frame: Frame, children}: {frame:Frame; children: import('react').ReactNode}) =>
    <Frame title="工作台" actions={<button>操作</button>}>{children}</Frame>,
}));
vi.mock('../../../node/frontend/on/http', async original => ({
  ...await original<typeof import('../../../node/frontend/on/http')>(),
  adminRequest: passkey.staffRequest,
}));
vi.mock('../../../node/frontend/on/orgs', async original => ({
  ...await original<typeof import('../../../node/frontend/on/orgs')>(),
  getOwnInstitution: passkey.ownInstitution,
  getGovernanceState: async (_auth: unknown, cidNumber: string) => ({ cidNumber,
    representative: { personCid: 'CN220-CTZN2-198805200-2026', familyName: '示例', givenName: '法代' } }),
  useInstitutionCodeLabels: () => ({SFGY:'公益组织'}),
  RolesView: ({frame: Frame}: {frame:Frame}) => <Frame title="链上岗位"><span>岗位视图</span></Frame>,
  AssignmentsView: ({frame: Frame}: {frame:Frame}) => <Frame title="任职管理"><span>任职视图</span></Frame>,
}));

const auth = (kind: string) => ({ workspace: { workspace_kind: kind, workspace_modules: [] } }) as never;
beforeEach(() => {
  passkey.staffRequest.mockReset().mockImplementation(async (path: string) => path.endsWith('/staff/roles')
    ? {
        tuyufood: ['途遇餐饮', [['URY Cashier', true]], true],
        tuyuticket: ['途遇票务', [['SUPERADMIN', false], ['VIEWER', true]], true],
        tuyutour: ['途遇活动', [['owner', false], ['editor', true]], true],
      }
    : {});
  passkey.ownInstitution.mockResolvedValue({ institution: {
    cidNumber:'GZ018-SFGYR-201206100-2026',institutionCode:'SFGY',category:'PRIVATE_INSTITUTION',
    fullName:'示例机构全称',fullNameEn:'Example Foundation',privateType:'WELFARE',hasLegalPersonality:true,
  }});
  vi.stubGlobal('matchMedia', (media: string) => ({
    media, matches: false, addListener: vi.fn(), removeListener: vi.fn(),
    addEventListener: vi.fn(), removeEventListener: vi.fn(),
  }));
});

describe('链下人员任职', () => {
  const institution = 'GZ018-SFGYR-201206100-2026';
  const person = 'CN220-CTZN2-198805200-2026';
  const base = `/api/node/institutions/${institution}/staff`;

  it.each([
    ['途遇票务', 'tuyuticket', 'VIEWER', 'SUPERADMIN'],
    ['途遇活动', 'tuyutour', 'editor', 'owner'],
  ])('只提交 %s 的可任岗位', async (label, moduleId, roleId, reservedRole) => {
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    const open = async (id: string) => {
      const selector = host.querySelector(`#${id}`)?.closest('.ant-select')?.querySelector('.ant-select-selector');
      expect(selector).toBeTruthy();
      await act(async () => selector!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true })));
    };
    const option = (label: string) => document.querySelector<HTMLElement>(`.ant-select-item-option[title="${label}"]`);
    try {
      await act(async () => root.render(<StaffPeople auth={auth('private')} cidNumber={institution} />));
      const input = host.querySelector<HTMLInputElement>('#staff-cid')!;
      await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, person);
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
      await open('staff-module');
      expect(option(label)?.classList.contains('ant-select-item-option-disabled')).toBe(false);
      await act(async () => option(label)!.click());
      await open('staff-role');
      expect(option(reservedRole)).toBeNull();
      await act(async () => option(roleId)!.click());
      const submit = host.querySelector<HTMLButtonElement>('button[type="submit"]')!;
      expect(submit.disabled).toBe(false);
      await act(async () => submit.click());
      const body = passkey.staffRequest.mock.calls.find(([path]) => path === `${base}/assign`)?.[2]?.body;
      expect(Object.fromEntries(body ?? [])).toEqual({ personCid: person, moduleId, roleId });
    } finally {
      await act(async () => root.unmount());
      host.remove();
    }
  });

  it('岗位目录加载失败时仍可解除已有任职', async () => {
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    passkey.staffRequest.mockImplementation(async (path: string) => {
      if (path === `${base}/roles`) throw new Error('目录不可用');
      if (path === base) return { [person]: [['tuyutour', 'editor']] };
      return true;
    });
    const host = document.createElement('div');
    const root = createRoot(host);
    try {
      await act(async () => root.render(<StaffPeople auth={auth('private')} cidNumber={institution} />));
      const revoke = [...host.querySelectorAll('button')].find(button => button.textContent === '解除任职');
      expect(revoke?.disabled).toBe(false);
      await act(async () => revoke!.click());
      const body = passkey.staffRequest.mock.calls.find(([path]) => path === `${base}/revoke`)?.[2]?.body;
      expect(Object.fromEntries(body ?? [])).toEqual({ personCid: person, moduleId: 'tuyutour', roleId: 'editor' });
    } finally {
      await act(async () => root.unmount());
    }
  });
});
afterEach(() => vi.unstubAllGlobals());

describe('私权本机构工作台', () => {
  it('登录复用统一扫码卡片并保留私权机构注册入口', () => {
    const previous = passkey.auth;
    try {
      passkey.auth = null;
      const html = renderToStaticMarkup(<PrivateApplication moduleName="机构管理" loadCitizenPay={passkey.loadPay} />);
      expect(html).toContain('data-platform-country="true">中华民族联邦共和国');
      expect(html).toContain('data-platform-name="true">链上应用平台');
      expect(html).toContain('data-platform-module="true">机构管理');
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
    const render = () => act(async () => root.render(<PrivateApplication moduleName="机构管理" loadCitizenPay={passkey.loadPay} />));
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
      expect(host.querySelector('[role=tab][aria-selected=true]')?.textContent).toBe('工作台');
    } finally {
      await act(async () => root.unmount());
      vi.unstubAllGlobals();
    }
  });
  it('缺少工作台和其他机构工作台均不渲染', () => {
    expect(renderToStaticMarkup(<PrivateInstitutionWorkspace loadCitizenPay={passkey.loadPay} auth={{} as never} />)).toBe('');
    for (const kind of ['registry', 'judicial', 'legislation']) expect(renderToStaticMarkup(<PrivateInstitutionWorkspace loadCitizenPay={passkey.loadPay} auth={auth(kind)} />)).toBe('');
  });
  it('机构管理默认进入工作台，显示操作和人员管理入口', () => {
    const normal = renderToStaticMarkup(<PrivateInstitutionWorkspace loadCitizenPay={passkey.loadPay} auth={auth('private')} />);
    expect(normal).toContain('机构 CID'); expect(normal).not.toContain('管理员'); expect(normal).not.toContain('ant-spin');
    const tabs = [...new DOMParser().parseFromString(normal, 'text/html').querySelectorAll('[role="tab"]')];
    expect(tabs.map(tab => tab.textContent))
      .toEqual(['工作台', '公民付', '账户管理', '岗位管理', '人员管理', '任职管理', '机构管理']);
    expect(tabs[0].getAttribute('aria-selected')).toBe('true');
    expect(normal).toContain('>操作</button>');
    expect(tabs[0].children).toHaveLength(0);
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


it('各页签分别打开自己的内容，顶栏与退出在公民付失败时仍可用', async () => {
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
  function expectFrame(count = 1) {
    expect(panel()?.hasAttribute('data-workspace-panel')).toBe(true);
    expect(panel()?.querySelectorAll('.onapp-directory-card')).toHaveLength(count);
    const body = panel()?.querySelector<HTMLElement>('.ant-card-body');
    expect([body?.style.paddingLeft,body?.style.paddingRight,body?.style.paddingBottom]).toEqual(['24px','24px','24px']);
  }
  try {
    await act(async () => root.render(<PrivateApplication moduleName="机构管理" loadCitizenPay={passkey.loadPay}/>));
    const header = host.querySelector('header');
    expect(header?.querySelector('[data-platform-country]')?.textContent).toBe('中华民族联邦共和国');
    expect(header?.querySelector('[data-platform-name]')?.textContent).toBe('链上应用平台');
    expect(header?.querySelector('[data-platform-module]')?.textContent).toBe('机构管理');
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
      ['账户管理', '账户视图'], ['岗位管理', '岗位视图'], ['人员管理', '个人 CID'],
      ['任职管理', '任职视图'], ['机构管理', '机构管理'], ['工作台', '机构 CID'],
    ]) {
      await click(tab);
      expect(panel()?.textContent).toContain(text);
      expectFrame(tab === '岗位管理' ? 2 : 1);
      if (tab === '岗位管理') expect(panel()?.textContent).toContain('URY Cashier');
      if (tab === '机构管理') {
        const grid = panel()?.querySelector('.ant-descriptions');
        const label = grid?.querySelector('.ant-descriptions-item-label');
        expect(label?.nextElementSibling?.matches('.ant-descriptions-item-content')).toBe(true);
        expect(grid?.textContent).toContain('公益组织');
        expect(grid?.textContent).toContain('具有法人资格');
        expect(grid?.textContent).not.toContain('主账户');
        expect(grid?.textContent).not.toContain('创建时间');
        const representative=panel()?.querySelector('[aria-label="法定代表人"]');
        expect(representative?.textContent).toContain('示例法代');
        expect(representative?.textContent).toContain('CN220-CTZN2-198805200-2026');
        for (const label of ['刷新', '解除任职', '更换', '设置']) expect(representative?.textContent).not.toContain(label);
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
