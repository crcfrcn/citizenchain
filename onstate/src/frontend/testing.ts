// 平台包唯一公开测试辅助；各独立前端直读真实前后端协议常量。 / The platform package is the only public test assistant; each independent front-end directly reads the real front-end and back-end protocol constants.
import { vi } from 'vitest';
import { readFileSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';

// 三档鉴权在前端的头部组装 + 与 Rust 后端的 header 名跨端锁。 / Three-speed authentication is assembled in the head of the front end + and the header name cross-end lock of the back end of Rust.
//
// 后端独立执行鉴权；这里同时核验实际业务请求，防止只断言辅助函数而漏掉 Bearer。 / The back-end independently executes authentication; here, the actual business request is verified at the same time to prevent only assertions auxiliary functions from missing Bearer.
// 覆盖内容: / Covering content:
//   1. 档位对应的头部组装 —— Passkey 档不得带 grant 头,PasskeyColdSign 档必须两头俱全 / 1. The head assembly corresponding to the gear - the Passkey file must not have a grant header, and the PasskeyColdSign file must have both ends.
//   2. header 名与后端逐字对齐 —— 漂移会让请求被后端当作"未带凭证"整笔拒绝 / 2. The header name is aligned with the back-end word by word - drift will cause the request to be rejected by the back-end as "without credentials"
//
// `assertPasskey` 走 WebAuthn(navigator.credentials),这里 mock 掉: / `assertPasskey` Go to WebAuthn(navigator.credentials), here mock down:
// 要测真实 WebAuthn 就得 mock 整套浏览器 API,测的是 mock 而非真实行为。 / To test the real WebAuthn, you have to mock the whole set of browser APIs, and the test is a mock, not the real behavior.

vi.mock('../../../node/frontend/on/auth', async () => {
  const actual = await vi.importActual<
    typeof import('../../../node/frontend/on/auth')
  >('../../../node/frontend/on/auth');
  const assertPasskey = vi.fn(async () => 'fake-passkey-assertion');
  actual.passkeyClient.assert = assertPasskey;
  return {
    ...actual,
    // 只替换需要浏览器的那一个;常量仍取真实值,否则跨端锁就成了自证。 / Only replace the one that needs the browser; the constant still takes the real value, otherwise the cross-end lock becomes self-probation.
    assertPasskey,
  };
});

const {
  SECURITY_GRANT_HEADER,
  passkeySubmitHeaders,
  securityGrantSubmitHeaders,
  commitAdminAction,
} = await import('../../../node/frontend/on/auth');
const { PASSKEY_ASSERTION_HEADER } = await import(
  '../../../node/frontend/on/auth'
);

// 中文注释：按平台包根定位实际Rust源码，测试不保存第二份协议常量。 / Chinese annotation: Locate the actual Rust source code according to the root of the platform package, and the test does not save the second protocol constant.
let repository = process.cwd();
while (!existsSync(join(repository, 'onstate/src/Cargo.toml'))) {
  const parent = dirname(repository);
  if (parent === repository) throw new Error('测试不属于本产品真实工程');
  repository = parent;
}
const PLATFORM_ROOT = join(repository, 'onstate/src');

/** 从 Rust 源码里抠出 `const NAME: &str = "value";` 的字面量。 / The literal quantity of `const NAME: &str = "value";` from the Rust source code. */
function rustConst(relativePath: string, name: string): string {
  const source = readFileSync(join(PLATFORM_ROOT, relativePath), 'utf8');
  const matched = source.match(
    new RegExp(`const\\s+${name}\\s*:\\s*&str\\s*=\\s*"([^"]+)"`),
  );
  if (!matched) throw new Error(`未在 ${relativePath} 找到常量 ${name}`);
  return matched[1];
}

export { SECURITY_GRANT_HEADER, PASSKEY_ASSERTION_HEADER, passkeySubmitHeaders, securityGrantSubmitHeaders, commitAdminAction, rustConst };
