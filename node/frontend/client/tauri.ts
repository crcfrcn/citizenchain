// 导出原生IPC调用并规范有界用户错误文本。 / Export native IPC calls and standardize bounded user error text.

import { invoke } from '@tauri-apps/api/core';

const ERROR_MAX_LENGTH = 500;

export { invoke };

/** 提取错误消息并截断，防止超长或异常内容影响 UI。 / Extract and truncate error messages to prevent over-long or abnormal content from affecting the UI. */
export function sanitizeError(e: unknown): string {
  const raw = e instanceof Error ? e.message : String(e);
  return raw.length > ERROR_MAX_LENGTH
    ? `${raw.slice(0, ERROR_MAX_LENGTH)}...`
    : raw;
}
