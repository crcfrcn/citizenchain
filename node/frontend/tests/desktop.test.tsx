// 验证签名弹窗的挂载、内部点击和外部取消交互。 / Verify the mounting, internal click and external cancellation interaction of the signature pop-up window.

import {expect,it,vi} from 'vitest';
import {act,fireEvent,render,screen,within} from '@testing-library/react';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {CitizenSignatureModal} from "../desktop/signing";
import {TransferForm} from '../onchain/TransferForm';
import {QrSession} from '@gmb/scanner-react';
const camera = vi.hoisted(() => ({raw: undefined as undefined | ((text:string)=>Promise<void|false>)}));
// 仅替换摄像头组件，其余公开导出使用真实实现。 / Only replace the camera components, and use the real implementation for the rest of the public export.
vi.mock('../exchange/Section',()=>({ExchangeSection:()=> <p>跨链面板</p>}));
vi.mock('@gmb/scanner-react', async (importOriginal) => ({
  ...await importOriginal<typeof import('@gmb/scanner-react')>(),
  ScannerView: ({onRawValue}:{onRawValue:(text:string)=>Promise<void|false>}) => {camera.raw=onRawValue;return <p>签名内容</p>;},
}));
it('隐藏弹窗不挂载，内部点击不会取消，外部和关闭按钮保留取消动作',()=>{const onCancel=vi.fn(),props={title:'签名',qrValue:'合成请求',onScan:vi.fn(),onScanError:vi.fn(),onCancel};const view=render(<CitizenSignatureModal {...props} open={false}/>);expect(view.container.childElementCount).toBe(0);view.rerender(<CitizenSignatureModal {...props} open/>);fireEvent.click(screen.getByText('签名内容'));expect(onCancel).not.toHaveBeenCalled();fireEvent.click(view.container.querySelector('.citizen-signature-modal-overlay')!);fireEvent.click(screen.getByRole('button',{name:'×'}));expect(onCancel).toHaveBeenCalledTimes(2);});

it('真实分片接收进度位于摄像画面下方，与有效时间使用相同文字样式',async()=>{
 const encoder=await QrSession.open('encode','public-progress'.repeat(300));
 const style=document.createElement('style');style.textContent=readFileSync(resolve(process.cwd(),'desktop/global.css'),'utf8');document.head.append(style);
 const view=render(<CitizenSignatureModal open title="合成签名" qrValue="public-request" countdownSeconds={300} onScan={vi.fn()} onScanError={vi.fn()} onCancel={vi.fn()}/>);
 try{
  await act(async()=>{await camera.raw!(encoder.next().text);});
  const progress=screen.getByText(/^正在接收签名 \d+%$/),time=screen.getByText('有效时间: 300 秒');
  expect(view.container.querySelector('.qr-scanner-wrapper')!.contains(progress)).toBe(false);
  expect(progress.className).toBe(time.parentElement!.className);
  expect(getComputedStyle(progress).fontSize).toBe(getComputedStyle(time.parentElement!).fontSize);
  expect(progress.previousElementSibling?.className).toBe('qr-scanner-wrapper');
 }finally{encoder.close();view.unmount();style.remove();}
});

it('批量默认组及新增组的真实扫码弹层均高于批量弹窗，关闭扫码后保留原弹窗',()=>{
 const style=document.createElement('style');style.textContent=readFileSync(resolve(process.cwd(),'desktop/global.css'),'utf8');document.head.append(style);
 const view=render(<TransferForm activeWallet={{name:'合成钱包',signMode:'cold',accountId:'0x'+'11'.repeat(32)}} balance="100000" onSubmit={vi.fn()}/>);
 try{
  fireEvent.click(screen.getByRole('button',{name:'批量转账'}));fireEvent.click(screen.getByRole('button',{name:'添加'}));
  for(const index of [1,2]){
   fireEvent.click(screen.getByTitle(`扫描第${index}组地址`));
   const camera=view.container.querySelector('.address-scan-modal-mask')!,batch=view.container.querySelector('.wallet-manager-modal-mask')!;
   expect(camera.parentElement).toBe(batch.parentElement);
   expect(Number(getComputedStyle(camera).zIndex)).toBeGreaterThan(Number(getComputedStyle(batch).zIndex));
   expect(within(camera as HTMLElement).getByText('签名内容')).toBeTruthy();
   const modal=camera.querySelector('.address-scan-modal')!,title=within(camera as HTMLElement).getByText('扫描收款地址二维码'),preview=camera.querySelector('.qr-scanner-wrapper')!;
   expect(getComputedStyle(preview).aspectRatio).toBe('1 / 1');expect(getComputedStyle(preview).width).toBe('320px');expect(getComputedStyle(preview).height).toBe('auto');
   expect(getComputedStyle(title).marginTop).toBe('0px');expect(getComputedStyle(title).marginBottom).toBe(getComputedStyle(modal).paddingTop);
   const rule=Array.from(style.sheet!.cssRules).find(rule=>rule instanceof CSSStyleRule && rule.selectorText==='.qr-scanner-frame') as CSSStyleRule;expect(rule.style.width).toBe('calc(100% - 32px)');expect(rule.style.height).toBe(rule.style.width);
   fireEvent.click(within(camera as HTMLElement).getByRole('button',{name:'取消'}));
   expect(view.container.querySelector('.address-scan-modal-mask')).toBeNull();expect(screen.getByRole('dialog')).toBeTruthy();
   expect(screen.getByLabelText(`第${index}组金额`)).toBeTruthy();
  }
 }finally{view.unmount();style.remove();}
});

// 仅隔离业务页及更新查询；使用真实App验证导航顺序和页面挂载切换。 / Only isolate business pages and update queries; use real apps to verify the navigation order and page mount switching.
import App from '../desktop/App';
vi.mock('../control/index',()=>({HomeNodeSection:()=> <p>节点首页</p>,SettingsSection:()=> <p>设置页面</p>,OtherTabsSection:()=>null}));
vi.mock('../onchain/TransactionPanel',()=>({TransactionPanel:()=> <p>转账页面</p>,TransactionHistorySection:()=> <section aria-label="交易记录">独立记录页面</section>}));
vi.mock('../control/api',()=>({homeNodeApi:{getNodeStatus:async()=>({running:false,state:'stopped'}),getNodeIdentity:async()=>({countryCode:null})},settingsApi:{desktopUpdateStatus:async()=>({status:'idle'}),checkDesktopUpdate:async()=>null}}));
it('交易记录tab位于跨链右侧挖矿左侧，切换时独立挂载并移除首页面板',async()=>{
 const view=render(<App/>);
 const nav=view.container.querySelector('nav')!;
 expect(Array.from(nav.querySelectorAll('button')).slice(0,5).map(x=>x.textContent)).toEqual(['首页','跨链','交易记录','挖矿','国家储委会']);
 expect(screen.queryByRole('region',{name:'交易记录'})).toBeNull();
 fireEvent.click(within(nav).getByRole('button',{name:'交易记录'}));
 expect(screen.getByRole('region',{name:'交易记录'})).toBeTruthy();expect(screen.queryByText('转账页面')).toBeNull();
 expect(within(nav).getByRole('button',{name:'交易记录'}).className).toBe('active');
 fireEvent.click(within(nav).getByRole('button',{name:'首页'}));expect(screen.queryByRole('region',{name:'交易记录'})).toBeNull();view.unmount();
});
