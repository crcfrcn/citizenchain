// 在32字节账户和规范公民链CC58地址之间转换。 / Convert between a 32-byte account and a standardized CitizenChain CC58 address.

import { blake2b } from '@noble/hashes/blake2.js';
import * as chain from '../../../chains/citizenchain-cn.json';

export const ADDRESS_INPUT_PLACEHOLDER = '请输入公民链或以太坊地址';

/** 仅做输入形状预检；后端验证实际账户和以太坊映射。 */
export function normalizeAccountAddress(input: string): string {
  const address = input.trim();
  if (/^(?:0x)?[0-9a-f]{64}$/i.test(address) || /^0x[0-9a-f]{40}$/i.test(address)) {
    return address;
  }
  return normalizeCc58Address(address, ADDRESS_INPUT_PLACEHOLDER);
}

type ChainMetadata = {
  id: string;
  properties: { cc58Format: number; enabled: boolean; countryCode: string };
};

// 静态读取所需字段，构建时剔除创世资料。 / Statically access the metadata so the build drops genesis data.
const id = (chain as ChainMetadata).id;
const properties = (chain as ChainMetadata).properties;
const CC58_PREFIX = properties.cc58Format;
if (!properties.enabled || id !== 'citizenchain-' + properties.countryCode.toLowerCase()
    || !Number.isInteger(CC58_PREFIX) || CC58_PREFIX < 0 || CC58_PREFIX >= 16384 || [46, 47].includes(CC58_PREFIX)) {
  throw new Error('国家链规未启用或地址参数无效');
}
const BASE58_ALPHABET = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz';
const BASE58_INDEX = new Map<string, number>(
  [...BASE58_ALPHABET].map((ch, idx) => [ch, idx])
);

/** 将唯一账户 ID 编码为 CitizenChain CC58 展示地址，使用国家链规前缀。 / Encode the account with the national specification prefix. */
export function accountIdToCc58(accountId: string): string {
  if (!/^0x[0-9a-f]{64}$/.test(accountId)) return '无效账户 ID';
  const clean = accountId.slice(2);
  const accountIdBytes = new Uint8Array(32);
  for (let i = 0; i < 32; i++) {
    accountIdBytes[i] = parseInt(clean.substring(i * 2, i * 2 + 2), 16);
  }

  const prefixBytes = encodeCc58Prefix(CC58_PREFIX);
  const cc58Pre = new Uint8Array([0x53, 0x53, 0x35, 0x38, 0x50, 0x52, 0x45]);
  const payload = new Uint8Array(cc58Pre.length + prefixBytes.length + accountIdBytes.length);
  payload.set(cc58Pre);
  payload.set(prefixBytes, cc58Pre.length);
  payload.set(accountIdBytes, cc58Pre.length + prefixBytes.length);
  const hash: Uint8Array = blake2b(payload, { dkLen: 64 });
  const checksum = hash.slice(0, 2);

  const full = new Uint8Array(prefixBytes.length + accountIdBytes.length + checksum.length);
  full.set(prefixBytes);
  full.set(accountIdBytes, prefixBytes.length);
  full.set(checksum, prefixBytes.length + accountIdBytes.length);
  return encodeBase58(full);
}

/** 校验仅用于输入和展示的 CitizenChain CC58 地址。 / The verification is only used to enter and display the CitizenChain CC58 address. */
export function normalizeCc58Address(input: string, emptyMessage = '请输入 CC58 地址'): string {
  const value = input.trim();
  if (!value) {
    throw new Error(emptyMessage);
  }
  const data = decodeBase58(value);
  const { prefix, prefixLen } = decodeCc58Prefix(data);
  if (prefix !== CC58_PREFIX) {
    throw new Error('CC58 地址前缀无效，必须为 ' + CC58_PREFIX);
  }
  if (data.length < prefixLen + 32 + 2) {
    throw new Error('CC58 地址长度无效');
  }
  const payloadLen = data.length - prefixLen - 2;
  if (payloadLen !== 32) {
    throw new Error('CC58 地址账户长度无效，必须是 32 字节账户地址');
  }

  // 按 Substrate CC58 标准校验 Blake2b-512 前两字节校验和。 / Check the first two-byte checksum of Blake2b-512 according to the Substrate CC58 standard.
  const withoutChecksum = data.slice(0, data.length - 2);
  const actualChecksum = data.slice(data.length - 2);
  const cc58Pre = new Uint8Array([0x53, 0x53, 0x35, 0x38, 0x50, 0x52, 0x45]);
  const preimage = new Uint8Array(cc58Pre.length + withoutChecksum.length);
  preimage.set(cc58Pre);
  preimage.set(withoutChecksum, cc58Pre.length);
  const hash = blake2b(preimage, { dkLen: 64 });
  if (actualChecksum[0] !== hash[0] || actualChecksum[1] !== hash[1]) {
    throw new Error('CC58 地址校验和无效');
  }

  return value;
}

/** 将与收款框同口径的 CC58 地址转换为 32 字节账户。 */
export function cc58AccountId(input: string): string {
  const bytes = decodeBase58(normalizeCc58Address(input));
  const {prefixLen} = decodeCc58Prefix(bytes);
  return '0x' + Array.from(bytes.slice(prefixLen, prefixLen + 32), b => b.toString(16).padStart(2, '0')).join('');
}

function encodeCc58Prefix(prefix: number): Uint8Array {
  if (prefix <= 63) {
    return new Uint8Array([prefix]);
  }
  const first = ((prefix >> 2) & 0x3f) | 0x40;
  const second = ((prefix & 0x03) << 6) | ((prefix >> 8) & 0x3f);
  return new Uint8Array([first, second]);
}

function decodeCc58Prefix(data: Uint8Array): { prefix: number; prefixLen: number } {
  if (data.length === 0) {
    throw new Error('CC58 地址为空');
  }
  const first = data[0];
  if (first <= 63) {
    return { prefix: first, prefixLen: 1 };
  }
  if (first <= 127) {
    if (data.length < 2) {
      throw new Error('CC58 地址格式无效');
    }
    const second = data[1];
    const prefix = ((first & 0x3f) << 2) | (second >> 6) | ((second & 0x3f) << 8);
    return { prefix, prefixLen: 2 };
  }
  throw new Error('CC58 地址格式无效');
}

function decodeBase58(input: string): Uint8Array {
  if (!input) {
    throw new Error('CC58 地址为空');
  }
  let leadingZeros = 0;
  while (leadingZeros < input.length && input[leadingZeros] === '1') {
    leadingZeros += 1;
  }

  const bytes: number[] = [0];
  for (const ch of input) {
    const val = BASE58_INDEX.get(ch);
    if (val === undefined) {
      throw new Error('CC58 地址解码失败');
    }
    let carry = val;
    for (let i = 0; i < bytes.length; i += 1) {
      const x = bytes[i] * 58 + carry;
      bytes[i] = x & 0xff;
      carry = x >> 8;
    }
    while (carry > 0) {
      bytes.push(carry & 0xff);
      carry >>= 8;
    }
  }

  const out = new Uint8Array(leadingZeros + bytes.length);
  out.fill(0, 0, leadingZeros);
  for (let i = 0; i < bytes.length; i += 1) {
    out[out.length - 1 - i] = bytes[i];
  }
  return out;
}

function encodeBase58(data: Uint8Array): string {
  let leadingZeros = 0;
  while (leadingZeros < data.length && data[leadingZeros] === 0) leadingZeros++;
  const digits: number[] = [0];
  for (let i = leadingZeros; i < data.length; i++) {
    let carry = data[i];
    for (let j = 0; j < digits.length; j++) {
      const x = digits[j] * 256 + carry;
      digits[j] = x % 58;
      carry = Math.floor(x / 58);
    }
    while (carry > 0) {
      digits.push(carry % 58);
      carry = Math.floor(carry / 58);
    }
  }
  let result = '1'.repeat(leadingZeros);
  for (let i = digits.length - 1; i >= 0; i--) {
    result += BASE58_ALPHABET[digits[i]];
  }
  return result;
}
