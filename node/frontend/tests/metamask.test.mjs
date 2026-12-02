// 验证MetaMask接入页HTTPS、固定链配置及钱包权限和失败处理。 / Verify MetaMask access page HTTPS, fixed chain configuration and wallet permissions and failure handling.

import {installHtml,renderInstallHtml} from '../desktop/metamask.mjs';
import {fileURLToPath,pathToFileURL} from 'node:url';
const generator = new URL('../desktop/metamask.mjs', import.meta.url);
const generatorPath = fileURLToPath(generator);
const { default: assert } = await import('node:assert/strict');
  const { readFileSync, readdirSync } = await import('node:fs');
  const { resolve, join } = await import('node:path');
  const { execFileSync } = await import('node:child_process');
  const { default: test } = await import('node:test');
  const { default: vm } = await import('node:vm');
  const html = installHtml;
  const plain = value => JSON.parse(JSON.stringify(value));

  // 执行实际接入页脚本；钱包替身只验证请求合同，不冒充 MetaMask 实机验收。 / Execute the actual access page script; the wallet stand-in only verifies the request contract and does not pretend to be MetaMask for real machine acceptance.
  const page = ({ href = 'https://localhost:9443/', provider, request, pageHtml = html } = {}) => {
    const elements = Object.fromEntries(['rpc', 'add-network', 'status'].map(id => [id, {
      value: id === 'rpc' ? pageHtml.match(/id="rpc"[^>]*value="([^"]+)"/)[1] : '',
      textContent: '', disabled: false, handlers: {},
      addEventListener(name, callback) { this.handlers[name] = callback; },
    }]));
    const calls = [], events = [], listeners = {};
    const fakeProvider = provider === undefined ? {
      isMetaMask: true,
      async request(input) {
        calls.push(plain(input));
        return request ? request(input) : input.method === 'eth_chainId' ? '0x7eb' : null;
      },
    } : provider;
    // 保留可变的注入对象，覆盖钱包缺失及页面加载后的真实注入时序。 / Keep the variable injection object and overwrite the real injection timing after the missing wallet and the page is loaded.
    const window = {
      ethereum: fakeProvider,
      addEventListener(name, callback) { listeners[name] = callback; },
      dispatchEvent(event) { events.push(event.type); },
    };
    vm.runInNewContext(pageHtml.match(/<script>([\s\S]*?)<\/script>/)[1], {
      document: { getElementById: id => elements[id] },
      window,
      location: new URL(href), URL, Event: class { constructor(type) { this.type = type; } },
    }, { timeout: 1000 });
    return { elements, calls, events, listeners, window, click: () => elements['add-network'].handlers.click() };
  };

  test('页面只有一个添加并切换按钮，展示费率、最低费与估算边界', () => {
    assert.equal((html.match(/<button\b/g) ?? []).length, 1);
    assert.match(html, /转账费率：0\.1%/);
    assert.match(html, /最低手续费：0\.10 GMB/);
    assert.match(html, /按分四舍五入/);
    assert.match(html, /网络费估算可能包含缓冲/);
    assert.match(html, /src="\/icons\/gmb\.png"/);
    assert.doesNotMatch(html, /\/crates\/icons\//);
    assert.doesNotMatch(html, /wallet_requestSnaps|snap\.manifest|npm:|安装公民链费用|支持 Snaps/);
    assert.match(html, /connect-src 'none'/);
    assert.match(html, /role="status" aria-live="polite"/);
  });

  test('页面加载仅发现钱包，默认公共 HTTPS RPC，不请求账户或网络权限', () => {
    const p = page();
    assert.deepEqual(p.calls, []);
    assert.deepEqual(p.events, ['eip6963:requestProvider']);
    assert.equal(p.elements.rpc.value, 'https://nrcrpc.crcfrcn.com/');
    assert.match(html, /id="rpc"[^>]*readonly/);
  });

  test('仅 window.ethereum 注入时按顺序添加、切换并回读链号，名称与币种精度准确', async () => {
    const p = page(); await p.click();
    assert.deepEqual(p.calls, [
      { method: 'wallet_addEthereumChain', params: [{ chainId: '0x7eb', chainName: '公民链',
        nativeCurrency: { name: '公民币', symbol: 'GMB', decimals: 18 }, rpcUrls: ['https://nrcrpc.crcfrcn.com/'] }] },
      { method: 'wallet_switchEthereumChain', params: [{ chainId: '0x7eb' }] },
      { method: 'eth_chainId' },
    ]);
    assert.match(p.elements.status.textContent, /^已切换到公民链/);
    assert.equal(p.elements['add-network'].disabled, false);
  });

  test('固定 HTTPS RPC 规范化去除周围空格', async () => {
    const p = page(); p.elements.rpc.value = ' https://nrcrpc.crcfrcn.com '; await p.click();
    assert.deepEqual(p.calls[0].params[0].rpcUrls, ['https://nrcrpc.crcfrcn.com/']);
  });

  test('旧域名、其他域名、非根路径、端口及异常地址在请求钱包之前拒绝', async () => {
    for (const value of ['', 'invalid', 'https://rpc.crcfrcn.com/', 'https://other.example/',
      'https://nrcrpc.crcfrcn.com/api', 'https://nrcrpc.crcfrcn.com:8443/',
      'http://nrcrpc.crcfrcn.com/', 'wss://nrcrpc.crcfrcn.com/',
      'https://user:password@nrcrpc.crcfrcn.com', 'https://nrcrpc.crcfrcn.com/?key=token', 'https://nrcrpc.crcfrcn.com/#fragment']) {
      const p = page(); p.elements.rpc.value = value; await p.click();
      assert.deepEqual(p.calls, []);
      assert.match(p.elements.status.textContent, /HTTPS/);
      assert.doesNotMatch(p.elements.status.textContent, /password|token/);
      assert.equal(p.elements['add-network'].disabled, false);
    }
  });

  test('页面自身必须 HTTPS，文件与明文页面不请求钱包', async () => {
    for (const href of ['http://localhost:9443/install.html', 'file:///install.html']) {
      const p = page({ href }); await p.click(); assert.deepEqual(p.calls, []);
      assert.equal(p.elements.status.textContent, '请通过 HTTPS 打开本页面。');
    }
  });

  test('钱包缺失、非 MetaMask 或 request 无效时给出两端引导且不请求权限', async () => {
    for (const provider of [null, {}, { isMetaMask: false, request() { throw Error('不得选择其他钱包'); } },
      { isMetaMask: true, request: null }]) {
      const p = page({ provider }); await p.click();
      assert.deepEqual(p.calls, []);
      assert.equal(p.elements.status.textContent, '未发现 MetaMask。电脑请使用已安装 MetaMask 扩展的浏览器；手机请在 MetaMask App 的内置浏览器中打开本页面。');
      assert.equal(p.elements['add-network'].disabled, false);
    }
  });

  test('优先使用 EIP-6963 的 MetaMask，忽略其他钱包及异常公告', async () => {
    const p = page({ provider: { isMetaMask: true, request() { throw Error('不得使用回退提供者'); } } });
    p.listeners['eip6963:announceProvider']({});
    p.listeners['eip6963:announceProvider']({ detail: { info: { rdns: 'other.wallet' }, provider: { request() { throw Error('不得选择其他钱包'); } } } });
    p.listeners['eip6963:announceProvider']({ detail: { info: { rdns: 'io.metamask' }, provider: {} } });
    const calls = [];
    p.listeners['eip6963:announceProvider']({ detail: { info: { rdns: 'io.metamask' }, provider: {
      async request(input) { calls.push(input.method); return input.method === 'eth_chainId' ? '0x7eb' : null; },
    } } });
    await p.click();
    assert.deepEqual(calls, ['wallet_addEthereumChain', 'wallet_switchEthereumChain', 'eth_chainId']);
    assert.match(p.elements.status.textContent, /^已切换/);
  });

  test('仅 EIP-6963 公告且没有 window.ethereum 时完成同一添加合同', async () => {
    const p = page(), provider = p.window.ethereum;
    delete p.window.ethereum;
    p.listeners['eip6963:announceProvider']({ detail: { info: { rdns: 'io.metamask' }, provider } });
    assert.deepEqual(p.calls, []);
    await p.click();
    assert.deepEqual(p.calls, [
      { method: 'wallet_addEthereumChain', params: [{ chainId: '0x7eb', chainName: '公民链',
        nativeCurrency: { name: '公民币', symbol: 'GMB', decimals: 18 }, rpcUrls: ['https://nrcrpc.crcfrcn.com/'] }] },
      { method: 'wallet_switchEthereumChain', params: [{ chainId: '0x7eb' }] },
      { method: 'eth_chainId' },
    ]);
    assert.match(p.elements.status.textContent, /^已切换到公民链/);
  });

  test('window.ethereum 延迟注入后可重试，首次缺失不产生钱包请求', async () => {
    const p = page(), provider = p.window.ethereum;
    delete p.window.ethereum;
    await p.click();
    assert.deepEqual(p.calls, []);
    assert.match(p.elements.status.textContent, /未发现 MetaMask/);
    assert.equal(p.elements['add-network'].disabled, false);
    p.window.ethereum = provider;
    assert.deepEqual(p.calls, []);
    await p.click();
    assert.deepEqual(p.calls.map(call => call.method), ['wallet_addEthereumChain', 'wallet_switchEthereumChain', 'eth_chainId']);
    assert.match(p.elements.status.textContent, /^已切换到公民链/);
  });

  test('EIP-6963 延迟公告后可重试，公告本身不请求网络或账户权限', async () => {
    const p = page(), provider = p.window.ethereum;
    delete p.window.ethereum;
    await p.click();
    assert.deepEqual(p.calls, []);
    assert.match(p.elements.status.textContent, /未发现 MetaMask/);
    p.listeners['eip6963:announceProvider']({ detail: { info: { rdns: 'io.metamask' }, provider } });
    assert.deepEqual(p.calls, []);
    await p.click();
    assert.deepEqual(p.calls.map(call => call.method), ['wallet_addEthereumChain', 'wallet_switchEthereumChain', 'eth_chainId']);
    assert.match(p.elements.status.textContent, /^已切换到公民链/);
  });

  test('仅 EIP-6963 钱包取消添加或切换后保留真实状态并允许重试', async () => {
    for (const cancelledMethod of ['wallet_addEthereumChain', 'wallet_switchEthereumChain']) {
      let cancelled = false;
      const p = page({ request(input) {
        if (!cancelled && input.method === cancelledMethod) { cancelled = true; throw { code: 4001 }; }
        return input.method === 'eth_chainId' ? '0x7eb' : null;
      } }), provider = p.window.ethereum;
      delete p.window.ethereum;
      p.listeners['eip6963:announceProvider']({ detail: { info: { rdns: 'io.metamask' }, provider } });
      await p.click();
      assert.equal(p.elements.status.textContent, cancelledMethod === 'wallet_addEthereumChain'
        ? '你已取消请求。' : '公民链已添加，切换未完成。你已取消请求。');
      assert.deepEqual(p.calls.map(call => call.method), cancelledMethod === 'wallet_addEthereumChain'
        ? ['wallet_addEthereumChain'] : ['wallet_addEthereumChain', 'wallet_switchEthereumChain']);
      assert.equal(p.elements['add-network'].disabled, false);
      const count = p.calls.length;
      await p.click();
      assert.deepEqual(p.calls.slice(count).map(call => call.method), ['wallet_addEthereumChain', 'wallet_switchEthereumChain', 'eth_chainId']);
      assert.match(p.elements.status.textContent, /^已切换到公民链/);
    }
  });

  test('取消添加不请求切换，不回显钱包原始错误', async () => {
    const p = page({ request() { throw { code: 4001, message: 'sensitive-wallet-detail' }; } });
    await p.click(); assert.equal(p.calls.length, 1);
    assert.equal(p.elements.status.textContent, '你已取消请求。');
  });

  test('取消切换明确保留已添加的事实，不虚报成功', async () => {
    const p = page({ request(input) { if (input.method === 'wallet_switchEthereumChain') throw { code: 4001 }; return null; } });
    await p.click(); assert.equal(p.calls.length, 2);
    assert.equal(p.elements.status.textContent, '公民链已添加，切换未完成。你已取消请求。');
  });

  test('添加结果不是 null 时不得继续切换或显示成功', async () => {
    for (const reply of [undefined, {}, true, '0x7eb']) {
      const p = page({ request: () => reply }); await p.click();
      assert.equal(p.calls.length, 1); assert.doesNotMatch(p.elements.status.textContent, /已添加|已切换/);
    }
  });

  test('切换回执异常或实际链号不匹配时不显示切换成功', async () => {
    for (const reply of [undefined, {}, true]) {
      const p = page({ request: input => input.method === 'wallet_switchEthereumChain' ? reply : null });
      await p.click(); assert.equal(p.calls.length, 2);
      assert.match(p.elements.status.textContent, /已添加，切换未完成/);
    }
    for (const chainId of ['0x1', undefined, {}, 2027]) {
      const p = page({ request: input => input.method === 'eth_chainId' ? chainId : null });
      await p.click(); assert.equal(p.calls.length, 3); assert.doesNotMatch(p.elements.status.textContent, /^已切换/);
    }
  });

  test('钱包待处理、不支持与其他失败有固定中文提示且不暴露错误', async () => {
    for (const [code, message] of [[-32002, /已有待确认/], [-32601, /检查 MetaMask 版本/], [-1, /检查 RPC/]]) {
      const p = page({ request() { throw { code, message: 'sensitive-wallet-detail', localMessage: 'sensitive-wallet-detail' }; } });
      await p.click(); assert.match(p.elements.status.textContent, message);
      assert.doesNotMatch(p.elements.status.textContent, /sensitive-wallet-detail/);
      assert.equal(p.elements['add-network'].disabled, false);
    }
  });

  test('已有操作时抑制重复点击，完成后可以再次执行', async () => {
    let release;
    const p = page({ request: input => input.method === 'wallet_addEthereumChain'
      ? new Promise(resolve => { release = resolve; }) : input.method === 'eth_chainId' ? '0x7eb' : null });
    const first = p.click(); assert.equal(p.elements['add-network'].disabled, true);
    await p.click(); assert.equal(p.calls.length, 1); release(null); await first;
    assert.equal(p.elements['add-network'].disabled, false);
    const second = p.click(); assert.equal(p.calls.length, 4); release(null); await second;
    assert.equal(p.calls.length, 6);
  });

  // 文本只展示 Runtime 真源的制度，不在页面维护第二套收费实现。 / The text only shows the system of Runtime true source, and does not maintain the second set of charges on the page.
  test('链号、EVM 精度、固定费率与最低手续费仍与 Runtime 真源一致', () => {
    // 环境变量是原生文件路径；Windows盘符不能直接作为URL的base。 / Environment variables are native file paths; Windows disk characters cannot be directly used as the base of URLs.
    const root = resolve(process.env.CITIZENCHAIN_SOURCE_ROOT || resolve(import.meta.dirname, '../../..'));
    const policy = readFileSync(join(root, 'runtime/primitives/src/fee_policy.rs'), 'utf8');
    const units = readFileSync(join(root, 'runtime/primitives/src/core_const.rs'), 'utf8');
    assert.match(policy, /ONCHAIN_FEE_RATE[^;]*1_000_000/);
    assert.match(policy, /ONCHAIN_MIN_FEE[^;]*10/);
    assert.match(units, /NATIVE_TO_ETH_RATIO == 10_000_000_000_000_000/);
    assert.match(units, /ETHEREUM_CHAIN_ID: u64 = 2027/);
  });

  // 子进程移除测试上下文，准确模拟生产生成入口，避免把测试调度误作页面输出。 / The sub-process removes the test context, accurately simulates the production generation entrance, and avoids mistaking the test scheduling as a page output.
  test('正式生成入口只输出唯一 HTML，不混入测试代码或测试报告', () => {
    const { NODE_TEST_CONTEXT, ...environment } = process.env;
    const generated = execFileSync(process.execPath, [generatorPath], { env: environment, encoding: 'utf8' });
    assert.equal(generated, installHtml);
    assert.doesNotMatch(generated, /TAP version|node:test|inlineTestEntry/);
  });

  test('普通导入与测试上下文中的导入均无输出和测试注册副作用', () => {
    const source = `const page = await import(${JSON.stringify(generator.href)}); if (typeof page.installHtml !== 'string' || !page.installHtml.startsWith('<!doctype html>')) throw Error('页面导出无效'); process.stdout.write('loaded');`;
    const { NODE_TEST_CONTEXT, ...environment } = process.env;
    for (const env of [environment, { ...environment, NODE_TEST_CONTEXT: 'child-v8' }]) {
      const output = execFileSync(process.execPath, ['--input-type=module', '--eval', source], { env, encoding: 'utf8' });
      assert.equal(output, 'loaded');
    }
  });

  // 仅测试入口处理生成视图；三个准确绑定点同时替换，不改正式CLI或钱包业务脚本。 / Only test the entrance to process the generated view; three accurate binding points are replaced at the same time, and the formal CLI or wallet business script is not changed.
  const isolatedOrigin = 'https://metamask-test.crcfrcn.com';
  const isolatePage = (input, origin) => {
    if (origin !== isolatedOrigin) throw Error('隔离入口只允许已确认的测试HTTPS域');
    if (input !== html) throw Error('隔离页面绑定模板漂移');
    const formalOrigin = 'https://nrcrpc.crcfrcn.com';
    const bindings = [
      [`value="${formalOrigin}/" readonly`, `value="${origin}/" readonly`],
      [`url.origin !== '${formalOrigin}'`, `url.origin !== '${origin}'`],
      [`RPC 仅允许固定的 HTTPS 地址 ${formalOrigin}/`, `RPC 仅允许固定的 HTTPS 地址 ${origin}/`],
      ['<h1>公民链</h1>', '<h1>公民链 · 隔离测试链</h1>'],
    ];
    if (typeof input !== 'string' || input.split(formalOrigin).length !== 4) throw Error('隔离页面绑定数量不符');
    let output = input;
    for (const [before, after] of bindings) {
      if (output.split(before).length !== 2) throw Error('隔离页面绑定位置不符');
      output = output.replace(before, after);
    }
    return output;
  };

  test('隔离生成视图沿用同一钱包脚本，展示地址、校验和提示绑定同一测试域', async () => {
    const pageHtml = isolatePage(html, isolatedOrigin), p = page({ href: isolatedOrigin + '/', pageHtml });
    assert.match(pageHtml, /公民链 · 隔离测试链/);
    assert.doesNotMatch(pageHtml, /nrcrpc\.crcfrcn\.com/);
    assert.equal(p.elements.rpc.value, isolatedOrigin + '/');
    await p.click();
    assert.deepEqual(p.calls.map(call => call.method), ['wallet_addEthereumChain', 'wallet_switchEthereumChain', 'eth_chainId']);
    assert.deepEqual(p.calls[0].params[0], { chainId: '0x7eb', chainName: '公民链', nativeCurrency: { name: '公民币', symbol: 'GMB', decimals: 18 }, rpcUrls: [isolatedOrigin + '/'] });
    assert.match(p.elements.status.textContent, /^已切换到公民链/);
  });

  test('正式与隔离页面互相拒绝对方RPC，隔离页面拒绝越界地址', async () => {
    const formal = page(); formal.elements.rpc.value = isolatedOrigin + '/'; await formal.click(); assert.deepEqual(formal.calls, []);
    const pageHtml = isolatePage(html, isolatedOrigin);
    for (const rpc of ['https://nrcrpc.crcfrcn.com/', 'https://other.example/', isolatedOrigin + '/rpc', isolatedOrigin + '/?key=fixture', isolatedOrigin + '/#fragment', 'http://metamask-test.crcfrcn.com/', 'https://metamask-test.crcfrcn.com:8443/']) {
      const p = page({ href: isolatedOrigin + '/', pageHtml }); p.elements.rpc.value = rpc; await p.click();
      assert.deepEqual(p.calls, []); assert.match(p.elements.status.textContent, /HTTPS/);
      assert.equal(p.elements['add-network'].disabled, false);
    }
  });

  test('测试绑定拒绝未经确认的域、缺失标记、重复标记和模板漂移', () => {
    for (const origin of ['https://nrcrpc.crcfrcn.com', isolatedOrigin + '/', 'http://metamask-test.crcfrcn.com', 'https://other.example']) assert.throws(() => isolatePage(html, origin), /只允许/);
    for (const input of [html.replace('value="https://nrcrpc.crcfrcn.com/" readonly', 'value="https://nrcrpc.crcfrcn.com/"'), html + 'https://nrcrpc.crcfrcn.com', html.replace('<h1>公民链</h1>', '<h1>另一个页面</h1>'), html.replace('wallet_addEthereumChain', 'wallet_requestSnaps')]) assert.throws(() => isolatePage(input, isolatedOrigin), /绑定/);
  });

  test('隔离HTML生成入口仅写入调用方持有的本产品测试现场', async () => {
    const output = process.env.CITIZENCHAIN_TEST_PAGE_OUTPUT;
    if (output === undefined) { assert.equal(typeof isolatePage(html, isolatedOrigin), 'string'); return; }
    const { dirname, join } = await import('node:path');
    const { writeFileSync, realpathSync } = await import('node:fs');
    const work = process.env.CITIZENCHAIN_TEST_ROOT;
    const {resolve,relative,isAbsolute,sep}=await import('node:path');
    const base=resolve(import.meta.dirname,'../../../target/test'),rel=relative(base,work||'');
    if(!isAbsolute(work||'')||!rel||rel==='..'||rel.startsWith('..'+sep)||isAbsolute(rel)||realpathSync(work)!==work)throw Error('隔离HTML缺少本轮产品测试现场');
    if (output !== join(work, 'metamask', 'install.html') || realpathSync(generatorPath) !== generatorPath || realpathSync(dirname(output)) !== dirname(output)) throw Error('隔离HTML输出越出本轮产品测试现场');
    writeFileSync(output, isolatePage(html, isolatedOrigin), { flag: 'wx', mode: 0o444 });
    assert.equal(readFileSync(output, 'utf8'), isolatePage(html, isolatedOrigin));
  });

test('国家文件决定接入参数，禁用与损坏配置不能生成页面', () => {
  const config = JSON.parse(readFileSync(new URL('../../../chains/citizenchain-cn.json', import.meta.url), 'utf8'));
  assert.equal(renderInstallHtml(config), html);
  const changed = structuredClone(config);
  changed.id = 'citizenchain-zz';
  Object.assign(changed.properties, {countryCode: 'ZZ', ethereumChainId: 4242, tokenSymbol: 'TEST',
    rpcUrl: 'https://rpc.synthetic.example/', website: 'https://support.synthetic.example/'});
  const alternate = renderInstallHtml(changed);
  assert.match(alternate, /chainId: '0x1092'/);
  assert.match(alternate, /symbol: 'TEST'/);
  assert.doesNotMatch(alternate, /nrcrpc|www\.crcfrcn|GMB/);
  for (const [key, value] of [['enabled', false], ['enabled', null], ['ethereumChainId', 0],
      ['ethereumChainId', Number.MAX_SAFE_INTEGER + 1], ['tokenSymbol', ''], ['evmDecimals', -1],
      ['rpcUrl', 'http://rpc.synthetic.example/'], ['rpcUrl', 'https://user@rpc.synthetic.example/'],
      ['rpcUrl', 'https://rpc.synthetic.example/?key=fixture'], ['website', 'http://support.synthetic.example/']]) {
    const invalid = structuredClone(config);
    invalid.properties[key] = value;
    assert.throws(() => renderInstallHtml(invalid), undefined, key);
  }
});

// 登记公共元数据按固定位置和顺序交付，未部署国家只保留明确空值。
test('all full-node country files share the same public metadata layout', () => {
  const folder = new URL('../../../chains/', import.meta.url);
  const files = readdirSync(folder).filter(name => /^citizenchain-[a-z]{2}\.json$/.test(name));
  assert.equal(files.length, 195);
  const common = ['countryCode','countryName','cc58Format','tokenSymbol','tokenDecimals','genesisHash','signatureAlgorithms','website'];
  const root = ['description','name','id','chainType','protocolId','properties','bootNodes','telemetryEndpoints','codeSubstitutes','genesis','lightSyncState'];
  const props = [...common, 'enabled','status','ethereumChainId','evmDecimals','rpcUrl','institutionCatalog','sdkMinVersion','bootstrapUrl','apiUrl','mediaUrl'];
  for (const file of files) {
    const value = JSON.parse(readFileSync(new URL(file, folder), 'utf8'));
    assert.deepEqual(Object.keys(value), root, file);
    assert.deepEqual(Object.keys(value.properties), props, file);
    assert.deepEqual(Object.keys(value.properties.countryName), ['full_name','short_name','full_name_zh','short_name_zh','full_name_en','short_name_en'], file);
    if (!value.properties.enabled) {
      assert.equal(value.genesis, null);
      assert.deepEqual(value.bootNodes, []);
      assert.equal(value.properties.rpcUrl, null);
    }
  }
});

test('CC58构建只核对锁定正式版，拒绝锁冲突和被移动的Tag', async () => {
  const root=resolve(process.env.CITIZENCHAIN_SOURCE_ROOT || resolve(import.meta.dirname,'../../..'));
  const {prepareCc58}=await import(pathToFileURL(join(root,'scripts/runtime.mjs')).href);
  const commit='a'.repeat(40), manifest=`cc58 = { git = "https://github.com/crcfrcn/cc58.git", rev = "${commit}" }`;
  const lock=`[[package]]\nname = "cc58"\nversion = "1.51.4"\nsource = "git+https://github.com/crcfrcn/cc58.git?rev=${commit}#${commit}"\n`;
  for(const broken of ['', 'draft', 'prerelease', 'tag', 'lock']) {
    const calls=[];
    const request=prepareCc58({read:file=>String(file).endsWith('Cargo.lock') ? (broken==='lock'?lock.replace(commit,'b'.repeat(40)):lock) : manifest,
      fetchImpl:async url=>{calls.push(url);
        if(url.endsWith('/releases/tags/v1.51.4'))return Response.json({tag_name:'v1.51.4',draft:broken==='draft',prerelease:broken==='prerelease',published_at:'published'});
        if(url.endsWith('/git/ref/tags/v1.51.4'))return Response.json({object:{type:'commit',sha:broken==='tag'?'c'.repeat(40):commit}});
        throw Error('Unexpected version request '+url);
      }});
    if(broken)await assert.rejects(request);else assert.equal(await request,'v1.51.4');
    assert.ok(calls.every(url=>!url.includes('/latest')));
    if(broken==='lock')assert.equal(calls.length,0);
  }
});
