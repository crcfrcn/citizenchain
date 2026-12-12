import { describe, expect, it, vi } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { PersonalWorkspace } from './workspace';

vi.mock('@gmb/onchina-platform/workspace/modules', () => ({
  moduleView: () => () => <div>共享公民付</div>,
}));

describe('个人工作台', () => {
  it('显示个人资料和共享公民付入口', () => {
    const html = renderToStaticMarkup(<PersonalWorkspace auth={{
      cid: 'CN-PERSON', wallet: '0x01', mainWallet: '0x02', genesisHash: '0x03',
      accessToken: 'session',
    }} />);
    expect(html).toContain('个人信息');
    expect(html).toContain('主钱包收款账户');
    expect(html).toContain('公民付');
    expect(html).toContain('0x02');
  });
});
