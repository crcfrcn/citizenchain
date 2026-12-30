// 完整显示身份 CID，普通复制直接使用可见原值。
import { Fragment } from 'react';

export const IDENTITY_CID_LABEL = '身份CID号';
const cidPattern = () => /(?<![A-Za-z0-9-])[A-Z0-9]{5}-[A-Z0-9]{5}-[0-9]{9}-[0-9]{4,10}(?![A-Za-z0-9-])/g;

/** 只统一系统标签，号码和用户内容沿用原值。 */
export function identityCidUiText(value: string): string {
  return value.replace(
    /机构身份CID号|身份\s*ID|(?:公民|居民|机构|身份)\s*CID(?:\s*(?:编号|号码|号))?|公民号|(?:身份\s*)?CID\s*(?:编号|号码|号)|\bCID(?![A-Za-z0-9_])/g,
    IDENTITY_CID_LABEL,
  );
}

/** 原号完整呈现，窄列允许折行。 */
export function IdentityCidText({ value, systemText = false }: { value: string | number | null | undefined; systemText?: boolean }) {
  const original = value == null ? '' : String(value);
  const raw = systemText ? identityCidUiText(original) : original;
  const parts = [];
  let start = 0;
  for (const match of raw.matchAll(cidPattern())) {
    const index = match.index!;
    parts.push(<Fragment key={`text-${index}`}>{raw.slice(start, index)}</Fragment>);
    parts.push(<span key={`cid-${index}`} data-identity-cid={match[0]} style={{ whiteSpace: 'normal', overflowWrap: 'anywhere' }}>{match[0]}</span>);
    start = index + match[0].length;
  }
  parts.push(<Fragment key="tail">{raw.slice(start)}</Fragment>);
  return <>{parts}</>;
}
