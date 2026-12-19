// 固定上游与资产索引必须覆盖厂家实际运行的两项应用。
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { test } from 'node:test';
import { source, verifyAssets } from '../build.mjs';

test('厂家仅加载现有固定的 Frappe 与 ERPNext', () => {
  const { apps, lock } = source();
  assert.deepEqual(apps, ['frappe', 'erpnext']);
  assert.deepEqual(apps.map(name => lock.apps[name].repository), [
    'https://github.com/tuyutata/frappe.git',
    'https://github.com/tuyutata/erpnext.git',
  ]);
});

test('发布资产必须存在并属于这两个应用', async () => {
  const root = await mkdtemp(join(tmpdir(), 'factory-assets-'));
  const assets = join(root, 'sites', 'assets');
  try {
    for (const app of ['frappe', 'erpnext']) {
      await mkdir(join(assets, app), { recursive: true });
      await writeFile(join(assets, app, 'entry.js'), '');
    }
    const index = join(assets, 'assets.json');
    const valid = { framework: '/assets/frappe/entry.js', desk: '/assets/erpnext/entry.js' };
    await writeFile(index, JSON.stringify(valid));
    verifyAssets(root);
    for (const value of ['/assets/erpnext/missing.js', '/assets/erpnext/../frappe/entry.js', null]) {
      await writeFile(index, JSON.stringify({ ...valid, invalid: value }));
      assert.throws(() => verifyAssets(root), /资产索引/);
    }
    await writeFile(index, JSON.stringify({ framework: valid.framework }));
    assert.throws(() => verifyAssets(root), /erpnext/);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
