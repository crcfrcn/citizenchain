// 解析登录和业务签名响应，核对统一信封字段。 / Parse the login and business signature response, and check the unified envelope field.

import { parseQrEnvelope, QrParseError } from './citizenQr';
import type { SignResponseBody } from './citizenQr';

// 两层字段名不同,别"顺手改成一致": / The field names of the two layers are different. Don't "change them to the same":
// - QR body 层:`sign_response.b.u` 解析后叫 `signer_public_key`(与 Dart 的 / - QR body layer: `sign_response.b.u` After parsing, it is called `signer_public_key` (and Dart's
//   `signerPublicKey`、Rust 的 `u` 同名同义),表达"这次签名是谁签的"。 / `signerPublicKey`, Rust's `u` is synonymous with the same name), expressing "who signed this time".
// - 后端 DTO 层:接口收的是 `account_id`。 / - Back-end DTO layer: The interface receives `account_id`.
// sr25519 公钥即账户标识,`parseSignResponseBody` 已把 `u` 转成 `0x` + 64 hex 的 / Sr25519 public key is the account identification, `parseSignResponseBody` has converted `u` into `0x` + 64 hex
// 规范 account_id,所以此处是直接改名映射,不是格式转换。 / Standard account_id, so this is a direct name name mapping, not a format conversion.
export type SignedLoginPayload = {
  challengeId: string;
  accountId: string;
  signature: string;
};

export function parseSignedLoginPayload(
  raw: string,
  fallbackChallengeId: string,
): SignedLoginPayload {
  let env;
  try {
    env = parseQrEnvelope(raw);
  } catch (e) {
    if (e instanceof QrParseError) {
      throw new Error(`签名二维码解析失败: ${e.message}`);
    }
    throw e;
  }
  if (env.kind !== 'sign_response') {
    throw new Error(`期望 sign_response,实际: ${env.kind}`);
  }
  const body = env.body as SignResponseBody;
  const challengeId = env.id || fallbackChallengeId;
  if (!challengeId || !body.signer_public_key || !body.signature) {
    throw new Error('签名二维码缺少必要字段(id/signer_public_key/signature)');
  }
  return {
    challengeId,
    accountId: body.signer_public_key,
    signature: body.signature,
  };
}

export type SignedReceiptPayload = {
  challengeId: string;
  signature: string;
  accountId?: string;
  payloadHash?: string;
  currentAccountId?: string;
  currentAccountSignature?: string;
};

// 解析"挑战签名响应"二维码 payload。 / Analyze the "Challenge Signature Response" QR code payload.
// 只接受 QR_V1 envelope(sign_response)。 / Only QR_V1 envelope(sign_response) is accepted.
// 返回结构供调用方提交后端 verify/commit。 / Return the structure for the caller to submit the back-end verify/commit.
export function parseSignedReceiptPayload(
  raw: string,
  fallbackChallengeId: string,
): SignedReceiptPayload {
  const trimmed = raw.trim();
  if (!trimmed) {
    throw new Error('签名二维码内容为空');
  }
  if (!trimmed.startsWith('{')) {
    throw new Error('签名二维码必须使用 QR_V1 envelope');
  }
  let env;
  try {
    env = parseQrEnvelope(trimmed);
  } catch (e) {
    if (e instanceof QrParseError) {
      throw new Error(`签名二维码解析失败: ${e.message}`);
    }
    throw e;
  }
  if (env.kind !== 'sign_response') {
    throw new Error(`期望 sign_response,实际: ${env.kind}`);
  }
  const challengeId = env.id || fallbackChallengeId;
  const body = env.body as SignResponseBody;
  if (!challengeId || !body.signature || !body.signer_public_key) {
    throw new Error('签名二维码缺少必要字段(id/signer_public_key/signature)');
  }
  return {
    challengeId,
    signature: body.signature,
    accountId: body.signer_public_key,
    currentAccountId: body.current_account_id,
    currentAccountSignature: body.current_account_signature,
  };
}
