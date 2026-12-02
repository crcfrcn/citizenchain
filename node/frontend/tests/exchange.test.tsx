// 验证跨链页面的真实金额、链身份、费用展示和提交行为。 / Verify real exchange-page amount handling, chain identity, fee presentation, and submission behavior.
import {beforeEach,expect,it,vi} from 'vitest';
import {act,fireEvent,render,screen,waitFor} from '@testing-library/react';
import {TransferForm} from '../exchange/TransferForm';
import {SwapForm} from '../exchange/SwapForm';
import {SigningFlow} from '../exchange/SigningFlow';
import {ExchangeSection} from '../exchange/Section';
import {readFileSync,readdirSync} from 'node:fs';
import {resolve} from 'node:path';
import {QrSession} from '@gmb/scanner-react';
import {units,display,type ChainState,type Prepared} from '../exchange/types';
const api=vi.hoisted(()=>({prepare:vi.fn(),quote:vi.fn(),hot:vi.fn(),cold:vi.fn(),submitCold:vi.fn(),state:vi.fn(),result:vi.fn(),status:vi.fn(),wallets:vi.fn()}));
vi.mock('../exchange/api',()=>({exchangeApi:api}));
vi.mock('../onchain/api',()=>({transactionApi:{getWallets:api.wallets}}));
const camera=vi.hoisted(()=>({raw:undefined as undefined|((text:string)=>Promise<void|false>)}));
// 只替换相机硬件，真实签名面板与WASM二维码接收器照常执行。 / Replace camera hardware only; retain the real panel and WASM QR receiver.
vi.mock('@gmb/scanner-react',async importOriginal=>({...await importOriginal<typeof import('@gmb/scanner-react')>(),ScannerView:({onRawValue}:{onRawValue:(text:string)=>Promise<void|false>})=>{camera.raw=onRawValue;return <p>测试相机</p>;}}));
const local='0x'+'01'.repeat(32),foreign='0x'+'02'.repeat(32),account='0x'+'03'.repeat(32);
const chain:ChainState={genesis:local,country:'CN',timestamp:100_000,peers:[{genesis:foreign,country:'BB'}],assets:[{origin:local,id:null,country:'CN',symbol:'AAA',decimals:2,balance:'1000000'},{origin:foreign,id:42,country:'BB',symbol:'BBB',decimals:18,balance:'10000000000000000000000'}]};
const request:Prepared={genesis:local,account,nonce:0,specVersion:1,transactionVersion:1,callHex:'0x1d03',review:{action:'swap',input:null,output:42,amount:'1000',limit:'99',lpFeeParts:1000},payloadHex:'0x01',signingMessage:'0x02',fee:'0',pqRegistered:false};
beforeEach(()=>{Object.values(api).forEach(fn=>fn.mockReset());api.prepare.mockResolvedValue(request);api.hot.mockResolvedValue({txHash:'0x'+'04'.repeat(32)});api.wallets.mockResolvedValue({wallets:[{accountId:account,name:'测试钱包',signMode:'hot'}],activeAccountId:account});});
it('金额以资产精度精确转换，不接受超精度、浮点特殊值和u128溢出',()=>{
 expect(units('1000',18)).toBe('1000000000000000000000');expect(units('105',2)).toBe('10500');expect(display('10500',2)).toBe('105');expect(display('1',18)).toBe('0.000000000000000001');
 for(const invalid of ['0','-1','1e3','NaN','Infinity'])expect(()=>units(invalid,2)).toThrow();
 expect(()=>units('0.001',2)).toThrow();expect(()=>units((2n**128n).toString(),0)).toThrow();
});
it('外来资产转出传递发行身份及原始最小单位，费用提示仍是发送链本币',async()=>{
 const done=vi.fn();render(<TransferForm chain={chain} account={account} busy={false} onPrepared={done}/>);
 fireEvent.change(screen.getByLabelText('转出资产'),{target:{value:foreign}});fireEvent.change(screen.getByLabelText('接收国家链'),{target:{value:foreign}});fireEvent.change(screen.getByLabelText('接收钱包'),{target:{value:account}});fireEvent.change(screen.getByLabelText('转出金额'),{target:{value:'1000'}});
 fireEvent.click(screen.getByRole('button',{name:'查看并核对转账'}));
 await waitFor(()=>expect(done).toHaveBeenCalledWith(request));
 expect(api.prepare).toHaveBeenCalledWith(account,{kind:'transfer',issuer:foreign,destination:foreign,recipient:account,amount:'1000000000000000000000',expiresAt:3_700_000});
 expect(screen.getByText(/手续费仅扣发送链 AAA/)).toBeTruthy();
});
it('兑换显示上游含LP费报价，最少到账量进入制备请求',async()=>{
 const done=vi.fn();api.quote.mockResolvedValue({amountIn:'1000',amountOut:'99000000000000000000',lpFeeParts:1000});render(<SwapForm chain={chain} account={account} busy={false} onPrepared={done}/>);
 fireEvent.change(screen.getByLabelText('接收资产'),{target:{value:foreign}});fireEvent.change(screen.getByLabelText('支付数量'),{target:{value:'10'}});fireEvent.click(screen.getByRole('button',{name:'获取链上报价'}));
 await waitFor(()=>expect(screen.getByText(/LP费率 0.1%/)).toBeTruthy());
 expect(api.quote).toHaveBeenCalledWith(null,42,'1000');expect(screen.getByLabelText('最少到账数量')).toHaveProperty('value','99');
 fireEvent.click(screen.getByRole('button',{name:'核对兑换'}));await waitFor(()=>expect(done).toHaveBeenCalled());
 expect(api.prepare).toHaveBeenCalledWith(account,{kind:'swap',input:null,output:42,amount:'1000',limit:'99000000000000000000',exactOutput:false});
});
it('没有资金池时只显示真实报价错误，不生成可提交兑换',async()=>{
 api.quote.mockRejectedValue(new Error('无有效资金池报价'));render(<SwapForm chain={chain} account={account} busy={false} onPrepared={vi.fn()}/>);
 fireEvent.change(screen.getByLabelText('接收资产'),{target:{value:foreign}});fireEvent.change(screen.getByLabelText('支付数量'),{target:{value:'1'}});fireEvent.click(screen.getByRole('button',{name:'获取链上报价'}));
 await waitFor(()=>expect(screen.getByRole('alert').textContent).toContain('无有效资金池'));expect(api.prepare).not.toHaveBeenCalled();
});
it('热签审阅显示零额外本币费，连续点击只提交一次',async()=>{
 let complete:(v:{txHash:string})=>void=()=>{};api.hot.mockReturnValue(new Promise(r=>{complete=r;}));const done=vi.fn();render(<SigningFlow request={request} wallet={{accountId:account,name:'测试钱包',signMode:'hot'}} chain={chain} onClose={vi.fn()} onSubmitted={done}/>);
 expect(screen.getByText('额外本币交易费：0 AAA')).toBeTruthy();fireEvent.change(screen.getByLabelText('设备开机密码'),{target:{value:'fixture-password'}});
 const button=screen.getByRole('button',{name:'确认并提交'});fireEvent.click(button);fireEvent.click(button);expect(api.hot).toHaveBeenCalledTimes(1);
 await act(async()=>complete({txHash:'0x04'}));expect(done).toHaveBeenCalledWith({txHash:'0x04'});
});
it('国家切换后迟到的旧链响应不能恢复旧资产或旧签名请求',async()=>{
 let complete:(v:ChainState)=>void=()=>{};api.state.mockReturnValue(new Promise(r=>{complete=r;}));const view=render(<ExchangeSection ready countryCode="CN"/>);
 await waitFor(()=>expect(api.state).toHaveBeenCalled());view.rerender(<ExchangeSection ready={false} countryCode={null}/>);
 await act(async()=>complete(chain));expect(screen.queryByText(/当前国家链：CN/)).toBeNull();expect(screen.getByText(/请先启动节点/)).toBeTruthy();
});

it('冷签沿用原二维码会话并明确离线绿色不证明链上结果',async()=>{
 const requestJson=JSON.stringify({p:'QR_V1',k:1,i:'exchange-review',e:Math.floor(Date.now()/1000)+120,b:{a:0x1d03,g:0,u:'',d:''}});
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
 const records=root?readdirSync(root).filter(name=>name.endsWith('.session.json')).map(name=>({session:JSON.parse(readFileSync(resolve(root,name),'utf8')),prepared:JSON.parse(readFileSync(resolve(root,name.replace('.session.json','.prepared.json')),'utf8')),response:readFileSync(resolve(root,name.replace('.session.json','.response.json')),'utf8')})):[{session:{requestJson:JSON.stringify({p:'QR_V1',k:1,i:'cold-ui',e:Math.floor(Date.now()/1000)+120,b:{a:0x1d03,g:0,u:'',d:''}}),requestId:'cold-ui',expectedPayloadHash:'0x01',callDataHex:'0x1d03',signNonce:0,signBlockNumber:0},prepared:request,response:JSON.stringify({...JSON.parse(readFileSync(resolve(process.cwd(),'../../crates/protocol/tests/sign_response.json'),'utf8')),i:'cold-ui',e:Math.floor(Date.now()/1000)+120})}];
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
