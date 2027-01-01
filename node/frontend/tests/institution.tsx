import {DesktopReads, DesktopReadContext} from '../institution/council';
// 验证任职原有展示、钱包激活及公开账户和提案列表。

import {beforeEach, expect, it, vi} from 'vitest';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {rolesApi} from '../institution/roles';
const mocks=vi.hoisted(()=>({invoke:vi.fn(),listen:vi.fn(),activationScan:undefined as ((s:string)=>void)|undefined,activationScanError:undefined as ((s:string)=>void)|undefined}));
vi.mock('../client/tauri',()=>({invoke:mocks.invoke,sanitizeError:String}));
vi.mock('@tauri-apps/api/event',()=>({listen:mocks.listen}));
const api=rolesApi as unknown as Record<string,(...args:unknown[])=>Promise<unknown>>;
beforeEach(()=>{
  mocks.invoke.mockReset();
  mocks.listen.mockReset().mockResolvedValue(() => {});
  mocks.activationScan=undefined;mocks.activationScanError=undefined;
});
it("buildRoleAccessRequest保留唯一IPC合同且返回真实回执", async () => { const receipt = { receipt: '合成回执' }; mocks.invoke.mockResolvedValueOnce(receipt); await expect(api["buildRoleAccessRequest"](...["public","44","person","ROLE",{"cidNumber":"44","institutionCode":"NRC"}])).resolves.toBe(receipt); expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("build_role_access_request", {"signerPublicKey":"public","cidNumber":"44","personCid":"person","roleCode":"ROLE","expectedInstitutionCode":"NRC"}); });
it("getRoleAccess保留唯一IPC合同且返回真实回执", async () => { const receipt = { receipt: '合成回执' }; mocks.invoke.mockResolvedValueOnce(receipt); await expect(api["getRoleAccess"](...["44"])).resolves.toBe(receipt); expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("get_role_access", {"cidNumber":"44","expectedInstitutionCode":null}); });
it("getInstitutionRoles保留唯一IPC合同且返回真实回执", async () => { const receipt = { receipt: '合成回执' }; mocks.invoke.mockResolvedValueOnce(receipt); await expect(api["getInstitutionRoles"](...[{"cidNumber":"44","institutionCode":"NRC"}])).resolves.toBe(receipt); expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith("get_institution_roles", {"cidNumber":"44","expectedInstitutionCode":"NRC"}); });
it('IPC失败保留拒绝状态且不自动重放', async()=>{const failure=new Error('合成失败');mocks.invoke.mockRejectedValueOnce(failure);await expect(api["buildRoleAccessRequest"](...["public","44","person","ROLE",{"cidNumber":"44","institutionCode":"NRC"}])).rejects.toBe(failure);expect(mocks.invoke).toHaveBeenCalledOnce();});

import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { InstitutionDetailPage } from '../institution/detail';
import voteHelp from './vote-help.json';
import { accountIdToCc58 } from '../client/cc58';
import {AssignmentsPage} from '../institution/assignments.tsx';
import {NrcSection} from '../institution/nrc';
import {PrcSection} from '../institution/prc';
import {PrbSection} from '../institution/prb';

// 2da4e79：本轮重构前省级目录的原始布局金标。 / 2da4e79: This round of reconstruction of the original layout of the former provincial catalog golden fixtures.
const originalDirectoryStyles = `
.institution-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
  gap: 8px;
}

/* 两个省级机构列表填满面板，四周沿用面板的 24px 内边距。 */
.app:has(> .content > .institution-list-view),
.app:has(> .content > .institution-list-view) > .content,
.institution-list-view {
  display: flex;
  flex-direction: column;
}

.app:has(> .content > .institution-list-view) > .content,
.institution-list-view,
.institution-list-view > .institution-grid {
  flex: 1;
}

.institution-list-view {
  padding: 0;
}

.institution-list-view > .institution-grid {
  grid-auto-rows: minmax(min-content, 1fr);
}

.institution-list-view .institution-card {
  display: flex;
  flex-direction: column;
  justify-content: center;
}

.institution-card {
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 8px 12px;
  background: var(--bg-card);
  cursor: pointer;
  transition: border-color 0.15s, box-shadow 0.15s;
}

.institution-card:hover {
  border-color: var(--primary);
  box-shadow: 0 1px 4px rgba(6, 182, 212, 0.2);
}

.institution-card-name {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
}

.institution-card-meta {
  margin-top: 4px;
}

.institution-card-type {
  font-size: 12px;
  color: var(--text-muted);
}

`;
it('省级目录与原版完整样式一致，不继承其他卡片的居中和间距', () => {
 const actual=readFileSync(resolve(process.cwd(),'desktop/styles.css'),'utf8');
 const start=actual.indexOf('.institution-grid {');
 const end=actual.indexOf('/* 机构详情页',start);expect(end).toBeGreaterThan(start);
 // 双语注释不属于CSS行为；完整规则金标仍逐字比较。 / Bilingual comments are not CSS behavior; all complete rule text remains pinned.
 const withoutComments=(css:string)=>css.replace(/\/\*[\s\S]*?\*\//g,'').trim();
 expect(withoutComments(actual.slice(start,end))).toBe(withoutComments(originalDirectoryStyles));
 const capture=(css:string)=>{
  const style=document.createElement('style');style.textContent=css;document.head.append(style);
  const host=document.createElement('div');
  host.innerHTML='<div class="app"><main class="content"><div class="governance-section institution-list-view"><div class="institution-grid"><div class="institution-card"><div class="institution-card-name">省级机构</div><div class="institution-card-meta"><span class="institution-card-type">省储委会</span></div></div></div></div></main></div><div class="institution-row-grid">其他账户</div>';
  document.body.append(host);
  const read=(selector:string,properties:string[])=>{const value=getComputedStyle(host.querySelector(selector)!);return properties.map(property=>value.getPropertyValue(property));};
  try{return {
   view:read('.institution-list-view',['display','flex-direction','flex-grow','padding']),
   grid:read('.institution-grid',['display','grid-template-columns','grid-auto-rows','gap','flex-grow']),
   card:read('.institution-card',['display','flex-direction','align-items','justify-content','row-gap','column-gap','padding','border-radius']),
   name:read('.institution-card-name',['font-size','font-weight']),
   meta:read('.institution-card-meta',['margin-top']),
   type:read('.institution-card-type',['font-size']),
   other:read('.institution-row-grid',['grid-template-columns']),
  };}finally{host.remove();style.remove();}
 };
 const actualLayout=capture(actual),originalLayout=capture(originalDirectoryStyles);
 expect(actualLayout).toEqual({...originalLayout,other:['1fr 1fr']});
});

it.each([{familyName:'合成',givenName:'人员',name:'合成人员'},{familyName:'',givenName:'',name:'未填写'},{familyName:'  ',givenName:'\t',name:'未填写'}])('实际委员卡片显示$name并保留激活操作',async({familyName,givenName,name})=>{
 const state=assignmentState(1);
 const personCid='GZ001-CTZN0-000000001-2026';
 state.roles[0].termRequired=true;
 Object.assign(state.roles[0].assignments[0],{personCid,familyName,givenName,termStart:1,termEnd:2});
 const cid=mockRosterInterface(1,state),base=mocks.invoke.getMockImplementation()!;
 mocks.invoke.mockImplementation(async(command,args)=>command==='build_role_access_request'?activationRequest():base(command,args));
 const view=render(<AssignmentsPage orgType={1} cidNumber={cid} accountRef={{cidNumber:cid}} onBack={()=>{}}/>);
 const person=await screen.findByText(name),node=person.closest('.institution-assignment-card')!;
 const card=within(node as HTMLElement);
 expect(card.getByText('1')).toBeTruthy();
 expect(card.getByText('委员')).toBeTruthy();
 expect(card.getByText('1970/01/02-1970/01/03')).toBeTruthy();
 expect(card.getByText(accountIdToCc58(signerAccountId))).toBeTruthy();
 expect(card.getByText(personCid).getAttribute('data-identity-cid')).toBe(personCid);
 expect(screen.getByText('共 19 席')).toBeTruthy();
 await card.findByText('123.45 元');
 const activation=card.getByRole<HTMLButtonElement>('button',{name:'激活'});
 await waitFor(()=>expect(activation.disabled).toBe(false));
 fireEvent.click(activation);
 await screen.findByRole('dialog',{name:'激活 · 委员'});
 expect(mocks.invoke).toHaveBeenCalledWith('build_role_access_request',expect.objectContaining({personCid,roleCode:'COMMITTEE_MEMBER'}));
 view.unmount();
});

vi.mock('../desktop/signing', () => ({
  CitizenSignatureModal:({open,title,onScan,onScanError,onCancel,countdownSeconds,status='ready',statusTitle,error}:{open:boolean;title:string;onScan:(s:string)=>void;onScanError:(s:string)=>void;onCancel:()=>void;countdownSeconds?:number;status?:string;statusTitle?:string;error?:string|null})=>{if(open&&status==='ready'){mocks.activationScan=onScan;mocks.activationScanError=onScanError;}return open?<section role="dialog" aria-label={title}><span>有效时间: {countdownSeconds} 秒</span>{status==='ready'?<button onClick={()=>onScan('模拟签名响应')}>扫描激活响应</button>:<p>{statusTitle}{error}</p>}<button onClick={onCancel}>关闭激活</button></section>:null;},

}));

const accountId = (byte: string) => '0x' + byte.repeat(32);
const heAccountId = accountId('05');

it.each([
  {orgType:0, expected:['主账户','公民付账户','安全基金账户','两和基金账户']},
  {orgType:1, expected:['主账户','公民付账户']},
  {orgType:2, expected:['主账户','公民付账户','永久质押账户']},
])('机构类型 $orgType 使用共用账户表并保留返回规则', async ({orgType, expected}) => {
  const cidNumber = 'TEST-CID';
  mocks.invoke.mockImplementation(async (command: string) => {
    switch (command) {
      case 'get_institution_detail':
        return {
          cidNumber, orgType, fullName:'测试机构', roles:[], internalThreshold:2, jointVoteWeight:1,
          mainAccountId:accountId('01'), balanceFen:'100',
          nrcAccountId:orgType === 0 ? accountId('02') : null, nrcPayFen:'200',
          fundAccountId:orgType === 0 ? accountId('03') : null, fundBalanceFen:'300',
          heAccountId:orgType === 0 ? heAccountId : null, heBalanceFen:null,
          cbAccountId:orgType === 1 ? accountId('02') : null, cbPayFen:'200',
          payAccountId:orgType === 2 ? accountId('02') : null, payBalanceFen:'200',
          stakeAccountId:orgType === 2 ? accountId('04') : null, stakingBalanceFen:'400',
        };
      case 'get_role_access': return [];
      case 'get_institution_proposal_page': return {items:[], hasMore:false};
    }
  });

  const onBack = vi.fn();
  const view = render(<InstitutionDetailPage cidNumber={cidNumber} onBack={onBack} hideBackButton={orgType === 0} />);
  const table = await screen.findByRole('table');
  expect(within(table).getAllByRole('rowheader').map(row => row.textContent)).toEqual(expected);
  if (orgType === 0) {
    expect(screen.queryByRole('button', {name:'返回'})).toBeNull();
    const heRow = within(table).getByRole('row', {name:/^两和基金账户/});
    expect(heRow.textContent).toContain(accountIdToCc58(heAccountId));
    expect(within(heRow).getByText('—')).toBeTruthy();
    const receive = mocks.listen.mock.calls.find(([name]) => name === 'governance-balance-updated')?.[1];
    expect(receive).toBeDefined();
    await act(async () => receive({payload:{cidNumber, heBalanceFen:'19581850196600'}}));
    expect(within(heRow).getByText('195,818,501,966.00')).toBeTruthy();
  } else {
    fireEvent.click(screen.getByRole('button', {name:'返回'}));
    expect(onBack).toHaveBeenCalledOnce();
  }
  view.unmount();
});

const mainAccountId = accountId('01');
const payAccountId = accountId('02');
const safetyFundAccountId = accountId('03');
const signerAccountId = accountId('06');
const overviewCid = 'TEST-OVERVIEW-CID';

function mockInstitutionOverview(orgType: number) {
  mocks.invoke.mockImplementation(async (command: string) => {
    switch (command) {
      case 'get_institution_detail':
        return {
          cidNumber: overviewCid, orgType, fullName: '测试机构',
          roles: [{roleCode: orgType === 2 ? 'DIRECTOR' : 'COMMITTEE_MEMBER', seats: 9}],
          mainAccountId, payAccountId, cbAccountId: payAccountId, nrcAccountId: payAccountId,
          fundAccountId: safetyFundAccountId, heAccountId, stakeAccountId: accountId('04'),
          balanceFen: '100000', internalThreshold: 6, jointVoteWeight: 1,
        };
      case 'get_role_access': return [];
      case 'get_institution_proposal_page':
        return { items: [{ proposalId:'7',displayId:'2026000007',kindLabel:'内部投票',status:0,statusLabel:'投票中',
          announcementEnd:100, card:{actionLabel:'决议销毁',amountFen:'111',remark:null} }], hasMore:false };
      default: throw new Error(`意外调用 ${command}`);
    }
  });
}

it('投票说明按金标展示四个投票模块，开头没有列表编号', async () => {
  mockInstitutionOverview(0);
  render(<InstitutionDetailPage cidNumber={overviewCid} onBack={vi.fn()} />);
  const trigger = await screen.findByRole('button', { name: '投票说明' });
  fireEvent.click(trigger);
  const dialog = await screen.findByRole('dialog', { name: '投票说明' });
  const inside = within(dialog);
  const intro = inside.getByText(voteHelp.intro);
  expect(intro.tagName).toBe('P');
  expect(dialog.querySelector('ol[start="0"]')).toBeNull();
  expect(inside.getAllByRole('heading', { level: 3 }).map(heading => heading.textContent)).toEqual(voteHelp.sections);
  fireEvent.keyDown(dialog, { key: 'Escape' });
  expect(screen.queryByRole('dialog', { name: '投票说明' })).toBeNull();
});

function installDialogMock() {
  const prototype = HTMLDialogElement.prototype;
  const show = Object.getOwnPropertyDescriptor(prototype, 'showModal');
  const close = Object.getOwnPropertyDescriptor(prototype, 'close');
  Object.defineProperties(prototype, {
    showModal: { configurable: true, value(this: HTMLDialogElement) { this.open = true; } },
    close: { configurable: true, value(this: HTMLDialogElement) { this.open = false; } },
  });
  return () => {
    if (show) Object.defineProperty(prototype, 'showModal', show);
    else Reflect.deleteProperty(prototype, 'showModal');
    if (close) Object.defineProperty(prototype, 'close', close);
    else Reflect.deleteProperty(prototype, 'close');
  };
}

it.each([0, 1, 2])('机构类型 %s 的账户说明逐字匹配，按机构区分专用账户并支持点外部关闭', async (orgType) => {
  const restoreDialog = installDialogMock();
  mockInstitutionOverview(orgType);
  const view = render(<InstitutionDetailPage cidNumber={overviewCid} onBack={vi.fn()} />);
  try {
    const accounts = await screen.findByRole('region', {name:'账户列表'});
    const trigger = within(accounts).getByRole('button', {name:'机构账户说明'});
    expect(trigger.textContent).toBe('说明');
    expect(trigger.previousElementSibling?.textContent).toBe('账户列表');
    const requestsBeforeHelp = mocks.invoke.mock.calls.length;
    fireEvent.click(trigger);
    const help = screen.getByRole('dialog', {name:'机构账户说明'});
    expect(within(help).getByRole('heading', {name:'机构账户说明'})).toBeTruthy();
    expect(within(help).getAllByRole('listitem').map(item => item.textContent)).toEqual([
      '所有机构均有1个主账户和1个公民付账户，主账户和公民付账户不可注销，所有机构特指链上注册的机构。',
      '机构可注册更多账户，机构账户由账户名称+身份CID号经哈希运算后产生，故一个身份CID号+不同账户名称可产生无限多的机构账户。',
      '机构账户转账由本机构账户管理员逐笔签名，在任至少三人，签名严格过半后执行。',
      ...(orgType === 0 ? [
        '国家储委会拥有安全基金专用账户，安全基金用于公民链的技术安全，赔付因公民链技术原因造成的用户资金损失。',
        '国家储委会拥有两和基金专用账户，两和基金用于历史和解与和平建国，修复因内战、运动、迫害等历史问题造成的民族创伤。',
      ] : orgType === 2 ? [
        '省储行拥有永久质押账户，永久质押账户用于永久质押省储行创立发行的公民币，永久质押账户只能收款，不能支出。',
      ] : []),
    ]);
    fireEvent.click(help.querySelector('.metric-help-content')!);
    expect(screen.getByRole('dialog', {name:'机构账户说明'})).toBe(help);
    fireEvent.click(help);
    expect(screen.queryByRole('dialog', {name:'机构账户说明'})).toBeNull();
    expect(within(accounts).getByRole('table')).toBeTruthy();
    expect(mocks.invoke.mock.calls.length).toBe(requestsBeforeHelp);
  } finally {
    view.unmount();
    restoreDialog();
  }
});

it.each([0, 1, 2])('机构类型 %i 无激活钱包也能打开公开提案，保留对应任职入口', async orgType => {
  mockInstitutionOverview(orgType);
  const openProposal = vi.fn();
  const openAssignments = vi.fn();
  render(<InstitutionDetailPage cidNumber={overviewCid} onBack={vi.fn()}
    onSelectProposal={openProposal} onOpenAssignments={openAssignments} />);
  fireEvent.click(await screen.findByRole('button', {name: /2026000007/}));
  expect(openProposal).toHaveBeenCalledExactlyOnceWith('7');
  fireEvent.click(screen.getByRole('button', {name: '岗位任职'}));
  expect(openAssignments).toHaveBeenCalledExactlyOnceWith(overviewCid, orgType);
  for (const name of ['转账', '安全基金转账', '两和基金转账', '决议销毁', '决议发行', '验证密钥', '协议升级']) {
    expect(screen.queryByRole('button', {name})).toBeNull();
  }
});

function activationRequest(seconds=300){return {requestId:'role-request',requestJson:JSON.stringify({e:Math.floor(Date.now()/1000)+seconds}),expectedPayloadHash:'hash',payloadHex:'0x00'};}
// 同一人兼任委员／董事和法代，页面仍只能激活指定的委员／董事岗位。 / If the same person is also a member/director and legal representative, the page can only activate the designated member/director position.
function assignmentState(orgType=0){
 const person={personCid:'same-person',accountId:signerAccountId,familyName:'合成',givenName:'人员',termStart:0,termEnd:0,assignmentSource:0,assignmentSourceLabel:'创世',assignmentSourceRef:'0x00',active:true,effective:true};
 return {cidNumber:'role-test',roles:[
  {roleCode:orgType===2?'DIRECTOR':'COMMITTEE_MEMBER',roleName:orgType===2?'董事':'委员',seats:19,active:true,termRequired:false,permissions:[],assignments:[{...person}]},
  {roleCode:'LR',roleName:'法定代表人',seats:1,active:true,termRequired:false,permissions:[],assignments:[{...person}]},
 ]};
}
function mockAssignmentCalls(implementation:(command:string,args:{cidNumber:string})=>unknown){
 mocks.invoke.mockImplementation(async(c,args)=>c==='get_account_balances'?{}:implementation(c,args));
}
it.each([0, 1, 2])('机构类型 %i 的任职列表只提供本机激活', async orgType => {
 const state = assignmentState(orgType);
 Object.assign(state.roles[0], { minimumAssignments: 7 });
 mockAssignmentCalls(command => {
  if (command === 'get_institution_roles') return state;
  if (command === 'get_role_access') return [];
  throw new Error(`未预期的调用 ${command}`);
 });
 const view = render(<AssignmentsPage orgType={orgType} cidNumber="role-test" accountRef={{cidNumber:'role-test'}} onBack={()=>{}}/>);
 try {
  expect((await screen.findAllByRole('button', { name: '激活' })).length).toBeGreaterThan(0);
  expect(screen.queryByRole('button', { name: '调整任职名册' })).toBeNull();
  expect(screen.queryByRole('button', { name: '系统岗位任免' })).toBeNull();
 } finally {
  view.unmount();
 }
});

it('同人多岗位的激活固定所选人员岗位，取消不消费证明',async()=>{
 mockAssignmentCalls(async c=>c==='get_institution_roles'?assignmentState():c==='get_role_access'?[]:c==='build_role_access_request'?activationRequest():null);
 const view=render(<AssignmentsPage orgType={0} cidNumber="role-test" accountRef={{cidNumber:'role-test'}} onBack={()=>{}}/>);
 fireEvent.click((await screen.findAllByRole('button',{name:'激活'}))[0]);await screen.findByRole('dialog',{name:'激活 · 委员'});
 expect(mocks.invoke).toHaveBeenCalledWith('build_role_access_request',expect.objectContaining({cidNumber:'role-test',personCid:'same-person',roleCode:'COMMITTEE_MEMBER',signerPublicKey:signerAccountId}));
 fireEvent.click(screen.getByRole('button',{name:'关闭激活'}));expect(mocks.invoke.mock.calls.some(([c])=>c==='verify_role_access')).toBe(false);view.unmount();
});
it('离页后迟到的激活请求不能重新打开签名或确认激活',async()=>{
 let finish!:(v:unknown)=>void;mockAssignmentCalls(async c=>c==='get_institution_roles'?assignmentState():c==='get_role_access'?[]:new Promise(resolve=>{finish=resolve;}));
 const view=render(<AssignmentsPage orgType={0} cidNumber="role-test" accountRef={{cidNumber:'role-test'}} onBack={()=>{}}/>);fireEvent.click((await screen.findAllByRole('button',{name:'激活'}))[0]);await waitFor(()=>expect(finish).toBeDefined());view.unmount();await act(async()=>finish({...activationRequest(),requestId:'late'}));expect(screen.queryByRole('dialog')).toBeNull();expect(mocks.invoke.mock.calls.some(([c])=>c==='verify_role_access')).toBe(false);
});
it('岗位读取失败显示错误并可重读，不当作空岗位',async()=>{
 let failed=true;mockAssignmentCalls(async c=>{if(c==='get_role_access')return[];if(failed)throw Error('合成链读失败');return assignmentState();});
 const view=render(<AssignmentsPage orgType={0} cidNumber="role-test" accountRef={{cidNumber:'role-test'}} onBack={()=>{}}/>);expect((await screen.findByRole('alert')).textContent).toContain('合成链读失败');expect(screen.queryByText('岗位空缺')).toBeNull();failed=false;fireEvent.click(screen.getByRole('button',{name:'重读'}));expect(await screen.findAllByRole('button',{name:'激活'})).toHaveLength(1);view.unmount();
});

it('切换机构后解除旧请求等待，迟到响应不能覆盖新机构',async()=>{
 let finish!:(v:unknown)=>void;
 mockAssignmentCalls(async(c,args)=>c==='get_institution_roles'?{...assignmentState(),cidNumber:args.cidNumber}:c==='get_role_access'?[]:new Promise(resolve=>{finish=resolve;}));
 const view=render(<AssignmentsPage orgType={0} cidNumber="role-test" accountRef={{cidNumber:'role-test'}} onBack={()=>{}}/>);
 try{
  fireEvent.click((await screen.findAllByRole('button',{name:'激活'}))[0]);
  await waitFor(()=>expect(finish).toBeDefined());
  view.rerender(<AssignmentsPage orgType={0} cidNumber="new-role-test" accountRef={{cidNumber:'new-role-test'}} onBack={()=>{}}/>);
  await waitFor(()=>expect((screen.getAllByRole('button',{name:'激活'})[0] as HTMLButtonElement).disabled).toBe(false));
  await act(async()=>finish({...activationRequest(),requestId:'late'}));
  expect(screen.queryByRole('dialog')).toBeNull();
 }finally{view.unmount();}
});


it('激活需验证成功才更新所选卡片；验证中防重复、不可关闭，重新进入恢复记录',async()=>{
 let finish!:(v:unknown)=>void;
 let saved:unknown[]=[];
 mockAssignmentCalls(async c=>c==='get_institution_roles'?assignmentState():c==='get_role_access'?saved:c==='build_role_access_request'?activationRequest():new Promise(resolve=>{finish=resolve;}));
 const props={orgType:0,cidNumber:'role-test',accountRef:{cidNumber:'role-test'},onBack:()=>{}};
 const view=render(<AssignmentsPage {...props}/>);
 fireEvent.click((await screen.findAllByRole('button',{name:'激活'}))[0]);
 const dialog=await screen.findByRole('dialog',{name:'激活 · 委员'});
 const scan=within(dialog).getByRole('button',{name:'扫描激活响应'});
 const lateScan=mocks.activationScan!,lateError=mocks.activationScanError!;
 act(()=>{fireEvent.click(scan);fireEvent.click(scan);});
 await screen.findByText('正在验证激活签名');
 expect(screen.queryByText('已激活')).toBeNull();
 expect(mocks.invoke.mock.calls.filter(([c])=>c==='verify_role_access')).toHaveLength(1);
 expect(mocks.invoke).toHaveBeenCalledWith('verify_role_access',{requestId:'role-request',signerPublicKey:signerAccountId,expectedPayloadHash:'hash',payloadHex:'0x00',responseJson:'模拟签名响应'});
 fireEvent.click(within(dialog).getByRole('button',{name:'关闭激活'}));
 expect(screen.getByRole('dialog')).toBe(dialog);
 saved=[{cidNumber:'role-test',personCid:'same-person',roleCode:'COMMITTEE_MEMBER',accountId:signerAccountId,activatedAtMs:1}];
 await act(async()=>finish(saved[0]));
 await screen.findByText('激活成功');
 act(()=>{lateScan('迟到的重复响应');lateError('迟到的扫码错误');});
 expect(screen.getByText('激活成功')).toBeTruthy();
 expect(mocks.invoke.mock.calls.filter(([c])=>c==='verify_role_access')).toHaveLength(1);
 expect(screen.getAllByText('已激活')).toHaveLength(1);
 fireEvent.click(within(dialog).getByRole('button',{name:'关闭激活'}));
 expect(screen.queryByRole('dialog')).toBeNull();
 view.unmount();
 const reopened=render(<AssignmentsPage {...props}/>);
 await screen.findByText('已激活');
 expect(screen.queryAllByRole('button',{name:'激活'})).toHaveLength(0);
 reopened.unmount();
});

it('激活验证失败保留错误、不激活，关闭后生成全新请求而不重扫已消费的证明',async()=>{
 mockAssignmentCalls(async c=>{if(c==='get_institution_roles')return assignmentState();if(c==='get_role_access')return[];if(c==='build_role_access_request')return activationRequest();throw Error('签名期间人员绑定或岗位任职已变化');});
 const view=render(<AssignmentsPage orgType={0} cidNumber="role-test" accountRef={{cidNumber:'role-test'}} onBack={()=>{}}/>);
 fireEvent.click((await screen.findAllByRole('button',{name:'激活'}))[0]);
 fireEvent.click(await screen.findByRole('button',{name:'扫描激活响应'}));
 await screen.findByText(/激活失败.*签名期间人员绑定或岗位任职已变化/);
 expect(screen.queryByText('已激活')).toBeNull();
 expect(screen.queryByRole('button',{name:'扫描激活响应'})).toBeNull();
 fireEvent.click(screen.getByRole('button',{name:'关闭激活'}));
 fireEvent.click(screen.getAllByRole('button',{name:'激活'})[0]);
 await screen.findByRole('button',{name:'扫描激活响应'});
 expect(mocks.invoke.mock.calls.filter(([c])=>c==='build_role_access_request')).toHaveLength(2);
 expect(mocks.invoke.mock.calls.filter(([c])=>c==='verify_role_access')).toHaveLength(1);
 view.unmount();
});

it('激活按签名请求实际到期倒计时，到期停止扫码，成功提示按原流程自动关闭',async()=>{
 mockAssignmentCalls(async c=>c==='get_institution_roles'?assignmentState():c==='get_role_access'?[]:c==='build_role_access_request'?activationRequest():{cidNumber:'role-test',personCid:'same-person',roleCode:'COMMITTEE_MEMBER',accountId:signerAccountId,activatedAtMs:1});
 const view=render(<AssignmentsPage orgType={0} cidNumber="role-test" accountRef={{cidNumber:'role-test'}} onBack={()=>{}}/>);
 try{
  await screen.findAllByRole('button',{name:'激活'});
  vi.useFakeTimers();vi.setSystemTime(new Date('2026-11-27T02:00:00Z'));
  await act(async()=>fireEvent.click(screen.getAllByRole('button',{name:'激活'})[0]));
  expect(screen.getByText('有效时间: 300 秒')).toBeTruthy();
  await act(async()=>vi.advanceTimersByTimeAsync(299000));
  expect(screen.getByText('有效时间: 1 秒')).toBeTruthy();
  await act(async()=>vi.advanceTimersByTimeAsync(1000));
  expect(screen.getByText('激活失败签名请求已过期，请重新激活')).toBeTruthy();
  expect(screen.queryByRole('button',{name:'扫描激活响应'})).toBeNull();
  expect(mocks.invoke.mock.calls.some(([c])=>c==='verify_role_access')).toBe(false);
  fireEvent.click(screen.getByRole('button',{name:'关闭激活'}));
  await act(async()=>fireEvent.click(screen.getAllByRole('button',{name:'激活'})[0]));
  await act(async()=>fireEvent.click(screen.getByRole('button',{name:'扫描激活响应'})));
  expect(screen.getByText('激活成功')).toBeTruthy();
  await act(async()=>vi.advanceTimersByTimeAsync(1999));
  expect(screen.getByRole('dialog')).toBeTruthy();
  await act(async()=>vi.advanceTimersByTimeAsync(1));
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(screen.getAllByText('已激活')).toHaveLength(1);
 }finally{view.unmount();vi.useRealTimers();}
});

it('无效激活请求不展示二维码，禁用岗位或无当前绑定不得激活，旧绑定记录不显示已激活',async()=>{
 mockAssignmentCalls(async c=>c==='get_institution_roles'?assignmentState():c==='get_role_access'?[{cidNumber:'role-test',personCid:'same-person',roleCode:'COMMITTEE_MEMBER',accountId:'0x'+'5c'.repeat(32)}]:{...activationRequest(),requestJson:'{}'});
 const props={orgType:0,cidNumber:'role-test',accountRef:{cidNumber:'role-test'},onBack:()=>{}};
 const view=render(<AssignmentsPage {...props}/>);
 fireEvent.click((await screen.findAllByRole('button',{name:'激活'}))[0]);
 expect(screen.queryByText('已激活')).toBeNull();
 expect((await screen.findByRole('alert')).textContent).toContain('激活签名请求无效或已过期');
 expect(screen.queryByRole('dialog')).toBeNull();view.unmount();
 const inactive=assignmentState();inactive.roles[0].active=false;
 mockAssignmentCalls(async c=>c==='get_institution_roles'?inactive:[]);
 const disabled=render(<AssignmentsPage {...props}/>);
 const button=(await screen.findAllByRole('button',{name:'激活'}))[0] as HTMLButtonElement;
 expect(button.disabled).toBe(true);const requests=mocks.invoke.mock.calls.filter(([c])=>c==='build_role_access_request').length;
 fireEvent.click(button);expect(mocks.invoke.mock.calls.filter(([c])=>c==='build_role_access_request')).toHaveLength(requests);disabled.unmount();
 const unbound=assignmentState();Object.assign(unbound.roles[0].assignments[0],{accountId:null});
 mockAssignmentCalls(async c=>c==='get_institution_roles'?unbound:[]);
 const next=render(<AssignmentsPage {...props}/>);
 expect(((await screen.findAllByRole('button',{name:'激活'}))[0] as HTMLButtonElement).disabled).toBe(true);
 next.unmount();
});


function mockRosterInterface(orgType:number,state=assignmentState(orgType)){
 const cidNumber=orgType===0?'LN001-NRC0G-944805165-2026':'role-test';
 const item={cidNumber,shortName:'合成目录机构',orgTypeLabel:orgType===2?'省储行':'省储委会'};
 mocks.invoke.mockImplementation(async(c,args)=>{
  if(c==='get_governance_overview')return {nationalCouncils:[],provincialCouncils:[item],provincialBanks:[item]};
  if(c==='get_institution_detail')return {cidNumber:args.cidNumber,orgType,fullName:'合成机构',roles:state.roles,mainAccountId:signerAccountId,balanceFen:'0',internalThreshold:2,jointVoteWeight:1};
  if(c==='get_institution_roles')return {...state,cidNumber:args.cidNumber};
  if(c==='get_role_access')return [{cidNumber:args.cidNumber,personCid:'same-person',roleCode:'LR',accountId:state.roles[1]?.assignments[0]?.accountId,activatedAtMs:1}];
  if(c==='get_account_balances')return Object.fromEntries((args.accountIds as string[]).map(account=>[account,
   {[signerAccountId]:'12345',[accountId('08')]:'67890',[accountId('09')]:'45678'}[account]??null]));
  if(c==='get_institution_proposal_page')return {items:[],hasMore:false};
  return null;
 });
 return cidNumber;
}

it('本机激活读取未完成或失败时仍可查看任职，重读后恢复激活',async()=>{
 const state=assignmentState(1);
 state.roles.push({...state.roles[0],roleCode:'ACCOUNT_ADMINISTRATOR',roleName:'账户管理员',assignments:[
  {...state.roles[0].assignments[0],givenName:'账户管理员'},
 ]});
 const cid=mockRosterInterface(1,state),base=mocks.invoke.getMockImplementation()!;
 let rejectAccess!:(error:Error)=>void;
 let reads=0;
 mocks.invoke.mockImplementation(async(command,args)=>{
  if(command!=='get_role_access')return base(command,args);
  if(++reads===1)return new Promise((_resolve,reject)=>{rejectAccess=reject;});
  return [];
 });
 const view=render(<AssignmentsPage orgType={1} cidNumber={cid} accountRef={{cidNumber:cid}} onBack={()=>{}}/>);
 try{
  const activation=await screen.findByRole<HTMLButtonElement>('button',{name:'激活'});
  expect(activation.disabled).toBe(true);
  fireEvent.click(screen.getByRole('tab',{name:'账户管理员'}));
  expect(screen.getByText('合成账户管理员')).toBeTruthy();
  await act(async()=>rejectAccess(Error('合成本机激活记录读取失败')));
  expect(screen.queryByText(/合成本机激活记录读取失败/)).toBeNull();
  expect(screen.getByText('合成账户管理员')).toBeTruthy();
  fireEvent.click(screen.getByRole('tab',{name:'委员'}));
  expect(screen.getByText(/合成本机激活记录读取失败/)).toBeTruthy();
  expect(screen.getByRole<HTMLButtonElement>('button',{name:'激活'}).disabled).toBe(true);
  fireEvent.click(screen.getByRole('button',{name:'重读'}));
  await waitFor(()=>expect(screen.getByRole<HTMLButtonElement>('button',{name:'激活'}).disabled).toBe(false));
  expect(screen.queryByText(/合成本机激活记录读取失败/)).toBeNull();
  expect(mocks.invoke.mock.calls.filter(([command])=>command==='get_institution_roles')).toHaveLength(1);
 }finally{view.unmount();}
});

it('切换机构后旧激活记录的迟到错误不影响新机构',async()=>{
 const first='role-test',second='new-role-test';
 let rejectOld!:(error:Error)=>void;
 mockAssignmentCalls(async(command,args)=>{
  if(command==='get_institution_roles')return {...assignmentState(),cidNumber:args.cidNumber};
  if(command==='get_role_access'&&args.cidNumber===first)return new Promise((_resolve,reject)=>{rejectOld=reject;});
  return [];
 });
 const page=(cidNumber:string)=><AssignmentsPage cidNumber={cidNumber} orgType={0} accountRef={{cidNumber}} onBack={()=>{}}/>;
 const view=render(page(first));
 try{
  expect((await screen.findByRole<HTMLButtonElement>('button',{name:'激活'})).disabled).toBe(true);
  view.rerender(page(second));
  await waitFor(()=>expect(screen.getByRole<HTMLButtonElement>('button',{name:'激活'}).disabled).toBe(false));
  await act(async()=>rejectOld(Error('旧机构激活记录读取失败')));
  expect(screen.queryByText(/旧机构激活记录读取失败/)).toBeNull();
  expect(screen.getByRole<HTMLButtonElement>('button',{name:'激活'}).disabled).toBe(false);
 }finally{view.unmount();}
});

it('切换岗位后迟到的账户管理员余额不能覆盖法定代表人页',async()=>{
 const state=assignmentState(1);
 state.roles[1].assignments[0].accountId=accountId('09');
 state.roles.push({...state.roles[0],roleCode:'ACCOUNT_ADMINISTRATOR',roleName:'账户管理员',assignments:[
  {...state.roles[0].assignments[0],accountId:accountId('08')},
 ]});
 const cid=mockRosterInterface(1,state),base=mocks.invoke.getMockImplementation()!;
 let finish!:(balances:Record<string,string>)=>void;
 mocks.invoke.mockImplementation(async(command,args)=>{
  if(command==='get_account_balances'&&args.accountIds.includes(accountId('08')))return new Promise(resolve=>{finish=resolve;});
  return base(command,args);
 });
 const view=render(<AssignmentsPage orgType={1} cidNumber={cid} accountRef={{cidNumber:cid}} onBack={()=>{}}/>);
 try{
  await screen.findByText('123.45 元');
  fireEvent.click(screen.getByRole('tab',{name:'账户管理员'}));
  await waitFor(()=>expect(finish).toBeDefined());
  fireEvent.click(screen.getByRole('tab',{name:'法定代表人'}));
  await screen.findByText('456.78 元');
  await act(async()=>finish({[accountId('08')]:'67890',[accountId('09')]:'99999'}));
  expect(screen.getByText('456.78 元')).toBeTruthy();
  expect(screen.queryByText('999.99 元')).toBeNull();
  fireEvent.click(screen.getByRole('tab',{name:'账户管理员'}));
  await screen.findByText('678.90 元');
 }finally{view.unmount();}
});

it.each([{orgType:0,Section:NrcSection,label:'委员'},{orgType:1,Section:PrcSection,label:'委员'},{orgType:2,Section:PrbSection,label:'董事'}])('类型$orgType默认显示$label，四个岗位可切换并返回原机构',async({orgType,Section,label})=>{
 const state=assignmentState(orgType);state.roles[1].assignments[0].givenName='只限法代';state.roles[1].assignments[0].accountId=accountId('09');
 state.roles.push(
  {...state.roles[0],roleCode:'ACCOUNT_ADMINISTRATOR',roleName:'账户管理员',seats:6,assignments:[
   {...state.roles[0].assignments[0],givenName:'账户管理员',accountId:accountId('08')},
   {...state.roles[0].assignments[0],personCid:'expired',givenName:'已离任',effective:false},
  ]},
  {...state.roles[0],roleCode:'SYSTEM_ADINISTRATOR',roleName:'系统管理员',seats:4,assignments:[]},
 );
 const cid=mockRosterInterface(orgType,state);
 const style=document.createElement('style');
 style.textContent=['desktop/styles.css','institution/styles.css'].map(file=>readFileSync(file,'utf8')).join('\n');
 document.head.append(style);
 const view=render(<main className="app"><section className="content institution-pages"><Section/></section></main>);
 try {
 if(orgType!==0)fireEvent.click(await screen.findByText('合成目录机构'));
 const entry=await screen.findByRole('button',{name:'岗位任职'});
 expect(getComputedStyle(entry.querySelector('.institution-arrow[data-direction="right"]')!).maskImage).toContain('right.svg');
 if(orgType!==0){
   const back=screen.getByRole('button',{name:'返回'});
   expect(back.parentElement).toBe(entry.parentElement);
   expect(getComputedStyle(entry.parentElement!).alignItems).toBe('center');
   expect(getComputedStyle(back.querySelector('.institution-arrow[data-direction="left"]')!).maskImage).toContain('left.svg');
 }
 expect(screen.queryByText(/已激活.*席/)).toBeNull();
 fireEvent.click(entry);
 await screen.findByRole('heading',{name:`${label}列表`});
 expect(await screen.findAllByRole('button',{name:'激活'})).toHaveLength(1);
 const tablist=screen.getByRole('tablist');
 expect(getComputedStyle(tablist).height).toBe('36px');
 expect(getComputedStyle(tablist).justifySelf).toBe('end');
 const tabs=within(tablist);
 expect(tabs.getAllByRole('tab').map(button=>button.textContent)).toEqual([label,'账户管理员','系统管理员','法定代表人']);
 expect(tabs.getByRole('tab',{name:label,selected:true})).toBeTruthy();
 expect(screen.queryByText('合成只限法代')).toBeNull();
 expect(screen.queryByText('已激活')).toBeNull();
 expect(view.container.querySelectorAll('.institution-assignment-card')).toHaveLength(19);
 await screen.findByText('123.45 元');
 expect(mocks.invoke).toHaveBeenCalledWith('get_account_balances',{accountIds:[signerAccountId]});
 expect(mocks.invoke).toHaveBeenCalledWith('get_institution_roles',expect.objectContaining({cidNumber:cid}));
 fireEvent.click(tabs.getByRole('tab',{name:'账户管理员'}));
 const panel=within(screen.getByRole('tabpanel'));
 expect(panel.getByRole('heading',{name:'账户管理员列表'})).toBeTruthy();
 expect(panel.getByText('共 6 席')).toBeTruthy();
 expect(panel.getByText('合成账户管理员')).toBeTruthy();
 expect(panel.queryByText('合成已离任')).toBeNull();
 expect(panel.queryByText('暂无任职')).toBeNull();
 expect(panel.queryByRole('button',{name:'激活'})).toBeNull();
 await panel.findByText('678.90 元');
 expect(mocks.invoke).toHaveBeenCalledWith('get_account_balances',{accountIds:[accountId('08')]});
 fireEvent.keyDown(tabs.getByRole('tab',{name:'账户管理员'}),{key:'ArrowRight'});
 expect(panel.getByRole('heading',{name:'系统管理员列表'})).toBeTruthy();
 expect(panel.getByText('共 4 席')).toBeTruthy();
 expect(view.container.querySelectorAll('.institution-assignment-card')).toHaveLength(0);
 fireEvent.click(tabs.getByRole('tab',{name:'法定代表人'}));
 expect(panel.getByText('合成只限法代')).toBeTruthy();
 expect(panel.getByText('共 1 席')).toBeTruthy();
 fireEvent.click(tabs.getByRole('tab',{name:label}));
 expect(view.container.querySelectorAll('.institution-assignment-card')).toHaveLength(19);
 expect(mocks.invoke.mock.calls.filter(([command])=>command==='get_institution_roles')).toHaveLength(1);
 const back=screen.getByRole('button',{name:'返回'});
 expect(getComputedStyle(back.querySelector('.institution-arrow[data-direction="left"]')!).maskImage).toContain('left.svg');
 const frame=getComputedStyle(view.container.querySelector('.app')!);
 const roster=getComputedStyle(view.container.querySelector('.institution-roster')!);
 const position=getComputedStyle(back);
 expect([parseFloat(frame.paddingLeft)+parseFloat(roster.paddingLeft)+parseFloat(position.left),
  parseFloat(frame.paddingTop)+parseFloat(roster.paddingTop)+parseFloat(position.top)]).toEqual([15,15]);
 expect(getComputedStyle(screen.getByRole('tablist')).gridColumn).toBe('2');
 fireEvent.click(back);
 await screen.findByRole('button',{name:'岗位任职'});
 } finally {view.unmount();style.remove();}
});

it.each([0,1,2])('类型%s总席位与实际人数独立：空缺仍显示容量，不伪造已任职人数',async orgType=>{
 const state=assignmentState(orgType);state.roles[0].seats=37;state.roles[0].assignments=[];
 const cid=mockRosterInterface(orgType,state);const name=orgType===2?'董事':'委员';
 const view=render(<InstitutionDetailPage cidNumber={cid} onBack={()=>{}}/>);
 const entry=await screen.findByRole('button',{name:'岗位任职'});expect((entry as HTMLButtonElement).disabled).toBe(false);view.unmount();
 const page=render(<AssignmentsPage orgType={orgType} cidNumber={cid} accountRef={{cidNumber:cid}} onBack={()=>{}}/>);
 await screen.findByRole('heading',{name:`${name}列表`});expect(screen.queryByText('岗位空缺')).toBeNull();expect(screen.queryByText(/暂无数据/)).toBeNull();
 expect(page.container.querySelector('.admin-list-summary')?.textContent).toBe('共 37 席');expect(page.container.querySelectorAll('.institution-assignment-name')).toHaveLength(37);expect(page.container.querySelectorAll('.institution-assignment-card')).toHaveLength(37);for(const value of page.container.querySelectorAll('.institution-assignment-value'))expect(value.textContent).toBe('暂无');
 expect(mocks.invoke.mock.calls.some(([c])=>c==='get_account_balances')).toBe(false);page.unmount();
});

it.each(['missing','zero','fraction'] as const)('岗位容量异常%s明确报错，入口及列表不把错误伪造为0席',async invalid=>{
 const state=assignmentState();if(invalid==='missing')state.roles.shift();else state.roles[0].seats=invalid==='zero'?0:1.5;
 const cid=mockRosterInterface(1,state);
 const view=render(<InstitutionDetailPage cidNumber={cid} onBack={()=>{}}/>);
 const entry=await screen.findByRole('button',{name:'岗位任职'});expect((entry as HTMLButtonElement).disabled).toBe(false);
 expect((await screen.findByRole('alert')).textContent).toContain('委员席位数据不可用');view.unmount();
 const page=render(<AssignmentsPage orgType={1} cidNumber={cid} accountRef={{cidNumber:cid}} onBack={()=>{}}/>);
 expect((await screen.findByRole('alert')).textContent).toContain('委员席位数据不可用');
 expect(screen.queryByText('岗位空缺')).toBeNull();expect(screen.queryByRole('button',{name:'激活'})).toBeNull();
 fireEvent.click(screen.getByRole('tab',{name:'法定代表人'}));
 expect(screen.getByText('共 1 席')).toBeTruthy();
 page.unmount();
});

it('旧卡片保留方形序号、右侧操作、来源任期同排、余额与账户，字段来自现有绑定',async()=>{
 const state=assignmentState();Object.assign(state.roles[0],{termRequired:true});Object.assign(state.roles[0].assignments[0],{termStart:1,termEnd:2});
 mockRosterInterface(0,state);const cid='role-test';
 const view=render(<AssignmentsPage orgType={0} cidNumber={cid} accountRef={{cidNumber:cid}} onBack={()=>{}}/>);
 await screen.findByText('123.45 元');
 const card=view.container.querySelector('.institution-admin-list-grid > .metric-card.institution-assignment-card')!;
 expect(card.querySelector('.institution-assignment-top > .admin-card-index')?.textContent).toBe('1');
 expect(card.querySelector('.institution-assignment-person')?.textContent).toBe('委员合成人员');
 expect(card.querySelector('.institution-assignment-top-action > .activate-button')?.textContent).toBe('激活');
 expect(Array.from(card.querySelectorAll('.institution-assignment-account > .institution-assignment-list-row .institution-assignment-label')).map(x=>x.textContent)).toEqual(['来源:','任期:']);
 expect(card.textContent).toContain('来源:创世');expect(card.textContent).not.toContain('依据');expect(card.textContent).not.toContain('0x00');expect(card.textContent).toContain('1970/01/02-1970/01/03');
 expect(card.textContent).toContain('账户余额:123.45 元');expect(card.textContent).toContain(`绑定主账户:${accountIdToCc58(signerAccountId)}`);
 expect(Array.from(card.querySelectorAll('.institution-assignment-account > .institution-assignment-field .institution-assignment-label')).map(node=>node.textContent)).toEqual(['账户余额:','身份CID号:','绑定主账户:']);
 expect(card.textContent).toContain('身份CID号:same-person');expect(card.textContent).not.toContain('委员账户');
 expect(card.textContent).not.toContain('席位容量');expect(card.textContent).not.toContain('法定代表人');view.unmount();
});

it('余额读取失败显示未知且可重读，不阻塞激活；真实零余额显示0.00',async()=>{
 let failed=true;
 mocks.invoke.mockImplementation(async(c)=>{
  if(c==='get_institution_roles')return assignmentState();if(c==='get_role_access')return[];
  if(c==='get_account_balances'){if(failed)throw Error('合成余额失败');return {[signerAccountId]:'0'};}
  return activationRequest();
 });
 const view=render(<AssignmentsPage orgType={0} cidNumber="role-test" accountRef={{cidNumber:'role-test'}} onBack={()=>{}}/>);
 await screen.findByText(/余额读取失败/);
 const balance=view.container.querySelector('.institution-assignment-account > .institution-assignment-field .institution-assignment-value');
 expect(balance?.textContent).toBe('—');expect((screen.getByRole('button',{name:'激活'}) as HTMLButtonElement).disabled).toBe(false);
 expect(screen.queryByText('0.00 元')).toBeNull();
 failed=false;fireEvent.click(screen.getByRole('button',{name:'重读余额'}));await screen.findByText('0.00 元');
 expect(screen.queryByText(/余额读取失败/)).toBeNull();
 fireEvent.click(screen.getByRole('button',{name:'激活'}));await screen.findByRole('dialog',{name:'激活 · 委员'});view.unmount();
});

it('切换机构后旧余额的迟到结果不能覆盖新页面',async()=>{
 let finish!:(value:unknown)=>void;let read=0;
 mocks.invoke.mockImplementation(async(c,args)=>{
  if(c==='get_institution_roles')return {...assignmentState(),cidNumber:args.cidNumber};if(c==='get_role_access')return[];
  if(c==='get_account_balances'){if(++read===1)return new Promise(resolve=>{finish=resolve;});return {[signerAccountId]:'200'};}
 });
 const view=render(<AssignmentsPage orgType={0} cidNumber="role-test" accountRef={{cidNumber:'role-test'}} onBack={()=>{}}/>);
 await waitFor(()=>expect(finish).toBeDefined());
 view.rerender(<AssignmentsPage orgType={1} cidNumber="next" accountRef={{cidNumber:'next'}} onBack={()=>{}}/>);
 await screen.findByText('2.00 元');await act(async()=>finish({[signerAccountId]:'99999'}));
 expect(screen.queryByText('999.99 元')).toBeNull();expect(screen.getByText('2.00 元')).toBeTruthy();view.unmount();
});

it('旧卡片关键样式对照2da4e79金标，新增样式仅限三个储委会储行任职页',()=>{
 const css=readFileSync(resolve(process.cwd(),'institution/styles.css'),'utf8');
 const marker=/\/\* 三个储委会／储行任职页：[\s\S]*?\*\//.exec(css);expect(marker).not.toBeNull();
 const start=marker!.index+marker![0].length,end=css.indexOf('/* 投票详情恢复原任职卡片；',start);expect(end).toBeGreaterThan(start);
 const scoped=css.slice(start,end);
 const style=document.createElement('style');style.textContent=scoped;document.head.append(style);
 try{
  const rules=Array.from(style.sheet!.cssRules) as CSSStyleRule[];
  expect(rules.every(rule=>rule.selectorText.split(',').every(selector=>selector.trim().startsWith('.institution-roster ')))).toBe(true);
  // 以下属性取自重构前历史版本，锁定布局、序号、操作及字段行，避免重画卡片。 / The following attributes are taken from the pre-reconstruction historical version, pinned layout, serial number, operation and field lines to avoid redrawing the card.
  const golden:Record<string,Record<string,string>>={
   '.institution-roster .institution-admin-list-grid':{display:'grid','grid-template-columns':'repeat(3, minmax(300px, 1fr))',gap:'8px','overflow-x':'auto'},
   '.institution-roster .institution-assignment-card .admin-card-index':{display:'inline-flex','min-width':'28px',height:'28px','border-radius':'8px','font-size':'12px','font-weight':'700'},
   '.institution-roster .institution-assignment-top-action':{display:'inline-flex','min-height':'28px','justify-content':'flex-end','margin-left':'auto'},
   '.institution-roster .institution-assignment-list-row':{display:'grid','grid-template-columns':'repeat(2, minmax(0, 1fr))',gap:'12px'},
   '.institution-roster .institution-assignment-field':{display:'grid','grid-template-columns':'max-content minmax(0, 1fr)',gap:'6px'},
   '.institution-roster .activated-tag':{color:'#4ade80','font-size':'11px','border-radius':'4px'},
   '.institution-roster .activate-button':{color:'#60a5fa','font-size':'11px',padding:'2px 8px'},
  };
  for(const [selector,properties] of Object.entries(golden)){
   const rule=rules.find(rule=>rule.selectorText===selector);expect(rule,selector).toBeDefined();
   for(const [property,value] of Object.entries(properties))expect(rule!.style.getPropertyValue(property),`${selector} ${property}`).toBe(value);
  }
 }finally{style.remove();}
});


it.each([{orgType:1,Section:PrcSection},{orgType:2,Section:PrbSection}])('省级类型$orgType没有任职仍保留原机构及席位卡片，进入后不显示空缺提示或任职数据',async({orgType,Section})=>{
 const state=assignmentState(orgType);state.roles[0].assignments=[];mockRosterInterface(orgType,state);
 const view=render(<Section/>);const item=await screen.findByText('合成目录机构');
 expect(item.closest('.institution-card')).toBeTruthy();fireEvent.click(item);
 const name=orgType===2?'董事':'委员';fireEvent.click(await screen.findByRole('button',{name:'岗位任职'}));
 await screen.findByRole('heading',{name:`${name}列表`});
 expect(view.container.querySelectorAll('.institution-assignment-card')).toHaveLength(19);expect(view.container.querySelector('.admin-list-summary')?.textContent).toBe('共 19 席');expect(screen.getAllByText('暂无任职')).toHaveLength(19);for(const value of view.container.querySelectorAll('.institution-assignment-value'))expect(value.textContent).toBe('暂无');
 expect(screen.queryByText('岗位空缺')).toBeNull();expect(screen.queryByText(/暂无数据/)).toBeNull();
 fireEvent.click(screen.getByRole('button',{name:'返回'}));await screen.findByRole('button',{name:'岗位任职'});
 fireEvent.click(screen.getByRole('button',{name:'返回'}));expect((await screen.findByText('合成目录机构')).closest('.institution-card')).toBeTruthy();view.unmount();
});


it.each([0,1,2])('类型%s卡片在余额后显示任职公民身份CID号，并统一显示绑定主账户',async orgType=>{
 const citizenCid='GZ001-CTZN0-000000001-2026'; // 合成公民CID，区别于机构CID。 / Synthetic citizen CID is different from institutional CID.
 const state=assignmentState(orgType);state.roles[0].assignments[0].personCid=citizenCid;mockRosterInterface(orgType,state);
 const page=render(<AssignmentsPage orgType={orgType} cidNumber="role-test" accountRef={{cidNumber:'role-test'}} onBack={()=>{}}/>);
 await screen.findByText('123.45 元');
 const fields=Array.from(page.container.querySelector('.institution-assignment-card')!.querySelectorAll('.institution-assignment-account > .institution-assignment-field'));
 expect(fields.map(node=>node.querySelector('.institution-assignment-label')?.textContent)).toEqual(['账户余额:','身份CID号:','绑定主账户:']);
 expect(fields[1].querySelector('[data-identity-cid]')?.getAttribute('data-identity-cid')).toBe(citizenCid);
 expect(fields[1].textContent).toContain('GZ001-CTZN0-000000001');expect(fields[2].textContent).toContain(accountIdToCc58(signerAccountId));
 const panel=within(screen.getByRole('tabpanel'));
 expect(panel.queryByText('委员账户')).toBeNull();expect(panel.queryByText('董事账户')).toBeNull();page.unmount();
});

it('实际委员卡片无余额和绑定时仍显示个人 CID，保持字段顺序',async()=>{
 const state=assignmentState(1);
 Object.assign(state.roles[0].assignments[0],{accountId:null});
 const cid=mockRosterInterface(1,state);
 const page=render(<AssignmentsPage orgType={1} cidNumber={cid} accountRef={{cidNumber:cid}} onBack={()=>{}}/>);
 const person=await screen.findByText('合成人员');
 const fields=Array.from(person.closest('.institution-assignment-card')!.querySelectorAll('.institution-assignment-account > .institution-assignment-field'));
 expect(fields.map(node=>node.textContent)).toEqual(['账户余额:—','身份CID号:same-person','绑定主账户:无有效绑定']);
 expect(within(person.closest<HTMLElement>('.institution-assignment-card')!).getByRole<HTMLButtonElement>('button',{name:'激活'}).disabled).toBe(true);
 page.unmount();
});


it.each([1,2])('省级类型%s空席卡片保留身份CID号及绑定主账户结构，有任职只填本人的CID',async orgType=>{
 const state=assignmentState(orgType);state.roles[0].seats=9;state.roles[0].assignments=[];mockRosterInterface(orgType,state);
 const props={orgType,cidNumber:'role-test',accountRef:{cidNumber:'role-test'},onBack:()=>{}};
 const view=render(<AssignmentsPage {...props}/>);await screen.findByRole('heading',{name:`${orgType===2?'董事':'委员'}列表`});
 const cards=view.container.querySelectorAll('.institution-assignment-card');expect(cards).toHaveLength(9);
 for(const card of cards){expect(Array.from(card.querySelectorAll('.institution-assignment-account > .institution-assignment-field .institution-assignment-label')).map(node=>node.textContent)).toEqual(['账户余额:','身份CID号:','绑定主账户:']);expect(card.querySelectorAll('[data-identity-cid]')).toHaveLength(0);expect(card.querySelector('button')).toBeNull();}
 expect(screen.queryByText('岗位空缺')).toBeNull();expect(screen.queryByText(/暂无数据/)).toBeNull();view.unmount();
});

it('机构详情和岗位返回时同步展示，同一最终块只取一次，切块保留旧内容',async()=>{
 const reads=new DesktopReads();
 const cid=mockRosterInterface(1);
 const page=(height:number,roster:boolean)=><DesktopReadContext.Provider value={{reads,height}}>
  {roster?<AssignmentsPage cidNumber={cid} accountRef={{cidNumber:cid}} orgType={1} onBack={()=>{}}/>:
   <InstitutionDetailPage cidNumber={cid} onBack={()=>{}}/>}
 </DesktopReadContext.Provider>;
 const view=render(page(100,false));
 await screen.findByRole('table');
 view.rerender(page(100,true));await screen.findByText('123.45 元');
 view.rerender(page(100,false));expect(screen.getByRole('table')).toBeTruthy();
 view.rerender(page(100,true));expect(screen.getByText('123.45 元')).toBeTruthy();
 await act(async()=>{});
 for(const method of ['get_institution_detail','get_institution_roles','get_role_access','get_account_balances','get_institution_proposal_page'])
  expect(mocks.invoke.mock.calls.filter(([name])=>name===method),method).toHaveLength(1);
 view.rerender(page(101,true));
 expect(screen.getByText('123.45 元')).toBeTruthy();
 expect(screen.queryByText('读取中…')).toBeNull();
 await waitFor(()=>expect(mocks.invoke.mock.calls.filter(([name])=>name==='get_institution_roles')).toHaveLength(2));
 view.unmount();
});

it.each([false, true])('最终块到达公告截止后移除原提案并保留公投翻页，刷新失败 %s', async (refreshFails) => {
  const reads = new DesktopReads();
  const cid = mockRosterInterface(0);
  const base = mocks.invoke.getMockImplementation()!;
  const old = { proposalId: '2', displayId: '2026000002', kindLabel: '内部投票', statusLabel: '已执行', status: 3, announcementEnd: 21703 };
  const civic = { proposalId: '1', displayId: '2026000001', kindLabel: '联合投票', statusLabel: '已移交公投', status: 3 };
  let expired = false;
  mocks.invoke.mockImplementation(async (command, args) => {
    if (command !== 'get_institution_proposal_page') return base(command, args);
    if (args.startId === '1') return { items: [civic], hasMore: false, nextStartId: null };
    if (expired && refreshFails) throw new Error('合成节点暂时不可读');
    return { items: expired ? [] : [old], hasMore: true, nextStartId: '1' };
  });
  const page = (height: number) => <DesktopReadContext.Provider value={{reads, height}}>
    <InstitutionDetailPage cidNumber={cid} onBack={vi.fn()} />
  </DesktopReadContext.Provider>;
  const view = render(page(21702));
  try {
    expect(await screen.findByText(old.displayId)).toBeTruthy();
    expired = true;
    view.rerender(page(21703));
    expect(screen.queryByText(old.displayId)).toBeNull();
    if (refreshFails) expect(await screen.findByText(/提案列表刷新失败/)).toBeTruthy();
    const next = await screen.findByRole('button', { name: '加载更多' });
    expect((next as HTMLButtonElement).disabled).toBe(false);
    fireEvent.click(next);
    expect(await screen.findByText(civic.displayId)).toBeTruthy();
    expect(mocks.invoke).toHaveBeenCalledWith('get_institution_proposal_page', expect.objectContaining({ startId: '1' }));
  } finally {
    view.unmount();
  }
});


it('旧机构页面同一最终块连续刷新失败后自动恢复', async () => {
  const reads = new DesktopReads();
  const cid = mockRosterInterface(0);
  const base = mocks.invoke.getMockImplementation()!;
  let attempts = 0;
  mocks.invoke.mockImplementation(async (command, args) => {
    if (command !== 'get_institution_proposal_page') return base(command, args);
    if (++attempts === 1) throw new Error('合成节点暂时不可读');
    if (attempts === 2) return { items: [], hasMore: false, warning: '旧队列读取失败' };
    return { items: [{ proposalId: '0', displayId: '2026000000', kindLabel: '内部投票', status: 3,
      statusLabel: '已执行', announcementEnd: 21703 }], hasMore: false, nextStartId: null };
  });
  vi.useFakeTimers();
  const view = render(<DesktopReadContext.Provider value={{reads, height: 21702}}>
    <InstitutionDetailPage cidNumber={cid} onBack={vi.fn()} />
  </DesktopReadContext.Provider>);
  try {
    await act(async () => {});
    expect(screen.getByText(/提案列表刷新失败/)).toBeTruthy();
    for (let retry = 0; retry < 2; retry += 1) {
      await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
    }
    expect(attempts).toBe(3);
    expect(screen.getByText('2026000000')).toBeTruthy();
    expect(screen.queryByText(/提案列表刷新失败/)).toBeNull();
  } finally {
    view.unmount();
    vi.useRealTimers();
  }
});
