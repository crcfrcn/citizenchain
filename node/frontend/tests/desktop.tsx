import {NoticeCenter, WindowNotice} from '../desktop/help';
// 验证签名弹窗的挂载、内部点击和外部取消交互。 / Verify the mounting, internal click and external cancellation interaction of the signature pop-up window.

import {beforeEach,expect,it,vi} from 'vitest';
import {act,fireEvent,render,screen,within} from '@testing-library/react';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {CitizenSignatureModal} from "../desktop/signing";
import {TransferForm} from '../onchain/transfer';
import {QrSession} from '@citizenchain/protocol';
import {changeLanguage, english, i18n, selectedLanguage, restoreLanguage, refreshDeviceLanguage, languages, resources} from '../client/format';
import {homeNodeApi, onAppApi} from '../control/api';
import ts from 'typescript';
import {readdirSync} from 'node:fs';
beforeEach(async()=>{localStorage.removeItem('citizenchain.language');await changeLanguage('zh-CN');});
const camera = vi.hoisted(() => ({raw: undefined as undefined | ((text:string)=>Promise<void|false>)}));
// 仅替换摄像头组件，其余公开导出使用真实实现。 / Only replace the camera components, and use the real implementation for the rest of the public export.
vi.mock('../exchange/page',()=>({ExchangeSection:()=> <p>跨链交易面板</p>}));
vi.mock('@citizenchain/protocol', async (importOriginal) => ({
  ...await importOriginal<typeof import('@citizenchain/protocol')>(),
  ScannerView: ({onRawValue}:{onRawValue:(text:string)=>Promise<void|false>}) => {camera.raw=onRawValue;return <p>签名内容</p>;},
}));
it('隐藏弹窗不挂载，内部点击不会取消，外部和关闭按钮保留取消动作',()=>{const onCancel=vi.fn(),props={title:'签名',qrValue:'合成请求',onScan:vi.fn(),onScanError:vi.fn(),onCancel};const view=render(<CitizenSignatureModal {...props} open={false}/>);expect(view.container.childElementCount).toBe(0);view.rerender(<CitizenSignatureModal {...props} open/>);fireEvent.click(screen.getByText('签名内容'));expect(onCancel).not.toHaveBeenCalled();fireEvent.click(view.container.querySelector('.citizen-signature-modal-overlay')!);fireEvent.click(screen.getByRole('button',{name:'×'}));expect(onCancel).toHaveBeenCalledTimes(2);});

it('真实分片接收进度位于摄像画面下方，与有效时间使用相同文字样式',async()=>{
 const encoder=await QrSession.open('encode','public-progress'.repeat(300));
 const style=document.createElement('style');style.textContent=readFileSync(resolve(process.cwd(),'desktop/styles.css'),'utf8');document.head.append(style);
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
 const style=document.createElement('style');style.textContent=readFileSync(resolve(process.cwd(),'desktop/styles.css'),'utf8');document.head.append(style);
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
   expect(within(camera as HTMLElement).queryByRole('button',{name:'取消'})).toBeNull();
   const emptyProgress=camera.querySelector('.citizen-signature-meta')!;expect(getComputedStyle(emptyProgress).display).toBe('none');
   expect(getComputedStyle(modal).paddingBottom).toBe(getComputedStyle(modal).paddingLeft);
   fireEvent.click(camera);
   expect(view.container.querySelector('.address-scan-modal-mask')).toBeNull();expect(screen.getByRole('dialog')).toBeTruthy();
   expect(screen.getByLabelText(`第${index}组金额`)).toBeTruthy();
  }
 }finally{view.unmount();style.remove();}
});

// 仅隔离业务页及更新查询；使用真实App验证导航顺序和页面挂载切换。 / Only isolate business pages and update queries; use real apps to verify the navigation order and page mount switching.
import App from '../desktop/app';
vi.mock('../control/index',()=>({HomeNodeSection:()=> <><p>节点首页</p><input aria-label="合成输入"/></>,SettingsSection:()=> <p>设置页面</p>,OtherTabsSection:()=>null}));
vi.mock('../onchain/panel',()=>({TransactionPanel:()=> <p>转账页面</p>,TransactionHistorySection:()=> <section aria-label="交易记录">独立记录页面</section>}));
vi.mock('../control/api',()=>({
 homeNodeApi:{getNodeStatus:async()=>({running:false,state:'stopped'}),getNodeIdentity:async()=>({countryCode:null})},
 settingsApi:{desktopUpdateStatus:async()=>({status:'idle'}),checkDesktopUpdate:async()=>null},
 onAppApi:{modules:async()=>[],open:async()=>{}},
}));
it('十三个入口顺序固定，交易记录独立挂载',async()=>{
 const view=render(<App/>);
 const nav=view.container.querySelector('nav')!;
 expect(Array.from(nav.querySelectorAll('button')).map(x=>x.textContent)).toEqual(['首页','挖矿','链上应用','链上中国','跨链交易','交易记录','国家储委会','省储委会','省储行','清算行','白皮书','公民宪法','设置']);
 expect(screen.queryByRole('region',{name:'交易记录'})).toBeNull();
 fireEvent.click(within(nav).getByRole('button',{name:'交易记录'}));
 expect(screen.getByRole('region',{name:'交易记录'})).toBeTruthy();expect(screen.queryByText('转账页面')).toBeNull();
 expect(within(nav).getByRole('button',{name:'交易记录'}).className).toBe('active');
 fireEvent.click(within(nav).getByRole('button',{name:'首页'}));expect(screen.queryByRole('region',{name:'交易记录'})).toBeNull();view.unmount();
});

it('链上应用在挖矿和链上中国之间，打开页签只读取模块', async () => {
 const modules = vi.spyOn(onAppApi, 'modules').mockResolvedValue([]);
 const open = vi.spyOn(onAppApi, 'open').mockResolvedValue();
 const view = render(<App/>);
 const nav = view.container.querySelector('nav')!;
 const names = Array.from(nav.querySelectorAll('button')).map(button => button.textContent);
 const index = names.indexOf('链上应用');
 expect(names.slice(index - 1, index + 2)).toEqual(['挖矿', '链上应用', '链上中国']);
 fireEvent.click(within(nav).getByRole('button', { name: '链上应用' }));
 expect(await screen.findByRole('region', { name: '链上应用' })).toBeTruthy();
 expect(modules).toHaveBeenCalledOnce();
 expect(open).not.toHaveBeenCalled();
 view.unmount();
});

it('储委会与省储行快捷入口挂在链上中国页签', () => {
 const view = render(<App/>);
 const nav = within(view.container.querySelector('nav')!);
 fireEvent.click(nav.getByRole('button', { name: '链上中国' }));
 const region = screen.getByRole('region', { name: '链上中国模块' });
 const cards = within(region).getAllByRole('button');
 expect(cards.map(card => card.textContent)).toEqual([
  '国家储委会', '省储委会', '省储行', '总统府', '注册局', '立法院', '司法院',
 ]);
 expect(region.querySelector('.onapp-modules [data-module="onstate"]')).toBeNull();
 fireEvent.click(nav.getByRole('button', { name: '链上应用' }));
 expect(screen.queryByRole('region', { name: '链上中国模块' })).toBeNull();
});

it.each(['CN','US'])('切换语言保留实际%s胶囊、表单和节点会话',async country=>{
 vi.spyOn(homeNodeApi,'getNodeStatus').mockResolvedValue({running:true,state:'running',pid:null,lastError:null});
 vi.spyOn(homeNodeApi,'getNodeIdentity').mockResolvedValue({countryCode:country,peerId:null,role:null,genesisHash:null});
 const view=render(<App/>);
 const capsule=await screen.findByLabelText(`国家代码 ${country}`);
 const input=screen.getByLabelText('合成输入');fireEvent.change(input,{target:{value:'100.25'}});
 const reads=vi.mocked(homeNodeApi.getNodeStatus).mock.calls.length;
 expect(screen.getByRole('button',{name:'选择语言'}).textContent).toContain('简体中文');
 const languageIcon=screen.getByRole('button',{name:'选择语言'}).querySelector('svg')!;
 expect(languageIcon).not.toBeNull();expect(languageIcon.getAttribute('stroke')).toBe('currentColor');
 expect(languageIcon.getAttribute('aria-hidden')).toBe('true');expect(languageIcon.getAttribute('width')).toBe('16');
 fireEvent.click(screen.getByRole('button',{name:'选择语言'}));
 fireEvent.click(screen.getByRole('menuitemradio',{name:'English'}));
 expect(await screen.findByRole('button',{name:'Select language'})).toBeTruthy();
 expect(view.container.querySelector('.app-brand')!.textContent).toBe(`CitizenChain${country}`);
 expect(screen.getByLabelText(`Country code ${country}`)).toBe(capsule);
 expect(view.container.querySelector('.country-code-capsule')).toBe(capsule);
 expect(screen.getByRole('button',{name:'Select language'}).querySelector('svg')).toBe(languageIcon);
 expect((screen.getByLabelText('合成输入') as HTMLInputElement).value).toBe('100.25');
 expect(screen.getByLabelText('合成输入')).toBe(input);
 expect(vi.mocked(homeNodeApi.getNodeStatus).mock.calls.length).toBe(reads);
 expect(document.documentElement.lang).toBe('en');expect(document.title).toBe('CitizenChain');
 expect(localStorage.getItem('citizenchain.language')).toBe('en');expect(selectedLanguage()).toBe('en');
 fireEvent.click(screen.getByRole('button',{name:'Select language'}));
 fireEvent.click(screen.getByRole('menuitemradio',{name:'简体中文'}));
 expect(await screen.findByRole('button',{name:'选择语言'})).toBeTruthy();
 expect(view.container.querySelector('.app-brand')!.textContent).toBe(`公民链${country}`);
 expect(screen.getByLabelText(`国家代码 ${country}`)).toBe(capsule);
});

it('切换语言保留当前Tab，并支持键盘和外部关闭',async()=>{
 const view=render(<App/>);fireEvent.click(screen.getByRole('button',{name:'交易记录'}));
 const picker=screen.getByRole('button',{name:'选择语言'});fireEvent.click(picker);
 const menu=screen.getByRole('menu');
 expect(document.activeElement).toBe(screen.getByRole('menuitemradio',{name:'简体中文'}));
 fireEvent.keyDown(menu,{key:'ArrowDown'});
 expect(document.activeElement).toBe(screen.getByRole('menuitemradio',{name:languages[1].label}));
 fireEvent.keyDown(menu,{key:'End'});expect(document.activeElement).toBe(screen.getByRole('menuitemradio',{name:languages[languages.length-1].label}));
 fireEvent.keyDown(menu,{key:'Home'});expect(document.activeElement).toBe(screen.getByRole('menuitemradio',{name:resources['zh-CN'].translation.followSystem}));
 fireEvent.keyDown(menu,{key:'Escape'});expect(screen.queryByRole('menu')).toBeNull();expect(document.activeElement).toBe(picker);
 fireEvent.click(picker);fireEvent.pointerDown(document.body);expect(screen.queryByRole('menu')).toBeNull();
 fireEvent.click(picker);fireEvent.click(screen.getByRole('menuitemradio',{name:'English'}));
 expect((await screen.findByRole('button',{name:'Transactions'})).className).toBe('active');
 expect(view.container.querySelector('.home-dual-panel')).toBeNull();
 expect(view.container.querySelector('.language-picker')!.hasAttribute('data-tauri-drag-region')).toBe(false);
});

it('首次及无效语言跟随设备，存储受限仍保留本次手动选择',async()=>{
 const device=vi.spyOn(navigator,'languages','get').mockReturnValue(['fr-CA']);
 localStorage.removeItem('citizenchain.language');await restoreLanguage();expect(selectedLanguage()).toBeNull();expect(i18n.language).toBe('fr');
 localStorage.setItem('citizenchain.language','unknown');await restoreLanguage();expect(selectedLanguage()).toBeNull();
 const get=vi.spyOn(Storage.prototype,'getItem').mockImplementation(()=>{throw Error('disabled');});
 await restoreLanguage();expect(selectedLanguage()).toBeNull();get.mockRestore();
 const set=vi.spyOn(Storage.prototype,'setItem').mockImplementation(()=>{throw Error('disabled');});
 await changeLanguage('en');expect(i18n.t('公民链')).toBe('CitizenChain');expect(selectedLanguage()).toBe('en');
 device.mockReturnValue(['de-DE']);await refreshDeviceLanguage();expect(i18n.language).toBe('en');set.mockRestore();
 await changeLanguage(null);expect(selectedLanguage()).toBeNull();expect(i18n.language).toBe('de');expect(localStorage.getItem('citizenchain.language')).toBeNull();device.mockRestore();
});

it.skipIf(process.env.CITIZENCHAIN_STRICT_LANGUAGE!=='1')('所有已接入的静态界面文案均交付英文',()=>{
 const root=resolve(process.cwd());let checked=0;
 const missing:string[]=[];
 for(const file of readdirSync(root,{recursive:true}).map(String).filter(file=>/\.tsx?$/.test(file)&&!(/^(tests|node_modules|dist|target)\//.test(file)))){
  const source=ts.createSourceFile(file,readFileSync(resolve(root,file),'utf8'),ts.ScriptTarget.Latest,true);
  function check(node:ts.Node){
   if(ts.isStringLiteral(node)||ts.isNoSubstitutionTemplateLiteral(node)){
    if(/[\u3400-\u9fff]/.test(node.text)||node.text==='reviewDeregisterOffbank'){
     checked++;
     if(!Object.prototype.hasOwnProperty.call(english,node.text))missing.push(file+':'+(source.getLineAndCharacterOfPosition(node.getStart(source)).line+1)+' '+node.text);
    }
   }else if(ts.isConditionalExpression(node)){check(node.whenTrue);check(node.whenFalse);}
   else if(ts.isParenthesizedExpression(node))check(node.expression);
   else if(ts.isBinaryExpression(node)&&[ts.SyntaxKind.QuestionQuestionToken,ts.SyntaxKind.BarBarToken,ts.SyntaxKind.AmpersandAmpersandToken].some(kind=>kind===node.operatorToken.kind)){
    check(node.left);check(node.right);
   }
  }
  function visit(node:ts.Node){
   if(ts.isCallExpression(node)&&['t','i18n.t'].includes(node.expression.getText(source))&&node.arguments[0])check(node.arguments[0]);
   ts.forEachChild(node,visit);
  }
  visit(source);
 }
 expect(checked).toBeGreaterThan(500);
 expect(missing).toEqual([]);
});

it('国别代码胶囊保持14px居中',()=>{
 const root=resolve(process.cwd());
 const styles=readFileSync(resolve(root,'desktop/styles.css'),'utf8');
 expect(styles).toMatch(/\.country-code-capsule \{[^}]*height:14px/);
 expect(styles).toMatch(/\.country-code-capsule > span \{[^}]*scale\(\.8\)/);
});


it('可用语言逐项切换和恢复，允许词条回退',async()=>{
 expect(languages).toHaveLength(17);expect(languages.map(x=>x.code).sort()).toEqual(Object.keys(resources).sort());
 const view=render(<App/>);
 for(const item of languages){
  const pack=resources[item.code].translation;expect(Object.keys(pack).sort()).toEqual(Object.keys(english).sort());
  await act(()=>changeLanguage(item.code));expect(selectedLanguage()).toBe(item.code);expect(document.documentElement.lang).toBe(item.code);
  expect(view.container.querySelector('.app-brand')!.textContent).toContain(pack['公民链']);
  expect(view.container.querySelector('.language-button')!.textContent).toBe(item.label);
  expect(document.documentElement.dir).toBe(item.code==='ar'?'rtl':'ltr');
 }
 localStorage.setItem('citizenchain.language','__proto__');await act(()=>restoreLanguage());expect(selectedLanguage()).toBeNull();
});

it('语言菜单使用线条箭头，macOS名称紧随原生按钮右侧并保持同排',()=>{
 const view=render(<App/>),button=screen.getByRole('button',{name:'选择语言'});
 expect(button.querySelectorAll('svg')).toHaveLength(2);expect(button.textContent).not.toMatch(/[▾▼▸]/);
 for(const icon of button.querySelectorAll('svg'))expect(icon.getAttribute('fill')).toBe('none');
 const style=document.createElement('style');style.textContent=readFileSync(resolve(process.cwd(),'desktop/styles.css'),'utf8');document.head.append(style);
 try{const page=view.container.querySelector('.page')!;page.classList.add('platform-macos');expect(getComputedStyle(page).paddingTop).toBe('16px');const bar=page.querySelector('.app-titlebar')!;expect(getComputedStyle(bar).paddingLeft).toBe('80px');expect(getComputedStyle(bar).marginTop).toBe('-16px');expect(getComputedStyle(bar).height).toBe('44px');expect(getComputedStyle(page.querySelector('.app-brand')!).paddingRight).toBe('36px');
 const capsule=document.createElement('span');capsule.className='country-code-capsule';capsule.innerHTML='<span>CN</span>';page.querySelector('.app-brand')!.append(capsule);
 const brand=getComputedStyle(page.querySelector('.app-brand')!);
 expect(brand.height).toBe('32px');expect(brand.alignSelf).toBe('flex-start');expect(brand.alignItems).toBe('center');
 expect(getComputedStyle(button).height).toBe('28px');
 expect(getComputedStyle(page.querySelector('.language-picker')!).transform).toBe('translateY(8px)');
 expect(getComputedStyle(capsule).top).toBe('50%');expect(getComputedStyle(capsule).transform).toBe('translateY(-50%)');expect(getComputedStyle(capsule).height).toBe('14px');expect(getComputedStyle(capsule).alignItems).toBe('center');expect(getComputedStyle(capsule).paddingTop).toBe(getComputedStyle(capsule).paddingBottom);
 }finally{style.remove();}
});


it('设备首项和共享排序保留菜单键盘、选中与关闭交互',async()=>{
 const device=vi.spyOn(navigator,'languages','get').mockReturnValue(['en-GB']);localStorage.removeItem('citizenchain.language');await restoreLanguage();
 const view=render(<App/>);fireEvent.click(screen.getByRole('button',{name:'Select language'}));
 const items=screen.getAllByRole('menuitemradio');expect(items).toHaveLength(18);expect(items[0].getAttribute('aria-checked')).toBe('true');
 expect(items.slice(1).map(item=>item.getAttribute('lang'))).toEqual(languages.map(item=>item.code));
 fireEvent.click(screen.getByRole('menuitemradio',{name:'简体中文'}));expect(await screen.findByRole('button',{name:'选择语言'})).toBeTruthy();expect(selectedLanguage()).toBe('zh-CN');
 device.mockReturnValue(['de-DE']);await act(async()=>{window.dispatchEvent(new Event('languagechange'));});expect(i18n.language).toBe('zh-CN');
 fireEvent.click(screen.getByRole('button',{name:'选择语言'}));fireEvent.click(screen.getByRole('menuitemradio',{name:resources['zh-CN'].translation.followSystem}));
 expect(await screen.findByRole('button',{name:resources.de.translation['选择语言']})).toBeTruthy();expect(selectedLanguage()).toBeNull();expect(i18n.language).toBe('de');expect(view.container.querySelector('.language-menu')).toBeNull();device.mockRestore();
});

it('窗口顶部通知共用一处，替换后重新计时，三秒隐藏且重试保留',async()=>{
 vi.useFakeTimers();
 const frame=(text:string)=><NoticeCenter><WindowNotice>{text}<button>重试</button></WindowNotice></NoticeCenter>;
 const view=render(frame('第一条'));
 try{
  expect(screen.getAllByRole('alert')).toHaveLength(1);
  await act(async()=>vi.advanceTimersByTimeAsync(1200));
  view.rerender(frame('第二条'));
  expect(screen.getByRole('alert').textContent).toBe('第二条');
  await act(async()=>vi.advanceTimersByTimeAsync(2999));
  expect(screen.getAllByRole('alert')).toHaveLength(1);
  await act(async()=>vi.advanceTimersByTimeAsync(1));
  expect(screen.queryByRole('alert')).toBeNull();
  expect(screen.getByRole('button',{name:'重试'})).toBeTruthy();
 }finally{view.unmount();vi.useRealTimers();}
});
