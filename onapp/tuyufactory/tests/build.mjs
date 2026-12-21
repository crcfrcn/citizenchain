// 固定上游与资产索引必须覆盖厂家实际运行的两项应用。
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { lstat, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { test } from 'node:test';
import { pythonRuntime } from '../../platform/frappe/build.mjs';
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

for (const platform of ['linux', 'win32']) {
  test(`Frappe 为 ${platform} 复制 Python 可执行文件和平台库`, async t => {
    const systemPlatform = Object.getOwnPropertyDescriptor(process, 'platform');
    const interpreter = process.env.CITIZENCHAIN_TEST_PYTHON ?? (systemPlatform.value === 'win32' ? 'python' : 'python3');
    const [version, executable] = JSON.parse(execFileSync(interpreter, ['-I', '-c',
      'import json, platform, sys; print(json.dumps([platform.python_version(), sys.executable]))',
    ], { encoding: 'utf8' }));
    const root = await mkdtemp(join(tmpdir(), 'frappe-python-'));
    t.after(() => rm(root, { recursive: true, force: true }));
    const stdlib = join(root, 'lib', 'python3.14');
    const dlls = join(root, 'DLLs');
    const library = platform === 'win32' ? join(root, 'python314.dll') : join(root, 'lib', 'libpython3.14.so.1.0');
    const runtime = join(root, 'runtime');
    await mkdir(stdlib, { recursive: true });
    await mkdir(dlls);
    await writeFile(join(stdlib, 'os.py'), '# standard library fixture\n');
    await writeFile(join(dlls, '_ssl.pyd'), 'extension');
    await writeFile(library, 'platform library');

    const copied = new Error('Python 文件复制阶段已完成');
    const run = async (command, args) => {
      assert.equal(command, interpreter);
      if (args[0] === '-c') return version;
      if (args[2].includes('sysconfig.get_path')) return JSON.stringify([root, executable, stdlib]);
      assert.match(args[2], /tomllib/u);
      throw copied;
    };
    // 测试文件复制及平台目录布局；在安装 Python 依赖之前结束。
    Object.defineProperty(process, 'platform', { ...systemPlatform, value: platform });
    try {
      await assert.rejects(pythonRuntime(runtime, root, root, { python: interpreter }, { python: version },
        root, run, ['frappe', 'erpnext']), error => error === copied);
    } finally {
      Object.defineProperty(process, 'platform', systemPlatform);
    }

    const installed = join(runtime, 'python', 'bin', platform === 'win32' ? 'python3.exe' : 'python3');
    assert.ok((await lstat(installed)).isFile());
    assert.deepEqual(await readFile(installed), await readFile(executable));
    const installedLibrary = platform === 'win32'
      ? join(runtime, 'python', 'bin', 'python314.dll')
      : join(runtime, 'python', 'lib', 'libpython3.14.so.1.0');
    assert.deepEqual(await readFile(installedLibrary), await readFile(library));
    if (platform === 'win32') {
      assert.equal(await readFile(join(runtime, 'python', 'DLLs', '_ssl.pyd'), 'utf8'), 'extension');
    }
  });
}
