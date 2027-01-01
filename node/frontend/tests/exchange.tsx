// 验证跨链页面的真实金额、链身份、费用展示和提交行为。 / Verify real exchange-page amount handling, chain identity, fee presentation, and submission behavior.
import { signingQrLifetimeSeconds } from './setup';
import {beforeEach,expect,it,vi} from 'vitest';
import {act,fireEvent,render,screen,waitFor,within} from '@testing-library/react';
import {TransferForm} from '../exchange/transfer';
import {SwapForm} from '../exchange/swap';
import {SigningFlow} from '../exchange/signing';
import {ExchangeSection} from '../exchange/page';
import {readFileSync,readdirSync} from 'node:fs';
import {resolve} from 'node:path';
import {QrSession} from '@citizenchain/protocol';
import {units,display,type ChainState,type Prepared} from '../exchange/types';
import {changeLanguage,countryChainLabel} from '../client/format';
import qrFixtures from '../../../crates/protocol/test/qr.json';
import {accountIdToCc58,ADDRESS_INPUT_PLACEHOLDER} from '../client/cc58';

const { account_id_code: accountCode } = qrFixtures;

const api=vi.hoisted(()=>({prepare:vi.fn(),quote:vi.fn(),hot:vi.fn(),cold:vi.fn(),submitCold:vi.fn(),state:vi.fn(),wallets:vi.fn()}));
vi.mock('../exchange/api',()=>({exchangeApi:api}));
vi.mock('../onchain/api',()=>({transactionApi:{getWallets:api.wallets}}));
const camera=vi.hoisted(()=>({raw:undefined as undefined|((text:string)=>Promise<void|false>)}));
// 只替换相机硬件，真实签名面板与WASM二维码接收器照常执行。 / Replace camera hardware only; retain the real panel and WASM QR receiver.
vi.mock('@citizenchain/protocol',async importOriginal=>({...await importOriginal<typeof import('@citizenchain/protocol')>(),ScannerView:({onRawValue}:{onRawValue:(text:string)=>Promise<void|false>})=>{camera.raw=onRawValue;return <p>测试相机</p>;}}));
const local='0x'+'01'.repeat(32),foreign='0x'+'02'.repeat(32),account='0x'+'03'.repeat(32);
const chain:ChainState={genesis:local,country:'CN',timestamp:100_000,peers:[{genesis:foreign,country:'BB'}],assets:[{origin:local,id:null,country:'CN',symbol:'AAA',decimals:2,balance:'1000000'},{origin:foreign,id:42,country:'BB',symbol:'BBB',decimals:18,balance:'10000000000000000000000'}]};
const request:Prepared={genesis:local,account,nonce:0,specVersion:1,transactionVersion:1,callHex:'0x1d03',review:{action:'swap',input:null,output:42,amount:'1000',limit:'99',lpFeeParts:1000},payloadHex:'0x01',signingMessage:'0x02',fee:'0',pqRegistered:false};
beforeEach(()=>{Object.values(api).forEach(fn=>fn.mockReset());api.prepare.mockResolvedValue(request);api.hot.mockResolvedValue({txHash:'0x'+'04'.repeat(32)});api.wallets.mockResolvedValue({wallets:[{accountId:account,name:'测试钱包',signMode:'hot'}],activeAccountId:account});});
function selectPicker(label:string,value:string){
 fireEvent.click(screen.getByRole('button',{name:label}));
 const menu=screen.getByRole('menu',{name:label});
 const option=within(menu).getAllByRole('menuitemradio').find(item=>(item as HTMLButtonElement).value===value);
 expect(option).toBeTruthy();fireEvent.click(option!);
}

it('跨链表单切换English保留外来币精度、本币收费、账户和输入',async()=>{
 const done=vi.fn();render(<TransferForm chain={chain} account={account} busy={false} onPrepared={done}/>);
 selectPicker('转出货币',foreign);
 selectPicker('接收链',foreign);
 fireEvent.change(screen.getByLabelText('收款地址'),{target:{value:account}});
 const amount=screen.getByLabelText('转出金额');fireEvent.change(amount,{target:{value:'1000'}});
 await act(()=>changeLanguage('en'));
 expect(screen.getByLabelText('Amount to send')).toBe(amount);
 expect(amount).toHaveProperty('value','1,000');
 expect(screen.getByLabelText('Recipient address')).toHaveProperty('value',account);
 expect(screen.queryByText(/Fees are charged only/)).toBeNull();
 expect(api.prepare).not.toHaveBeenCalled();
 fireEvent.click(screen.getByRole('button',{name:'Review transfer'}));
 await waitFor(()=>expect(done).toHaveBeenCalledWith(request));
 expect(api.prepare).toHaveBeenCalledWith(account,{kind:'transfer',issuer:foreign,destination:foreign,recipient:account,amount:'1000000000000000000000',expiresAt:3_700_000});
});

it('兑换切换English保留链上报价、滑点限制和零额外交易费',async()=>{
 api.quote.mockResolvedValue({amountIn:'1000',amountOut:'99000000000000000000',lpFeeParts:1000});
 render(<SwapForm chain={chain} account={account} busy={false} onPrepared={vi.fn()}/>);
 selectPicker('接收货币',foreign);
 fireEvent.change(screen.getByLabelText('支付金额'),{target:{value:'10'}});
 fireEvent.click(screen.getByRole('button',{name:'获取链上报价'}));
 const limit=await screen.findByLabelText('最少到账金额');await waitFor(()=>expect(limit).toHaveProperty('value','99'));
 fireEvent.change(limit,{target:{value:'98'}});await act(()=>changeLanguage('en'));
 expect(screen.getByLabelText('Minimum received amount')).toBe(limit);expect(limit).toHaveProperty('value','98');
 expect(screen.getByText(/LP fee rate 0.1%/)).toBeTruthy();
 expect(api.quote).toHaveBeenCalledTimes(1);expect(api.prepare).not.toHaveBeenCalled();
 fireEvent.click(screen.getByRole('button',{name:'Review swap'}));
 await waitFor(()=>expect(api.prepare).toHaveBeenCalledWith(account,{kind:'swap',input:null,output:42,amount:'1000',limit:'98000000000000000000',exactOutput:false}));
});
it('金额以资产精度精确转换，不接受超精度、浮点特殊值和u128溢出',()=>{
 expect(units('1000',18)).toBe('1000000000000000000000');expect(units('105',2)).toBe('10500');expect(display('10500',2)).toBe('105');expect(display('1',18)).toBe('0.000000000000000001');
 for(const invalid of ['0','-1','1e3','NaN','Infinity'])expect(()=>units(invalid,2)).toThrow();
 expect(()=>units('0.001',2)).toThrow();expect(()=>units((2n**128n).toString(),0)).toThrow();
});
it('外来资产转出传递发行身份及原始最小单位，不显示已删除的说明',async()=>{
 const done=vi.fn();render(<TransferForm chain={chain} account={account} busy={false} onPrepared={done}/>);
 selectPicker('转出货币',foreign);selectPicker('接收链',foreign);fireEvent.change(screen.getByLabelText('收款地址'),{target:{value:account}});fireEvent.change(screen.getByLabelText('转出金额'),{target:{value:'1000'}});
 fireEvent.click(screen.getByRole('button',{name:'查看并核对转账'}));
 await waitFor(()=>expect(done).toHaveBeenCalledWith(request));
 expect(api.prepare).toHaveBeenCalledWith(account,{kind:'transfer',issuer:foreign,destination:foreign,recipient:account,amount:'1000000000000000000000',expiresAt:3_700_000});
 expect(screen.queryByText(/本金全额到账/)).toBeNull();
});
it('兑换显示上游含LP费报价，最少到账量进入制备请求',async()=>{
 const done=vi.fn();api.quote.mockResolvedValue({amountIn:'1000',amountOut:'99000000000000000000',lpFeeParts:1000});render(<SwapForm chain={chain} account={account} busy={false} onPrepared={done}/>);
 selectPicker('接收货币',foreign);fireEvent.change(screen.getByLabelText('支付金额'),{target:{value:'10'}});fireEvent.click(screen.getByRole('button',{name:'获取链上报价'}));
 await waitFor(()=>expect(screen.getByText(/LP费率 0.1%/)).toBeTruthy());
 expect(api.quote).toHaveBeenCalledWith(null,42,'1000');expect(screen.getByLabelText('最少到账金额')).toHaveProperty('value','99');
 fireEvent.click(screen.getByRole('button',{name:'核对兑换'}));await waitFor(()=>expect(done).toHaveBeenCalled());
 expect(api.prepare).toHaveBeenCalledWith(account,{kind:'swap',input:null,output:42,amount:'1000',limit:'99000000000000000000',exactOutput:false});
});
it('没有资金池时只显示真实报价错误，不生成可提交兑换',async()=>{
 api.quote.mockRejectedValue(new Error('无有效资金池报价'));render(<SwapForm chain={chain} account={account} busy={false} onPrepared={vi.fn()}/>);
 selectPicker('接收货币',foreign);fireEvent.change(screen.getByLabelText('支付金额'),{target:{value:'1'}});fireEvent.click(screen.getByRole('button',{name:'获取链上报价'}));
 await waitFor(()=>expect(screen.getByRole('alert').textContent).toContain('无有效资金池'));expect(api.prepare).not.toHaveBeenCalled();
});
it('热签审阅显示零额外本币费，连续点击只提交一次',async()=>{
 let complete:(v:{txHash:string})=>void=()=>{};api.hot.mockReturnValue(new Promise(r=>{complete=r;}));const done=vi.fn();render(<SigningFlow request={request} wallet={{accountId:account,name:'测试钱包',signMode:'hot'}} chain={chain} onClose={vi.fn()} onSubmitted={done}/>);
 const summary=screen.getByText('核对链与交易身份');
 const details=summary.closest('details')!;
 expect(summary.classList.contains('exchange-identity-summary')).toBe(true);
 expect(details.open).toBe(false);
 fireEvent.click(summary);expect(details.open).toBe(true);
 fireEvent.click(summary);expect(details.open).toBe(false);
 expect(screen.getByText('额外本币交易费：0 AAA')).toBeTruthy();fireEvent.change(screen.getByLabelText('设备开机密码'),{target:{value:'fixture-password'}});
 const button=screen.getByRole('button',{name:'确认并提交'});fireEvent.click(button);fireEvent.click(button);expect(api.hot).toHaveBeenCalledTimes(1);
 await act(async()=>complete({txHash:'0x04'}));expect(done).toHaveBeenCalledWith({txHash:'0x04'});
});
it('国家切换后迟到的旧链响应不能恢复旧资产或旧签名请求',async()=>{
 let complete:(v:ChainState)=>void=()=>{};api.state.mockReturnValue(new Promise(r=>{complete=r;}));const view=render(<ExchangeSection ready countryCode="CN"/>);
 await waitFor(()=>expect(api.state).toHaveBeenCalled());view.rerender(<ExchangeSection ready={false} countryCode={null}/>);
 await act(async()=>complete(chain));expect(screen.queryByText(/当前链：CN/)).toBeNull();expect(screen.getByText(/请先启动节点/)).toBeTruthy();
});

it('冷签沿用原二维码会话并明确离线绿色不证明链上结果',async()=>{
 const requestJson=JSON.stringify({p:'QR_V1',k:1,i:'exchange-review',e:Math.floor(Date.now()/1000)+signingQrLifetimeSeconds,b:{a:0x1d03,g:0,u:'',d:''}});
 api.cold.mockResolvedValue({requestJson,requestId:'exchange-review',expectedPayloadHash:'0x01',callDataHex:'0x1d03',signNonce:0,signBlockNumber:0});
 render(<SigningFlow request={request} wallet={{accountId:account,name:'离线账户',signMode:'cold'}} chain={chain} onClose={vi.fn()} onSubmitted={vi.fn()}/>);
 fireEvent.click(screen.getByRole('button',{name:'生成冷签请求'}));
 await waitFor(()=>expect(screen.getByText(/离线绿色不代表链上状态、实际费用或到账已验证/)).toBeTruthy());
 expect(screen.getByText('扫码签名')).toBeTruthy();expect(screen.getByText('识别签名')).toBeTruthy();expect(screen.queryByText(/尚待完成/)).toBeNull();
 expect(api.cold).toHaveBeenCalledWith(request);expect(api.hot).not.toHaveBeenCalled();expect(api.submitCold).not.toHaveBeenCalled();
});

// 显式现场复用本轮节点/钱包实际生成的公开记录；普通单测沿用协议所有者的固定响应。 / Explicit sessions reuse actual node/wallet records; normal tests use the protocol owner's existing response fixture.
it('真实面板经UR响应回传原会话，重复扫描不重复提交，节点拒绝如实展示',async()=>{
 const root=process.env.CITIZENCHAIN_COLD_TEST_DIR;
 const expiresAt = Math.floor(Date.now()/1000) + signingQrLifetimeSeconds;
 const records=root?readdirSync(root).filter(name=>name.endsWith('.session.json')).map(name=>({session:JSON.parse(readFileSync(resolve(root,name),'utf8')),prepared:JSON.parse(readFileSync(resolve(root,name.replace('.session.json','.prepared.json')),'utf8')),response:readFileSync(resolve(root,name.replace('.session.json','.response.json')),'utf8')})):[{session:{requestJson:JSON.stringify({p:'QR_V1',k:1,i:'cold-ui',e:expiresAt,b:{a:0x1d03,g:0,u:'',d:''}}),requestId:'cold-ui',expectedPayloadHash:'0x01',callDataHex:'0x1d03',signNonce:0,signBlockNumber:0},prepared:request,response:JSON.stringify({...JSON.parse(qrFixtures.sign_response),i:'cold-ui',e:expiresAt})}];
 expect(records.length).toBeGreaterThan(0);
 const sourceFor=(row:typeof records[number])=>({...chain,genesis:row.prepared.genesis,peers:chain.peers.map(peer=>({...peer,genesis:row.prepared.review.destination??peer.genesis})),assets:chain.assets.map(asset=>({...asset,id:asset.id===null?null:(row.prepared.review.input??row.prepared.review.output??42),origin:asset.id===null?row.prepared.genesis:(row.prepared.review.assetOrigin??asset.origin)}))});
 for(const row of records) {
  const source=sourceFor(row);
  let finish:(v:{txHash:string})=>void=()=>{};api.cold.mockResolvedValue(row.session);api.submitCold.mockReturnValue(new Promise(r=>{finish=r;}));
  const done=vi.fn(),view=render(<SigningFlow request={row.prepared} wallet={{accountId:row.prepared.account,name:'离线账户',signMode:'cold'}} chain={source} onClose={vi.fn()} onSubmitted={done}/>);
  fireEvent.click(screen.getByRole('button',{name:'生成冷签请求'}));await waitFor(()=>expect(screen.getByText('测试相机')).toBeTruthy());await waitFor(()=>expect(screen.getByText(/有效时间: [1-9][0-9]* 秒/)).toBeTruthy());
  const encoder=await QrSession.open('encode',row.response),before=api.submitCold.mock.calls.length;
  try {await act(async()=>{for(let n=0;n<1024&&api.submitCold.mock.calls.length===before;n++)await camera.raw!(encoder.next().text);});}
  finally {encoder.close();}
  expect(screen.queryByRole('alert')?.textContent??'').toBe('');
  expect(api.submitCold).toHaveBeenLastCalledWith(row.prepared,row.session,row.response);
  await act(async()=>{await camera.raw!(row.response);});expect(api.submitCold.mock.calls.length).toBe(before+1);
  await act(async()=>finish({txHash:'0x04'}));expect(done).toHaveBeenCalledWith({txHash:'0x04'});view.unmount();
 }
 api.submitCold.mockRejectedValue(new Error('签名请求不属于当前链'));api.cold.mockResolvedValue(records[0].session);
 const done=vi.fn(),first=records[0],view=render(<SigningFlow request={first.prepared} wallet={{accountId:first.prepared.account,name:'离线账户',signMode:'cold'}} chain={sourceFor(first)} onClose={vi.fn()} onSubmitted={done}/>);
 fireEvent.click(screen.getByRole('button',{name:'生成冷签请求'}));await waitFor(()=>expect(screen.getByText(/有效时间: [1-9][0-9]* 秒/)).toBeTruthy());await act(async()=>{await camera.raw!(first.response);});
 await waitFor(()=>expect(screen.getByRole('alert').textContent).toContain('签名请求不属于当前链'));expect(done).not.toHaveBeenCalled();view.unmount();
});


it('未升级仍显示完整页面，输入保留且报价和制备不被调用',async()=>{
 api.state.mockRejectedValue(Error('本链尚未启用跨链模块'));const view=render(<ExchangeSection ready countryCode="CN"/>);
 await waitFor(()=>expect(api.state).toHaveBeenCalled());
 expect(screen.queryByText(/本链协议待升级/)).toBeNull();expect(screen.queryByRole('alert')).toBeNull();
 expect(screen.getByRole('region',{name:'跨链转账'})).toBeTruthy();expect(screen.getByRole('region',{name:'跨链兑换'})).toBeTruthy();expect(screen.queryByRole('region',{name:'交易进度'})).toBeNull();
 expect(screen.getByLabelText('转出货币')).toHaveProperty('disabled',true);expect(screen.getByLabelText('最少到账金额')).toHaveProperty('disabled',true);
 const recipient=screen.getByLabelText('收款地址'),amount=screen.getByLabelText('转出金额');fireEvent.change(recipient,{target:{value:account}});fireEvent.change(amount,{target:{value:'100'}});
 for(const name of ['获取链上报价','查看并核对转账','核对兑换']){const button=screen.getByRole('button',{name});expect(button).toHaveProperty('disabled',true);fireEvent.click(button);}
 expect(api.prepare).not.toHaveBeenCalled();expect(api.quote).not.toHaveBeenCalled();
 await act(()=>changeLanguage('en'));expect(screen.getByLabelText('Recipient address')).toBe(recipient);expect(screen.getByLabelText('Amount to send')).toHaveProperty('value','100');
 expect(view.container.querySelectorAll('.exchange-forms > section')).toHaveLength(2);
});

it('RPC读取失败和无钱包均保留面板，不伪装为协议待升级',async()=>{
 api.state.mockRejectedValue(Error('fixture RPC failed'));const view=render(<ExchangeSection ready countryCode="CN"/>);await screen.findByText('fixture RPC failed');
 expect(screen.queryByText('本链协议待升级，交易功能暂未开放')).toBeNull();expect(view.container.querySelectorAll('.exchange-forms > section')).toHaveLength(2);
 view.unmount();api.wallets.mockResolvedValue({wallets:[],activeAccountId:null});render(<ExchangeSection ready countryCode="CN"/>);await screen.findByText('请先在首页钱包管理中添加或选择钱包。');
 expect(screen.getByRole('button',{name:'查看并核对转账'})).toHaveProperty('disabled',true);
});

it('协议就绪后启用原接口，失去链身份后的迟到制备结果不得进入签名',async()=>{
 let complete:(v:Prepared)=>void=()=>{};api.prepare.mockReturnValue(new Promise(r=>{complete=r;}));const done=vi.fn(),view=render(<TransferForm chain={null} account={account} busy={false} onPrepared={done}/>);
 fireEvent.change(screen.getByLabelText('收款地址'),{target:{value:account}});fireEvent.change(screen.getByLabelText('转出金额'),{target:{value:'100'}});
 view.rerender(<TransferForm chain={chain} account={account} busy={false} onPrepared={done}/>);expect(screen.getByLabelText('转出金额')).toHaveProperty('value','100');selectPicker('接收链',foreign);
 fireEvent.click(screen.getByRole('button',{name:'查看并核对转账'}));expect(api.prepare).toHaveBeenCalledTimes(1);view.rerender(<TransferForm chain={null} account={account} busy={false} onPrepared={done}/>);await act(async()=>complete(request));expect(done).not.toHaveBeenCalled();
});

it('失去链上下文后不恢复迟到报价，重连后必须重新报价',async()=>{
 let complete:(v:{amountIn:string;amountOut:string;lpFeeParts:number})=>void=()=>{};api.quote.mockReturnValue(new Promise(r=>{complete=r;}));const view=render(<SwapForm chain={chain} account={account} busy={false} onPrepared={vi.fn()}/>);
 selectPicker('接收货币',foreign);fireEvent.change(screen.getByLabelText('支付金额'),{target:{value:'10'}});fireEvent.click(screen.getByRole('button',{name:'获取链上报价'}));
 view.rerender(<SwapForm chain={null} account={account} busy={false} onPrepared={vi.fn()}/>);await act(async()=>complete({amountIn:'1000',amountOut:'99000000000000000000',lpFeeParts:1000}));
 expect(screen.getByLabelText('最少到账金额')).toHaveProperty('value','');expect(screen.getByRole('button',{name:'核对兑换'})).toHaveProperty('disabled',true);
 view.rerender(<SwapForm chain={chain} account={account} busy={false} onPrepared={vi.fn()}/>);expect(screen.getByRole('button',{name:'核对兑换'})).toHaveProperty('disabled',true);expect(api.prepare).not.toHaveBeenCalled();
});


it('已选外来资产资料消失时不自动换成本币制备',()=>{
 const view=render(<TransferForm chain={chain} account={account} busy={false} onPrepared={vi.fn()}/>);selectPicker('转出货币',foreign);
 selectPicker('接收链',foreign);fireEvent.change(screen.getByLabelText('收款地址'),{target:{value:account}});fireEvent.change(screen.getByLabelText('转出金额'),{target:{value:'100'}});
 view.rerender(<TransferForm chain={{...chain,assets:chain.assets.slice(0,1)}} account={account} busy={false} onPrepared={vi.fn()}/>);
 expect(screen.getByLabelText('转出货币')).toHaveProperty('value','');expect(screen.getByRole('button',{name:'查看并核对转账'})).toHaveProperty('disabled',true);expect(api.prepare).not.toHaveBeenCalled();
});


it('标题同排使用紧凑钱包控件，实际国家链显示本地化名称',async()=>{
 api.state.mockResolvedValue(chain);const view=render(<ExchangeSection ready countryCode="CN"/>);
 await waitFor(()=>expect(screen.getByLabelText('交易钱包').textContent).toBe('测试钱包'));
 const heading=view.container.querySelector('.exchange-heading')!;
 expect(heading.contains(screen.getByText('当前链：中国公民链'))).toBe(true);
 expect(screen.queryByRole('heading',{name:'跨链交易'})).toBeNull();
 expect(heading.contains(screen.getByLabelText('交易钱包'))).toBe(true);
 expect(screen.getByLabelText('交易钱包').classList.contains('wallet-manage-btn')).toBe(true);
 expect(screen.getByText('当前链：中国公民链')).toBeTruthy();
 await act(()=>changeLanguage('en'));expect(countryChainLabel('US')).toBe('United States CitizenChain');
 expect(countryChainLabel(null)).toBe('—');expect(countryChainLabel('invalid')).toBe('—');
});

it('跨链收款复用首页占位与账户二维码扫描，扫描不会制备交易',async()=>{
 render(<TransferForm chain={chain} account={account} busy={false} onPrepared={vi.fn()}/>);
 const input=screen.getByLabelText('收款地址');expect(input).toHaveProperty('placeholder',ADDRESS_INPUT_PLACEHOLDER);
 fireEvent.click(screen.getByRole('button',{name:'扫码填入'}));await screen.findByText('测试相机');
 await act(async()=>{await camera.raw!(JSON.stringify(accountCode));});
 await waitFor(()=>expect(input).toHaveProperty('value',accountIdToCc58(accountCode.b.n)));
 expect(screen.queryByText('测试相机')).toBeNull();expect(api.prepare).not.toHaveBeenCalled();
});

it('五个选择框与首页钱包管理按钮等高，扫码底部无取消且可按Escape关闭',async()=>{
 api.state.mockResolvedValue(chain);
 const style=document.createElement('style');style.textContent=readFileSync(resolve(process.cwd(),'desktop/styles.css'),'utf8');document.head.append(style);
 const view=render(<ExchangeSection ready countryCode="CN"/>);
 const reference=document.createElement('button');reference.className='wallet-manage-btn';document.body.append(reference);
 try{
  await waitFor(()=>expect(screen.getByLabelText('交易钱包').textContent).toBe('测试钱包'));
  await waitFor(()=>expect(screen.getByLabelText('转出货币')).toHaveProperty('disabled',false));
  for(const label of ['交易钱包','转出货币','接收链','支付货币','接收货币']){
   const control=screen.getByLabelText(label);
   expect(getComputedStyle(control).height).toBe(getComputedStyle(reference).height);
   expect(getComputedStyle(control).minHeight).toBe(getComputedStyle(reference).minHeight);
  }
  const chainLine=screen.getByText('当前链：中国公民链');
  expect(chainLine.tagName).toBe('P');expect(getComputedStyle(chainLine).alignSelf).toBe('flex-start');
  expect(getComputedStyle(chainLine).lineHeight).toBe('1');expect(getComputedStyle(chainLine).paddingTop).toBe('7px');
  expect(getComputedStyle(view.container.querySelector('.exchange-heading')!).marginTop).toBe('-8px');
  expect(screen.queryByRole('region',{name:'交易进度'})).toBeNull();
  expect(view.container.querySelector('textarea')).toBeNull();
  fireEvent.click(screen.getByRole('button',{name:'扫码填入'}));
  const dialog=await screen.findByRole('dialog',{name:'扫描收款地址二维码'});
  expect(dialog.querySelector('.cancel-button')).toBeNull();
  expect(getComputedStyle(dialog).paddingBottom).toBe(getComputedStyle(dialog).paddingLeft);
  fireEvent.keyDown(document,{key:'Escape'});expect(screen.queryByRole('dialog')).toBeNull();
 }finally{view.unmount();reference.remove();style.remove();}
});

it('货币logo与首页共用圆角图片，实际占位且选择仍传递原发行身份',()=>{
 const source={...chain,assets:chain.assets.map(asset=>({...asset,symbol:`GMB.${asset.country}`}))};
 const style=document.createElement('style');style.textContent=readFileSync(resolve(process.cwd(),'desktop/styles.css'),'utf8');document.head.append(style);
 const view=render(<div className="exchange-page"><TransferForm chain={source} account={account} busy={false} onPrepared={vi.fn()}/><SwapForm chain={source} account={account} busy={false} onPrepared={vi.fn()}/></div>);
 const reference=document.createElement('button');reference.className='wallet-manage-btn';document.body.append(reference);
 const homeLogo=document.createElement('img');homeLogo.className='transfer-form-currency';document.body.append(homeLogo);
 try{
  fireEvent.click(screen.getByRole('button',{name:'接收链'}));
  expect(within(screen.getByRole('menu',{name:'接收链'})).getByRole('menuitemradio',{name:'请选择接收链'})).toBeTruthy();
  fireEvent.keyDown(screen.getByRole('menu'),{key:'Escape'});
  expect(screen.getByLabelText('接收货币').querySelector('img')).toBeNull();
  selectPicker('接收货币',foreign);selectPicker('转出货币',foreign);
  for(const label of ['转出货币','支付货币','接收货币']){
   const control=screen.getByRole('button',{name:label});
   const logo=control.querySelector('img')!;
   expect(logo.getAttribute('src')).toContain('gmb.png');expect(logo.getAttribute('alt')).toBe('');
   expect(logo.getAttribute('aria-hidden')).toBe('true');
   expect(getComputedStyle(logo).borderRadius).toBe(getComputedStyle(homeLogo).borderRadius);
   expect(getComputedStyle(logo).objectFit).toBe(getComputedStyle(homeLogo).objectFit);
   expect(getComputedStyle(logo).width).toBe('18px');expect(getComputedStyle(logo).height).toBe('18px');
   expect(getComputedStyle(logo.parentElement!).display).toBe('flex');expect(getComputedStyle(logo.parentElement!).gap).toBe('6px');
   expect(getComputedStyle(control).height).toBe(getComputedStyle(reference).height);
   expect(getComputedStyle(control).backgroundImage).not.toContain('gmb.png');
   fireEvent.click(control);const menu=screen.getByRole('menu',{name:label});
   expect(menu.classList.contains('language-menu')).toBe(true);expect(getComputedStyle(menu).position).toBe('absolute');
   for(const option of within(menu).getAllByRole('menuitemradio').filter(item=>(item as HTMLButtonElement).value)){
    expect(option.querySelector('img')).toBeTruthy();expect(option.querySelector('.exchange-picker-value')?.textContent).toBe('GMB');
   }
   fireEvent.keyDown(menu,{key:'Escape'});
  }
  expect(screen.getByLabelText('转出货币')).toHaveProperty('value',foreign);expect(screen.getByLabelText('接收货币')).toHaveProperty('value',foreign);
  expect(api.prepare).not.toHaveBeenCalled();expect(api.quote).not.toHaveBeenCalled();
 }finally{view.unmount();reference.remove();homeLogo.remove();style.remove();}
});

it('四个表单菜单均沿用钱包浮层，选择当前项保留输入且失去链资料后关闭',()=>{
 const view=render(<div className="exchange-page"><TransferForm chain={chain} account={account} busy={false} onPrepared={vi.fn()}/><SwapForm chain={chain} account={account} busy={false} onPrepared={vi.fn()}/></div>);
 const amount=screen.getByLabelText('转出金额');fireEvent.change(amount,{target:{value:'10'}});
 for(const label of ['转出货币','接收链','支付货币','接收货币']){
  const trigger=screen.getByRole('button',{name:label});fireEvent.keyDown(trigger,{key:'ArrowDown'});
  const menu=screen.getByRole('menu',{name:label});expect(menu.classList.contains('language-menu')).toBe(true);
  const current=within(menu).getAllByRole('menuitemradio').find(item=>item.getAttribute('aria-checked')==='true')!;
  expect(document.activeElement).toBe(current);fireEvent.click(current);expect(screen.queryByRole('menu')).toBeNull();expect(document.activeElement).toBe(trigger);
 }
 expect(amount).toHaveProperty('value','10');
 fireEvent.click(screen.getByRole('button',{name:'转出货币'}));
 view.rerender(<div className="exchange-page"><TransferForm chain={null} account={account} busy={false} onPrepared={vi.fn()}/><SwapForm chain={null} account={account} busy={false} onPrepared={vi.fn()}/></div>);
 expect(screen.queryByRole('menu')).toBeNull();expect(screen.getByRole('button',{name:'转出货币'})).toHaveProperty('disabled',true);
 expect(api.prepare).not.toHaveBeenCalled();expect(api.quote).not.toHaveBeenCalled();
});

it('系统将CN称为中国大陆时，界面仍按语言资源显示中国公民链',async()=>{
 vi.spyOn(Intl.DisplayNames.prototype,'of').mockReturnValue('中国大陆');
 expect(countryChainLabel('CN')).toBe('中国公民链');
 await changeLanguage('zh-TW');expect(countryChainLabel('CN')).toBe('中國公民鏈');
 await changeLanguage('en');expect(countryChainLabel('CN')).toBe('China CitizenChain');
});

it('交易钱包复用语言菜单样式，选择切换真实账户并支持键盘和外部关闭',async()=>{
 const other='0x'+'07'.repeat(32);
 api.wallets.mockResolvedValue({wallets:[{accountId:account,name:'测试钱包',signMode:'hot'},{accountId:other,name:'第二钱包',signMode:'cold'}],activeAccountId:account});
 api.state.mockResolvedValue(chain);
 const style=document.createElement('style');style.textContent=readFileSync(resolve(process.cwd(),'desktop/styles.css'),'utf8');document.head.append(style);
 const languageMenu=document.createElement('div'),languageItem=document.createElement('button');languageMenu.className='language-menu';languageItem.setAttribute('aria-checked','true');languageMenu.append(languageItem);document.body.append(languageMenu);
 const view=render(<ExchangeSection ready countryCode="CN"/>);
 try{
  const trigger=screen.getByRole('button',{name:'交易钱包'});
  await waitFor(()=>expect(trigger.textContent).toBe('测试钱包'));
  fireEvent.click(trigger);
  const menu=screen.getByRole('menu',{name:'交易钱包'}),selected=within(menu).getByRole('menuitemradio',{name:'测试钱包'});
  expect(menu.classList.contains('language-menu')).toBe(true);expect(selected.getAttribute('aria-checked')).toBe('true');expect(document.activeElement).toBe(selected);
  expect(getComputedStyle(selected).minHeight).toBe(getComputedStyle(languageItem).minHeight);expect(getComputedStyle(selected).padding).toBe(getComputedStyle(languageItem).padding);
  fireEvent.keyDown(menu,{key:'End'});const second=within(menu).getByRole('menuitemradio',{name:'第二钱包'});expect(document.activeElement).toBe(second);
  fireEvent.click(second);expect(screen.queryByRole('menu')).toBeNull();expect(document.activeElement).toBe(trigger);
  expect(trigger.textContent).toBe('第二钱包');await waitFor(()=>expect(api.state).toHaveBeenLastCalledWith(other));
  fireEvent.keyDown(trigger,{key:'ArrowDown'});expect(screen.getByRole('menuitemradio',{name:'第二钱包'}).getAttribute('aria-checked')).toBe('true');
  fireEvent.keyDown(screen.getByRole('menu'),{key:'Escape'});expect(screen.queryByRole('menu')).toBeNull();expect(document.activeElement).toBe(trigger);
  fireEvent.click(trigger);fireEvent.pointerDown(document.body);expect(screen.queryByRole('menu')).toBeNull();
  fireEvent.click(trigger);view.rerender(<ExchangeSection ready={false} countryCode={null}/>);expect(screen.queryByRole('menu')).toBeNull();expect(screen.getByRole('button',{name:'交易钱包'})).toHaveProperty('disabled',true);
 }finally{view.unmount();languageMenu.remove();style.remove();}
});
