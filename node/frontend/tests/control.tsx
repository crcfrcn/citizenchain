// 验证节点控制IPC、失败不重放及精确发行金额和安装更新入口。 / Verify the node control IPC, failure does not replay and accurate issuance amount and install-update availability.

import {beforeEach, expect, it, vi} from 'vitest';
import {existsSync, readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
const desktopStyles=readFileSync(`${process.cwd()}/desktop/styles.css`,'utf8');
import iconPalette from './icons.json';
import {homeNodeApi} from '../control/api';
const mocks=vi.hoisted(()=>({invoke:vi.fn(), moduleInvoke:vi.fn()}));
vi.mock('@tauri-apps/api/core', async importOriginal => {
  const actual = await importOriginal<typeof import('@tauri-apps/api/core')>();
  return { ...actual, invoke: mocks.moduleInvoke, Channel: class { onmessage?: (event: unknown) => void; } };
});
vi.mock('../client/tauri',()=>({invoke:mocks.invoke,sanitizeError:(error:unknown)=>String(error)}));
const api=homeNodeApi as unknown as Record<string,(...args:unknown[])=>Promise<unknown>>;
beforeEach(()=>{mocks.invoke.mockReset();mocks.moduleInvoke.mockReset().mockResolvedValue({});});
it("getNodeStatus保留唯一IPC合同且返回真实回执", async () => { const receipt = { receipt: '合成回执' }; mocks.invoke.mockResolvedValueOnce(receipt); await expect(api["getNodeStatus"](...[])).resolves.toBe(receipt); expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("get_node_status"); });
it("startNode保留唯一IPC合同且返回真实回执", async () => { const receipt = { receipt: '合成回执' }; mocks.invoke.mockResolvedValueOnce(receipt); await expect(api["startNode"](...[])).resolves.toBe(receipt); expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("start_node"); });
it("stopNode保留唯一IPC合同且返回真实回执", async () => { const receipt = { receipt: '合成回执' }; mocks.invoke.mockResolvedValueOnce(receipt); await expect(api["stopNode"](...[])).resolves.toBe(receipt); expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("stop_node"); });
it("getTotalIssuance保留唯一IPC合同且返回真实回执", async () => { const receipt = { receipt: '合成回执' }; mocks.invoke.mockResolvedValueOnce(receipt); await expect(api["getTotalIssuance"](...[])).resolves.toBe(receipt); expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("get_total_issuance"); });
it('IPC失败保留拒绝状态且不自动重放', async()=>{const failure=new Error('合成失败');mocks.invoke.mockRejectedValueOnce(failure);await expect(api["getNodeStatus"](...[])).rejects.toBe(failure);expect(mocks.invoke).toHaveBeenCalledOnce();});

import {hasDesktopUpdate} from '../control/update';
it.each(['checking','unavailable','error'] as const)('状态%s不显示安装更新入口', status => { expect(hasDesktopUpdate({status})).toBe(false); });
it('已发现新版显示安装更新入口', () => { expect(hasDesktopUpdate({status:'available'})).toBe(true); });

import {act, fireEvent, render, screen, waitFor, within} from '@testing-library/react';
import {IssuanceSection} from '../control/issuance';
import {HomeNodeSection} from '../control/node';
import {OtherTabsSection} from '../control/docs';
import {OnAppPlatformSection} from '../control/onapp';
import type {NodeStatus} from '../control/types';

it.each([
  { id: 'tuyufood', name: '途遇餐饮', url: 'https://food.tuyulove.com' },
  { id: 'tuyutour', name: '途遇旅行', url: 'https://tour.tuyulove.com' },
])('$name图标显示模块名称，点击只提交模块 ID', async ({ id, name, url }) => {
  const iconData = 'data:image/png;base64,iVBORw0KGgo=';
  mocks.invoke.mockImplementation(async (command: string) => {
    if (command === 'get_onapp_modules') {
      return [{ id, name, icon: `${id}.png`, iconData, url }];
    }
  });
  render(<OnAppPlatformSection />);
  const icon = await screen.findByRole('button', { name });
  expect(icon.querySelector('img')?.getAttribute('src')).toBe(iconData);
  expect(screen.queryByRole('switch')).toBeNull();
  expect(screen.queryByRole('checkbox')).toBeNull();
  fireEvent.click(icon);
  await waitFor(() => expect(mocks.invoke).toHaveBeenLastCalledWith('open_onapp_module', { moduleId: id }));
});

function stubDownloadDialog(entry: HTMLElement) {
  const id = entry.getAttribute('aria-controls');
  const dialog = id ? document.getElementById(id) : null;
  if (!(dialog instanceof HTMLDialogElement)) throw new Error('缺少平台选择弹窗');
  Object.defineProperties(dialog, {
    showModal: { value() { dialog.open = true; dialog.querySelector('button')?.focus(); } },
    close: { value() { dialog.open = false; dialog.dispatchEvent(new Event('close')); } },
  });
  return dialog;
}

it('员工端弹窗的四个平台都只显示未发布提示', async () => {
  mocks.invoke.mockResolvedValue([]);
  render(<OnAppPlatformSection />);
  const entry = screen.getByRole('button', { name: '途遇工作端' });
  const dialog = stubDownloadDialog(entry);
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith('get_onapp_modules'));
  expect(entry.dataset.module).toBe('tuyuwork');
  expect(entry.querySelector('image')?.getAttribute('href')).toContain('tuyu-mark.png');
  expect(screen.queryByRole('dialog')).toBeNull();

  const platforms = ['iOS', 'Android', 'macOS', 'Windows'];
  for (const platform of platforms) {
    fireEvent.click(entry);
    const chooser = within(screen.getByRole('dialog', { name: '途遇工作端' }));
    expect(chooser.getAllByRole('button').map(button => button.lastElementChild?.textContent)).toEqual(platforms);
    expect(document.activeElement).toBe(dialog.querySelector('.onapp-download-options'));
    expect(dialog.dataset.placement).toBe('below');
    expect(chooser.queryByRole('status')).toBeNull();
    fireEvent.click(chooser.getByRole('button', { name: `途遇工作端 ${platform}` }));
    expect(chooser.getByRole('status').textContent).toBe('途遇工作端尚未正式发布，敬请期待。');
    expect(chooser.queryByRole('link')).toBeNull();
    fireEvent.click(dialog);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(entry);
  }
  expect(mocks.invoke).toHaveBeenCalledTimes(1);
});

it('途遇入口对应独立tuyulove产品且只提供iOS与Android', async () => {
  mocks.invoke.mockResolvedValue([]);
  render(<OnAppPlatformSection />);
  const entry=screen.getByRole('button',{name:'途遇'});
  expect(entry.dataset.module).toBe('tuyulove');
  expect(entry.querySelector('img')?.getAttribute('src')).toContain('tuyu-mark.png');
  const dialog=stubDownloadDialog(entry);
  for(const platform of ['iOS','Android']){
    fireEvent.click(entry);
    const chooser=within(screen.getByRole('dialog',{name:'途遇'}));
    expect(chooser.getAllByRole('button').map(button=>button.lastElementChild?.textContent)).toEqual(['iOS','Android']);
    fireEvent.click(chooser.getByRole('button',{name:'途遇 '+platform}));
    expect(chooser.getByRole('status').textContent).toBe('途遇尚未正式发布，敬请期待。');
    fireEvent.click(dialog);
  }
  expect(mocks.invoke).not.toHaveBeenCalledWith('open_onapp_module',expect.anything());
});

it('司机端紧随工作端且仅提供两个移动平台', async () => {
  mocks.invoke.mockResolvedValue([]);
  render(<OnAppPlatformSection />);
  const work=screen.getByRole('button',{name:'途遇工作端'});
  const driver=screen.getByRole('button',{name:'途遇司机端'});
  expect(work.compareDocumentPosition(driver) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(driver.dataset.module).toBe('tuyudriver');
  // 司机端与其它途遇入口共用品牌资源，不能再出现手绘方向盘。
  expect(driver.querySelector('image')?.getAttribute('href')).toBe(work.querySelector('image')?.getAttribute('href'));
  expect(driver.querySelector('image')?.getAttribute('href')).toContain('tuyu-mark.png');
  expect(driver.querySelector('circle, path')).toBeNull();
  expect(driver.querySelector('filter')?.id).not.toBe(work.querySelector('filter')?.id);
  const dialog=stubDownloadDialog(driver);
  fireEvent.click(driver);
  const chooser=within(screen.getByRole('dialog',{name:'途遇司机端'}));
  expect(chooser.getAllByRole('button').map(button=>button.lastElementChild?.textContent)).toEqual(['iOS','Android']);
  fireEvent.click(chooser.getByRole('button',{name:'途遇司机端 iOS'}));
  expect(chooser.getByRole('status').textContent).toBe('途遇司机端尚未正式发布，敬请期待。');
  fireEvent.click(dialog);
  expect(document.activeElement).toBe(driver);
  expect(mocks.invoke).not.toHaveBeenCalledWith('open_onapp_module',expect.anything());
});

it('清算银行只通过模块标识打开管理工作台',async()=>{
  mocks.invoke.mockImplementation(async(command:string)=>{
    if(command==='get_onapp_modules')return [{id:'offbank',name:'清算银行',iconData:'data:image/png;base64,iVBORw0KGgo='}];
    if(command==='open_onapp_module')return;
    throw Error(command);
  });
  render(<OnAppPlatformSection/>);
  fireEvent.click(await screen.findByRole('button',{name:'清算银行'}));
  await waitFor(()=>expect(mocks.invoke).toHaveBeenCalledWith('open_onapp_module',{moduleId:'offbank'}));
});

it('途遇、公民和公民钱包依次紧随私权机构，各有两个移动平台', async () => {
  const iconData = 'data:image/png;base64,iVBORw0KGgo=';
  mocks.invoke.mockResolvedValue([
    { id: 'offbank', name: '清算银行', iconData },
    { id: 'personal', name: '个人应用', iconData },
    { id: 'private', name: '私权机构', iconData },
    { id: 'tuyufood', name: '途遇餐饮', iconData },
  ]);
  const { container } = render(<OnAppPlatformSection />);
  await screen.findByRole('button', { name: '私权机构' });
  expect([...container.querySelectorAll<HTMLButtonElement>('.onapp-open')].map(button => button.dataset.module))
    .toEqual(['offbank', 'personal', 'private', 'tuyulove', 'citizenapp', 'citizenwallet', 'tuyufood', 'tuyuwork', 'tuyudriver']);
  for (const image of container.querySelectorAll('.onapp-icon img')) {
    expect(image.getAttribute('width')).toBe('50');
    expect(image.getAttribute('height')).toBe('50');
  }

  const citizenLogo = screen.getByRole('button', { name: '公民' }).querySelector('img')?.getAttribute('src');
  expect(citizenLogo).toContain('citizenapp-mark.png');
  expect(screen.getByRole('button', { name: '公民钱包' }).querySelector('img')?.getAttribute('src')).toBe(citizenLogo);

  for (const name of ['公民', '公民钱包']) {
    const entry = screen.getByRole('button', { name });
    const dialog = stubDownloadDialog(entry);
    for (const platform of ['iOS', 'Android']) {
      fireEvent.click(entry);
      const chooser = within(screen.getByRole('dialog', { name }));
      expect(chooser.getAllByRole('button').map(button => button.lastElementChild?.textContent))
        .toEqual(['iOS', 'Android']);
      expect(chooser.queryByRole('status')).toBeNull();
      fireEvent.click(chooser.getByRole('button', { name: `${name} ${platform}` }));
      expect(chooser.getByRole('status').textContent).toBe(`${name}尚未正式发布，敬请期待。`);
      expect(chooser.queryByRole('link')).toBeNull();
      fireEvent.click(dialog);
    }
  }
  expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith('get_onapp_modules');
});

it.each(['公民', '公民钱包', '途遇工作端'])('%s 弹窗空间不足时向上展开，箭头仍指向图标', async name => {
  mocks.invoke.mockResolvedValue([]);
  render(<OnAppPlatformSection />);
  const entry = screen.getByRole('button', { name });
  const dialog = stubDownloadDialog(entry);
  await waitFor(() => expect(mocks.invoke).toHaveBeenCalledOnce());
  const anchor = vi.spyOn(entry, 'getBoundingClientRect').mockReturnValue(
    new DOMRect(window.innerWidth - 55, window.innerHeight - 72, 40, 44),
  );
  vi.spyOn(dialog, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, 0, 278, 140));
  fireEvent.click(entry);
  expect(dialog.dataset.placement).toBe('above');
  expect(dialog.style.bottom).toBe('80px');
  expect(dialog.style.getPropertyValue('--onapp-popover-arrow-x')).toBe('255px');
  expect(document.activeElement).toBe(dialog.querySelector('.onapp-download-options'));
  expect(dialog.querySelector('button')).not.toBe(document.activeElement);
  const outline = dialog.querySelector('.onapp-download-outline path');
  expect(outline?.getAttribute('d')).toMatch(/^M[^M]+Z$/);
  expect(outline?.getAttribute('transform')).toBe('translate(0 140) scale(1 -1)');

  fireEvent.click(dialog);
  anchor.mockReturnValue(new DOMRect(40, 20, 40, 44));
  fireEvent.click(entry);
  expect(dialog.dataset.placement).toBe('below');
  expect(outline?.getAttribute('d')).toMatch(/^M[^M]+Z$/);
  expect(outline?.getAttribute('transform')).toBeNull();
});

it('节点模式显示已选值和实际运行值，保存后不伪报即时切换',async()=>{
 const {NodeModeSection}=await vi.importActual<typeof import('../control/mode')>('../control/mode');
 const options=[
  {mode:'canon' as const,label:'归档全节点',implementationStatus:'active' as const,enabled:true,description:'保留全部主链历史，清理淘汰分叉。'},
  {mode:'pruned' as const,label:'剪裁全节点',implementationStatus:'active' as const,enabled:true,description:'保留最近128个最终块的数据，减少存储占用。'},
 ];
 const onUpdated=vi.fn();
 const initial={selectedMode:'canon' as const,effectiveMode:'canon' as const,options};
 const receipt={selectedMode:'pruned' as const,effectiveMode:'canon' as const,options};
 mocks.invoke.mockResolvedValue(receipt);
 const view=render(<NodeModeSection nodeMode={initial} onUpdated={onUpdated}/>);
 expect(screen.getByRole('button',{name:/剪裁全节点/}).hasAttribute('disabled')).toBe(false);
 fireEvent.click(screen.getByRole('button',{name:/剪裁全节点/}));
 await waitFor(()=>expect(onUpdated).toHaveBeenCalledWith(receipt));
 expect(mocks.invoke).toHaveBeenCalledWith('set_node_mode',{mode:'pruned'});
 view.rerender(<NodeModeSection nodeMode={receipt} onUpdated={onUpdated}/>);
 expect(screen.getByText('已保存，重启节点后生效。')).toBeTruthy();
 expect(screen.getByText(/当前运行：/).textContent).toContain('归档全节点');
 expect(screen.getByRole('button',{name:/剪裁全节点/}).getAttribute('aria-pressed')).toBe('true');
 view.unmount();
});

it('节点模式保存失败保留错误，未运行状态不冒充已启动',async()=>{
 const {NodeModeSection}=await vi.importActual<typeof import('../control/mode')>('../control/mode');
 const options=[{mode:'canon' as const,label:'归档全节点',implementationStatus:'active' as const,enabled:true,description:'保留全部主链历史，清理淘汰分叉。'},
 {mode:'pruned' as const,label:'剪裁全节点',implementationStatus:'active' as const,enabled:true,description:'保留最近128个最终块的数据，减少存储占用。'}];
 const onUpdated=vi.fn();mocks.invoke.mockRejectedValue(new Error('保存失败'));
 const view=render(<NodeModeSection nodeMode={{selectedMode:'canon',effectiveMode:null,options}} onUpdated={onUpdated}/>);
 expect(screen.getByText(/当前运行：/).textContent).toContain('未运行');
 fireEvent.click(screen.getByRole('button',{name:/剪裁全节点/}));
 await screen.findByText(/保存失败/);expect(onUpdated).not.toHaveBeenCalled();
 view.unmount();
});

it('引导或最终性身份锁定归档，剪裁按钮禁用且不伪报当前运行模式',async()=>{
 const {NodeModeSection}=await vi.importActual<typeof import('../control/mode')>('../control/mode');
 const options=[
  {mode:'canon' as const,label:'归档全节点',implementationStatus:'active' as const,enabled:true,description:'保留全部主链历史，清理淘汰分叉。'},
  {mode:'pruned' as const,label:'剪裁全节点',implementationStatus:'active' as const,enabled:false,description:'保留最近128个最终块的数据，减少存储占用。'},
 ];
 const onUpdated=vi.fn();
 const view=render(<NodeModeSection nodeMode={{selectedMode:'canon',effectiveMode:'pruned',options}} onUpdated={onUpdated}/>);
 const pruned=screen.getByRole('button',{name:/剪裁全节点/});
 expect(pruned.hasAttribute('disabled')).toBe(true);
 expect(screen.getByRole('button',{name:/归档全节点/}).getAttribute('aria-pressed')).toBe('true');
 expect(screen.getByText(/当前运行：/).textContent).toContain('剪裁全节点');
 fireEvent.click(pruned);
 expect(mocks.invoke).not.toHaveBeenCalled();
 expect(onUpdated).not.toHaveBeenCalled();
 view.unmount();
});

const runningNode: NodeStatus = {running:true,state:'running',pid:1,lastError:null};
const stoppedNode: NodeStatus = {running:false,state:'stopped',pid:null,lastError:null};
const homeReceipts: Record<string, unknown> = {
  get_chain_status: {blockHeight:10,finalizedHeight:9,syncing:false,specVersion:1,transactionVersion:1,nodeVersion:'1.0.3'},
  get_node_identity: {peerId:null,role:null,genesisHash:null},
  get_total_issuance: {totalIssuance:'100.00'},
  get_total_stake: {totalStake:'20.00'},
  get_total_frozen: {totalFrozen:'75.25'},
  get_local_miner_cc58_address: null,
};
function deferred<T>() {
  let resolve!: (value:T) => void;
  let reject!: (error:Error) => void;
  const promise = new Promise<T>((yes,no) => {resolve=yes;reject=no;});
  return {promise,resolve,reject};
}
function mockHome(status: () => Promise<NodeStatus>, overrides: Record<string, () => Promise<unknown>> = {}) {
  mocks.invoke.mockImplementation((command: string) => {
    if (command === 'get_node_status') return status();
    return overrides[command]?.() ?? Promise.resolve(homeReceipts[command] ?? null);
  });
}

it('冻结总额通过独立 IPC 查询，保留完整精度的金额字符串', async () => {
  const receipt = { totalFrozen: '3,402,823,669,209,384,634,633,746,074,317,682,114.55' };
  mocks.invoke.mockResolvedValueOnce(receipt);
  await expect(homeNodeApi.getTotalFrozen()).resolves.toBe(receipt);
  expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith('get_total_frozen');
});

it.each([
  [null, '-'], ['0.00', '0.00元（公民币）'], ['1,234.56', '1,234.56元（公民币）'],
])('冻结金额 %s 显示在永久质押卡片下方', (amount, expected) => {
  const view = render(<IssuanceSection issuance={{totalIssuance:'10.00'}} stake={{totalStake:'5.00'}}
    frozen={{totalFrozen:amount}}/>);
  const cards = [...view.container.querySelectorAll('.metric-card')];
  expect(cards.map(card => card.querySelector('.metric-label > span')?.textContent))
    .toEqual(['全链发行总额', '永久质押金额', '临时冻结金额']);
  expect(cards[2].querySelector('.metric-value')?.textContent).toBe(expected);
  expect(within(cards[2] as HTMLElement).getByRole('button', {name:'全链冻结金额说明'}).textContent).toBe('说明');
});

it('冻结说明保留原文及达标表格，发行和永久质押说明可打开并显示第5条利息规则', () => {
  const prototype = HTMLDialogElement.prototype;
  const show = Object.getOwnPropertyDescriptor(prototype, 'showModal');
  const close = Object.getOwnPropertyDescriptor(prototype, 'close');
  Object.defineProperties(prototype, {
    showModal: {configurable:true, value(this:HTMLDialogElement) {this.open=true;}},
    close: {configurable:true, value(this:HTMLDialogElement) {this.open=false;}},
  });
  const view = render(<IssuanceSection issuance={{totalIssuance:'10.00'}} stake={{totalStake:'5.00'}}
    frozen={{totalFrozen:'0.00'}}/>);
  try {
    fireEvent.click(screen.getByRole('button', {name:'全链冻结金额说明'}));
    const dialog = screen.getByRole('dialog', {name:'全链冻结金额说明'});
    const items = within(dialog).getAllByRole('listitem');
    expect(items).toHaveLength(3);
    expect(items[0].textContent).toBe('所有市注册局的「主账户」达标前只进不出，达标前冻结市注册局主账户。');
    expect(items[1].textContent).toContain('市注册局达标规则如下：');
    expect(items[2].textContent).toBe('市注册局的注册公民人数达标后，主账户冻结资金自动解冻。');
    const table = within(dialog).getByRole('table', {name:'市注册局达标规则'});
    expect(within(table).getAllByRole('columnheader').map(cell=>cell.textContent))
      .toEqual(['全国达标顺序','该市注册局累计注册公民数']);
    expect(within(table).getAllByRole('cell').map(cell=>cell.textContent))
      .toEqual(['第 1～100 个','≥ 1,001 人','第 101～1,000 个','≥ 10,001 人','第 1,001 个起','≥ 100,001 人']);
    fireEvent.click(table);
    expect(screen.getByRole('dialog', {name:'全链冻结金额说明'})).toBe(dialog);
    fireEvent.click(dialog);
    expect(screen.queryByRole('dialog')).toBeNull();
    fireEvent.click(screen.getByRole('button', {name:'全链发行总额说明'}));
    expect(screen.getByRole('dialog', {name:'全链发行总额说明'})).toBeTruthy();
    expect(screen.getByText('新增发行统一由公民协议「即公民链的Runtime」的发行模组执行。')).toBeTruthy();
    fireEvent.click(screen.getByRole('dialog', {name:'全链发行总额说明'}));
    fireEvent.click(screen.getByRole('button', {name:'永久质押金额说明'}));
    const stakeDialog = screen.getByRole('dialog', {name:'永久质押金额说明'});
    const stakeItems = within(stakeDialog).getAllByRole('listitem');
    expect(stakeItems).toHaveLength(5);
    expect(stakeItems[4].textContent).toContain('按创世本金计息');
    expect(stakeItems[4].textContent).toContain('第1年按1%的年利率');
    expect(stakeItems[4].textContent).toContain('每年线性减少0.01个百分点');
    expect(stakeItems[4].textContent).toContain('利息由质押利息模块发行并汇入省储行主账户');
  } finally {
    view.unmount();
    if (show) Object.defineProperty(prototype, 'showModal', show);
    else Reflect.deleteProperty(prototype, 'showModal');
    if (close) Object.defineProperty(prototype, 'close', close);
    else Reflect.deleteProperty(prototype, 'close');
  }
});

it('首页首次不显示假状态，节点回执和后续状态刷新不等待慢数据', async () => {
  vi.useFakeTimers();
  const initial = deferred<NodeStatus>();
  const frozen = deferred<{totalFrozen:string}>();
  let reads = 0;
  const ready = vi.fn();
  mockHome(() => ++reads === 1 ? initial.promise : Promise.resolve(stoppedNode), {
    get_total_frozen: () => frozen.promise,
  });
  const view = render(<HomeNodeSection onNodeReadyChange={ready}/>);
  try {
    expect(screen.queryByText(/^状态：(已停止|启动中|运行中|关闭中)$/)).toBeNull();
    expect(screen.queryByText(/查询中|加载中/)).toBeNull();
    expect(screen.getByRole<HTMLButtonElement>('button',{name:'启动节点'}).disabled).toBe(true);
    await act(async () => initial.resolve(runningNode));
    expect(screen.getByText('状态：运行中')).toBeTruthy();
    expect(ready).toHaveBeenLastCalledWith(true);
    await act(async () => {await vi.advanceTimersByTimeAsync(3000);});
    expect(screen.getByText('状态：已停止')).toBeTruthy();
    expect(ready).toHaveBeenLastCalledWith(false);
    await act(async () => frozen.resolve({totalFrozen:'75.25'}));
    expect(screen.getByText('临时冻结金额').closest('.metric-card')?.querySelector('.metric-value')?.textContent).toBe('-');
  } finally {
    view.unmount();
    vi.useRealTimers();
  }
});

it('运行中切回首页立即保留状态，读取失败也不闪现已停止，真实停止仍能更新', async () => {
  mockHome(() => Promise.resolve(runningNode));
  let view!: ReturnType<typeof render>;
  await act(async () => {view=render(<HomeNodeSection onNodeReadyChange={vi.fn()}/>);});
  expect(screen.getByText('状态：运行中')).toBeTruthy();
  view.unmount();
  const pending = deferred<NodeStatus>();
  mockHome(() => pending.promise);
  view=render(<HomeNodeSection onNodeReadyChange={vi.fn()}/>);
  expect(screen.getByText('状态：运行中')).toBeTruthy();
  expect(screen.queryByText('状态：已停止')).toBeNull();
  await act(async () => pending.reject(new Error('fixture status unavailable')));
  expect(screen.getByText('状态：运行中')).toBeTruthy();
  expect(screen.getByText(/fixture status unavailable/)).toBeTruthy();
  view.unmount();
  mockHome(() => Promise.resolve(stoppedNode));
  await act(async () => {view=render(<HomeNodeSection onNodeReadyChange={vi.fn()}/>);});
  expect(screen.getByText('状态：已停止')).toBeTruthy();
  view.unmount();
  mockHome(() => Promise.reject(new Error('fixture stopped status unavailable')));
  await act(async () => {view=render(<HomeNodeSection onNodeReadyChange={vi.fn()}/>);});
  expect(screen.getByText('状态：已停止')).toBeTruthy();
  expect(screen.getByText(/fixture stopped status unavailable/)).toBeTruthy();
  view.unmount();
});

it('离开页面后的旧回执不能覆盖重新进入时确认的运行状态', async () => {
  const old = deferred<NodeStatus>();
  mockHome(() => old.promise);
  const first=render(<HomeNodeSection onNodeReadyChange={vi.fn()}/>);
  first.unmount();
  mockHome(() => Promise.resolve(runningNode));
  let second!: ReturnType<typeof render>;
  await act(async () => {second=render(<HomeNodeSection onNodeReadyChange={vi.fn()}/>);});
  expect(screen.getByText('状态：运行中')).toBeTruthy();
  await act(async () => old.resolve(stoppedNode));
  expect(screen.getByText('状态：运行中')).toBeTruthy();
  second.unmount();
  mockHome(() => new Promise(() => {}));
  const third=render(<HomeNodeSection onNodeReadyChange={vi.fn()}/>);
  expect(screen.getByText('状态：运行中')).toBeTruthy();
  third.unmount();
});

it('启停保持原确认流程，迟到查询不覆盖启停回执，慢数据不延长启动状态', async () => {
  vi.useFakeTimers();
  const old = deferred<NodeStatus>();
  const stop = deferred<NodeStatus>();
  const start = deferred<NodeStatus>();
  const frozen = deferred<{totalFrozen:string}>();
  let backend = runningNode;
  let reads = 0;
  let slow = false;
  mockHome(() => ++reads === 2 ? old.promise : Promise.resolve(backend), {
    stop_node: () => stop.promise,
    start_node: () => start.promise,
    get_total_frozen: () => slow ? frozen.promise : Promise.resolve(homeReceipts.get_total_frozen),
  });
  let view!: ReturnType<typeof render>;
  try {
    await act(async () => {view=render(<HomeNodeSection onNodeReadyChange={vi.fn()}/>);});
    await act(async () => {await vi.advanceTimersByTimeAsync(3000);});
    fireEvent.click(screen.getByRole('button',{name:'关闭节点'}));
    expect(screen.getByRole('dialog')).toBeTruthy();
    expect(mocks.invoke.mock.calls.some(([name]) => name==='stop_node')).toBe(false);
    fireEvent.click(screen.getByRole('button',{name:'确认关闭'}));
    expect(screen.getByText('状态：关闭中')).toBeTruthy();
    backend=stoppedNode;
    await act(async () => stop.resolve(backend));
    expect(screen.getByText('状态：已停止')).toBeTruthy();
    await act(async () => old.resolve(runningNode));
    expect(screen.getByText('状态：已停止')).toBeTruthy();
    fireEvent.click(screen.getByRole('button',{name:'启动节点'}));
    fireEvent.click(screen.getByRole('button',{name:'确认启动'}));
    expect(screen.getByText('状态：启动中')).toBeTruthy();
    backend=runningNode;
    slow=true;
    await act(async () => start.resolve(backend));
    expect(screen.getByText('状态：运行中')).toBeTruthy();
    expect(screen.getByRole<HTMLButtonElement>('button',{name:'关闭节点'}).disabled).toBe(false);
    await act(async () => frozen.resolve({totalFrozen:'75.25'}));
    expect(mocks.invoke.mock.calls.filter(([name]) => name==='stop_node')).toHaveLength(1);
    expect(mocks.invoke.mock.calls.filter(([name]) => name==='start_node')).toHaveLength(1);
  } finally {
    view?.unmount();
    vi.useRealTimers();
  }
});

it('上次启动的慢刷新结束后，不会提前取消随后关闭中的状态', async () => {
  const start=deferred<NodeStatus>();
  const stop=deferred<NodeStatus>();
  const frozen=deferred<{totalFrozen:string}>();
  let backend=stoppedNode;
  let slow=false;
  mockHome(() => Promise.resolve(backend), {
    start_node: () => start.promise,
    stop_node: () => stop.promise,
    get_total_frozen: () => slow ? frozen.promise : Promise.resolve(homeReceipts.get_total_frozen),
  });
  let view!: ReturnType<typeof render>;
  await act(async () => {view=render(<HomeNodeSection onNodeReadyChange={vi.fn()}/>);});
  fireEvent.click(screen.getByRole('button',{name:'启动节点'}));
  fireEvent.click(screen.getByRole('button',{name:'确认启动'}));
  backend=runningNode;
  slow=true;
  await act(async () => start.resolve(backend));
  expect(screen.getByText('状态：运行中')).toBeTruthy();
  fireEvent.click(screen.getByRole('button',{name:'关闭节点'}));
  fireEvent.click(screen.getByRole('button',{name:'确认关闭'}));
  await act(async () => frozen.resolve({totalFrozen:'75.25'}));
  expect(screen.getByText('状态：关闭中')).toBeTruthy();
  expect(screen.getByRole<HTMLButtonElement>('button',{name:'关闭中...'}).disabled).toBe(true);
  backend=stoppedNode;
  await act(async () => stop.resolve(backend));
  expect(screen.getByText('状态：已停止')).toBeTruthy();
  view.unmount();
});

it.each([
  ['stopped',false,'已停止'], ['running',true,'运行中'],
  ['starting',false,'启动中'], ['initializing',false,'启动中'], ['restarting',false,'启动中'],
  ['stopping',false,'关闭中'], ['failed',false,'已停止'], ['exited',false,'已停止'], ['lock_held',false,'已停止'],
] as const)('首页状态%s仅显示约定四种文案：%s/%s', async (state,running,label) => {
  mockHome(() => Promise.resolve({running,state,pid:running?1:null,lastError:null}));
  let view!: ReturnType<typeof render>;
  await act(async () => {view=render(<HomeNodeSection onNodeReadyChange={vi.fn()}/>);});
  expect(view.container.querySelector('.status-line')?.textContent).toBe(`状态：${label}`);
  view.unmount();
});

it('首页定时更新冻结金额，失败或节点停止时清空，重新运行后恢复查询', async () => {
  vi.useFakeTimers();
  let running = true;
  let failFrozen = false;
  let amount = '75.25';
  mocks.invoke.mockImplementation(async (command: string) => {
    switch (command) {
      case 'get_node_status': return {running,state:running?'running':'stopped',pid:running?1:null,lastError:null};
      case 'get_chain_status': return {blockHeight:10,finalizedHeight:9,syncing:false,specVersion:1,transactionVersion:1,nodeVersion:'1.0.3'};
      case 'get_node_identity': return {peerId:null,role:null,genesisHash:null};
      case 'get_total_issuance': return {totalIssuance:'100.00'};
      case 'get_total_stake': return {totalStake:'20.00'};
      case 'get_total_frozen':
        if (failFrozen) throw new Error('查询失败');
        return {totalFrozen:amount};
      default: return null;
    }
  });
  let view: ReturnType<typeof render> | undefined;
  const frozenValue = () => screen.getByText('临时冻结金额').closest('.metric-card')?.querySelector('.metric-value')?.textContent;
  try {
    await act(async () => {view = render(<HomeNodeSection onNodeReadyChange={vi.fn()}/>);});
    expect(frozenValue()).toBe('75.25元（公民币）');
    failFrozen = true;
    await act(async () => {await vi.advanceTimersByTimeAsync(3000);});
    expect(frozenValue()).toBe('-');
    failFrozen = false;
    amount = '0.00';
    await act(async () => {await vi.advanceTimersByTimeAsync(3000);});
    expect(frozenValue()).toBe('0.00元（公民币）');
    running = false;
    await act(async () => {await vi.advanceTimersByTimeAsync(3000);});
    expect(frozenValue()).toBe('-');
    running = true;
    amount = '12.34';
    await act(async () => {await vi.advanceTimersByTimeAsync(3000);});
    expect(frozenValue()).toBe('12.34元（公民币）');
  } finally {
    view?.unmount();
    vi.useRealTimers();
  }
});
vi.mock('../control/reader',()=>({LocalDocViewer:({doc}:{doc:{markdown:string}})=><article>{doc.markdown}</article>}));
vi.mock('../desktop/constitution',()=>({RuntimeConstitutionViewer:()=>null}));
it('白皮书请求中可切换、失败可重试、成功后重新进入复用正文', async()=>{
  let reject!:(error:Error)=>void;
  mocks.invoke.mockImplementationOnce(()=>new Promise((_resolve,fail)=>{reject=fail;}));
  const first=render(<OtherTabsSection activeKey="whitepaper"/>);
  expect(screen.getByText('白皮书加载中...')).toBeTruthy();
  first.unmount();
  const second=render(<OtherTabsSection activeKey="whitepaper"/>);
  expect(mocks.invoke).toHaveBeenCalledOnce();
  reject(new Error('合成读取失败'));
  await waitFor(()=>expect(screen.getByText('Error: 合成读取失败')).toBeTruthy());
  mocks.invoke.mockResolvedValueOnce({markdown:'# 已加载正文'});
  fireEvent.click(screen.getByRole('button',{name:'重试'}));
  await waitFor(()=>expect(screen.getByText('# 已加载正文')).toBeTruthy());
  expect(mocks.invoke).toHaveBeenCalledTimes(2);
  second.unmount();
  const third=render(<OtherTabsSection activeKey="whitepaper"/>);
  expect(screen.getByText('# 已加载正文')).toBeTruthy();
  expect(mocks.invoke).toHaveBeenCalledTimes(2);
  third.unmount();
});


import {SettingsSection} from '../control/settings';
import {NodeKeySection} from '../control/keys';
vi.mock('../control/mode',()=>({NodeModeSection:()=>null}));
import {OnStatePlatformSection} from '../control/onstate';
vi.mock('../control/rewards',()=>({RewardAccountSection:()=>null}));
function settingsStatus(command:string) {
 if(command==='get_bootnode_key')return {nodeKey:null,peerId:null,shortName:null};
 if(command==='get_grandpa_key')return {key:null,shortName:null};
 if(command==='get_onstate_host_key_status'||command==='has_role_access')return false;
 return null;
}
it.each(['未授权','授权读取失败'])('设置页在%s时保留三个配置区且禁止上传',async(mode)=>{
 mocks.invoke.mockImplementation(async(command:string)=>{
  if(command==='has_role_access'){if(mode==='授权读取失败')throw Error('fixture role unavailable');return false;}
  if(command==='get_chain_status')return {nodeVersion:'1.0.0',specVersion:7,transactionVersion:6};
  if(command==='get_bootnode_key'||command==='get_grandpa_key')return {peerId:null,shortName:null};
  if(command==='get_onstate_host_key_status')return false;
  return null;
 });
 render(<SettingsSection desktopUpdateInfo={{status:'unavailable',currentVersion:'1.0.0',latestVersion:null,error:null}} onUpdateDesktop={vi.fn()}/>);
 await screen.findByText('Runtime 7');
 for(const name of ['引导节点','最终性节点','链上中国主机'])expect(screen.getByRole('heading',{name})).toBeTruthy();
 for(const field of ['请输入引导节点私钥（Ed25519 十六进制）','请输入最终性节点私钥','请输入链上中国主机HTTPS密钥'])expect(screen.getByPlaceholderText<HTMLInputElement>(field).disabled).toBe(true);
 expect(screen.queryByText('请先在机构岗位任职页完成有效授权，再管理节点配置。')).toBeNull();
 fireEvent.click(screen.getByRole('button',{name:'绑定身份'}));
 fireEvent.click(screen.getByRole('button',{name:'上传链上中国主机私钥'}));
 expect(screen.queryByText('设备密码验证')).toBeNull();
 expect(mocks.invoke.mock.calls.some(([command])=>String(command).startsWith('set_'))).toBe(false);
 expect(mocks.invoke.mock.calls.some(([command])=>command==='get_grandpa_key'||command==='get_onstate_host_key_status')).toBe(false);
});

it('最终性身份设置成功后通知设置页刷新模式限制',async()=>{
 mocks.invoke.mockImplementation(async(command:string)=>{
  if(command==='get_onstate_host_key_status')return false;
  if(command==='set_grandpa_key')return {key:null,shortName:'fixture-finality'};
  return {key:null,shortName:null};
 });
 const onApplied=vi.fn();
 const view=render(<NodeKeySection canManage={true} nodeKey={{nodeKey:null,peerId:null,shortName:null}} onUpdated={vi.fn()} onApplied={onApplied}/>);
 const row=within(screen.getByRole('heading',{name:'最终性节点'}).closest<HTMLElement>('.settings-credential-row')!);
 await row.findByText('未设置');
 fireEvent.change(row.getByPlaceholderText('请输入最终性节点私钥'),{target:{value:'fixture-finality-key'}});
 fireEvent.click(row.getByRole('button',{name:'上传私钥'}));
 fireEvent.change(screen.getByPlaceholderText('请输入设备开机密码'),{target:{value:'fixture-password'}});
 fireEvent.click(screen.getByRole('button',{name:'确认'}));
 await waitFor(()=>expect(onApplied).toHaveBeenCalledTimes(1));
 expect(mocks.invoke).toHaveBeenCalledWith('set_grandpa_key',{key:'fixture-finality-key',unlockPassword:'fixture-password'});
 expect(row.getByText('已设置')).toBeTruthy();
 view.unmount();
});

it('岗位授权失效立即清空密钥草稿和待确认密码',async()=>{
 mocks.invoke.mockImplementation(async(command:string)=>command==='get_onstate_host_key_status'?false:{shortName:null});
 const props={nodeKey:{nodeKey:null,peerId:null,shortName:null},onUpdated:vi.fn(),onApplied:vi.fn()};
 const view=render(<NodeKeySection {...props} canManage={true}/>);
 const input=screen.getByPlaceholderText<HTMLInputElement>('请输入引导节点私钥（Ed25519 十六进制）');
 fireEvent.change(input,{target:{value:'fixture-node-key'}});
 fireEvent.click(screen.getByRole('button',{name:'绑定身份'}));
 fireEvent.change(screen.getByPlaceholderText('请输入设备开机密码'),{target:{value:'fixture-password'}});
 view.rerender(<NodeKeySection {...props} canManage={false}/>);
 await waitFor(()=>expect(screen.queryByText('设备密码验证')).toBeNull());
 expect(input.value).toBe('');expect(input.disabled).toBe(true);
 expect(mocks.invoke.mock.calls.some(([command])=>command==='set_bootnode_key')).toBe(false);
});

it.each([
  ['available','安装更新',false,0], ['downloading','下载中',true,45],
  ['ready','安装更新',false,100], ['installing','安装中',true,100],
  ['error','重试下载',false,0],
] as const)('设置更新状态%s显示正确按钮与实际进度',async(status,label,disabled,downloaded)=>{
  mocks.invoke.mockImplementation(async(command:string)=>command==='get_chain_status'
    ? {nodeVersion:'1.0.0',specVersion:2,transactionVersion:1} : settingsStatus(command));
  const onUpdateDesktop=vi.fn().mockResolvedValue(undefined);
  const view=render(<SettingsSection desktopUpdateInfo={{status,currentVersion:'1.0.0',latestVersion:'1.0.1',
    downloaded,total:100,error:status==='error'?'下载中断':null}} onUpdateDesktop={onUpdateDesktop}/>);
  const button=await screen.findByRole('button',{name:label});
  expect((button as HTMLButtonElement).disabled).toBe(disabled);
  if(['downloading','ready','installing'].includes(status)){
    expect((screen.getByRole('progressbar',{name:'新版下载进度'}) as HTMLProgressElement).value).toBe(downloaded);
    expect(screen.getByText(`${downloaded}%`)).toBeTruthy();
  }
  fireEvent.click(button);
  expect(onUpdateDesktop).toHaveBeenCalledTimes(disabled?0:1);
  view.unmount();
});

it.each([[0, '0'], [null, '未取得链上版本']] as const)(
  '设置页显示节点程序、公民协议和交易签名版本 %s',
  async (transactionVersion, expected) => {
    mocks.invoke.mockImplementation(async (command: string) => command === 'get_chain_status'
      ? { nodeVersion: '1.0.3', specVersion: 7, transactionVersion }
      : settingsStatus(command));
    render(<SettingsSection desktopUpdateInfo={{ status: 'unavailable', currentVersion: '1.0.0',
      latestVersion: null, error: null }} onUpdateDesktop={vi.fn()}/>);
    const label = await screen.findByText('交易签名版本');
    const row = label.closest('.settings-version-row');
    expect(row?.querySelector('.settings-version-value')?.textContent).toBe(expected);
    expect(row?.previousElementSibling?.textContent).toContain('公民协议版本');
    expect(row?.previousElementSibling?.textContent).toContain('Runtime 7');
    const nodeVersionRow = screen.getByText('节点程序版本').closest('.settings-version-row');
    expect(nodeVersionRow?.querySelector('.settings-version-value')?.textContent).toBe('v1.0.3');
  },
);

it('设置页显示引导节点和最终性节点的标题、私钥占位和空输入提示', async () => {
  mocks.invoke.mockImplementation(async (command: string) => {
    if (command === 'has_role_access') return true;
    if (command === 'get_bootnode_key') return { nodeKey: null, peerId: null, shortName: null };
    if (command === 'get_grandpa_key') return { key: null, shortName: null };
    return settingsStatus(command);
  });
  render(<SettingsSection desktopUpdateInfo={{ status: 'unavailable', currentVersion: '1.0.0',
    latestVersion: null, error: null }} onUpdateDesktop={vi.fn()}/>);
  expect(await screen.findByRole('heading', { name: /^引导节点/ })).toBeTruthy();
  expect(screen.getByRole('heading', { name: /^最终性节点/ })).toBeTruthy();
  expect(screen.getByPlaceholderText('请输入引导节点私钥（Ed25519 十六进制）')).toBeTruthy();
  expect(screen.getByPlaceholderText('请输入最终性节点私钥')).toBeTruthy();
  await waitFor(() => expect((screen.getByRole('button', {name: '绑定身份'}) as HTMLButtonElement).disabled).toBe(false));
  fireEvent.click(screen.getByRole('button', { name: '绑定身份' }));
  expect(screen.getByText('请输入引导节点私钥')).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: '上传私钥' }));
  expect(screen.getByText('请输入最终性节点私钥')).toBeTruthy();
});

it('链上中国主机在设备密码验证后提交完整多行 PEM 并更新设置状态', async () => {
  mocks.invoke.mockImplementation(async (command: string) => {
    if (command === 'has_role_access') return true;
    if (command === 'get_bootnode_key') return { peerId: 'test-peer-id' };
    if (command === 'get_grandpa_key') return { shortName: null };
    if (command === 'get_onstate_host_key_status') return false;
    if (command === 'set_onstate_host_key') return undefined;
    return null;
  });
  render(<SettingsSection desktopUpdateInfo={{ status: 'unavailable', currentVersion: '1.0.0',
    latestVersion: null, error: null }} onUpdateDesktop={vi.fn()}/>);
  const heading = await screen.findByRole('heading', { name: '链上中国主机' });
  const hostRow = within(heading.closest<HTMLElement>('.settings-credential-row')!);
  await hostRow.findByText('未设置');
  const field = hostRow.getByPlaceholderText<HTMLInputElement>('请输入链上中国主机HTTPS密钥');
  await waitFor(() => expect(field.disabled).toBe(false));
  const pem = '-----BEGIN PRIVATE KEY-----\nfixture\n-----END PRIVATE KEY-----';
  fireEvent.paste(field, { clipboardData: { getData: () => pem } });
  fireEvent.click(hostRow.getByRole('button', { name: '上传链上中国主机私钥' }));
  expect(mocks.invoke.mock.calls.some(([command]) => command === 'set_onstate_host_key')).toBe(false);
  fireEvent.change(screen.getByPlaceholderText('请输入设备开机密码'), { target: { value: 'fixture-password' } });
  fireEvent.click(screen.getByRole('button', { name: '确认' }));
  await hostRow.findByText('已设置');
  expect(mocks.invoke).toHaveBeenCalledWith('set_onstate_host_key', { key: pem, unlockPassword: 'fixture-password' });
  expect(field.value).toBe('');
});

it('主机状态在重新进入及查询失败时保留上次结果，后续查询仍可刷新', async () => {
  const props = { canManage: true, nodeKey: {nodeKey: null, peerId: null, shortName: null}, onUpdated: vi.fn(), onApplied: vi.fn() };
  const hostRow = () => within(screen.getByRole('heading', {name: '链上中国主机'}).closest<HTMLElement>('.settings-credential-row')!);
  mocks.invoke.mockImplementation(async (command: string) => command === 'get_onstate_host_key_status' ? true : {shortName: null});
  const first = render(<NodeKeySection {...props}/>);
  await hostRow().findByText('已设置');
  first.unmount();
  let rejectStatus!: (error: Error) => void;
  mocks.invoke.mockImplementation((command: string) => command === 'get_onstate_host_key_status'
    ? new Promise<boolean>((_, reject) => {rejectStatus = reject;}) : Promise.resolve({shortName: null}));
  const second = render(<NodeKeySection {...props}/>);
  expect(hostRow().getByText('已设置')).toBeTruthy();
  expect(hostRow().queryByText('—')).toBeNull();
  await act(async () => rejectStatus(new Error('fixture status unavailable')));
  expect(hostRow().getByText('已设置')).toBeTruthy();
  expect(screen.getByText(/fixture status unavailable/)).toBeTruthy();
  second.unmount();
  mocks.invoke.mockImplementation(async (command: string) => command === 'get_onstate_host_key_status' ? false : {shortName: null});
  const third = render(<NodeKeySection {...props}/>);
  await hostRow().findByText('未设置');
  third.unmount();
});

it('主机密钥上传成功后不会被较早发出的状态查询覆盖', async () => {
  let resolveStatus!: (configured: boolean) => void;
  mocks.invoke.mockImplementation((command: string) => command === 'get_onstate_host_key_status'
    ? new Promise<boolean>((resolve) => {resolveStatus = resolve;}) : Promise.resolve({shortName: null}));
  const view = render(<NodeKeySection canManage={true} nodeKey={{nodeKey: null, peerId: null, shortName: null}} onUpdated={vi.fn()} onApplied={vi.fn()}/>);
  const row = within(screen.getByRole('heading', {name: '链上中国主机'}).closest<HTMLElement>('.settings-credential-row')!);
  fireEvent.change(row.getByPlaceholderText('请输入链上中国主机HTTPS密钥'), {target: {value: 'fixture-private-key'}});
  fireEvent.click(row.getByRole('button', {name: '上传链上中国主机私钥'}));
  fireEvent.change(screen.getByPlaceholderText('请输入设备开机密码'), {target: {value: 'fixture-password'}});
  fireEvent.click(screen.getByRole('button', {name: '确认'}));
  await waitFor(() => expect(screen.queryByText('设备密码验证')).toBeNull());
  expect(row.getByText('已设置')).toBeTruthy();
  await act(async () => resolveStatus(false));
  expect(row.getByText('已设置')).toBeTruthy();
  view.unmount();
});
it.each(['downloading','ready','installing'] as const)('状态%s保留安装更新入口',status=>{
  expect(hasDesktopUpdate({status})).toBe(true);
});

it('下载失败仍保留安装更新入口',()=>expect(hasDesktopUpdate({status:'error',latestVersion:'1.0.1'})).toBe(true));

it('链上中国复用链上应用的图标布局，点击只启动所选模块', async () => {
  let ready: () => void = () => {};
  mocks.invoke.mockImplementation((command: string) => {
    if (command === 'open_onstate_module') return new Promise<void>(resolve => { ready = resolve; });
    throw new Error(command);
  });
  render(<OnStatePlatformSection />);
  expect(screen.queryByText('链上中国平台')).toBeNull();
  expect(screen.queryByText('平台模块')).toBeNull();
  expect(screen.queryByRole('status')).toBeNull();
  expect(screen.queryByRole('button', { name: /启动链上中国|关闭链上中国/ })).toBeNull();
  const registry = screen.getByRole<HTMLButtonElement>('button', { name: '注册局' });
  const legislation = screen.getByRole<HTMLButtonElement>('button', { name: '立法院' });
  const judicial = screen.getByRole('button', { name: '司法院' });
  expect(legislation.querySelector('.onstate-legislation-icon')).toBeTruthy();
  expect(registry.querySelector('.onapp-icon svg path')).toBeTruthy();
  expect(judicial.querySelector('.onapp-icon svg path')).toBeTruthy();
  expect(registry.disabled).toBe(false);
  fireEvent.click(registry);
  expect(registry.disabled).toBe(true);
  expect(legislation.disabled).toBe(false);
  expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith('open_onstate_module', { moduleId: 'registry' });
  await act(async () => ready());
  expect(registry.disabled).toBe(false);
  fireEvent.click(legislation);
  expect(mocks.invoke).toHaveBeenLastCalledWith('open_onstate_module', { moduleId: 'legislation' });
  await act(async () => ready());
  const courtyard = screen.getByRole<HTMLButtonElement>('button', { name: '总统府' });
  const { asset, iconClass, sha256 } = onstate.courtyard;
  expect(courtyard.querySelector(`.onapp-icon .${iconClass}`)).toBeTruthy();
  expect(desktopStyles).toContain(`.${iconClass} {
  mask: url('../../../${asset}')`);
  expect(createHash('sha256').update(readFileSync(`../../${asset}`)).digest('hex')).toBe(sha256);
  expect(existsSync('../../assets/icons/courtyard.svg')).toBe(false);
  fireEvent.click(courtyard);
  expect(mocks.invoke).toHaveBeenLastCalledWith('open_onstate_module', { moduleId: 'courtyard' });
  expect(courtyard.disabled).toBe(true);
  await act(async () => ready());
  expect(courtyard.disabled).toBe(false);

  const region = screen.getByRole('region', { name: '链上中国模块' });
  const cards = within(region).getAllByRole<HTMLButtonElement>('button');
  expect(cards.map(card => card.textContent)).toEqual([
    ...onstateReserve.map(card => card.title), '总统府', '注册局', '立法院', '司法院',
  ]);
  expect(region.querySelector('.metric-help-button')).toBeNull();
  expect(region.querySelectorAll('.onapp-modules .onapp-open > .onapp-icon')).toHaveLength(cards.length);
  expect(desktopStyles).toMatch(/\.onapp-modules \{[^}]*minmax\(128px, 1fr\)[^}]*gap: 12px;/);
  expect(desktopStyles).toMatch(/\.onapp-open \{[^}]*gap: 8px;[^}]*padding: 12px 4px;/);
  expect(desktopStyles).toMatch(/\.onapp-icon \{[^}]*width: 50px;[^}]*height: 50px;[^}]*border-radius: 12px;/);
  for (const [index, { id, asset, iconClass, sha256 }] of onstateReserve.entries()) {
    expect(cards[index].querySelector(`.${iconClass}`)).toBeTruthy();
    expect(cards[index].querySelector('svg')).toBeNull();
    expect(desktopStyles).toContain(`.${iconClass} {
  mask: url('../../../${asset}')`);
    expect(createHash('sha256').update(readFileSync(`../../${asset}`)).digest('hex')).toBe(sha256);
    fireEvent.click(cards[index]);
    expect(mocks.invoke).toHaveBeenLastCalledWith('open_onstate_module', { moduleId: id });
    expect(cards[index].disabled).toBe(true);
    expect(courtyard.disabled).toBe(false);
    await act(async () => ready());
  }
});

it('默认启动三列按指定顺序显示，保存单项并回读失败后的状态', async () => {
  const options = [
    { id: 'personal', name: '个人应用', enabled: false, fixed: false },
    { id: 'private', name: '私权机构', enabled: false, fixed: false },
    { id: 'tuyufood', name: '途遇餐饮', enabled: false, fixed: false },
    { id: 'tuyuhotel', name: '途遇酒店', enabled: false, fixed: false },
    { id: 'tuyuticket', name: '途遇票务', enabled: false, fixed: false },
    { id: 'tuyutour', name: '途遇旅行', enabled: false, fixed: false },
    { id: 'tuyufactory', name: '途遇厂家', enabled: false, fixed: false },
    { id: 'citizenchain', name: '公民链', enabled: false, fixed: false },
    { id: 'citizenpay', name: '公民付', enabled: true, fixed: true },
    { id: 'courtyard', name: '总统府', enabled: false, fixed: false },
    { id: 'nrc', name: '国家储委会', enabled: false, fixed: false },
    { id: 'prc', name: '省储委会', enabled: false, fixed: false },
    { id: 'prb', name: '省储行', enabled: false, fixed: false },
    { id: 'offbank', name: '清算银行', enabled: false, fixed: false },
    { id: 'registry', name: '注册局', enabled: true, fixed: false },
    { id: 'legislation', name: '立法院', enabled: false, fixed: false },
    { id: 'judicial', name: '司法院', enabled: false, fixed: false },
  ];
  let rejectSave = false;
  mocks.invoke.mockImplementation(async (command: string, payload?: { moduleId: string; enabled: boolean }) => {
    if (command === 'get_module_autostart') return options.map(item => ({ ...item }));
    if (command === 'set_module_autostart') {
      const item = options.find(option => option.id === payload?.moduleId);
      if (item && payload) item.enabled = payload.enabled;
      if (rejectSave) throw new Error('合成的系统回读失败');
      return;
    }
    throw new Error(command);
  });
  render(<SettingsSection desktopUpdateInfo={{ status: 'unavailable', currentVersion: '1.0.0',
    latestVersion: null, error: null }} onUpdateDesktop={vi.fn()} />);
  const settings = screen.getByRole('button', { name: '设置' });
  fireEvent.click(settings);
  const panel = screen.getByRole('dialog', { name: '设置默认启动模块' });
  const dialog = within(panel);
  expect(document.activeElement).toBe(panel);
  expect(dialog.queryByRole('button', { name: '关闭' })).toBeNull();
  const food = await dialog.findByRole<HTMLInputElement>('checkbox', { name: '途遇餐饮' });
  const pay = dialog.getByRole<HTMLInputElement>('checkbox', { name: '公民付' });
  const node = dialog.getByRole<HTMLInputElement>('checkbox', { name: '公民链' });
  const registry = dialog.getByRole<HTMLInputElement>('checkbox', { name: '注册局' });
  expect(dialog.queryByText('链上应用')).toBeNull();
  expect(dialog.queryByText('链上中国')).toBeNull();
  expect(food.checked).toBe(false);
  expect(pay.checked).toBe(true);
  expect(pay.disabled).toBe(true);
  expect(registry.checked).toBe(true);
  expect(dialog.getAllByRole('checkbox')).toHaveLength(17);
  const offbank = dialog.getByRole<HTMLInputElement>('checkbox', {name:'清算行'});
  const courtyard = dialog.getByRole<HTMLInputElement>('checkbox', {name:'总统府'});
  expect(pay.parentElement?.nextElementSibling).toBe(courtyard.parentElement);
  const columns = panel.querySelector('.settings-autostart-columns')!;
  expect(columns.children).toHaveLength(3);
  expect(Array.from(columns.children, column =>
    within(column as HTMLElement).getAllByRole('checkbox').map(input => input.parentElement?.textContent)
  )).toEqual([
    ['个人应用', '私权机构', '途遇餐饮', '途遇酒店', '途遇票务', '途遇旅行', '途遇厂家'],
    ['国储会', '省储会', '省储行', '清算行'],
    ['公民链', '公民付', '总统府', '注册局', '立法院', '司法院'],
  ]);
  expect(offbank.disabled || offbank.checked).toBe(false);
  const reserves = ['国储会', '省储会', '省储行'];
  for (const [index, id] of ['nrc', 'prc', 'prb'].entries()) {
    const checkbox = dialog.getByRole<HTMLInputElement>('checkbox', {name: reserves[index]});
    expect(checkbox.checked || checkbox.disabled).toBe(false);
    fireEvent.click(checkbox);
    await waitFor(() => expect(checkbox.checked).toBe(true));
    expect(mocks.invoke).toHaveBeenCalledWith('set_module_autostart', { moduleId: id, enabled: true });
  }
  fireEvent.click(offbank);
  await waitFor(() => expect(offbank.checked).toBe(true));
  expect(mocks.invoke).toHaveBeenCalledWith('set_module_autostart', {moduleId:'offbank', enabled:true});
  expect(pay.checked && pay.disabled).toBe(true);
  expect(node.parentElement?.nextElementSibling).toBe(pay.parentElement);
  expect(node.disabled).toBe(false);
  expect(node.checked).toBe(false);
  fireEvent.click(node);
  await waitFor(() => expect(node.checked).toBe(true));
  expect(mocks.invoke).toHaveBeenCalledWith('set_module_autostart', { moduleId: 'citizenchain', enabled: true });
  rejectSave = true;
  fireEvent.click(node);
  await waitFor(() => expect(node.checked).toBe(false));
  expect(mocks.invoke.mock.calls.filter(([name]) => name === 'get_module_autostart')).toHaveLength(2);
  rejectSave = false;
  fireEvent.click(food);
  await waitFor(() => expect(food.checked).toBe(true));
  expect(mocks.invoke).toHaveBeenCalledWith('set_module_autostart', { moduleId: 'tuyufood', enabled: true });
  expect(registry.checked).toBe(true);
  expect(mocks.invoke.mock.calls.some(([name]) =>
    ['start_node', 'stop_node', 'open_onapp_module', 'open_onstate_module'].includes(name))).toBe(false);
  fireEvent.keyDown(panel, { key: 'Escape' });
  expect(screen.queryByRole('dialog', { name: '设置默认启动模块' })).toBeNull();
  expect(document.activeElement).toBe(settings);
  fireEvent.click(settings);
  expect((await screen.findByRole<HTMLInputElement>('checkbox', { name: '途遇餐饮' })).checked).toBe(true);
  for (const name of reserves) {
    expect(screen.getByRole<HTMLInputElement>('checkbox', { name }).checked).toBe(true);
  }
});

it('首页复用根组件状态与身份，不重复查询对应IPC',async()=>{
  mockHome(async()=>runningNode);
  const identity={peerId:null,role:null,genesisHash:null,countryCode:'CN'};
  const view=render(<HomeNodeSection onNodeReadyChange={vi.fn()} session={{status:runningNode,identity,applyStatus:vi.fn()}}/>);
  await act(async()=>{await Promise.resolve();});
  expect(mocks.invoke.mock.calls.filter(([name])=>name==='get_node_status'||name==='get_node_identity')).toHaveLength(0);
  expect(mocks.invoke.mock.calls.some(([name])=>name==='get_chain_status')).toBe(true);
  view.unmount();
});


it('只给新版模块显示更新，图标进入更新状态，更新完成后恢复正常入口', async () => {
  const now = vi.spyOn(Date, 'now').mockReturnValue(Date.now() + 600_000);
  try {
    const iconData = 'data:image/png;base64,iVBORw0KGgo=';
    mocks.invoke.mockImplementation(async (command: string) => command === 'get_onapp_modules'
      ? [{ id:'tuyufood', name:'途遇餐饮', iconData }, { id:'tuyuhotel', name:'途遇酒店', iconData }] : undefined);
    let finish: () => void = () => {};
    const pending = new Promise<void>(resolve => { finish = resolve; });
    mocks.moduleInvoke.mockImplementation(async (command: string) => command === 'check_application_updates'
      ? { tuyufood:'1.0.1' } : pending);
    render(<OnAppPlatformSection />);
    const update = await screen.findByRole('button', { name:'更新 途遇餐饮' });
    expect(screen.queryByRole('button', { name:'更新 途遇酒店' })).toBeNull();
    const icon = screen.getByRole<HTMLButtonElement>('button', { name:'途遇餐饮' });
    fireEvent.click(icon);
    expect(icon.disabled).toBe(true);
    expect(update.getAttribute('disabled')).not.toBeNull();
    expect(icon.querySelector('[data-updating]')).not.toBeNull();
    expect(mocks.moduleInvoke).toHaveBeenCalledWith('update_application', { moduleId:'tuyufood', progress:expect.anything() });
    expect(mocks.invoke).not.toHaveBeenCalledWith('open_onapp_module', { moduleId:'tuyufood' });
    await act(async () => { finish(); await pending; });
    expect(screen.queryByRole('button', { name:'更新 途遇餐饮' })).toBeNull();
    fireEvent.click(icon);
    await waitFor(() => expect(mocks.invoke).toHaveBeenLastCalledWith('open_onapp_module', { moduleId:'tuyufood' }));
  } finally {
    now.mockRestore();
  }
});

it('基础宿主有更新时提供文字入口，公民付保留图标和更新进度', async () => {
  const now = vi.spyOn(Date, 'now').mockReturnValue(Date.now() + 1_200_000);
  const finish = new Map<string, () => void>();
  mocks.moduleInvoke.mockImplementation((command, payload) => {
    if (command === 'check_application_updates') return Promise.resolve({ onstate: '1.0.1', citizenpay: '1.0.1' });
    if (command === 'update_application') return new Promise<void>(resolve => {
      finish.set(payload.moduleId, resolve);
      payload.progress.onmessage({ phase: 'downloading', downloaded: 1, total: 2 });
    });
    throw new Error(command);
  });
  try {
    const { container } = render(<OnStatePlatformSection />);
    const host = await screen.findByRole<HTMLButtonElement>('button', { name: '更新 链上中国基础宿主' });
    const pay = screen.getByRole<HTMLButtonElement>('button', { name: '公民付' });
    expect(host.closest('.onapp-modules')).toBeNull();
    expect(host.querySelector('.onapp-icon')).toBeNull();
    expect(pay.querySelector('.onapp-icon')).toBeTruthy();
    fireEvent.click(host);
    expect(host.disabled).toBe(true);
    expect(host.textContent).toContain('50%');
    expect(pay.disabled).toBe(false);
    fireEvent.click(pay);
    expect(pay.disabled).toBe(true);
    expect(pay.querySelector('.onapp-icon')?.getAttribute('data-updating')).toBe('true');
    expect(pay.querySelector<HTMLElement>('.onapp-icon')?.style.getPropertyValue('--module-progress')).toBe('50%');
    expect(mocks.invoke).not.toHaveBeenCalled();
    await act(async () => { finish.get('onstate')?.(); finish.get('citizenpay')?.(); });
    expect(container.querySelector('[data-module="citizenpay"]')).toBeNull();
    expect(screen.queryByRole('button', { name: '更新 链上中国基础宿主' })).toBeNull();
  } finally {
    now.mockRestore();
  }
});

it('工作台启动失败在入口显示原因并允许再次打开',async()=>{
  mocks.invoke.mockImplementation(async (name:string)=>{
    if(name==='get_onapp_modules')return [{id:'private',name:'私权机构',iconData:''}];
    if(name==='open_onapp_module')throw Error('合成入口不可用');
    return [];
  });
  const view=render(<OnAppPlatformSection/>);
  const button=await screen.findByRole('button',{name:'私权机构'});
  fireEvent.click(button);
  expect((await screen.findByRole('alert')).textContent).toContain('合成入口不可用');
  expect((button as HTMLButtonElement).disabled).toBe(false);
  view.unmount();
});

// 色值金标验证真实桌面样式，避免品牌图片与容器透明边缘出现异色。
const { onstate, onstateReserve, ...onappIcons } = iconPalette;

it('四个治理模块图形的尺寸符合金标', () => {
  const markSize = '.onstate-module-mark.onstate-reserve-bank-icon,\n.onstate-module-mark.onstate-reserve-committee-icon {';
  expect(onstate.bankMarkSize).toBe(onstate.committeeMarkSize);
  expect(desktopStyles).toContain(markSize + '\n  width: ' + onstate.committeeMarkSize + 'px;\n  height: ' + onstate.committeeMarkSize + 'px;');
  expect(desktopStyles).toContain(`.onstate-reserve-bank-icon { transform: scaleX(${onstate.horizontalScale.prb}); }`);
  expect(desktopStyles).toContain(`.onstate-courtyard-icon { transform: scaleX(${onstate.horizontalScale.courtyard}); }`);
});

it('链上中国以白色显示图形和名称，模块底板色符合金标', () => {
  expect(desktopStyles).toContain(`.onstate-modules .onapp-open {
  color: ${onstate.foreground};`);
  expect(desktopStyles).toContain('span.onstate-module-mark {\n  background-color: currentColor;');
  expect(desktopStyles).toContain('svg.onstate-module-mark {\n  fill: none;\n  stroke: currentColor;');
  for (const [id, background] of Object.entries(onstate.backgrounds)) {
    expect(desktopStyles).toContain(`.onstate-modules .onapp-open[data-module="${id}"] .onapp-icon { background: ${background}; }`);
  }
});
it.each(Object.entries(onappIcons))('独立产品%s的桌面图标色值符合金标', (id, expected) => {
  const rule=desktopStyles.split(`.onapp-open[data-module="${id}"] .onapp-icon {`)[1]?.split('}')[0];
  expect(rule).toBeDefined();
  const background=rule?.split('background:')[1]?.split(';')[0].trim();
  expect(background?.toUpperCase()).toBe(expected.background);
});

// 验证实际图像色彩映射，而非只检查会被不透明图片覆盖的容器背景。
it.each([['途遇工作端',iconPalette.tuyuwork],['途遇司机端',iconPalette.tuyudriver]] as const)('%s共用品牌Logo并保持底色、白色标识和透明度',(title,expected)=>{
  mocks.invoke.mockResolvedValue([]);
  render(<OnAppPlatformSection />);
  const entry=screen.getByRole('button',{name:title});
  expect(entry.querySelector('image')?.getAttribute('href')).toContain(expected.asset.split('/').pop());
  const matrix=entry.querySelector('feColorMatrix');
  const values=matrix?.getAttribute('values')?.split(' ').map(Number) ?? [];
  expect(values).toHaveLength(20);
  const filter=entry.querySelector('filter');
  expect(filter?.getAttribute('color-interpolation-filters')).toBe('sRGB');
  expect(entry.querySelector('image')?.getAttribute('filter')).toBe(`url(#${filter?.id})`);
  const rgb=(hex:string)=>[1,3,5].map(offset=>parseInt(hex.slice(offset,offset+2),16)/255);
  const map=(input:number[])=>[0,1,2,3].map(row=>values.slice(row*5,row*5+4).reduce((sum,value,column)=>sum+value*input[column],values[row*5+4]));
  const actual=map([...rgb(expected.sourceBackground),1]);
  rgb(expected.background).forEach((value,index)=>expect(actual[index]).toBeCloseTo(value,7));
  map([1,1,1,1]).forEach(value=>expect(value).toBeCloseTo(1,7));
  expect(map([0,0,0,0])[3]).toBe(0);
});
