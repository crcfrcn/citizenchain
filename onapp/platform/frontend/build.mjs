// 链上应用与链上中国复用同一份已锁定的前端工具和公民扫码包。
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join, resolve, sep } from 'node:path';
import { pathToFileURL } from 'node:url';
import { qrNoticePlugin, qrWasmDefinition } from '../../../node/frontend/vite.config.ts';

const root = resolve(import.meta.dirname, '../../..');
const sharedDirectory = join(root, 'onstate/platform/frontend');
const sharedManifest = join(sharedDirectory, 'package.json');
const shared = createRequire(sharedManifest);
const { build } = await import(pathToFileURL(shared.resolve('vite')).href);
const dependencies = ['react', 'react-dom', 'antd', '@ant-design/icons', '@noble/hashes', '@citizenchain/protocol'].map(name => {
  const path = join(root, 'onstate/platform/frontend/node_modules', name);
  return { find: name, replacement: path };
});

// 共用公民付的依赖回到平台源码，避免装载 npm 路径中的第二份认证上下文。
const sharedPackage = JSON.parse(readFileSync(sharedManifest, 'utf8'));
for (const [key, entry] of Object.entries(sharedPackage.exports).sort(([left], [right]) => right.length - left.length)) {
  if (typeof entry !== 'string') continue;
  const name = sharedPackage.name + (key === '.' ? '' : key.slice(1));
  dependencies.push({ find: name, replacement: resolve(sharedDirectory, entry) });
}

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
    __CITIZEN_QR_WASM__: qrWasmDefinition(),
    __ONAPP_PRIVATE__: JSON.stringify(!process.env.CITIZENCHAIN_ONAPP_MODULE || process.env.CITIZENCHAIN_ONAPP_MODULE === 'private'),
    __ONAPP_PERSONAL__: JSON.stringify(!process.env.CITIZENCHAIN_ONAPP_MODULE || process.env.CITIZENCHAIN_ONAPP_MODULE === 'personal'),
  },
  build: { outDir: join(work, 'resources', 'onapp-bin', 'frontend'), emptyOutDir: true },
});
