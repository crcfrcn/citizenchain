import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it, vi } from 'vitest';
import { RegistryWorkspace } from './workspace';
import catalog from '../tests/capabilities.json';

vi.mock('./citizens', () => ({ CitizensView: () => null }));

it('联邦注册局工作台按实际模块权限显示原有标签', () => {
  const registry = catalog.find(candidate => candidate.code === 'FRG')!;
  const capabilities = Object.fromEntries(registry.flags.map(flag => [flag, true]));
  const html = renderToStaticMarkup(<RegistryWorkspace
    auth={{ institutionCode: registry.code, institutionCidNumber: 'registry-fixture',
      accountId: 'registry-wallet-fixture' } as never} capabilities={capabilities as never}
    cidMeta={null} setCidMeta={vi.fn()}
  />);
  expect([...html.matchAll(/role="tab"[^>]*>([^<]+)<\/button>/g)].map(match => match[1]))
    .toEqual(registry.tabs);
});
