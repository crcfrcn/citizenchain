import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it, vi } from 'vitest';
import { RegistryWorkspace } from '../frontend/workspace';
import { directoryStyles, WORKSPACE_INSET } from '@citizenchain/onstate-platform/controls/cardStyles';
import catalog from './capabilities.json';

vi.mock('../frontend/citizens', () => ({ CitizensView: () => null }));

it('联邦注册局工作台按实际模块权限显示原有标签', () => {
  const registry = catalog.find(candidate => candidate.code === 'FRG')!;
  const capabilities = Object.fromEntries(registry.flags.map(flag => [flag, true]));
  const html = renderToStaticMarkup(<RegistryWorkspace
    auth={{ institutionCode: registry.code, institutionCidNumber: 'ZS001-FRG07-249474503-2026',
      accountId: 'registry-wallet-fixture' } as never} capabilities={capabilities as never}
  />);
  expect([...html.matchAll(/role="tab"[^>]*>([^<]+)<\/button>/g)].map(match => match[1]))
    .toEqual(registry.tabs);
  expect(html).toContain('data-registry-workspace');
  expect(html.match(/data-registry-content/g)).toHaveLength(1);
  expect(WORKSPACE_INSET).toBe(24);
  expect(directoryStyles).toContain('--detail-inset: 24px');
  expect(directoryStyles).toContain('padding-inline: 24px');
  expect(directoryStyles).toContain('padding-block-end: 24px');
});

it.each(['LR', 'SYSTEM_ADINISTRATOR', 'CITY_REGISTRY_COMMISSIONER'])(
  '市局 %s 的旧会话不能显示联邦注册局或将其作为默认页面', role => {
    const registry = catalog.find(candidate => candidate.code === 'CREG')!;
    expect(registry.flags).not.toContain('canViewFederalRegistry');
    const auth = {
      institutionCode: 'CREG', institutionCidNumber: 'NX013-CREGN-937676656-2026',
      accountId: 'registry-wallet-fixture', roleCodes: [role], occupyRoles: [{ code: role, province: '宁夏回族自治区', city: '吴忠市' }],
    } as never;
    for (const legacyFlag of [false, true]) {
      const capabilities = { canViewCityRegistry: true, canViewFederalRegistry: legacyFlag } as never;
      const html = renderToStaticMarkup(<RegistryWorkspace auth={auth} capabilities={capabilities} />);
      expect(html).toContain('>市注册局</button>');
      expect(html).not.toContain('联邦注册局');
    }
    const html = renderToStaticMarkup(<RegistryWorkspace auth={auth} capabilities={{ canViewFederalRegistry: true } as never} />);
    expect(html).toContain('当前身份没有可访问的工作台入口');
    expect(html).not.toContain('联邦注册局');
  },
);
