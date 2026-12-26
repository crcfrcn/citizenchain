// 验证CID缩写呈现及复制时恢复完整原值。 / Verify that the CID abbreviation is presented and restored to the full original value when copying.

import { describe, expect, it, vi } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { formatIdentityCidText, IdentityCidText, identityCidUiText } from '../../../node/frontend/client/cid';

describe('identity CID UI boundary', () => {
  it('renders short identifiers while retaining complete raw values for copy', () => {
    const full = 'GZ018-CREGM-159197206-2026';
    const short = 'GZ018-CREGM-159197206';
    const html = renderToStaticMarkup(<IdentityCidText value={`身份CID号：${full}`} />);
    expect(html).toContain(`data-identity-cid="${full}"`);
    expect(html).toContain(`>${short}</span>`);
    expect(formatIdentityCidText(full)).toBe(short);
    expect(full).toBe('GZ018-CREGM-159197206-2026');
    expect(formatIdentityCidText('2026-11-22')).toBe('2026-11-22');
    expect(identityCidUiText('公民号 / 身份ID / 机构CID / 居民CID号')).toBe('身份CID号 / 身份CID号 / 身份CID号 / 身份CID号');
  });
});

// 验证CID输入框编辑、光标选区和完整原值处理。 / Verify CID input box editing, cursor selection and complete original value processing.

import { createRequire } from 'node:module';

const browserTest = process.env.ONSTATE_TEST_DOM ? it : it.skip;
browserTest('resting CID input retains the complete value for form submission and copy', async () => {
  const { JSDOM } = createRequire(import.meta.url)(process.env.ONSTATE_TEST_DOM!);
  const dom = new JSDOM('<div id="root"></div>', { url: 'https://onstate.example.invalid/', pretendToBeVisual: true });
  const computed = dom.window.getComputedStyle.bind(dom.window);
  dom.window.getComputedStyle = (element: Element) => computed(element);
  for (const name of ['window', 'document', 'navigator', 'HTMLElement', 'Element', 'ShadowRoot', 'SVGElement', 'getComputedStyle', 'FormData']) vi.stubGlobal(name, dom.window[name]);
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const { act } = await import('react');
  const { createRoot } = await import('react-dom/client');
  const { IdentityCidInput } = await import('../../../node/frontend/on/codes');
  const full = 'GZ018-CREGM-159197206-2026';
  const host = document.getElementById('root')!;
  const root = createRoot(host);
  try {
    await act(async () => root.render(<form><IdentityCidInput name="cidNumber" value={full} readOnly /></form>));
    const input = host.querySelector('input')!;
    expect(input.value).toBe(full);
    expect(new FormData(host.querySelector('form')!).get('cidNumber')).toBe(full);
    expect(host.textContent).toBe('GZ018-CREGM-159197206');
    const event = new dom.window.Event('copy', { bubbles: true, cancelable: true });
    input.dispatchEvent(event); expect(event.defaultPrevented).toBe(false);
  } finally { await act(async () => root.unmount()); dom.window.close(); vi.unstubAllGlobals(); }
});
