// 严格解析统一二维码信封、签名请求和账户载荷。 / Strictly analyze unified QR code envelopes, signature requests and account loads.

import { decodeGeneratedBase64Url, GENERATED_FIXED_KINDS, GENERATED_QR_KIND_CODE, type GeneratedQrKind, validateGeneratedQrV1 } from "./qrBodies.g";


export const QR_V1 = 'QR_V1' as const;

/** 倒计时只读取原请求的到期时间，不另起一份固定寿命或逐秒漂移的时钟。 / The countdown uses only the original request's expiry time; it does not start a separate fixed-lifetime timer or a clock that drifts with each tick. */
export function signatureSecondsRemaining(requestJson: string): number {
  const value: unknown = JSON.parse(requestJson);
  const expiresAt = value && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>).e : undefined;
  if (typeof expiresAt !== 'number' || !Number.isSafeInteger(expiresAt) || expiresAt <= 0) {
    throw new QrParseError('签名请求有效期无效');
  }
  return Math.max(0, expiresAt - Math.floor(Date.now() / 1000));
}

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

/** 用户码 body:身份主键 + 其当前绑定账户。不含昵称与 CC58(见 spec 第 6 节)。 / User code body: identity primary key + its current binding account. Nickname and CC58 are not included (see section 6 of spec). */
export interface UserContactBody {
  cid_number: string;
  account_id: string;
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
    account_id: b['n'] as string,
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
