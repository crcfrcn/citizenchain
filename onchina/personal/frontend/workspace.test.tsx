import { describe, expect, it, vi } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { PersonalWorkspace } from './workspace';

vi.mock('@gmb/onchina-platform/workspace/modules', () => ({
  moduleView: () => ({ personalView }: { personalView: string }) =>
    <div data-view={personalView}>收款记录内容</div>,
}));


describe('个人工作台', () => {
  it('沿用机构横向导航，首页直接显示收款记录', () => {
    const wallet = '0x' + '11'.repeat(32);
    const mainWallet = '0x' + '22'.repeat(32);
    const html = renderToStaticMarkup(<PersonalWorkspace auth={{
      cid: 'CN-PERSON', wallet, mainWallet, genesisHash: '0x03', accessToken: 'session',
    }} />);
    expect([...html.matchAll(/role="tab"[^>]*>([^<]+)<\/button>/g)].map(tab => tab[1]))
      .toEqual(['首页', '公民付', '收款项目']);
    expect(html.match(/aria-selected="true"[^>]*>首页/)).toBeTruthy();
    expect(html).toContain('linear-gradient(135deg, #0d9488, #0f766e)');
    expect(html).toContain('data-view="receipts"');
    for (const removed of ['个人 CID', '登录钱包', '绑定主账户', mainWallet]) {
      expect(html).not.toContain(removed);
    }
  });
});
