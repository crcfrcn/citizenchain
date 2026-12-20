import {readNodeCatalog} from 'language/prepare';
// 配置节点React前端构建、测试及链原语常量注入。 / Configure node React front-end construction, testing and chain original constant injection.

import {fileURLToPath} from 'node:url';
import { defineConfig, type UserConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { createSecureContext } from 'node:tls';

const host = process.env.TAURI_DEV_HOST;

// 开发及预览必须显式提供证书和私钥；构建静态资源不启动TLS服务。 / Certificates and private keys must be explicitly provided for development and preview; building static resources does not start TLS services.
const root = fileURLToPath(new URL('../..', import.meta.url));
const FLAT_FEE = Number(readFileSync(join(root, 'runtime/genesis/src/core.rs'), 'utf8').match(/^pub const FLAT_FEE: u128 = ([0-9_]+);$/m)![1].replace(/_/g, ''));

export function developmentTLS(cert: string | undefined, key: string | undefined) {
  if (!cert || !key) throw Error('开发 HTTPS 需要证书和私钥');
  const options = {cert: readFileSync(cert), key: readFileSync(key), minVersion: 'TLSv1.3' as const};
  createSecureContext(options);
  return options;
}

export function qrWasmDefinition() {
  const target = join(root, 'target/build/qr');
  execFileSync(process.env.CARGO || 'cargo', ['rustc', '--lib', '--crate-type', 'cdylib', '--locked', '--release', '--manifest-path',
    join(root, 'crates/protocol/Cargo.toml'), '--no-default-features', '--features', 'wasm', '--target', 'wasm32-unknown-unknown'],
    {cwd: root, env: {...process.env, CARGO_TARGET_DIR: target}, stdio: 'inherit'});
  return JSON.stringify(readFileSync(join(target, 'wasm32-unknown-unknown/release/qr_protocol.wasm')).toString('base64'));
}

export function qrNoticePlugin() {
  return {name: 'citizen-qr-notice', generateBundle(this: {emitFile: (asset: {type: 'asset'; fileName: string; source: Uint8Array}) => unknown}) {
    this.emitFile({type: 'asset', fileName: 'NOTICE', source: readFileSync(join(root, 'crates/protocol/NOTICE'))});
  }};
}

export default defineConfig(async ({ command }): Promise<UserConfig> => {
  const https = command === "serve" ? developmentTLS(process.env.CITIZENCHAIN_NODE_TLS_CERT_FILE, process.env.CITIZENCHAIN_NODE_TLS_KEY_FILE) : undefined;
  return {
  plugins: [react(), qrNoticePlugin()],
  // 国家JSON按字段导入，未使用的创世WASM和patch由打包器移除。 / Tree-shake unused genesis fields from named JSON imports.
  json: { namedExports: true, stringify: false },
  define: { __LANGUAGE_CATALOG__: JSON.stringify(readNodeCatalog()), FLAT_FEE: JSON.stringify(FLAT_FEE), __CITIZEN_QR_WASM__: await qrWasmDefinition() },
  // 本仓扫码组件与宿主共用同一React实例，避免链接包加载第二套Hooks运行库。 / The scanning component of this warehouse shares the same React instance with the host to avoid the link package loading the second set of Hooks runtime libraries.
  resolve: {
    dedupe: ['react', 'react-dom', 'intl-messageformat'],
  },
  build: {
    outDir: process.env.CITIZENCHAIN_FRONTEND_DIST || join(tmpdir(), 'citizenchain', 'node-frontend')
  },
  // 白皮书由节点编译内置正文和配图；公民宪法由链上 runtime API 返回。 / The white paper is compiled by the node with built-in text and pictures; the citizen constitution is returned by the on-chain runtime API.
  publicDir: false,
  clearScreen: false,
  preview: { https, host: host ?? "127.0.0.1", port: 5173, strictPort: true },
  server: {
    fs: {allow: [fileURLToPath(new URL('.',import.meta.url)),fileURLToPath(new URL('../../chains',import.meta.url)),fileURLToPath(new URL('../../assets/icons',import.meta.url)),fileURLToPath(new URL('../../onapp/tuyustaff/tuyu_logo.png',import.meta.url)),fileURLToPath(new URL('../../crates/protocol',import.meta.url)),fileURLToPath(new URL('../../crates/language',import.meta.url))]},
    https,
    host: host ?? '127.0.0.1',
    port: 5173,
    strictPort: true,
    hmr: { protocol: 'wss', host: host ?? '127.0.0.1', clientPort: 5173 }
  }
  };
});
