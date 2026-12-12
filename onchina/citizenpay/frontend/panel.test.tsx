import { expect, it } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { CitizenPayPanel } from './panel';

it('等待服务端校验主体后再展示收款操作', () => {
  const html = renderToStaticMarkup(<CitizenPayPanel accessToken="recipient-session" />);
  expect(html).not.toContain('创建收款项目');
  expect(html).not.toContain('终止此合约');
});
