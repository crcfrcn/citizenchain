// 个人与私权入口使用应用自己的锁定依赖。整包及商业登录使用同一套私权前端工具。
import { browserOutput } from '../../../scripts/config.mjs';
import { readBuildNodeCatalog } from '../../../crates/language/src/prepare.mjs';
import { createRequire } from 'node:module';
import { join, resolve, sep } from 'node:path';
import { pathToFileURL } from 'node:url';
const root = resolve(import.meta.dirname, '../../..');

if (import.meta.main) {
  const { qrNoticePlugin, qrWasmDefinition } = await import('../../../node/frontend/vite.config.ts');
  const owner = process.env.CITIZENCHAIN_ONAPP_MODULE === 'personal' ? 'personal' : 'private';
  const sharedDirectory = join(root, 'onapp', owner, 'frontend');
  const sharedManifest = join(sharedDirectory, 'package.json');
  const shared = createRequire(sharedManifest);
  const { build } = await import(pathToFileURL(shared.resolve('vite')).href);
  const dependencies = ['react', 'react-dom', 'antd', 'dayjs', '@ant-design/icons', '@noble/hashes', '@citizenchain/protocol'].map(name => {
    const path = join(sharedDirectory, 'node_modules', name);
    return { find: name, replacement: path };
  });

  const work = process.env.CITIZENCHAIN_WORK_DIR;
  if (!work || !resolve(work).startsWith(join(root, 'target') + sep)) throw Error('链上应用前端输出目录无效');
  await build({
    configFile: false,
    root: import.meta.dirname,
    base: '/onapp-assets/',
    publicDir: false,
    plugins: [qrNoticePlugin()],
    resolve: { alias: dependencies, dedupe: ['react', 'react-dom', 'antd'] },
    oxc: { jsx: { runtime: 'automatic' } },
    define: {
      // 所有链上应用入口与桌面节点使用同一语言目录真源。
      __LANGUAGE_CATALOG__: JSON.stringify(readBuildNodeCatalog()),
      __CITIZEN_QR_WASM__: qrWasmDefinition(),
      __ONAPP_PRIVATE__: JSON.stringify(!process.env.CITIZENCHAIN_ONAPP_MODULE || process.env.CITIZENCHAIN_ONAPP_MODULE === 'private'),
      __ONAPP_PERSONAL__: JSON.stringify(!process.env.CITIZENCHAIN_ONAPP_MODULE || process.env.CITIZENCHAIN_ONAPP_MODULE === 'personal'),
      __ONAPP_BUILD_MODULE__: JSON.stringify(process.env.CITIZENCHAIN_ONAPP_MODULE ?? ''),
    },
    build: { rolldownOptions: { output: browserOutput() }, outDir: join(work, 'resources', 'onapp-bin', 'frontend'), emptyOutDir: true },
  });
}
