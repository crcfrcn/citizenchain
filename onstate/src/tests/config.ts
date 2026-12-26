// 工程结构使用真实声明与公开入口，类型检查由本仓公开命令实际执行。 / The project structure uses true declarations and public entrances, and the type check is actually executed by the public order of the warehouse.
import { expect, it } from 'vitest';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';
it('独立前端只保留必需根文件，公开入口指向当前唯一实现', () => {
  const root = resolve(import.meta.dirname, '../../../onstate');
  const layout = JSON.parse(readFileSync(join(root, 'src/tests/layout.json'), 'utf8'));
  const packages = Object.values(layout.frontendPackages) as { path: string; name: string }[];
  for (const {path: folder, name} of packages) {
    const frontend = join(root, folder);
    const expected = layout.packageRoots[folder];
    const files = readdirSync(frontend, {withFileTypes: true})
      .filter(item => item.isFile() && item.name !== '.DS_Store')
      .map(item => item.name).sort();
    expect(files).toEqual(expected);
    const declared = JSON.parse(readFileSync(join(frontend, 'package.json'), 'utf8'));
    const lock = JSON.parse(readFileSync(join(frontend, 'package-lock.json'), 'utf8'));
    expect(declared.name).toBe(name);
    expect(lock.name).toBe(declared.name);
    expect(declared.scripts.typecheck).toContain('typecheck --frontend .');
    const command = declared.scripts.test.split(/\s+/);
    expect(command.slice(0, 3)).toEqual(['vitest', 'run', '--config']);
    expect(command).toHaveLength(4);
    expect(existsSync(resolve(frontend, command[3]))).toBe(true);
    for (const target of Object.values(declared.exports)) {
      // 仅供共享类型的入口使用标准types条件，不声明不存在的运行时对象。 / Only for the entrance of the shared type to use the standard types condition, do not declare non-existent runtime objects.
      if (typeof target !== 'string') expect(Object.keys(target as object)).toEqual(['types']);
      const source = typeof target === 'string' ? target : (target as { types: string }).types;
      expect(source.startsWith('./')).toBe(true);
      expect(existsSync(resolve(frontend, source))).toBe(true);
    }
    if (folder.endsWith('/frontend')) expect(readdirSync(frontend, {withFileTypes: true}).filter(item => item.isDirectory() && item.name !== 'node_modules')).toEqual([]);
  }
  expect(existsSync(join(root, 'tsconfig.json'))).toBe(false);
});

// 配置只从公开声明读取，不导入已删除的编译实现或启动宿主。 / The configuration is only read from the public declaration, and does not import the deleted compilation implementation or start the host.
it('办证授权只属于运行期，公开配置不读取构建环境或配置代理', () => {
  const file = pathToFileURL(resolve(import.meta.dirname, '../../../scripts/config.mjs'));
  // 配置入口是带顶层 await 的 ESM，在原生 Node 中加载公开声明。
  const {certificate, keys, hasCertificateInput, unchanged} = JSON.parse(execFileSync(process.execPath,
    ['--input-type=module', '--eval', `
      import {manifest, describeConfiguration} from ${JSON.stringify(file.href)};
      const before = describeConfiguration();
      process.env.ONSTATE_BASE_URL = 'invalid-build-only';
      const after = describeConfiguration();
      console.log(JSON.stringify({
        certificate: manifest.runtime.certificate,
        keys: Object.keys(after).sort(),
        hasCertificateInput: manifest.configuration.items.some(item => item.name === 'ONSTATE_CERT_AUTHORIZATION'),
        unchanged: JSON.stringify(before) === JSON.stringify(after),
      }));
    `], {encoding:'utf8'}));
  expect(certificate).toEqual({command:'onstate authorize-tls',input:'hidden-terminal',storage:'private-files'});
  expect(hasCertificateInput).toBe(false);
  expect(unchanged).toBe(true);
  expect(keys).toEqual(['configuration', 'product_id', 'schema']);
});

it('实际生产HTML允许二维码WASM而不开放任意脚本求值', () => {
  const html=readFileSync(resolve(import.meta.dirname,'../../../onstate/src/frontend/index.html'),'utf8');
  const policy=html.match(/content="(default-src[^"\n]+)"/)![1]!;
  const script=policy.split(';').find(value=>value.trim().startsWith('script-src'))!;
  expect(script.trim().split(/\s+/)).toEqual(['script-src',"'self'","'wasm-unsafe-eval'"]);
  expect(script).not.toContain("'unsafe-eval'");
});

it('共享空列表处理移除 AntD 默认空提示并保留非列表控件的默认行为', async () => {
  const { createElement } = await import('react');
  const { renderToStaticMarkup } = await import('react-dom/server');
  const { ConfigProvider, List, Table } = await import('antd');
  const { renderEmptyCollection } = await import('../frontend/cards');

  const html = renderToStaticMarkup(createElement(ConfigProvider, { renderEmpty: renderEmptyCollection },
    createElement(Table, { columns: [{ title: '姓名', dataIndex: 'name' }], dataSource: [] }),
    createElement(List, { dataSource: [] }),
  ));
  expect(html).toContain('ant-table-placeholder');
  expect(html).toContain('ant-list-empty-text');
  expect(html).not.toContain('ant-empty-description');
  expect(html).not.toContain('No data');
  expect(renderEmptyCollection('Select')).toBeNull();
});


// 两个宿主各自交付底框，桌面节点只有可注入的布局契约。
it('底框仅由链上中国和链上应用各自的宿主提供', () => {
  const root = resolve(import.meta.dirname, '../../..');
  const read = (file: string) => readFileSync(join(root, file), 'utf8');
  const node = JSON.parse(read('node/frontend/package.json'));
  expect(node.exports).not.toHaveProperty('./controls/cardStyles');
  for (const file of ['controls', 'accounts', 'orgs']) {
    expect(read(`node/frontend/on/${file}.tsx`)).not.toMatch(/DirectoryCard|DirectoryPager|DirectorySearch|WORKSPACE_INSET|onstate-directory|onstate-list-surface/);
  }
  expect(read('onstate/src/frontend/index.ts')).toContain('platform_core_cardStyles from "./cards"');
  expect(read('onapp/src/frontend/main.tsx')).toMatch(/useDirectorySize, directoryStyles, workspaceLayout } from '\.\/cards'/);
  expect(read('onapp/src/frontend/cards.tsx')).not.toContain('onstate/src');
});
