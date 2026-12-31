// 旅行团直接使用上游锁文件和原版构建入口。
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { prepareRunnerTools } from '../../../scripts/build.mjs';

test('Runner 活动准备会创建缺失的默认和指定 pnpm 缓存', t => {
  const root = fileURLToPath(new URL('../../../', import.meta.url));
  const { pnpm } = JSON.parse(readFileSync(new URL('../sources.lock.json', import.meta.url)));
  const work = mkdtempSync(join(realpathSync(tmpdir()), 'citizenchain-tour-'));
  t.after(() => rmSync(work, { recursive: true, force: true }));
  const tools = join(work, 'tataku');
  const executable = join(tools, 'pnpm/bin/pnpm.cjs');
  mkdirSync(dirname(executable), { recursive: true });
  writeFileSync(executable, `console.log(${JSON.stringify(pnpm)});`);

  const env = { NODE: process.execPath, PATH: join(work, 'no-network-tools') };
  const defaultStore = join(tools, 'sources/tuyutour/pnpm');
  const customStore = join(work, 'custom/pnpm');
  assert.equal(existsSync(defaultStore), false);
  assert.equal(existsSync(customStore), false);

  prepareRunnerTools(root, work, tools, env, { tour: true });
  assert.equal(env.CITIZENCHAIN_TOUR_STORE, defaultStore);
  assert.ok(statSync(defaultStore).isDirectory());

  env.CITIZENCHAIN_TOUR_STORE = customStore;
  prepareRunnerTools(root, work, tools, env, { tour: true });
  assert.equal(env.CITIZENCHAIN_TOUR_STORE, customStore);
  assert.ok(statSync(customStore).isDirectory());
});

test('Voyant 使用锁定源码的原锁和 Node 构建入口', () => {
  const recipe = readFileSync(new URL('../build.mjs', import.meta.url), 'utf8');
  assert.match(recipe, /'--frozen-lockfile'/u);
  assert.match(recipe, /'scripts\/build-tuyu\.mjs'/u);
  assert.doesNotMatch(recipe, /writeFile|nodeInterop|onapp-adapter/u);
});
