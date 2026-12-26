import { blake2b } from '@noble/hashes/blake2.js';
import { useState, forwardRef } from 'react';
import { formatIdentityCidText } from '../client/cid';
import { Input } from 'antd';
import type { InputProps, InputRef } from 'antd';

// 编解码公民链CC58展示地址及固定前缀。 / Coding and decoding CitizenChain CC58 display address and fixed prefix.


export const CITIZENCHAIN_CC58_PREFIX = 2027;

const BASE58_ALPHABET = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz';
const BASE58_INDEX = new Map<string, number>(
  [...BASE58_ALPHABET].map((ch, idx) => [ch, idx]),
);
const CC58PRE = new Uint8Array([0x53, 0x53, 0x35, 0x38, 0x50, 0x52, 0x45]);

function encodeBase58(bytes: Uint8Array): string {
  let zeros = 0;
  while (zeros < bytes.length && bytes[zeros] === 0) zeros++;

  // 转大整数 → base58 数字 / Convert large integers → base58 numbers
  const digits: number[] = [0];
  for (let i = zeros; i < bytes.length; i++) {
    let carry = bytes[i];
    for (let j = 0; j < digits.length; j++) {
      const v = digits[j] * 256 + carry;
      digits[j] = v % 58;
      carry = (v / 58) | 0;
    }
    while (carry > 0) {
      digits.push(carry % 58);
      carry = (carry / 58) | 0;
    }
  }

  let out = '';
  for (let i = 0; i < zeros; i++) out += BASE58_ALPHABET[0];
  for (let i = digits.length - 1; i >= 0; i--) out += BASE58_ALPHABET[digits[i]];
  return out;
}

function decodeBase58(input: string): Uint8Array {
  if (!input) throw new Error('地址为空');
  let zeros = 0;
  while (zeros < input.length && input[zeros] === BASE58_ALPHABET[0]) zeros++;

  const bytes: number[] = [0];
  for (const ch of input) {
    const v = BASE58_INDEX.get(ch);
    if (v === undefined) throw new Error('地址含非法字符');
    let carry = v;
    for (let i = 0; i < bytes.length; i++) {
      const x = bytes[i] * 58 + carry;
      bytes[i] = x & 0xff;
      carry = x >> 8;
    }
    while (carry > 0) {
      bytes.push(carry & 0xff);
      carry >>= 8;
    }
  }

  const out = new Uint8Array(zeros + bytes.length);
  for (let i = 0; i < bytes.length; i++) out[out.length - 1 - i] = bytes[i];
  return out;
}

/// 把 CC58 prefix 编码成 1 或 2 个字节，对照 substrate Cc58Codec： / Encode CC58 prefix into 1 or 2 bytes, and compare it with substrate Cc58Codec:
///   prefix ≤ 63       → 单字节 prefix / Prefix ≤ 63 → single-byte prefix
///   64 ≤ prefix ≤ 16383 → 双字节： / 64 ≤ prefix ≤ 16383 → Double byte:
///       first  = ((prefix & 0xfc) >> 2) | 0x40
///       second = (prefix >> 8) | ((prefix & 0x03) << 6)
function encodePrefix(prefix: number): Uint8Array {
  if (prefix < 0 || prefix > 16383) {
    throw new Error(`CC58 prefix 超出范围：${prefix}`);
  }
  if (prefix <= 63) {
    return new Uint8Array([prefix]);
  }
  const f = ((prefix & 0xfc) >> 2) | 0x40;
  const s = (prefix >> 8) | ((prefix & 0x03) << 6);
  return new Uint8Array([f, s]);
}

function decodePrefix(buf: Uint8Array): { prefix: number; len: number } {
  if (buf.length === 0) throw new Error('地址数据为空');
  const b0 = buf[0];
  if (b0 <= 63) {
    return { prefix: b0, len: 1 };
  }
  if (b0 <= 127) {
    if (buf.length < 2) throw new Error('CC58 prefix 截断');
    const b1 = buf[1];
    const prefix = ((b0 & 0x3f) << 2) | (b1 >> 6) | ((b1 & 0x3f) << 8);
    return { prefix, len: 2 };
  }
  throw new Error('CC58 prefix 编码无效');
}

function cc58Checksum(payload: Uint8Array): Uint8Array {
  const buf = new Uint8Array(CC58PRE.length + payload.length);
  buf.set(CC58PRE);
  buf.set(payload, CC58PRE.length);
  return blake2b(buf, { dkLen: 64 });
}

/// 把规范 account_id 编码成 CC58 展示地址。 / Encode the standard account_id into CC58 display address.
export function encodeCc58(accountId: string, prefix: number = CITIZENCHAIN_CC58_PREFIX): string {
  accountId = accountId.trim();
  if (!/^0x[0-9a-f]{64}$/.test(accountId)) {
    throw new Error('账户 ID 必须是小写 0x 加 64 位十六进制');
  }
  const cleaned = accountId.slice(2);
  const pubkey = new Uint8Array(32);
  for (let i = 0; i < 32; i++) {
    pubkey[i] = parseInt(cleaned.substr(i * 2, 2), 16);
  }
  const prefixBytes = encodePrefix(prefix);
  const payload = new Uint8Array(prefixBytes.length + pubkey.length);
  payload.set(prefixBytes);
  payload.set(pubkey, prefixBytes.length);
  const hash = cc58Checksum(payload);
  const checksum = hash.slice(0, 2);
  const full = new Uint8Array(payload.length + 2);
  full.set(payload);
  full.set(checksum, payload.length);
  return encodeBase58(full);
}

/// 把 CC58 地址解码回规范 account_id。 / Decode the CC58 address back to the specification account_id.
/// 同时校验 prefix 与校验和；任何不通过即抛错。 / Check the prefix and checksum at the same time; if you don't pass, you will throw an error.
export function decodeCc58(address: string, expectedPrefix: number = CITIZENCHAIN_CC58_PREFIX): string {
  const data = decodeBase58(address.trim());
  if (data.length < 3) throw new Error('地址长度无效');
  const { prefix, len: prefixLen } = decodePrefix(data);
  if (prefix !== expectedPrefix) {
    throw new Error(`地址 prefix 不匹配（应为 ${expectedPrefix}，实际 ${prefix}）`);
  }
  const payloadLen = data.length - prefixLen - 2;
  if (payloadLen !== 32) {
    throw new Error('地址账户长度不是 32 字节');
  }
  const payload = data.slice(0, prefixLen + payloadLen);
  const expectedChecksum = data.slice(prefixLen + payloadLen);
  const hash = cc58Checksum(payload);
  if (expectedChecksum[0] !== hash[0] || expectedChecksum[1] !== hash[1]) {
    throw new Error('地址校验和无效');
  }
  const pubkey = data.slice(prefixLen, prefixLen + payloadLen);
  let hex = '';
  for (let i = 0; i < pubkey.length; i++) {
    hex += pubkey[i].toString(16).padStart(2, '0');
  }
  return `0x${hex}`;
}

/// 安全版本：失败时返回原始值（用于无法保证输入正确性的展示场景）。 / Secure version: return the original value in case of failure (used for display scenarios where input correctness cannot be guaranteed).
export function tryEncodeCc58(accountId: string | null | undefined): string {
  if (!accountId) return '-';
  try {
    return encodeCc58(accountId);
  } catch {
    return accountId;
  }
}

// 编辑和展示CID输入，协调缩写选区与原始完整标识。 / Edit and display CID input, and coordinate the abbreviation selection with the original complete logo.


/** 原输入控件继续接收/提交/复制完整值；非编辑时用短号覆盖显示。 / The original input control continues to receive/submit/copy the complete value; when not editing, it is overwritten with a short sign. */
export const IdentityCidInput = forwardRef<InputRef, InputProps>(function IdentityCidInput(props, ref) {
  const [editing, setEditing] = useState(false);
  const raw = props.value == null ? '' : String(props.value);
  const display = formatIdentityCidText(raw);
  const masked = (!editing || props.readOnly || props.disabled) && display !== raw;
  return <span style={{ display: 'inline-grid', position: 'relative', width: '100%' }}
    onFocusCapture={() => setEditing(true)} onBlurCapture={() => setEditing(false)}>
    <Input {...props} ref={ref} style={{ ...props.style, ...(masked ? { color: 'transparent', WebkitTextFillColor: 'transparent' } : {}) }} />
    {masked && <span aria-hidden="true" style={{ position: 'absolute', inset: '0 44px 0 12px', display: 'flex', alignItems: 'center', pointerEvents: 'none', overflow: 'hidden', whiteSpace: 'nowrap', fontSize: 14 }}>{display}</span>}
  </span>;
});
