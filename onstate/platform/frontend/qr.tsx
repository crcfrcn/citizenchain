import { blake2b } from '@noble/hashes/blake2.js';
import { useState, useEffect, useRef, useCallback } from 'react';
import type { ReactNode } from 'react';
import { ScannerView, createQrAssembler, SigningQr } from '@gmb/protocol';
import { Button, Typography, Modal } from 'antd';
import { ScanOutlined } from '@ant-design/icons';
import { CID_MODAL_Z_INDEX, notice } from './controls';
import type { AdminAuth, PrepareAdminActionOutput } from './auth';
import { adminHeaders, request } from './http';

// BEGIN GENERATED QR BODIES
// 从统一注册表生成QR_V1码型和信封字段校验器，禁止手改。
export const QR_BODY_SCHEMA = [
  {
    "fields": [
      {
        "allowed_ints": [],
        "constraint": "positive_int",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "action",
        "min_bytes": null,
        "required": true,
        "wire_key": "a"
      },
      {
        "allowed_ints": [
          0,
          1,
          2
        ],
        "constraint": "enum_int",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "sig_alg",
        "min_bytes": null,
        "required": true,
        "wire_key": "g"
      },
      {
        "allowed_ints": [],
        "constraint": "signer_public_key",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "signer_public_key",
        "min_bytes": null,
        "required": true,
        "wire_key": "u"
      },
      {
        "allowed_ints": [],
        "constraint": "b64u_bytes",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "review_payload",
        "min_bytes": 1,
        "required": true,
        "wire_key": "d"
      }
    ],
    "kind_code": 1,
    "kind_key": "sign_request",
    "optional_pairs": [],
    "temporary": true
  },
  {
    "fields": [
      {
        "allowed_ints": [],
        "constraint": "b64u_bytes",
        "empty_for_action_codes": [],
        "exact_bytes": 32,
        "field_key": "signer_public_key",
        "min_bytes": null,
        "required": true,
        "wire_key": "u"
      },
      {
        "allowed_ints": [],
        "constraint": "b64u_bytes",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "signature",
        "min_bytes": 64,
        "required": true,
        "wire_key": "s"
      },
      {
        "allowed_ints": [],
        "constraint": "b64u_bytes",
        "empty_for_action_codes": [],
        "exact_bytes": 1952,
        "field_key": "pq_public_key",
        "min_bytes": null,
        "required": false,
        "wire_key": "q"
      },
      {
        "allowed_ints": [],
        "constraint": "b64u_bytes",
        "empty_for_action_codes": [],
        "exact_bytes": 32,
        "field_key": "current_account_id",
        "min_bytes": null,
        "required": false,
        "wire_key": "o"
      },
      {
        "allowed_ints": [],
        "constraint": "b64u_bytes",
        "empty_for_action_codes": [],
        "exact_bytes": 64,
        "field_key": "current_account_signature",
        "min_bytes": null,
        "required": false,
        "wire_key": "r"
      }
    ],
    "kind_code": 2,
    "kind_key": "sign_response",
    "optional_pairs": [
      [
        "o",
        "r"
      ]
    ],
    "temporary": true
  },
  {
    "fields": [
      {
        "allowed_ints": [],
        "constraint": "cid_number",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "cid_number",
        "min_bytes": null,
        "required": true,
        "wire_key": "c"
      },
      {
        "allowed_ints": [],
        "constraint": "chain_id",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "chain_id",
        "min_bytes": null,
        "required": true,
        "wire_key": "chain_id"
      },
      {
        "allowed_ints": [],
        "constraint": "hash32",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "genesis_hash",
        "min_bytes": null,
        "required": true,
        "wire_key": "genesis_hash"
      }
    ],
    "kind_code": 3,
    "kind_key": "user_contact",
    "optional_pairs": [],
    "temporary": false
  },
  {
    "fields": [
      {
        "allowed_ints": [],
        "constraint": "account_id",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "account_id",
        "min_bytes": null,
        "required": true,
        "wire_key": "n"
      },
      {
        "allowed_ints": [],
        "constraint": "text_nonempty",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "amount",
        "min_bytes": null,
        "required": true,
        "wire_key": "v"
      },
      {
        "allowed_ints": [],
        "constraint": "text_nonempty",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "symbol",
        "min_bytes": null,
        "required": true,
        "wire_key": "t"
      },
      {
        "allowed_ints": [],
        "constraint": "text",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "memo",
        "min_bytes": null,
        "required": true,
        "wire_key": "m"
      },
      {
        "allowed_ints": [],
        "constraint": "cid_number",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "bank_cid_number",
        "min_bytes": null,
        "required": true,
        "wire_key": "l"
      }
    ],
    "kind_code": 4,
    "kind_key": "user_transfer",
    "optional_pairs": [],
    "temporary": true
  },
  {
    "fields": [
      {
        "allowed_ints": [],
        "constraint": "account_id",
        "empty_for_action_codes": [],
        "exact_bytes": null,
        "field_key": "account_id",
        "min_bytes": null,
        "required": true,
        "wire_key": "n"
      }
    ],
    "kind_code": 5,
    "kind_key": "account_id_code",
    "optional_pairs": [],
    "temporary": false
  }
] as const;

export type GeneratedQrKind = (typeof QR_BODY_SCHEMA)[number]['kind_key'];
export const GENERATED_QR_KIND_CODE = Object.fromEntries(
  QR_BODY_SCHEMA.map((kind) => [kind.kind_key, kind.kind_code]),
) as Record<GeneratedQrKind, number>;
export const GENERATED_FIXED_KINDS = QR_BODY_SCHEMA
  .filter((kind) => !kind.temporary)
  .map((kind) => kind.kind_key) as readonly GeneratedQrKind[];

export type GeneratedQrShape = {
  kindKey: string;
  kindCode: number;
  temporary: boolean;
  id?: string;
  expiresAt?: number;
  body: Record<string, unknown>;
};

export function validateGeneratedQrV1(data: Record<string, unknown>): GeneratedQrShape {
  if (data.p !== 'QR_V1' || !Number.isInteger(data.k)) throw new Error('QR envelope 必须使用 QR_V1 与整数 k');
  const kind = QR_BODY_SCHEMA.find((entry) => entry.kind_code === data.k);
  if (!kind) throw new Error(`未知 k: ${String(data.k)}`);
  exactKeys(data, kind.temporary ? ['p', 'k', 'i', 'e', 'b'] : ['p', 'k', 'b'], 'QR envelope');
  let id: string | undefined;
  let expiresAt: number | undefined;
  if (kind.temporary) {
    if (typeof data.i !== 'string' || data.i.length === 0 || !Number.isInteger(data.e) || (data.e as number) <= 0) {
      throw new Error('临时码必须包含非空 i 与正整数 e');
    }
    id = data.i;
    expiresAt = data.e as number;
  }
  if (!data.b || typeof data.b !== 'object' || Array.isArray(data.b)) throw new Error('缺少 b 对象');
  const body = data.b as Record<string, unknown>;
  validateBody(kind, body);
  return { kindKey: kind.kind_key, kindCode: kind.kind_code, temporary: kind.temporary, id, expiresAt, body };
}

export function decodeGeneratedBase64Url(input: string, field: string): string {
  if (!/^[A-Za-z0-9_-]+$/.test(input)) throw new Error(`${field} 必须为无填充 base64url`);
  const padded = input.padEnd(input.length + ((4 - input.length % 4) % 4), '=');
  let binary: string;
  try { binary = atob(padded.replace(/-/g, '+').replace(/_/g, '/')); }
  catch { throw new Error(`${field} 必须为无填充 base64url`); }
  const canonical = btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  if (canonical !== input) throw new Error(`${field} 必须为规范无填充 base64url`);
  return `0x${Array.from(binary, (ch) => ch.charCodeAt(0).toString(16).padStart(2, '0')).join('')}`;
}

function validateBody(kind: (typeof QR_BODY_SCHEMA)[number], body: Record<string, unknown>): void {
  const allowed = new Set<string>(kind.fields.map((field) => field.wire_key));
  const required = kind.fields.filter((field) => field.required).map((field) => field.wire_key);
  if (Object.keys(body).some((key) => !allowed.has(key)) || required.some((key) => !(key in body))) {
    throw new Error(`${kind.kind_key}.b 字段集合不符合 QR_V1`);
  }
  for (const pair of kind.optional_pairs) {
    if ((pair[0] in body) !== (pair[1] in body)) throw new Error(`b.${pair[0]} 与 b.${pair[1]} 必须成对出现`);
  }
  for (const field of kind.fields) {
    if (!(field.wire_key in body)) continue;
    validateField(body[field.wire_key], field, body);
  }
  if (kind.kind_code === 2 && (decodeGeneratedBase64Url(body.s as string, 's').length - 2) / 2 !== ('q' in body ? 3309 : 64)) throw new Error('signature length does not match algorithm');
}

function validateField(value: unknown, field: (typeof QR_BODY_SCHEMA)[number]['fields'][number], body: Record<string, unknown>): void {
  const spec = field as typeof field & { allowed_ints: readonly number[]; exact_bytes: number | null; min_bytes: number | null; empty_for_action_codes: readonly number[] };
  const key = field.wire_key;
  if (spec.constraint === 'positive_int' && (!Number.isInteger(value) || (value as number) <= 0)) throw new Error(`b.${key} 必须为正整数`);
  if (spec.constraint === 'enum_int' && (!Number.isInteger(value) || !spec.allowed_ints.includes(value as number))) throw new Error(`b.${key} 不在允许值中`);
  if (spec.constraint === 'signer_public_key') {
    if (typeof value !== 'string') throw new Error(`b.${key} 必须为字符串`);
    if (spec.empty_for_action_codes.includes(body.a as number)) { if (value !== '') throw new Error(`b.${key} 在当前动作必须留空`); }
    else if ((decodeGeneratedBase64Url(value, `b.${key}`).length - 2) / 2 !== 32) throw new Error(`b.${key} 必须解码为 32 字节`);
  }
  if (spec.constraint === 'b64u_bytes') {
    if (typeof value !== 'string') throw new Error(`b.${key} 必须为字符串`);
    const length = (decodeGeneratedBase64Url(value, `b.${key}`).length - 2) / 2;
    if (spec.exact_bytes !== null && length !== spec.exact_bytes) throw new Error(`b.${key} 字节长度错误`);
    if (spec.min_bytes !== null && length < spec.min_bytes) throw new Error(`b.${key} 字节长度不足`);
  }
  if (spec.constraint === 'cid_number' && (typeof value !== 'string' || !/^[A-Za-z0-9-]{1,32}$/.test(value))) throw new Error(`b.${key} CID 格式错误`);
  if (spec.constraint === 'chain_id' && (typeof value !== 'string' || !/^[A-Za-z0-9_.-]{1,128}$/.test(value))) throw new Error(`b.${key} 链 ID 格式无效`);
  if ((spec.constraint === 'hash32' || spec.constraint === 'account_id') && (typeof value !== 'string' || !/^0x[0-9a-f]{64}$/.test(value))) throw new Error(`b.${key} 必须为小写 0x 加 64 位十六进制`);
  if (spec.constraint === 'text_nonempty' && (typeof value !== 'string' || value.length === 0)) throw new Error(`b.${key} 必须为非空字符串`);
  if (spec.constraint === 'text' && typeof value !== 'string') throw new Error(`b.${key} 必须为字符串`);
}

function exactKeys(data: Record<string, unknown>, expected: readonly string[], context: string): void {
  const actual = Object.keys(data);
  if (actual.length !== expected.length || actual.some((key) => !expected.includes(key))) throw new Error(`${context} 字段集合不符合 QR_V1`);
}
// END GENERATED QR BODIES

// 定义并严格解析QR_V1信封和签名文档，复用共享码型注册表。 / Define and strictly parse QR_V1 envelopes and signature documents, and reuse the shared code-type registry.


export const QR_V1 = 'QR_V1' as const;

export type QrKind = GeneratedQrKind;
export const QR_KIND_CODE = GENERATED_QR_KIND_CODE;

// 用户码与账户码都是固定码(无 i/e);收款码与签名请求/响应是临时码。 / The user code and the account code are both fixed codes (no i/e); the collection code and signature request/response are temporary codes.
export const FIXED_KINDS: readonly QrKind[] = GENERATED_FIXED_KINDS;

export function isFixedKind(kind: QrKind): boolean {
  return FIXED_KINDS.includes(kind);
}

export interface SignRequestBody {
  action: number;
  sig_alg: 0 | 1 | 2;
  signer_public_key: string;
  payload_hex: string;
}

export interface SignResponseBody {
  signer_public_key: string;
  signature: string;
  /** 换绑且当前账户可签名时,与 current_account_signature 成对出现。 / When the binding is changed and the current account can be signed, it will appear in pairs with current_account_signature. */
  current_account_id?: string;
  current_account_signature?: string;
}

/** 公民 App 用户 CID 及其身份登记链。 */
export interface UserContactBody {
  cid_number: string;
  chain_id: string;
  genesis_hash: string;
}

/** 收款码 body:收款账户 + 金额币种备注 + 收款方清算行 CID。不含收款人姓名。 / Collection code body: collection account + amount currency note + recipient's clearing bank CID. The name of the recipient is not included. */
export interface UserTransferBody {
  account_id: string;
  amount: string;
  symbol: string;
  memo: string;
  bank: string;
}

/** 账户码 body:只声明账户。钱包没有码,账户才有码。 / Account code body: only declare the account. There is no code for the wallet, only the account has the code. */
export interface AccountIdCodeBody {
  account_id: string;
}


export type QrBodyByKind = {
  sign_request: SignRequestBody;
  sign_response: SignResponseBody;
  user_contact: UserContactBody;
  user_transfer: UserTransferBody;
  account_id_code: AccountIdCodeBody;
};

export interface QrEnvelope<K extends QrKind = QrKind> {
  p: typeof QR_V1;
  k: number;
  kind: K;
  id?: string;
  expires_at?: number;
  body: QrBodyByKind[K];
}

export class QrParseError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'QrParseError';
  }
}

/** 输入总长度上限:二维码物理容量约 3KB,留足余量后拒绝超大输入。 / The upper limit of the total input length: the physical capacity of the QR code is about 3KB, and the oversized input will be rejected after leaving enough margin. */
const MAX_PAYLOAD_CHARS = 32768;

/** `account_id` 唯一格式:小写 0x + 64 位十六进制。锚定正则,免疫零宽/同形字。 / `account_id` unique format: lowercase 0x + 64-bit hexadecimal. Anchoring regular rules, immune zero width/symomorphic words. */
const ACCOUNT_ID_PATTERN = /^0x[0-9a-f]{64}$/;

/** CID / 清算行 CID 字符集白名单:仅 ASCII 字母数字与连字符,挡零宽字符钓鱼。 / CID / Clearing line CID character set white list: only ASCII alphanumeric characters and hyphens, blocking zero-width character fishing. */
function requireString(obj: Record<string, unknown>, key: string): string {
  const v = obj[key];
  if (typeof v !== 'string' || v.length === 0) {
    throw new QrParseError(`字段 ${key} 必填非空字符串`);
  }
  return v;
}

function requireInt(obj: Record<string, unknown>, key: string): number {
  const v = obj[key];
  if (typeof v !== 'number' || !Number.isInteger(v)) {
    throw new QrParseError(`字段 ${key} 必填整数`);
  }
  return v;
}

/** 严格字段闸:body 出现未知字段直接拒,防止旧协议字段混入。 / Strict field gate: body directly rejects unknown fields to prevent the old protocol fields from being mixed in. */
/**
 * base64url(无填充)解码为 0x 十六进制。 / Base64url (unfilled) is decoded as 0x hexadecimal.
 *
 * 严格字母表:拒绝 `=` 填充与标准 base64 的 `+`/`/`,并做重编码回环校验, / Strict alphabet: reject `=` to fill in the `+`/`/` of the standard base64, and do the re-coding loop check,
 * 拒绝非规范末位比特。与 citizenwallet 的实现同口径 —— 松一点就会出现 / Reject non-standard final bits. The same caliber as the realization of citizenwallet - it will appear a little loosely.
 * 「同一载荷此端过、彼端拒」的跨端分歧。 / The cross-end difference of "the same payload passes at one end and the other end rejects".
 */
function b64ToHex(input: string, field: string): string {
  return decodeGeneratedBase64Url(input, `b.${field}`);
}

function parseSignRequestBody(b: Record<string, unknown>): SignRequestBody {
  const action = requireInt(b, 'a');
  requireInt(b, 'g');
  const signerPublicKey = b['u'] as string;
  return {
    action,
    sig_alg: requireInt(b, 'g') as 0 | 1 | 2,
    signer_public_key: signerPublicKey === '' ? '0x' : b64ToHex(signerPublicKey, 'u'),
    payload_hex: b64ToHex(requireString(b, 'd'), 'd'),
  };
}

function parseSignResponseBody(b: Record<string, unknown>): SignResponseBody {
  // o/r 是换绑场景的可选对:要么都在要么都不在,禁止只出现其中一个。 / O/r is an optional pair of changing the binding scene: either both or none, and only one of them is prohibited.
  const hasO = 'o' in b;
  const out: SignResponseBody = {
    signer_public_key: b64ToHex(requireString(b, 'u'), 'u'),
    signature: ('q' in b ? b64ToHex(requireString(b, 'q'), 'q') : '0x') + b64ToHex(requireString(b, 's'), 's').slice(2),
  };
  if (hasO) {
    out.current_account_id = b64ToHex(requireString(b, 'o'), 'o');
    out.current_account_signature = b64ToHex(requireString(b, 'r'), 'r');
  }
  return out;
}

function parseUserContactBody(b: Record<string, unknown>): UserContactBody {
  return {
    cid_number: b['c'] as string,
    chain_id: b['chain_id'] as string,
    genesis_hash: b['genesis_hash'] as string,
  };
}

function parseUserTransferBody(b: Record<string, unknown>): UserTransferBody {
  return {
    account_id: b['n'] as string,
    amount: b['v'] as string,
    symbol: b['t'] as string,
    memo: b['m'] as string,
    bank: b['l'] as string,
  };
}

function parseAccountIdCodeBody(
  b: Record<string, unknown>,
): AccountIdCodeBody {
  return { account_id: b['n'] as string };
}


export function parseQrEnvelope(
  raw: string | Record<string, unknown>,
): QrEnvelope {
  let data: Record<string, unknown>;
  if (typeof raw === 'string') {
    if (raw.length > MAX_PAYLOAD_CHARS) {
      throw new QrParseError('QR 内容超长');
    }
    try {
      data = JSON.parse(raw) as Record<string, unknown>;
    } catch (e) {
      throw new QrParseError(`QR 内容非合法 JSON: ${(e as Error).message}`);
    }
  } else {
    data = raw;
  }
  if (!data || typeof data !== 'object') {
    throw new QrParseError('QR 内容不是对象');
  }
  let shape;
  try {
    shape = validateGeneratedQrV1(data);
  } catch (error) {
    throw new QrParseError((error as Error).message);
  }
  const kindCode = shape.kindCode;
  const kind = shape.kindKey as QrKind;
  const id = shape.id;
  const expiresAt = shape.expiresAt;
  const b = shape.body;

  let body: QrBodyByKind[QrKind];
  switch (kind) {
    case 'sign_request':
      body = parseSignRequestBody(b);
      break;
    case 'sign_response':
      body = parseSignResponseBody(b);
      break;
    case 'user_contact':
      body = parseUserContactBody(b);
      break;
    case 'user_transfer':
      body = parseUserTransferBody(b);
      break;
    case 'account_id_code':
      body = parseAccountIdCodeBody(b);
      break;
  }

  const env: QrEnvelope = {
    p: QR_V1,
    k: kindCode,
    kind,
    body,
  };
  if (id !== undefined) env.id = id;
  if (expiresAt !== undefined) env.expires_at = expiresAt;
  return env;
}

export function serializeQrEnvelope(env: QrEnvelope): string {
  const out: Record<string, unknown> = {
    p: QR_V1,
    k: QR_KIND_CODE[env.kind],
  };
  if (!isFixedKind(env.kind)) {
    if (env.id === undefined || env.expires_at === undefined) {
      throw new QrParseError(`临时码 ${env.kind} 必须提供 id/expires_at`);
    }
    out['i'] = env.id;
    out['e'] = env.expires_at;
  }
  out['b'] = env.body;
  return JSON.stringify(out);
}

export function buildSignatureMessage(args: {
  kind: QrKind | number;
  id: string;
  system?: string | null;
  expiresAt?: number | null;
  principal: string;
}): string {
  const sys = args.system ?? '';
  const exp = args.expiresAt ?? 0;
  const kindCode =
    typeof args.kind === 'number' ? args.kind : QR_KIND_CODE[args.kind];
  let pp = args.principal;
  if (pp.startsWith('0x') || pp.startsWith('0X')) pp = pp.slice(2);
  pp = pp.toLowerCase();
  if (!ACCOUNT_ID_PATTERN.test(`0x${pp}`)) {
    throw new QrParseError('principal 必须为 32 字节账户标识');
  }
  return `${QR_V1}|${kindCode}|${args.id}|${sys}|${exp}|${pp}`;
}

// 解析登录和业务签名响应，核对统一信封字段。 / Parse the login and business signature response, and check the unified envelope field.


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
  expiresAt?: number;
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
    expiresAt: env.expires_at,
    signature: body.signature,
    accountId: body.signer_public_key,
    currentAccountId: body.current_account_id,
    currentAccountSignature: body.current_account_signature,
  };
}

// 展示待签二维码并扫描签名响应，统一摄像头生命周期。 / Display the QR code to be signed and scan the signature response, and unify the camera lifecycle.


export interface CitizenSignaturePanelProps {
  qrTitle?: string;
  scannerTitle?: string;
  qrValue?: string | null;
  qrHint?: ReactNode;
  scannerHint?: ReactNode;
  primaryActionText?: string;
  primaryActionLoading?: boolean;
  primaryActionDisabled?: boolean;
  onPrimaryAction?: () => void;
  scannerButtonText?: string;
  scannerActiveText?: string;
  scannerDisabled?: boolean;
  /** 登录第一步需先读账户码，再创建挑战；普通签名流程仍等待真实请求。 / The first step of logging in is to read the account code before creating a challenge; the ordinary signature process is still waiting for the real request. */
  scannerRequiresQr?: boolean;
  scannerLoading?: boolean;
  onDetected: (raw: string) => void | Promise<void>;
  onScannerError?: (message: string) => void;
}


const cornerColor = '#0d9488';

export function CitizenSignaturePanel({
  qrTitle = '签名二维码',
  scannerTitle = '扫码窗口',
  qrValue,
  qrHint,
  scannerHint = '开启摄像头扫描已签名的二维码',
  primaryActionText,
  primaryActionLoading = false,
  primaryActionDisabled = false,
  onPrimaryAction,
  scannerButtonText = '开启扫码',
  scannerActiveText = '停止扫码',
  scannerDisabled = false,
  scannerRequiresQr = true,
  scannerLoading = false,
  onDetected,
  onScannerError,
}: CitizenSignaturePanelProps) {
  const [scannerActive, setScannerActive] = useState(false);
  const [scannerReady, setScannerReady] = useState(false);
  const session = useRef(0);
  useEffect(() => () => { session.current += 1; }, []);
  const [progress, setProgress] = useState(0);
  const assembler = useRef<ReturnType<typeof createQrAssembler> | null>(null);
  useEffect(() => {
    setProgress(0);
    const current = assembler.current ??= createQrAssembler(setProgress);
    return () => { current.close(); if (assembler.current === current) assembler.current = null; };
  }, [scannerActive, qrValue]);
  const assemble = (raw: string) => (assembler.current ??= createQrAssembler(setProgress))(raw);
  const displayReady = !!qrValue;
  const renderFrame = (image: ReactNode) => (
    <div data-qr-frame
      style={{
        position: 'relative',
        width: 320,
        maxWidth: '100%',
        minHeight: 'var(--signature-frame-min-height, 320px)',
        background: '#f8fffe',
        borderRadius: 16,
        border: '2px solid #e6f7f5',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        overflow: 'hidden',
      }}
    >
      <div style={{ position: 'absolute', top: 0, left: 0, width: 20, height: 20, borderTop: `3px solid ${cornerColor}`, borderLeft: `3px solid ${cornerColor}`, borderTopLeftRadius: 8 }} />
      <div style={{ position: 'absolute', top: 0, right: 0, width: 20, height: 20, borderTop: `3px solid ${cornerColor}`, borderRight: `3px solid ${cornerColor}`, borderTopRightRadius: 8 }} />
      <div style={{ position: 'absolute', bottom: 0, left: 0, width: 20, height: 20, borderBottom: `3px solid ${cornerColor}`, borderLeft: `3px solid ${cornerColor}`, borderBottomLeftRadius: 8 }} />
      <div style={{ position: 'absolute', bottom: 0, right: 0, width: 20, height: 20, borderBottom: `3px solid ${cornerColor}`, borderRight: `3px solid ${cornerColor}`, borderBottomRightRadius: 8 }} />
      <div
        aria-hidden={!displayReady}
        style={{
          filter: displayReady ? 'none' : 'blur(3px) opacity(0.4)',
          transition: 'filter 0.3s ease',
        }}
      >
        {image}
      </div>
    </div>
  );

  return (
    <div style={{ display: 'flex', gap: 'var(--signature-panel-gap, 32px)', alignItems: 'stretch', flexWrap: 'wrap' }}>
      <div
        style={{
          flex: '1 1 var(--signature-column-basis, 300px)',
          minWidth: 'var(--signature-column-min-width, 280px)',
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
        }}
      >
        <Typography.Text strong style={{ fontSize: 14, marginBottom: 16, color: '#374151' }}>
          {qrTitle}
        </Typography.Text>
        <SigningQr value={qrValue || 'ONSTATE_QR_PLACEHOLDER'} renderFrame={renderFrame} />

        <div style={{ marginTop: 14, textAlign: 'center' }}>
          <Typography.Text type="secondary" style={{ fontSize: 13, display: 'block', marginBottom: 12 }}>
            {qrHint}
          </Typography.Text>
          {primaryActionText ? (
            <Button
              type="primary"
              size="large"
              onClick={onPrimaryAction}
              loading={primaryActionLoading}
              disabled={primaryActionDisabled}
              style={{
                borderRadius: 10,
                fontWeight: 500,
                width: 200,
                boxShadow: '0 2px 8px rgba(13,148,136,0.3)',
              }}
            >
              {primaryActionText}
            </Button>
          ) : null}
        </div>
      </div>

      <div
        style={{
          width: 1,
          display: 'var(--signature-divider-display, block)',
          background: 'linear-gradient(to bottom, transparent, #e5e7eb, transparent)',
          alignSelf: 'stretch',
          margin: '0 4px',
        }}
      />

      <div
        style={{
          flex: '1 1 var(--signature-column-basis, 300px)',
          minWidth: 'var(--signature-column-min-width, 280px)',
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
        }}
      >
        <Typography.Text strong style={{ fontSize: 14, marginBottom: 16, color: '#374151' }}>
          {scannerTitle}
        </Typography.Text>
        <div data-scanner-frame
          style={{
            width: 320,
            maxWidth: '100%',
            minHeight: 'var(--signature-frame-min-height, 320px)',
            background: 'linear-gradient(145deg, #0f172a, #1e293b)',
            borderRadius: 16,
            overflow: 'hidden',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            position: 'relative',
            border: '2px solid #334155',
            boxShadow: 'inset 0 2px 8px rgba(0,0,0,0.3)',
          }}
        >
          <div style={{ position: 'absolute', top: 8, left: 8, width: 16, height: 16, borderTop: `2px solid ${cornerColor}`, borderLeft: `2px solid ${cornerColor}`, borderTopLeftRadius: 4, zIndex: 2 }} />
          <div style={{ position: 'absolute', top: 8, right: 8, width: 16, height: 16, borderTop: `2px solid ${cornerColor}`, borderRight: `2px solid ${cornerColor}`, borderTopRightRadius: 4, zIndex: 2 }} />
          <div style={{ position: 'absolute', bottom: 8, left: 8, width: 16, height: 16, borderBottom: `2px solid ${cornerColor}`, borderLeft: `2px solid ${cornerColor}`, borderBottomLeftRadius: 4, zIndex: 2 }} />
          <div style={{ position: 'absolute', bottom: 8, right: 8, width: 16, height: 16, borderBottom: `2px solid ${cornerColor}`, borderRight: `2px solid ${cornerColor}`, borderBottomRightRadius: 4, zIndex: 2 }} />
          <ScannerView
            active={scannerActive}
            style={{ width: '100%', height: '100%', objectFit: 'cover' }}
            onReady={() => setScannerReady(true)}
            onRawValue={async (raw): Promise<void | false> => {
              const current = session.current;
              try {
                const complete = await assemble(raw);
                if (current !== session.current) return;
                if (complete === null) return false;
                setScannerReady(false);
                setScannerActive(false);
                void onDetected(complete);
              } catch (error) {
                if (current !== session.current) return;
                setScannerReady(false);
                setScannerActive(false);
                onScannerError?.(String(error));
              }
            }}
            onFailure={(failure) => {
              session.current += 1;
              setScannerReady(false);
              setScannerActive(false);
              onScannerError?.(failure.message);
            }}
          />
          {!scannerReady ? (
            <div
              style={{
                position: 'absolute',
                inset: 0,
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                gap: 8,
              }}
            >
              <ScanOutlined style={{ color: 'rgba(255,255,255,0.25)', fontSize: 32 }} />
              <Typography.Text style={{ color: 'rgba(255,255,255,0.5)', fontSize: 12 }}>
                {scannerActive ? '摄像头初始化中...' : '等待开启摄像头'}
              </Typography.Text>
            </div>
          ) : null}
        </div>
        <div style={{ marginTop: 14, textAlign: 'center' }}>
          {progress > 0 && progress < 100 && <Typography.Text role="status" type="secondary" style={{fontSize: 13, display: 'block', marginBottom: 12}}>正在接收签名 {progress}%</Typography.Text>}
          <Typography.Text type="secondary" style={{ fontSize: 13, display: 'block', marginBottom: 12 }}>
            {scannerHint}
          </Typography.Text>
          <Button
            size="large"
            onClick={() => {
              session.current += 1;
              setScannerReady(false);
              setScannerActive((value) => !value);
            }}
            disabled={scannerDisabled || (scannerRequiresQr && !displayReady)}
            loading={scannerLoading}
            style={{ borderRadius: 10, fontWeight: 500, width: 200 }}
          >
            {scannerActive ? scannerActiveText : scannerButtonText}
          </Button>
        </div>
      </div>
    </div>
  );
}

// 以统一弹窗外壳承载公民钱包签名面板。 / The CitizenWallet signature panel is supported by a unified pop-up shell.


export interface CitizenSignatureModalProps extends CitizenSignaturePanelProps {
  open: boolean;
  title: string;
  onCancel: () => void;
  zIndex?: number;
}

export function CitizenSignatureModal({
  open,
  title,
  onCancel,
  zIndex = CID_MODAL_Z_INDEX.securitySignature,
  ...panelProps
}: CitizenSignatureModalProps) {
  return (
    <Modal
      title={<span style={{ display: 'block', textAlign: 'center', fontWeight: 600 }}>{title}</span>}
      open={open}
      onCancel={onCancel}
      footer={null}
      destroyOnClose
      maskClosable={false}
      keyboard={false}
      width={760}
      zIndex={zIndex}
    >
      <CitizenSignaturePanel {...panelProps} />
    </Modal>
  );
}

// 扫描固定账户码并向业务表单交付规范账户标识。 / Scan the fixed account code and deliver the standardized account identification to the business form.


export function ScanAccountModal(props: {
  open: boolean;
  onClose: () => void;
  onResolved: (accountId: string) => void;
}) {
  const [error, setError] = useState<string | null>(null);
  const [scanAttempt, setScanAttempt] = useState(0);
  const [progress,setProgress]=useState(0);
  const assembler=useRef<ReturnType<typeof createQrAssembler>|null>(null);
  useEffect(()=>{
    setProgress(0);
    const current=assembler.current ??= createQrAssembler(setProgress);
    return()=>{current.close();if(assembler.current===current)assembler.current=null;};
  },[props.open,scanAttempt]);


  useEffect(() => {
    if (!props.open) {
      setError(null);
    }
  }, [props.open]);

  const handleRawValue = async (raw: string):Promise<void|false> => {
    try {
      const complete=await (assembler.current ??= createQrAssembler(setProgress))(raw);
      if(complete===null)return false;
      const env = parseQrEnvelope(complete);
      if (env.kind !== 'account_id_code') {
        setError('请扫描账户码（钱包 → 账户详情右上角二维码）');
        setScanAttempt((attempt) => attempt + 1);
        return;
      }
      const accountId = (env.body as AccountIdCodeBody).account_id;
      props.onResolved(accountId);
    } catch (e) {
      if (e instanceof QrParseError) {
        setError(e.message);
      } else {
        setError('二维码不是有效 QR_V1 格式');
      }
      // 共享适配器领取一次原文后会停止；错误码必须开启新扫描会话。 / The shared adapter will stop after receiving the original text once; the error code must start a new scanning session.
      setScanAttempt((attempt) => attempt + 1);
    }
  };

  return (
    <Modal
      title={<div style={{ textAlign: 'center', width: '100%' }}>扫描账户码</div>}
      open={props.open}
      onCancel={props.onClose}
      footer={[
        <Button key="cancel" onClick={props.onClose}>
          取消
        </Button>,
      ]}
      destroyOnClose
      width={420}
      zIndex={CID_MODAL_Z_INDEX.accountScan}
    >
      <div
        style={{
          width: '100%',
          aspectRatio: '1 / 1',
          background: 'linear-gradient(145deg, #0f172a, #1e293b)',
          borderRadius: 12,
          overflow: 'hidden',
          position: 'relative',
        }}
      >
        <ScannerView
          key={scanAttempt}
          active={props.open}
          style={{ width: '100%', height: '100%', objectFit: 'cover' }}
          onRawValue={handleRawValue}
          onFailure={(failure) => setError(failure.message)}
        />
      </div>
      {progress>0 && progress<100 && <Typography.Text role="status" type="secondary" style={{fontSize:13,display:'block',textAlign:'center',marginTop:14}}>正在接收账户码 {progress}%</Typography.Text>}
      {error && (
        <Typography.Paragraph type="danger" style={{ marginTop: 12, marginBottom: 0 }}>
          {error}
        </Typography.Paragraph>
      )}
    </Modal>
  );
}

// 协调管理员冷签、统一链提交及同一签名会话的恢复。 / Coordinate the administrator's cold signature, unified chain submission and the recovery of the same signature session.


export type ChainSignResult = {
  accountId: string;
  signature: string;
  /** 原始QR_V1响应，机构接收证明必须原样交回服务端。 / For the original QR_V1 response, the institution's receipt certificate must be returned to the server as it is. */
  response?: string;
  /** 换绑扫码可在同一响应中附带当前账户授权，二者不得拆成两次交互。 / The current account authorization can be attached to the same response, and the two may not be split into two interactions. */
  currentAccountId?: string;
  currentAccountSignature?: string;
};

/** 所有 OnState 链交易 prepare 接口共用的最小返回结构。 / The minimum return structure shared by all OnState chain transaction prepare interfaces. */
export type ChainSignPrepare = { requestId: string; signRequest: string };

/**
 * 所有 OnState 链交易共用的提交结果。 / Submission results shared by all OnState chain transactions.
 * `citizen` 只在公民占号用途返回，其他业务不得为相同签名响应另建提交实现。 / `citizen` only returns for the purpose of citizen account, and other businesses may not be submitted separately for the same signature response.
 */
export type ChainSubmitResult<TCitizen = unknown> = {
  purpose: string;
  cidNumber: string;
  txHash: string;
  blockNumber?: number | null;
  citizen?: TCitizen | null;
};

/**
 * 统一链交易提交入口：OnState 回扫 CitizenWallet 的一次签名响应后， / Unified chain transaction submission entrance: After OnState scans CitizenWallet's signature response,
 * 由后端统一验签、dry-run、提交并等待进块。 / Unified signature verification, dry-run, submission and waiting for entry by the back-end.
 */
export async function submitChainSign<TCitizen = unknown>(
  auth: AdminAuth,
  requestId: string,
  accountId: string,
  signature: string,
): Promise<ChainSubmitResult<TCitizen>> {
  return request<ChainSubmitResult<TCitizen>>('/api/admin/chain/submit', {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      ...adminHeaders(auth),
    },
    body: JSON.stringify({
      requestId: requestId,
      accountId,
      signature,
    }),
  });
}

export type ChainSignOptions = { signal?: AbortSignal; expectedAccountId?: string; title?: string; qrTitle?: string; qrHint?: string; expiresAt?: number; captureResponse?: boolean };

type PendingChainSign = {
  options?: ChainSignOptions;
  cleanup: () => void;
  requestId: string;
  signRequest: string;
  resolve: (value: ChainSignResult) => void;
  reject: (reason?: unknown) => void;
};

export interface UseChainSignResult {
  /** 展示 sign_request 二维码，扫描 CitizenWallet 响应并解析 account_id / signature。 / Display the sign_request QR code, scan CitizenWallet to respond and parse account_id / signature. */
  signChain: (requestId: string, signRequest: string, options?: ChainSignOptions) => Promise<ChainSignResult>;
  /** 需在组件 JSX 中渲染的扫码签名弹窗。 / Scanning signature pop-up window that needs to be rendered in the component JSX. */
  chainSignModal: ReactNode;
}

export function useChainSign(title = '管理员公民钱包签名'): UseChainSignResult {
  const [pending, setPending] = useState<PendingChainSign | null>(null);
  const [scanning, setScanning] = useState(false);
  const current = useRef<PendingChainSign | null>(null);
  useEffect(() => () => {
    const active = current.current; current.current = null;
    active?.cleanup(); active?.reject(new Error('签名页面已关闭'));
  }, []);

  const signChain = useCallback(
    (requestId: string, signRequest: string, options?: ChainSignOptions) =>
      new Promise<ChainSignResult>((resolve, reject) => {
        if (options?.signal?.aborted) { reject(new Error('签名操作已取消')); return; }
        if (options?.expiresAt && options.expiresAt * 1000 <= Date.now()) { reject(new Error('签名请求已过期，请重新核对')); return; }
        let timer: ReturnType<typeof setTimeout> | undefined;
        const previous = current.current;
        previous?.cleanup(); previous?.reject(new Error('签名请求已切换'));
        const entry: PendingChainSign = { requestId, signRequest, options, resolve, reject,
          cleanup: () => { options?.signal?.removeEventListener('abort', abort); if (timer) clearTimeout(timer); } };
        const abort = () => {
          if (current.current !== entry) return;
          current.current = null; entry.cleanup(); reject(new Error('签名操作已取消'));
          setPending(null); setScanning(false);
        };
        current.current = entry;
        options?.signal?.addEventListener('abort', abort, { once: true });
        if (options?.expiresAt) timer = setTimeout(() => {
          if (current.current !== entry) return;
          current.current = null; entry.cleanup(); reject(new Error('签名请求已过期，请重新核对'));
          setPending(null); setScanning(false);
        }, Math.max(0, options.expiresAt * 1000 - Date.now()));
        setPending(entry);
      }),
    [],
  );

  const onDetected = useCallback(
    (raw: string) => {
      if (!pending || current.current !== pending) return;
      setScanning(true);
      try {
        const signed = parseSignedReceiptPayload(raw, pending.requestId);
        if (signed.challengeId !== pending.requestId) {
          throw new Error('签名响应与当前请求不匹配');
        }
        if (pending.options?.expiresAt !== undefined && signed.expiresAt !== pending.options.expiresAt) {
          throw new Error('签名响应的截止时间与当前请求不一致');
        }
        if (!signed.accountId) {
          throw new Error('签名响应缺少 account_id');
        }
        if (pending.options?.expectedAccountId && signed.accountId.toLowerCase() !== pending.options.expectedAccountId.toLowerCase()) throw new Error('签名钱包与本次指定账户不一致');
        pending.cleanup(); current.current = null;
        // 统一把新账户签名和可选的当前账户签名交回同一个提交调用。 / Uniformly submit the new account signature and the optional current account signature back to the same submission call.
        pending.resolve({
          accountId: signed.accountId,
          signature: signed.signature,
          ...(pending.options?.captureResponse ? { response: raw } : {}),
          currentAccountId: signed.currentAccountId,
          currentAccountSignature: signed.currentAccountSignature,
        });
        setPending(null);
      } catch (err) {
        pending.cleanup(); current.current = null;
        pending.reject(err);
        setPending(null);
        notice.error(err, '');
      } finally {
        setScanning(false);
      }
    },
    [pending],
  );

  const onCancel = useCallback(() => {
    current.current = null; pending?.cleanup();
    pending?.reject(new Error('已取消签名'));
    setPending(null);
    setScanning(false);
  }, [pending]);

  const chainSignModal = (
    <CitizenSignatureModal
      title={pending?.options?.title ?? title}
      open={!!pending}
      onCancel={onCancel}
      qrTitle={pending?.options?.qrTitle ?? "链交易签名二维码"}
      qrValue={pending?.signRequest ?? undefined}
      qrHint={pending?.options?.qrHint ?? "使用管理员公民钱包扫码签名"}
      scannerHint="扫描公民钱包生成的签名响应二维码"
      scannerDisabled={scanning}
      scannerLoading={scanning}
      onDetected={onDetected}
      onScannerError={(msg) => notice.error(msg)}
    />
  );

  return { signChain, chainSignModal };
}

// 为敏感动作显示扫码签名并关联账户和原始响应。 / Display the scan signature for sensitive actions and link the account and the original response.


type PendingScanSign = {
  prepared: PrepareAdminActionOutput;
  resolve: (value: { accountId: string; signature: string }) => void;
  reject: (reason?: unknown) => void;
};

export interface UseScanSignGrantResult {
  /** 传给 createScanSignSecurityGrant / create* API 的扫码签名解析回调。 / Scan signature parsing callback sent to createScanSignSecurityGrant / create* API. */
  signWithScan: (prepared: PrepareAdminActionOutput) => Promise<{ accountId: string; signature: string }>;
  /** 需在组件 JSX 中渲染的扫码签名弹窗。 / Scanning signature pop-up window that needs to be rendered in the component JSX. */
  scanSignModal: ReactNode;
}

export function useScanSignGrant(
  title = '公民钱包签名确认',
): UseScanSignGrantResult {
  const [pending, setPending] = useState<PendingScanSign | null>(null);
  const [scanning, setScanning] = useState(false);

  const signWithScan = useCallback(
    (prepared: PrepareAdminActionOutput) =>
      new Promise<{ accountId: string; signature: string }>((resolve, reject) => {
        setPending({ prepared, resolve, reject });
      }),
    [],
  );

  const onDetected = useCallback(
    async (raw: string) => {
      if (!pending) return;
      setScanning(true);
      try {
        const signed = parseSignedReceiptPayload(raw, pending.prepared.actionId);
        if (signed.challengeId !== pending.prepared.actionId) {
          throw new Error('签名响应与当前请求不匹配');
        }
        if (!signed.accountId) {
          throw new Error('签名响应缺少 account_id');
        }
        pending.resolve({ accountId: signed.accountId, signature: signed.signature });
        setPending(null);
      } catch (err) {
        pending.reject(err);
        setPending(null);
        notice.error(err, '');
      } finally {
        setScanning(false);
      }
    },
    [pending],
  );

  const onCancel = useCallback(() => {
    pending?.reject(new Error('已取消签名确认'));
    setPending(null);
    setScanning(false);
  }, [pending]);

  const scanSignModal = (
    <CitizenSignatureModal
      title={title}
      open={!!pending}
      onCancel={onCancel}
      qrTitle="签名二维码"
      qrValue={pending?.prepared.signRequest ?? undefined}
      qrHint="使用管理员公民钱包扫码签名"
      scannerHint="扫描公民钱包生成的签名响应二维码"
      scannerDisabled={scanning}
      scannerLoading={scanning}
      onDetected={onDetected}
      onScannerError={(msg) => notice.error(msg)}
    />
  );

  return { signWithScan, scanSignModal };
}
