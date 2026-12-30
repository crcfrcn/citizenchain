// 验证长短年份完整显示，以及普通复制不被拦截。
import { afterEach, expect, it } from 'vitest';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { IdentityCidText, identityCidUiText } from '../client/cid';

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

const full = 'GZ018-CREGM-159197206-2026';
const extended = 'CN001-CTZN4-123456789-4294967295';
let root: Root | undefined;
let host: HTMLDivElement | undefined;
afterEach(() => {
  if (root) act(() => root!.unmount());
  root = undefined;
  host?.remove();
  host = undefined;
  window.getSelection()?.removeAllRanges();
});

function mount(value: string, systemText = false) {
  host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  act(() => root!.render(<IdentityCidText value={value} systemText={systemText} />));
  return host;
}

it('完整显示四位和十位年份，只统一系统标签', () => {
  const raw = `公民CID号：${extended}；机构CID号：${full}`;
  expect(identityCidUiText(raw)).toBe(`身份CID号：${extended}；身份CID号：${full}`);
  const element = mount(raw, true);
  expect(element.textContent).toBe(identityCidUiText(raw));
  expect([...element.querySelectorAll('span')].map(span => span.textContent)).toEqual([extended, full]);
});

it('保留原始业务文字和同一前缀的两个完整 CID', () => {
  const later = full.replace('2026', '2036');
  const raw = `目标：${full}；原号：${later}；日期：2026-11-22；地址：0x1234`;
  expect(mount(raw).textContent).toBe(raw);
});

it('普通复制使用选中的可见文字，无需补回年份', () => {
  const element = mount(full);
  const range = document.createRange();
  range.selectNodeContents(element);
  const selection = window.getSelection()!;
  selection.addRange(range);
  const copied = new Event('copy', { bubbles: true, cancelable: true });
  element.dispatchEvent(copied);
  expect(selection.toString()).toBe(full);
  expect(copied.defaultPrevented).toBe(false);
});
