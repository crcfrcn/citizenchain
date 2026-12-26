// 验证司法工作台准确清单、分区及未开放动作的禁用状态。 / Verify the accurate list, subdivision and disabled status of unopened actions on the judicial workbench.

import { expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { JudicialOperations, JudicialWorkspace } from "../frontend/workspace";
import { Fragment, createElement } from "react";

vi.mock('@citizenchain/onstate-platform/institutions/InfoPanel', async original => ({ ...await original<typeof import('@citizenchain/onstate-platform/institutions/InfoPanel')>(), OwnInstitutionInfoPanel: () => createElement('span', null, '司法显示') }));

// 真实司法操作组件按后端能力清单展示。 / The real judicial operation components are displayed according to the back-end capability list.



it('无操作清单显示空态，禁用动作仍为禁用按钮', () => {
  expect(renderToStaticMarkup(<JudicialOperations auth={{} as never} />)).toContain('暂无可执行操作');
  const auth = { workspace: { workspace_sections: [{ workspace_section: 'operations', workspace_actions: [{ action: 'sign_legislation', title: '护宪终审', enabled: false }] }] } } as never;
  const html = renderToStaticMarkup(<JudicialOperations auth={auth} />);
  expect(html).toContain('护宪终审'); expect(html).toMatch(/<button[^>]*disabled/u);
});
it('后端明确开放动作才启用，其他分区动作不混入操作页', () => {
  const auth = { workspace: { workspace_sections: [{ workspace_section: 'display', workspace_actions: [{ action: 'other', title: '其他分区', enabled: true }] }, { workspace_section: 'operations', workspace_actions: [{ action: 'sign_legislation', title: '护宪终审', enabled: true }] }] } } as never;
  const html = renderToStaticMarkup(<JudicialOperations auth={auth} />);
  expect(html).toContain('护宪终审'); expect(html).not.toContain('其他分区'); expect(html).not.toMatch(/<button[^>]*disabled/u);
});

// 真实司法工作台只组合已有操作、显示和记录入口。 / The real judicial workbench only combines the existing operation, display and recording entrances.



vi.mock('@citizenchain/onstate-platform/workspace/WorkspaceShell', async original => ({ ...await original<typeof import('@citizenchain/onstate-platform/workspace/WorkspaceShell')>(), WorkspaceShell: ({operations, display, records}: Record<string, never>) => createElement(Fragment, null, operations, display, records) }));
vi.mock('@citizenchain/onstate-platform/accounts/AccountManageSection', async original => ({ ...await original<typeof import('@citizenchain/onstate-platform/accounts/AccountManageSection')>(), AccountManageSection: () => createElement('span', null, '本机构账户') }));

it('缺少后端工作台时不猜测或创建入口', () => {
  expect(renderToStaticMarkup(<JudicialWorkspace auth={{} as never} />)).toBe('');
});
it('工作台保留本机构账户、司法显示和记录并沿用禁用条件', () => {
  const auth = { workspace: { workspace_sections: [{ workspace_section: 'operations', workspace_actions: [{ action: 'sign_legislation', title: '护宪终审', enabled: false }] }] } } as never;
  const html = renderToStaticMarkup(<JudicialWorkspace auth={auth} />);
  for (const text of ['本机构账户', '司法显示', '暂无记录', '司法业务', '岗位管理', '任职管理', '法定代表人']) expect(html).toContain(text);
  expect(html).not.toContain('机构治理');
  // 默认账户页不挂载司法业务；动作禁用条件由真实业务组件测试覆盖。 / The default account page does not mount judicial business; the action disablement conditions are covered by the real business component test.
  expect(html).not.toContain('护宪终审');
});

it('退休的管理员钱包动作不能生成任何司法操作按钮', () => {
  const auth = { workspace: { workspace_sections: [{ workspace_section: 'operations', workspace_actions: [{ action: 'retired_action', title: '退休动作', enabled: true }] }] } } as never;
  expect(renderToStaticMarkup(<JudicialOperations auth={auth} />)).not.toContain('退休动作');
});
