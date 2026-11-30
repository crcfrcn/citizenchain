// 生成公民链MetaMask接入页，校验HTTPS来源并添加、切换和回读链号。 / Generate CitizenChain MetaMask access page, check the HTTPS source and add, switch and read back the chain number.

import {readFileSync} from 'node:fs';

// 生成时读取唯一国家文件；浏览器只接收已校验的公开参数。 / Read the national file at generation time.
export function renderInstallHtml(spec) {
  const p = spec?.properties;
  if (p?.enabled !== true || !/^[A-Z]{2}$/.test(p.countryCode) || spec.id !== 'citizenchain-' + p.countryCode.toLowerCase()
      || !Number.isSafeInteger(p.ethereumChainId) || p.ethereumChainId <= 0
      || !Number.isInteger(p.evmDecimals) || p.evmDecimals < 0 || p.evmDecimals > 255
      || typeof p.tokenSymbol !== 'string' || !p.tokenSymbol.trim()) throw Error('国家链规未启用或参数无效');
  const rpc = new URL(p.rpcUrl), support = new URL(p.supportUrl);
  for (const url of [rpc, support]) {
    if (url.protocol !== 'https:' || url.username || url.password || url.search || url.hash || url.pathname !== '/')
      throw Error('国家公开地址必须为完整HTTPS根地址');
  }
  const chainId = '0x' + p.ethereumChainId.toString(16);
  const html = value => String(value).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;').replaceAll("'", '&#39;');
  const js = value => JSON.stringify(String(value)).slice(1, -1).replaceAll("'", '\\u0027').replaceAll('<', '\\u003c');
  return String.raw`<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self'; connect-src 'none'; base-uri 'none'; object-src 'none'">
  <title>公民链 · MetaMask</title>
  <style>
    :root { color-scheme: light dark; font-family: system-ui, sans-serif; }
    body { max-width: 480px; margin: 8vh auto; padding: 24px; line-height: 1.6; }
    header { display: flex; align-items: center; gap: 16px; }
    header img { width: 64px; height: 64px; border-radius: 14px; }
    h1 { margin: 0; font-size: 26px; }
    header p { margin: 0; }
    label { display: block; margin-top: 28px; }
    input, button { box-sizing: border-box; width: 100%; padding: 13px; font: inherit; border-radius: 8px; }
    input { margin: 8px 0 16px; border: 1px solid #8b9693; background: transparent; }
    button { margin-bottom: 12px; border: 0; background: #008b70; color: white; cursor: pointer; }
    button:disabled { opacity: .6; cursor: wait; }
    button:focus-visible, input:focus-visible, a:focus-visible { outline: 3px solid #008b70; outline-offset: 3px; }
    #status { min-height: 3em; overflow-wrap: anywhere; }
    a { color: inherit; }
  </style>
</head>
<body>
  <header>
    <img src="/icons/gmb.png" alt="公民币 ${html(p.tokenSymbol)} 图标">
    <div><h1>公民链</h1><p>Chain ID ${p.ethereumChainId} · 公民币 ${html(p.tokenSymbol)}</p></div>
  </header>
  <p>添加并切换公民链后，可直接在 MetaMask 中查看余额、估算网络费并发起转账。</p>
  <p>电脑请使用已安装 MetaMask 扩展的浏览器；手机请在 MetaMask App 的“探索”内置浏览器中打开本页面。两端需要分别添加网络。</p>
  <p>转账费率：0.1%；最低手续费：0.10 ${html(p.tokenSymbol)}，按分四舍五入。MetaMask 的网络费估算可能包含缓冲，实际手续费以交易回执为准。</p>
  <label for="rpc">公民链 RPC 地址</label>
  <input id="rpc" type="url" inputmode="url" autocomplete="off" spellcheck="false" value="${html(rpc.href)}" readonly>
  <button id="add-network" type="button">添加并切换公民链</button>
  <p id="status" role="status" aria-live="polite"></p>
  <a href="${html(support.href)}" rel="noreferrer">公民链官网</a>
  <script>
    (() => {
      'use strict';
      const rpc = document.getElementById('rpc');
      const add = document.getElementById('add-network');
      const status = document.getElementById('status');
      let announcedProvider;
      let busy = false;
      const localErrors = new WeakSet();

      // 只发现钱包；页面加载不请求账户或签名权限。
      window.addEventListener('eip6963:announceProvider', (event) => {
        const detail = event.detail;
        if (detail?.info?.rdns === 'io.metamask' && typeof detail?.provider?.request === 'function') {
          announcedProvider ??= detail.provider;
        }
      });
      window.dispatchEvent(new Event('eip6963:requestProvider'));

      // 每次点击读取当前钱包，允许两端钱包在页面加载后完成注入。
      const wallet = () => {
        if (location.protocol !== 'https:') throw new Error('请通过 HTTPS 打开本页面。');
        const provider = announcedProvider ?? (window.ethereum?.isMetaMask ? window.ethereum : undefined);
        if (typeof provider?.request !== 'function') throw new Error('未发现 MetaMask。电脑请使用已安装 MetaMask 扩展的浏览器；手机请在 MetaMask App 的内置浏览器中打开本页面。');
        return provider;
      };

      // 永久公共 RPC 固定；拒绝其他域名、路径、明文或附带凭据的地址。
      const rpcUrl = () => {
        let url;
        try { url = new URL(rpc.value.trim()); } catch { throw new Error('请输入有效的 HTTPS RPC 地址。'); }
        if (url.protocol !== 'https:' || url.origin !== '${js(rpc.origin)}' || url.pathname !== '/' || url.username || url.password || url.search || url.hash) {
          throw new Error('RPC 仅允许固定的 HTTPS 地址 ${js(rpc.href)}，不能使用其他地址或附带参数。');
        }
        return url.href;
      };
      const locally = (action) => {
        try { return action(); } catch (error) { localErrors.add(error); throw error; }
      };

      add.addEventListener('click', async () => {
        if (busy) return;
        busy = true;
        add.disabled = true;
        let added = false;
        status.textContent = '请在 MetaMask 中确认添加网络。';
        try {
          const provider = locally(wallet);
          const url = locally(rpcUrl);
          const result = await provider.request({
            method: 'wallet_addEthereumChain',
            params: [{
              chainId: '${chainId}', chainName: '公民链',
              nativeCurrency: { name: '公民币', symbol: '${js(p.tokenSymbol)}', decimals: ${p.evmDecimals} },
              rpcUrls: [url],
            }],
          });
          if (result !== null) throw new Error('无效的添加结果');
          added = true;
          status.textContent = '公民链已添加，请在 MetaMask 中确认切换网络。';
          // 添加成功并不代表已切换；分别校验两步回执及钱包当前链号。
          const switched = await provider.request({ method: 'wallet_switchEthereumChain', params: [{ chainId: '${chainId}' }] });
          if (switched !== null || await provider.request({ method: 'eth_chainId' }) !== '${chainId}') {
            throw new Error('无效的切换结果');
          }
          status.textContent = '已切换到公民链。可在 MetaMask 中查看 ${js(p.tokenSymbol)} 余额并发起转账。';
        } catch (error) {
          const prefix = added ? '公民链已添加，切换未完成。' : '';
          status.textContent = prefix + (error?.code === 4001 ? '你已取消请求。'
            : error?.code === -32002 ? 'MetaMask 中已有待确认请求，请先处理。'
            : error?.code === -32601 ? '当前钱包不支持该操作，请检查 MetaMask 版本。'
            : localErrors.has(error) ? error.message : '操作未完成，请检查 RPC 是否可用，并在 MetaMask 中查看原因。');
        } finally {
          busy = false;
          add.disabled = false;
        }
      });
    })();
  </script>
</body>
</html>
`;
}

export const installHtml = renderInstallHtml(JSON.parse(readFileSync(new URL('../../../chains/citizenchain-cn.json', import.meta.url), 'utf8')));

const directEntry = process.argv[1] === import.meta.filename &&
  !process.execArgv.some(value => /^(?:-e|-p|--eval|--print)(?:=|$)/u.test(value));
if (directEntry) {
  if (process.argv.length !== 2) {
    console.error('用法：node node/frontend/desktop/metamask.mjs（向标准输出生成接入页）');
    process.exitCode = 1;
  } else process.stdout.write(installHtml);
}

// 所有页面测试归属tests/metamask.test.mjs。 / All page tests belong to tests/metamask.test.mjs.
