import { expect, it, vi } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import * as signing from '@citizenchain/onstate-platform/qr/useChainSign';
import * as security from '@citizenchain/onstate-platform/authentication/security';
import { encodeCc58 } from '@citizenchain/onstate-platform/codes/cc58';
import { DirectoryCard } from '@citizenchain/onstate-platform/controls/cardStyles';
import { CitizenPayPanel, type MerchantRequest } from '../frontend/panel';
import { Receipts } from '../frontend/receipts';


function accountQr(genesisHash: string, cid: string, account: string, subject: 0 | 1) {
  return JSON.stringify({ p: 'QR_V1', k: 8, b: { g: genesisHash, c: cid, n: account, s: subject } });
}

it('等待服务端校验主体后再展示收款操作', () => {
  const html = renderToStaticMarkup(<CitizenPayPanel accessToken="recipient-session" />);
  expect(html).not.toContain('查看收款码');
});

it('本机构普通成员可查看收款码及到账记录', async () => {
  const cid = 'LN001-NRC0G-944805165-2026';
  const account = '0x' + '32'.repeat(32);
  const anchor = { genesisHash: '0x' + '11'.repeat(32), blockHash: 'fixture-block', blockHeight: 1 };
  const reads: Record<string, unknown> = {
    '/api/onstate/citizenpay/context': { kind: 'institution', cid, account, compatible: true, qr: accountQr(anchor.genesisHash, cid, account, 0), anchor },
    '/api/onstate/citizenpay/receipts': { items: [{ paymentId: '0x' + 'ef'.repeat(32), source: 'settlement', eventIndex: 9,
      payer: '0x' + '77'.repeat(32), recipient: account,
      amount: '101', status: 'paid' }], state: 'ready', cursor: null, anchor },
  };
  const fetcher = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const path = new URL(String(input), 'https://onstate.example').pathname;
    expect(init?.method ?? 'GET').toBe('GET');
    if (!(path in reads)) throw new Error('未预期的请求 ' + path);
    return new Response(JSON.stringify({ code: 0, data: reads[path] }));
  });
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('matchMedia', () => ({ matches: false, addListener() {}, removeListener() {},
    addEventListener() {}, removeEventListener() {} }));
  vi.stubGlobal('fetch', fetcher);
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const open = async (name: string) => await act(async () => {
    [...element.querySelectorAll<HTMLElement>('[role="tab"]')].find(tab => tab.textContent === name)!.click();
  });
  try {
    await act(async () => root.render(<CitizenPayPanel accessToken="institution-member"
      institutionAuth={{ institutionCidNumber: cid, roleCodes: [] } as never} />));
    expect(element.querySelector('button[aria-label="公民付收款码"]')).not.toBeNull();
    expect(element.textContent).not.toContain('查看收款码');
    expect(element.querySelector('button[aria-label="转账"]')?.textContent).toBe('转账');
    await open('到账记录');
    expect(element.textContent).toContain('101 分');
    expect(element.textContent).toContain('结算到账');
    expect(element.textContent).toContain(encodeCc58('0x' + '77'.repeat(32)));
    await act(async () => [...element.querySelectorAll('button')].find(b => b.getAttribute('aria-label') === '转账')!.click());
    expect(document.body.textContent).not.toContain('签名发起出款');
    expect(document.body.textContent).not.toContain('签署出款');
    await act(async () => root.render(<CitizenPayPanel key="framed" accessToken="institution-member"
      institutionAuth={{ institutionCidNumber: cid, roleCodes: [] } as never} frame={DirectoryCard} />));
    const frame = element.querySelector('.onstate-directory-card')!;
    expect(element.querySelectorAll('.onstate-directory-card')).toHaveLength(1);
    expect(frame.querySelector('.ant-card-head-title')?.textContent).toBe('公民付');
    const transfer = frame.querySelector<HTMLButtonElement>('.ant-card-extra button[aria-label="转账"]')!;
    expect(transfer.classList.contains('ant-btn-primary')).toBe(true);
    expect(transfer.querySelector('.anticon-plus')).not.toBeNull();
    expect(frame.querySelector('.ant-card-extra input[aria-label="查询收款记录"]')).not.toBeNull();
    const body = frame.querySelector<HTMLElement>('.ant-card-body')!;
    expect([body.style.paddingLeft, body.style.paddingRight, body.style.paddingBottom]).toEqual(['24px', '24px', '24px']);
    expect(body.querySelector('button[aria-label="公民付收款码"]')).not.toBeNull();
    expect(body.textContent).toContain('101 分');
    await act(async () => transfer.click());
    expect(document.body.textContent).toContain('机构公民付出款');
    expect(document.body.textContent).not.toContain('签名发起出款');
  } finally {
    await act(async () => root.unmount());
    element.remove();
    vi.unstubAllGlobals();
  }
});

it('到账翻页固定最终块，刷新回到新首页且不重复显示旧页', async () => {
  const requests: URLSearchParams[] = [];
  const anchor = { genesisHash: '0x' + '11'.repeat(32), blockHash: '0x' + '22'.repeat(32), blockHeight: 30 };
  const cursor = '29:0x' + '33'.repeat(32);
  const call: MerchantRequest = async <T,>(path: string) => {
    const query = new URL(path, 'https://onstate.example/').searchParams;
    requests.push(query);
    if (requests.length === 4) throw new Error('最终块锚点不一致');
    const page = query.has('cursor') ? 2 : requests.length === 1 ? 1 : 3;
    return {
      items: [{ paymentId: '0x' + String(page).repeat(64), payer: '0x' + '44'.repeat(32),
        recipient: '0x' + '55'.repeat(32), source: 'settlement', eventIndex: page,
        amount: String(page * 101), status: 'paid' }],
      state: 'ready', cursor: page === 1 ? cursor : null, anchor,
    } as T;
  };
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('matchMedia', () => ({ matches: false, addListener() {}, removeListener() {},
    addEventListener() {}, removeEventListener() {} }));
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const click = (label: string) => act(async () => {
    [...element.querySelectorAll('button')].find(b => b.textContent?.replace(/\s/g, '') === label)!.click();
  });
  try {
    await act(async () => root.render(<Receipts call={call} />));
    expect(element.textContent).toContain('101 分');
    await click('下一页');
    expect(requests[1]?.get('blockHeight')).toBe('30');
    expect(requests[1]?.get('blockHash')).toBe(anchor.blockHash);
    expect(requests[1]?.get('cursor')).toBe(cursor);
    expect(element.textContent).toContain('202 分');
    expect(element.textContent).not.toContain('101 分');
    await click('刷新');
    expect(requests).toHaveLength(3);
    expect(requests[2]?.has('cursor')).toBe(false);
    expect(requests[2]?.has('blockHash')).toBe(false);
    expect(element.textContent).toContain('303 分');
    expect(element.textContent).not.toContain('202 分');
    await click('刷新');
    expect(element.textContent).toContain('最终块锚点不一致');
    expect(element.textContent).not.toContain('303 分');
    expect(element.querySelectorAll('tr[data-row-key]')).toHaveLength(0);
  } finally {
    await act(async () => root.unmount());
    element.remove();
    vi.unstubAllGlobals();
  }
});

it('个人绑定钱包变化后仍查询已提交出款的原哈希', async () => {
  const account = '0x' + '22'.repeat(32);
  const genesisHash = '0x' + '11'.repeat(32);
  const txHash = '0x' + 'aa'.repeat(32);
  const from = { height: 18, hash: '0x' + 'bb'.repeat(32) };
  const lookup = { txHash, from, payoutId: '0x' + 'dd'.repeat(32) };
  const attempt = { ...lookup, recipient: '0x' + '77'.repeat(32), amount: '500', maxFee: '10' };
  const cursor = { height: 21, hash: '0x' + '33'.repeat(32) };
  const valid = { status: 'finalized', txHash, payoutId: attempt.payoutId, recipient: attempt.recipient,
    amount: attempt.amount, fee: '10', blockNumber: 24 };
  const conflicts = [
    { payoutId: '0x' + 'ee'.repeat(32) }, { txHash: '0x' + '55'.repeat(32) },
    { recipient: account }, { amount: '501' }, { fee: '11' }, { fee: '-1' }, { blockNumber: 18 },
  ];
  const key = `citizenpay:payout:${genesisHash}:${account}`;
  localStorage.setItem(key, JSON.stringify(attempt));
  const cid = 'CN220-CTZN2-198805200-2026';
  const result = {
    kind: 'personal', account, cid,
    mainWallet: '0x' + '33'.repeat(32),
    backupWallets: ['0x' + '44'.repeat(32), '0x' + '55'.repeat(32)],
    anchor: { genesisHash, blockHash: from.hash, blockHeight: 29 },
    qr: accountQr(genesisHash, cid, account, 1), compatible: false,
  };
  const fetcher = vi.fn(async (path: RequestInfo | URL, init?: RequestInit) => {
    if (String(path).endsWith('context?view=account')) {
      return new Response(JSON.stringify({code: 0, data: result}));
    }
    expect(String(path)).toBe('/api/onstate/citizenpay/payout/status');
    const n = fetcher.mock.calls.length;
    expect(JSON.parse(String(init?.body))).toEqual(n === 3 ? { ...lookup, cursor } : lookup);
    const data = n === 2 ? {status: 'pending', cursor} : n === 3 ? {status: 'pending'}
      : { ...valid, ...conflicts[n - 4] };
    return new Response(JSON.stringify({code: 0, data}));
  });
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('fetch', fetcher);
  vi.stubGlobal('matchMedia', () => ({
    matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {},
  }));
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  function button(label: string) {
    return [...document.querySelectorAll('button')].find(item => item.textContent === label)!;
  }
  try {
    await act(async () => root.render(<CitizenPayPanel accessToken="current-wallet" personalView="account" />));
    await act(async () => button('转账').click());
    await act(async () => button('查询原交易').click());
    expect(JSON.parse(localStorage.getItem(key)!)).toEqual({ ...attempt, cursor });
    await act(async () => button('查询原交易').click());
    expect(JSON.parse(localStorage.getItem(key)!)).toEqual(attempt);
    expect(document.body.textContent).toContain('等待原交易最终确认');
    for (let i = 0; i < conflicts.length; i++) {
      await act(async () => button('查询原交易').click());
      expect(document.body.textContent).toContain('原交易与出款回执不一致');
      expect(document.body.textContent).not.toContain('发起新出款');
      expect(JSON.parse(localStorage.getItem(key)!)).toEqual(attempt);
    }
    await act(async () => button('查询原交易').click());
    expect(document.body.textContent).toContain('已最终确认');
    expect(document.body.textContent).toContain('到账本金 5.00 元');
    expect(document.body.textContent).toContain(txHash);
    expect(fetcher.mock.calls).toHaveLength(conflicts.length + 4);
    // 记录无法解析时不能退回新出款页，也不能删除其他钱包留下的原交易。
    localStorage.setItem(key, '{');
    await act(async () => root.render(<CitizenPayPanel key="reopen" accessToken="current-wallet" personalView="account" />));
    expect(element.textContent).toContain('无法核对本机出款记录');
    expect(element.textContent).not.toContain('公民付出款');
    expect(localStorage.getItem(key)).toBe('{');
  } finally {
    await act(async () => root.unmount());
    element.remove();
    localStorage.removeItem(key);
    vi.unstubAllGlobals();
  }
});

it.each(['propose', 'sign'])('机构出款 %s 按原哈希找回请求编号，并用同一编号读取签名进度和回执', async (op) => {
  const cid = 'LN001-NRC0G-944805165-2026';
  const account = '0x' + '22'.repeat(32);
  const signer = '0x' + '44'.repeat(32);
  const personCid = 'CN220-CTZN2-198805200-2026';
  const from = { height: 18, hash: '0x' + 'bb'.repeat(32) };
  const genesisHash = '0x' + '11'.repeat(32);
  const txHash = '0x' + 'aa'.repeat(32);
  const proposalId = '340282366920938463463374607431768211455';
  const key = `citizenpay:orgout:${genesisHash}:${cid}:${personCid}`;
  localStorage.setItem(key, JSON.stringify({txHash, from, op, proposalId: op === 'sign' ? proposalId : undefined}));
  let confirmed = false;
  const fetched = vi.fn(async (url: RequestInfo | URL, init?: RequestInit) => {
    const {pathname} = new URL(String(url), 'https://onstate.example');
    const data = pathname.endsWith('/context') ? {
      kind: 'institution', account, cid, qr: accountQr(genesisHash, cid, account, 0), compatible: false,
      anchor: {genesisHash, blockHash: from.hash, blockHeight: from.height},
    } : pathname.endsWith('/orgout/status') ? {
      status: 'finalized', proposalId: confirmed ? proposalId : op === 'sign' ? '8' : undefined,
    } : pathname.endsWith('/orgout/proposal') ? {
      proposalId, state: 3, signed: 2, required: 2, endBlock: 50, canSign: false,
      source: account, recipient: signer, amount: '1000', maxFee: '10',
      validUntilMs: Date.now() + 10000, receipt: {amount: '1000', fee: '10', blockNumber: 29},
    } : [];
    if (pathname.endsWith('/orgout/status')) expect(JSON.parse(String(init?.body))).toEqual({txHash, from});
    if (pathname.endsWith('/orgout/proposal')) expect(JSON.parse(String(init?.body))).toEqual({proposalId});
    return new Response(JSON.stringify({code: 0, data}));
  });
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('fetch', fetched);
  vi.stubGlobal('matchMedia', () => ({
    matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {},
  }));
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const click = (label: string) => act(async () => {
    [...document.querySelectorAll('button')].find(button => button.textContent === label)!.click();
  });
  try {
    await act(async () => root.render(<CitizenPayPanel accessToken="institution-member"
      institutionAuth={{ institutionCidNumber: cid, accountId: signer, personCid, roleCodes: ['ACCOUNT_ADMINISTRATOR'] } as never} />));
    await click('转账');
    await click('查询原交易');
    expect(document.body.textContent).toContain('原交易与出款请求编号尚未核对');
    expect(JSON.parse(localStorage.getItem(key)!).txHash).toBe(txHash);
    expect(document.body.textContent).not.toContain('签名发起出款');
    confirmed = true;
    await click('查询原交易');
    expect(document.body.textContent).toContain('已执行');
    expect(document.body.textContent).not.toContain('签署出款');
    expect(document.body.textContent).toContain('到账 10.00 元');
    expect(document.querySelector<HTMLInputElement>('[aria-label="出款请求编号"]')?.value).toBe(proposalId);
    expect(localStorage.getItem(key)).toBeNull();
    expect(fetched.mock.calls.some(([url]) => String(url).includes('/payout/prepare'))).toBe(false);
  } finally {
    await act(async () => root.unmount());
    localStorage.removeItem(key);
    element.remove();
    vi.unstubAllGlobals();
  }
});

it('机构末签余额不足不签名，存储失败不广播，广播失联只查原交易', async () => {
  const cid = 'LN001-NRC0G-944805165-2026';
  const personCid = 'CN220-CTZN2-198805200-2026';
  const signer = '0x' + '44'.repeat(32);
  const account = '0x' + '22'.repeat(32);
  const txHash = '0x' + 'aa'.repeat(32);
  const anchor = {genesisHash: '0x' + '11'.repeat(32), blockHash: '0x' + 'bb'.repeat(32), blockHeight: 18};
  const key = `citizenpay:orgout:${anchor.genesisHash}:${cid}:${personCid}`;
  const signChain = vi.fn(async () => ({accountId: signer, signature: 'fixture'}));
  vi.spyOn(signing, 'useChainSign').mockReturnValue({signChain, chainSignModal: null});
  vi.spyOn(security, 'passkeySubmitHeaders').mockResolvedValue({});
  let enough = false;
  let broadcasts = 0;
  let storedAtBroadcast: string | null = null;
  let checks = 0;
  const ok = (data: unknown) => new Response(JSON.stringify({code: 0, data}));
  vi.stubGlobal('fetch', async (input: RequestInfo | URL, init?: RequestInit) => {
    const path = new URL(String(input), 'https://onstate.example').pathname;
    if (path.endsWith('/context')) return ok({kind: 'institution', account, cid, anchor,
      qr: accountQr(anchor.genesisHash, cid, account, 0), compatible: true});
    if (path.endsWith('/proposal')) return ok({proposalId: '7', state: 0, signed: 2, required: 3,
      source: account, recipient: signer, amount: '1000', maxFee: '10',
      validUntilMs: Date.now() + 300000, canSign: true, receipt: null});
    if (path.endsWith('/prepare')) {
      if (!enough) return new Response(JSON.stringify({code: 1001, message: '公民付余额不足以支付本金和执行费'}), {status: 400});
      return ok({requestId: 'fixture', signRequest: 'fixture', submitter: signer, nonce: 1, call: 'fixture', signingHash: 'fixture'});
    }
    if (path.endsWith('/pack')) return ok({txHash, anchor});
    if (path.endsWith('/submit')) {
      broadcasts++;
      storedAtBroadcast = localStorage.getItem(key);
      throw new Error('模拟广播失联');
    }
    if (path.endsWith('/status')) {
      expect(JSON.parse(String(init?.body)).txHash).toBe(txHash);
      checks++;
      return ok({status: 'pending'});
    }
    throw new Error(path);
  });
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('matchMedia', () => ({ matches: false, addListener() {}, removeListener() {},
    addEventListener() {}, removeEventListener() {} }));
  const host = document.createElement('div');
  document.body.append(host);
  const root = createRoot(host);
  const click = (label: string) => act(async () => {
    [...document.querySelectorAll('button')].find(b => b.textContent === label)!.click();
  });
  try {
    await act(async () => root.render(<CitizenPayPanel accessToken="member"
      institutionAuth={{institutionCidNumber: cid, personCid, accountId: signer, roleCodes: ['ACCOUNT_ADMINISTRATOR']} as never} />));
    await click('转账');
    const field = document.querySelector<HTMLInputElement>('[aria-label="出款请求编号"]')!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, '7');
      field.dispatchEvent(new Event('input', {bubbles: true}));
    });
    await click('查询出款');
    await click('签署出款');
    expect(document.body.textContent).toContain('公民付余额不足以支付本金和执行费');
    expect(signChain).not.toHaveBeenCalled();
    enough = true;
    const store = vi.spyOn(Storage.prototype, 'setItem').mockImplementationOnce(() => { throw new Error('存储失败'); });
    await click('签署出款');
    expect(document.body.textContent).toContain('存储失败');
    expect(broadcasts).toBe(0);
    store.mockRestore();
    await click('签署出款');
    expect(JSON.parse(storedAtBroadcast!)).toEqual({txHash, op: 'sign', proposalId: '7',
      from: {height: anchor.blockHeight, hash: anchor.blockHash}});
    await click('查询原交易');
    await click('查询原交易');
    expect(broadcasts).toBe(1);
    expect(checks).toBe(2);
    expect(signChain).toHaveBeenCalledTimes(2);
    expect(localStorage.getItem(key)).toBe(storedAtBroadcast);
  } finally {
    await act(async () => root.unmount());
    localStorage.removeItem(key);
    host.remove();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  }
});
