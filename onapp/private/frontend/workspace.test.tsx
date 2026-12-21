// 私权机构工作台和已退役的会员入口。
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { act, Fragment, createElement } from "react";
import { createRoot } from "react-dom/client";
import { PrivateApplication, PrivateInstitutionWorkspace } from "./workspace";

const passkey = vi.hoisted(() => ({
  auth: { setupRequired: true, workspace: { workspace_kind: 'private' } } as { setupRequired: boolean; workspace: { workspace_kind: string } } | null,
  register: vi.fn(),
  logout: vi.fn(),
  acceptLogin: vi.fn(),
}));

vi.mock('../../../onstate/platform/frontend/auth', async original => ({
  ...await original<typeof import('../../../onstate/platform/frontend/auth')>(),
  AuthProvider: Fragment,
  useAuth: () => ({ auth: passkey.auth }),
  useAuthContext: () => ({ logout: passkey.logout }),
  useAdminLoginSession: () => passkey.acceptLogin,
  usePasskeyRegistration: () => ({ busy: false, register: passkey.register }),
}));

vi.mock('../../../onstate/platform/frontend/workspace', async original => ({ ...await original<typeof import('../../../onstate/platform/frontend/workspace')>(),
  WorkspaceShell: ({operations, display, records}: Record<string, never>) => createElement(Fragment, null, operations, display, records),
  InstitutionDetailNavLayout: ({items}: {items: {key: string, label: string}[]}) =>
    createElement(Fragment, null, ...items.map(({key, label}) => createElement('span', {key}, label))),
}));
vi.mock('../../../onstate/platform/frontend/accounts', async original => ({ ...await original<typeof import('../../../onstate/platform/frontend/accounts')>(), AccountManageSection: () => null }));
vi.mock('../../../onstate/platform/frontend/orgs', async original => ({ ...await original<typeof import('../../../onstate/platform/frontend/orgs')>(), OwnInstitutionInfoPanel: () => createElement('span', null, '本机构信息') }));

vi.mock("../../../onstate/platform/frontend/modules", async importOriginal => ({
  ...await importOriginal<typeof import("../../../onstate/platform/frontend/modules")>(),
  ApplicationCitizenPayPanel: () => null,
}));

const auth = (kind: string, modules: string[] = []) => ({ workspace: { workspace_kind: kind, workspace_modules: modules } }) as never;
describe('私权本机构工作台', () => {
  it('登录复用统一扫码卡片并保留私权机构注册入口', () => {
    const previous = passkey.auth;
    try {
      passkey.auth = null;
      const html = renderToStaticMarkup(<PrivateApplication />);
      expect(html).toContain('<h1>私权机构</h1>');
      expect(html).toContain('href="/register"');
      expect(html).toMatch(/class="citizen-login-stage"><div data-citizen-login-card/);
      expect(html).toContain('统一扫码登录');
    } finally { passkey.auth = previous; }
  });
  it('首次设置失败保留会话，成功后进入私权工作台', async () => {
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    const host = document.createElement('div');
    const root = createRoot(host);
    const render = () => act(async () => root.render(<PrivateApplication />));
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
      expect(host.textContent).not.toContain('本机构信息');
      passkey.register.mockImplementationOnce(async () => {
        passkey.auth!.setupRequired = false;
        await render();
      });
      await act(async () => button()?.click());
      expect(button()).toBeUndefined();
      expect(host.textContent).toContain('本机构信息');
    } finally {
      await act(async () => root.unmount());
      vi.unstubAllGlobals();
    }
  });
  it('缺少工作台和其他机构工作台均不渲染', () => {
    expect(renderToStaticMarkup(<PrivateInstitutionWorkspace auth={{} as never} />)).toBe('');
    for (const kind of ['registry', 'judicial', 'legislation']) expect(renderToStaticMarkup(<PrivateInstitutionWorkspace auth={auth(kind)} />)).toBe('');
  });
  it('退役的会员入口不会随旧工作台配置重新出现', () => {
    const normal = renderToStaticMarkup(<PrivateInstitutionWorkspace auth={auth('private')} />);
    expect(normal).toContain('本机构信息'); expect(normal).not.toContain('管理员'); expect(normal).not.toContain('ant-spin');
    const pricing = renderToStaticMarkup(<PrivateInstitutionWorkspace auth={auth('private', ['platform_membership_price'])} />);
    expect(normal).not.toContain('会员定价');
    expect(pricing).not.toContain('会员定价');
    expect(pricing).not.toContain('发起调价提案');
    for (const label of ['岗位管理', '任职管理', '法定代表人']) expect(normal).toContain(label);
    expect(normal).not.toContain('机构治理');
  });
});
