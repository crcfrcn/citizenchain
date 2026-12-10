// 从支持的地址二维码解析收款账户并报告准确码型。 / Analyze the collection account from the supported address QR code and report the accurate code type.

import { accountIdToCc58 } from "./cc58";
import { parseQrEnvelope, QrParseError, type AccountIdCodeBody } from "./citizenQr";


export type AddressScanResult = {
  cc58Address: string;
};

export function parseAddressQr(raw: string): AddressScanResult {
  const trimmed = raw.trim();
  let env;
  try {
    env = parseQrEnvelope(trimmed);
  } catch (error) {
    const message = error instanceof QrParseError ? error.message : String(error);
    throw new Error(`二维码解析失败: ${message}`);
  }

  if (env.kind === 'account_id_code') {
    const body = env.body as AccountIdCodeBody;
    return { cc58Address: accountIdToCc58(body.account_id) };
  }
  throw new Error('请扫描账户码');
}
