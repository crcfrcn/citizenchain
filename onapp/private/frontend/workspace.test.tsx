// 私权机构工作台和已退役的会员入口。
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Fragment, createElement } from "react";
import { PrivateInstitutionWorkspace } from "./workspace";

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
