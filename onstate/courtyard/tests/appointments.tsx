import { act, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { Appointments, buildChange, DecisionForm, decisionStatus } from '../frontend/appointments';
import { CourtyardWorkspace } from '../frontend/workspace';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import type { GovernanceRole } from '@citizenchain/onstate-platform/institutions/governance';

const fixture = JSON.parse(readFileSync(join(import.meta.dirname, 'appointment-flow.json'), 'utf8')) as {
  navigation:string[]; roles:string[]; firstApproval:{status:string;submissions:number}; finalReceipt:{status:string;submissions:number};
  layout:{titles:string[];inset:number;listTitle:string;roleActions:Record<string,string[]>;dialogTitles:string[];dialogActions:string[];listColumns:string[];informationTitle:string;informationFields:string[];informationLayout:string;representativeFields:string[]};
  federalRoleCatalog:{code:string;name:string;active:boolean;catalogOnly:boolean}[];
};
type Frame = React.ComponentType<{title:string;children:ReactNode}>;
const mocks = vi.hoisted(() => ({ call:vi.fn(), scan:vi.fn() }));
vi.mock('@citizenchain/onstate-platform/http',()=>({adminRequest:mocks.call}));
vi.mock('@citizenchain/onstate-platform/authentication/security',()=>({passkeySubmitHeaders:async()=>({'content-type':'application/json'})}));
vi.mock('@citizenchain/onstate-platform/qr/useChainSign',()=>({useChainSign:()=>({signChain:mocks.scan,chainSignModal:null})}));
vi.mock('@citizenchain/onstate-platform/qr/ScanAccountModal',()=>({
  ScanAccountModal: ({manual,onResolved}:{manual?:{label:string;onResolved(value:string):void};onResolved(value:string):void})=>
    <section role="dialog" aria-label="扫描账户码">
      {manual&&<input aria-label={manual.label} onKeyDown={event=>{
        if(event.key==='Enter')manual.onResolved(event.currentTarget.value);
      }}/>}
      <button onClick={()=>onResolved('fixture-account')}>模拟账户扫码</button>
    </section>,
}));
vi.mock('@citizenchain/onstate-platform/institutions/governance',async original=>({
  ...await original<typeof import('@citizenchain/onstate-platform/institutions/governance')>(),
  RolesView:({frame:Frame}:{frame:Frame})=><Frame title="链上岗位"><div/></Frame>,
  AssignmentsView:()=><div>专用任免</div>,
  LegalRepresentativePhoto:()=><div/>,
  getGovernanceState:async()=>({roles:[],representative:{familyName:'张',givenName:'三',personCid:first}}),
  InstitutionCategoryLabel:{GOV_INSTITUTION:'公权机构'},
  getOwnInstitution:async()=>({institution:{
    cidNumber:actor, fullName:'中华民族联邦共和国总统府', shortName:'总统府',
    fullNameZh:'中华民族联邦共和国总统府', shortNameZh:'总统府',
    fullNameEn:'Presidential Office of the Federal Republic of the Chinese Nation', shortNameEn:'Presidential Office',
    category:'GOV_INSTITUTION', status:'ACTIVE', p1:'0', provinceName:'中枢省', cityName:'锦程市',
    legalRepresentative:{cid_number:first}, createdAt:'fixture-created',
  }}),
}));
vi.mock('@citizenchain/onstate-platform/codes/identityCid',()=>({IdentityCidText:({value}:{value:string})=><span>{value}</span>}));
vi.mock('@citizenchain/onstate-platform/accounts/AccountManageSection',()=>({
  AccountManageSection:({frame:Frame}:{frame:Frame})=><Frame title="账户管理"><div/></Frame>,
  InstitutionCitizenPay:({frame:Frame, transfer}:{frame?: Frame; transfer?: boolean})=>transfer ? <button>公民付转账</button> : Frame ? <Frame title="公民付"><div/></Frame> : null,
}));
vi.mock('antd',async original=>{
  const antd=await original<typeof import('antd')>();
  const Wrapper = ({children}: {children?:ReactNode})=><div>{children}</div>;
  const Modal = ({open,title,children,footer}:{
    title:ReactNode; open:boolean; children:ReactNode; footer?:ReactNode;
  })=>open?<section role="dialog"><header>{title}</header>{children}{footer}</section>:null;
  const Select = ({value,options,onChange,'aria-label':aria}:{
    value:string; options:{value:string;label:string}[];onChange:(value:string)=>void;'aria-label'?:string;
  })=><select aria-label={aria} value={value??''} onChange={event=>onChange(event.target.value)}>
    <option value=""/>{(options??[]).map(option=><option key={option.value} value={option.value}>{option.label}</option>)}</select>;
  const Detail = ({label,children}:{label:ReactNode;children:ReactNode})=><div><span>{label}</span>{children}</div>;
  const Input = Object.assign(({onPressEnter,...props}:React.InputHTMLAttributes<HTMLInputElement>&{onPressEnter?:()=>void})=>
    <input {...props} onKeyDown={event=>{if(event.key==='Enter')onPressEnter?.();}}/>,{});
  return {
    ...antd,
    Alert:({message}:{message:string})=><div>{message}</div>, Button:({children,icon,onClick,disabled,type,style,'aria-label':aria}:{
      children?:ReactNode;icon?:ReactNode;onClick?:()=>void;disabled?:boolean;type?:string;style?:React.CSSProperties;'aria-label'?:string;
    })=><button aria-label={aria} data-button-type={type} onClick={onClick} disabled={disabled} style={style}>{icon}{children}</button>,
    Card:({title,extra,children,className,styles}:{title?:ReactNode;extra?:ReactNode;children?:ReactNode;className?:string;styles?:{body?:React.CSSProperties}})=>
      <section className={className}><header><h2>{title}</h2>{extra}</header><div style={styles?.body}>{children}</div></section>,
    Spin:Wrapper,
    Descriptions:Object.assign(({children,items,column,layout}:{children?: ReactNode;items?:{key:string;label:ReactNode;children:ReactNode}[];column?:number;layout?:string})=>
      <div data-columns={column} data-layout={layout}>{children}{items?.map(({key,label,children})=><Detail key={key} label={label}>{children}</Detail>)}</div>,{Item:Detail}),
    Form:Object.assign(Wrapper,{Item:Wrapper}), Input, Modal, Select,
    Space:Object.assign(({children,style,'data-directory-pager':pager}:{children?:ReactNode;style?:React.CSSProperties;'data-directory-pager'?:boolean})=>
      <div style={style} data-directory-pager={pager}>{children}</div>,{Compact:Wrapper}),
    Table:({columns,dataSource,pagination}:{columns:{title:string;render?:(_:unknown,row:unknown)=>ReactNode}[];dataSource:unknown[];pagination?:boolean})=>
      <table data-row-count={dataSource.length} data-pagination={pagination}><thead><tr>{columns.map(column=><th key={column.title}>{column.title}</th>)}</tr></thead>
        <tbody>{dataSource.map((row,index)=><tr key={index}>{columns.map(column=><td key={column.title}>{column.render?.(undefined,row)}</td>)}</tr>)}</tbody>
      </table>,
    Tag:Wrapper,
  };
});

const target = 'ZS001-FRG07-249474503-2026';
const actor = 'ZS001-PRS0W-803866330-2026';
const first = 'CN990-CTZN1-000000001-2026';
const second = 'CN990-CTZN1-000000002-2026';
const candidate = {personCid:'CN990-CTZN1-000000003-2026',familyName:'张',givenName:'三'};
const directory = fixture.federalRoleCatalog;
const poster = directory.find(role=>role.code==='SYSTEM_ADINISTRATOR')!;
const vacantAdministrator: GovernanceRole = {
  roleCode: poster.code, roleName: poster.name, active: poster.active, catalogOnly: poster.catalogOnly,
  fixed: true, termRequired: false, seats: 4, assignmentLocked: true, maxAssignments: 4,
  minAssignments: 0, permissions: [], assignments: [],
};
const externalRoles = directory.filter(role=>role.active && ['LR','SYSTEM_ADINISTRATOR'].includes(role.code)).map(role=>({
  roleCode:role.code,roleName:role.name,active:role.active,catalogOnly:role.catalogOnly,assignments:[],
}));
const auth = {institutionCidNumber:actor,roleCodes:['LR','PRESIDENT'],personCid:first,accountId:'wallet-a'} as AdminAuth;
const signers = [{roleCode:'LR',personCid:first},{roleCode:'PRESIDENT',personCid:second}];
const proof = {...signers[0],accountId:'wallet-a',signature:'fixture-a'};
const decision = { id:'d3d49700-ccc9-4cc3-8a77-532eace2fc44', cidNumber:target,
  change:{kind:'administrator' as const, person:candidate.personCid}, personCid:candidate.personCid,
  operation:'appoint' as const, expectedStateHash:'fixture-state', expiresAt:2200000000 };
let host:HTMLDivElement;
let root:ReturnType<typeof createRoot>;

beforeEach(()=>{
  (globalThis as unknown as {IS_REACT_ACT_ENVIRONMENT:boolean}).IS_REACT_ACT_ENVIRONMENT=true;
  host=document.createElement('div'); document.body.append(host); root=createRoot(host);
  mocks.call.mockReset();
  mocks.call.mockImplementation(async (path:string, _auth:AdminAuth, init?:RequestInit)=>{
    if (path.includes('/lookup?')) {
      if (path.includes('account=')) return candidate;
      if (path.includes('target=')) return {roles:externalRoles};
      return [{cidNumber:target,name:'联邦注册局'}];
    }
    if (path.endsWith('/sign')) {
      const payload=JSON.parse(String(init?.body));
      if (payload.step.phase==='review') return {expectedStateHash:'fixture-state',signers:path.includes('/system/')
        ? [signers[0],{roleCode:poster.code,personCid:candidate.personCid},{roleCode:poster.code,personCid:second}] : signers};
      if (payload.step.phase==='verify') return {verified:true};
      return {requestId:'fixture-'+payload.step.phase,signRequest:'fixture',expiresAt:2200000000};
    }
    if (path.endsWith('/decisions') && !init?.method) return [{decision,approvals:[proof]}];
    return {id:decision.id};
  });
  mocks.scan.mockReset();
  mocks.scan.mockResolvedValue({accountId:'wallet-b',signature:'fixture-signed'});
});
afterEach(async()=>{await act(async()=>root.unmount());host.remove();});
const buttons = (name:string) => [...host.querySelectorAll('button')].filter(button=>button.textContent===name);
const click = async (name:string, index=0) => {await act(async()=>buttons(name)[index].click());};
const select = async (element:HTMLSelectElement,value:string) => {
  await act(async()=>{element.value=value;element.dispatchEvent(new Event('change',{bubbles:true}));});
};
const writes = () => mocks.call.mock.calls.filter(([url,,init])=>url.endsWith('/decisions') && init?.method==='POST')
  .map(([, ,init])=>JSON.parse(init.body));

async function openExternalForm(onClose = vi.fn()){
  await act(async()=>root.render(<DecisionForm auth={auth} onClose={onClose} onSaved={async()=>{}}/>));
  await select(host.querySelector<HTMLSelectElement>('[aria-label="目标机构"]')!,target);
  await select(host.querySelector<HTMLSelectElement>('[aria-label="目标岗位"]')!,'SYSTEM_ADINISTRATOR');
  expect(host.querySelector('[aria-label="任免人员地址"]')).toBeNull();
  await click('添加人员');
  const input=host.querySelector<HTMLInputElement>('[aria-label="任免人员地址"]')!;
  await act(async()=>{
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!.call(input,'fixture-account');
    input.dispatchEvent(new Event('input',{bubbles:true}));
  });
  await act(async()=>input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true})));
  const people=host.querySelector<HTMLElement>('[role="group"][aria-label="任职人员"]')!;
  const header=people.previousElementSibling as HTMLElement;
  const add=header.querySelector('button')!;
  expect([add.textContent,add.style.height,add.style.paddingInline,add.style.gap]).toEqual(['添加人员','28px','8px','4px']);
  expect(add.disabled).toBe(true);
  expect(people.querySelector('svg[width="13"][height="13"]')).not.toBeNull();
  expect(people.querySelector<HTMLElement>('[data-identity-cid]')?.parentElement?.style.textAlign).toBe('center');
}

it('总统府自己的横向导航位于内容上方，保持产品顺序并可切换',async()=>{
  await act(async()=>root.render(<CourtyardWorkspace auth={auth}/>));
  const bar=host.querySelector<HTMLElement>('[role="tablist"]')!;
  const items=[...bar.querySelectorAll<HTMLButtonElement>('[role="tab"]')];
  expect(items.map(item=>item.textContent)).toEqual(fixture.navigation);
  expect(bar.parentElement?.style.flexDirection).toBe('column');
  expect(bar.nextElementSibling?.getAttribute('role')).toBe('tabpanel');
  expect(host.textContent).not.toContain('专用任免');
  for (const [index, item] of items.entries()) {
    await act(async()=>item.click());
    expect(item.getAttribute('aria-selected')).toBe('true');
    const panels=host.querySelectorAll('[role="tabpanel"]:not([hidden])');
    expect(panels).toHaveLength(1);
    const frames=panels[0].querySelectorAll('.onstate-directory-card');
    expect(frames).toHaveLength(1);
    expect(frames[0].querySelector('header h2')?.textContent).toBe(fixture.layout.titles[index]);
    const body=frames[0].querySelector<HTMLElement>('header + div')!;
    expect([body.style.paddingLeft,body.style.paddingRight,body.style.paddingBottom])
      .toEqual(Array(3).fill(fixture.layout.inset+'px'));
  }
});

it('任职管理只有一个列表，左标题右任免按钮',async()=>{
  await act(async()=>root.render(<Appointments auth={auth}/>));
  const sections=host.querySelectorAll('section');
  expect(sections).toHaveLength(1);
  expect(sections[0].querySelector('header h2')?.textContent).toBe(fixture.layout.listTitle);
  expect([...sections[0].querySelectorAll('header button')].map(button=>button.textContent)).toEqual(fixture.layout.roleActions.LR);
  expect([...sections[0].querySelectorAll('th')].map(th=>th.textContent)).toEqual(fixture.layout.listColumns);
  expect(sections[0].querySelectorAll('table')).toHaveLength(1);
  expect(sections[0].querySelector('table')?.dataset.rowCount).toBe('1');
  expect(host.textContent).not.toContain('任职人员');
});

it('读取任免记录失败时只提示错误', async () => {
  mocks.call.mockRejectedValueOnce(new Error('任免记录暂不可用'));
  await act(async () => root.render(<Appointments auth={auth}/>));
  expect(host.textContent).toContain('任免记录暂不可用');
  expect(buttons('刷新')).toHaveLength(0);
  expect(mocks.call).toHaveBeenCalledTimes(1);
});

it('机构信息三列左右显示名称和值，法定代表人独立显示在下方',async()=>{
  await act(async()=>root.render(<CourtyardWorkspace auth={auth}/>));
  await click('机构管理');
  const panel=host.querySelector('[role="tabpanel"]:not([hidden])')!;
  const grid=panel.querySelector('[data-columns="3"]')!;
  expect(grid.getAttribute('data-layout')).toBe(fixture.layout.informationLayout);
  expect([...grid.querySelectorAll(':scope > div > span:first-child')].map(item=>item.textContent))
    .toEqual(fixture.layout.informationFields);
  expect(grid.textContent).toContain('Presidential Office of the Federal Republic of the Chinese Nation');
  expect(grid.textContent).toContain('非盈利');
  for (const label of ['主账户','法定代表人','创建时间','行政层级']) expect(grid.textContent).not.toContain(label);
  const representative=panel.querySelector('section[aria-label="法定代表人"]')!;
  expect(grid.compareDocumentPosition(representative) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  const detail=representative.querySelector('[data-columns="1"]')!;
  expect(detail.getAttribute('data-layout')).toBe(fixture.layout.informationLayout);
  expect([...detail.querySelectorAll(':scope > div > span:first-child')].map(item=>item.textContent))
    .toEqual(fixture.layout.representativeFields);
  expect(detail.textContent).toContain('张三');
  expect(detail.textContent).toContain(first);
});

it('按岗位显示入口，两个弹窗的标题居中并使用不同查询入口',async()=>{
  for (const [role,actions] of Object.entries(fixture.layout.roleActions)) {
    await act(async()=>root.render(<Appointments auth={{...auth,roleCodes:[role]}}/>));
    expect(['总统任免职','系统设置'].filter(name=>buttons(name).length > 0)).toEqual(actions);
  }
  await click('系统设置');
  expect([...host.querySelectorAll('[role=dialog] header button')].map(button=>button.textContent)).toEqual(fixture.layout.dialogActions);
  expect(host.querySelector<HTMLElement>('[role=dialog] [data-operation-title]')?.style.textAlign).toBe('center');
  expect(host.querySelector('[role=dialog] [data-operation-title]')?.textContent).toBe(fixture.layout.dialogTitles[1]);
  expect(host.querySelector('[role=dialog] [aria-label="目标机构"]')).toBeNull();
  expect(mocks.call).toHaveBeenCalledWith(expect.stringContaining('/system/lookup?target='),expect.anything(),expect.anything());
  expect(host.querySelector('[role=dialog]')?.textContent).not.toContain('总统签名');
  await select(host.querySelector<HTMLSelectElement>('[aria-label="目标岗位"]')!, poster.code);
  const systemWrites = writes().length;
  await click('取消');
  expect(host.querySelector('[role=dialog]')).toBeNull();
  expect(writes()).toHaveLength(systemWrites);
  await act(async()=>root.render(<Appointments auth={auth}/>));
  await click('总统任免职');
  expect(host.querySelector('[role=dialog] [data-operation-title]')?.textContent).toBe(fixture.layout.dialogTitles[0]);
  expect(host.querySelector<HTMLElement>('[role=dialog] [data-operation-title]')?.style.textAlign).toBe('center');
  expect(host.querySelector('[role=dialog] [aria-label="目标机构"]')).not.toBeNull();
  await select(host.querySelector<HTMLSelectElement>('[aria-label="目标机构"]')!, target);
  await click('取消');
  expect(host.querySelector('[role=dialog]')).toBeNull();
  expect(writes()).toHaveLength(systemWrites);
});

it('系统设置只签本机构法代加管理员事务，全部写入走系统设置入口',async()=>{
  const administrator={...auth,personCid:second,accountId:'wallet-b',roleCodes:[poster.code]};
  await act(async()=>root.render(<Appointments auth={administrator}/>));
  await click('系统设置');
  await select(host.querySelector<HTMLSelectElement>('[aria-label="目标岗位"]')!,poster.code);
  await click('添加人员');
  await click('模拟账户扫码');
  expect(mocks.scan).not.toHaveBeenCalled();
  mocks.scan.mockResolvedValueOnce({accountId:'wallet-a',signature:'fixture-a'});
  await click('扫码签名',0);
  await click('扫码签名',1);
  await click('确认');
  expect(writes()).toHaveLength(1);
  expect(writes()[0].decision).toMatchObject({mode:0,cidNumber:actor});
  expect(writes()[0].approvals.map((item:typeof proof)=>item.roleCode)).toEqual(['LR',poster.code]);
  expect(writes()[0].approvals[1]).toMatchObject({personCid:second,accountId:administrator.accountId});
  expect(writes()[0].submission.requestId).toBe('fixture-transaction');
  expect(mocks.call.mock.calls.filter(([, ,init])=>init?.method==='POST').every(([url])=>url.includes('/courtyard/system/'))).toBe(true);
});

it.each([true,false])('工作台和任职管理在底框右下角分页，详情居中并从左侧返回（工作台=%s）',async(overview)=>{
  const requestId = 'institution-governance-2eda3ccd-b5d9-4647-9ae9-9dd8447f9f02';
  const txHash = '0x' + 'ab'.repeat(32);
  mocks.call.mockResolvedValueOnce(Array.from({length:21},(_,i)=>({
    decision:{...decision,id:decision.id+'-'+i},approvals:[proof,signers[1]],requestId,txHash,blockNumber:42,
  })));
  await act(async()=>root.render(<Appointments auth={auth} overview={overview}/>));
  const pager=()=>host.querySelector<HTMLElement>('[data-directory-pager]')!;
  expect(host.querySelector('header [data-directory-pager]')).toBeNull();
  expect(host.querySelector('table')?.nextElementSibling).toBe(pager());
  expect(pager().style.justifyContent).toBe('flex-end');
  expect(pager().style.marginTop).toBe('auto');
  expect(host.querySelector('table')?.dataset.rowCount).toBe('20');
  expect(host.querySelector('table')?.dataset.pagination).toBe('false');
  await click('下一页');
  expect(pager().textContent).toContain('第2页');
  expect(host.querySelector('table')?.dataset.rowCount).toBe('1');
  await click('详情');
  expect(host.querySelector('header button')?.textContent).toBe('返回列表');
  expect(host.querySelector('header button')?.getAttribute('data-button-type')).toBe('text');
  expect(host.querySelector('header button img[alt=""]')?.getAttribute('src')).toMatch(/left\.svg|^data:image\/svg\+xml/);
  expect(host.querySelector('header')?.textContent).toContain(fixture.layout.dialogTitles[0]);
  const details = [...host.querySelectorAll('[data-layout="horizontal"]')];
  expect(details[0].textContent).toContain('人员身份CID号');
  expect(details[0].textContent).not.toContain('交易哈希');
  expect(details[1].querySelectorAll('li')).toHaveLength(2);
  expect(details[1].textContent).toContain(requestId);
  expect(details[1].textContent).toContain(txHash);
  expect(host.textContent).toContain('最终区块42');
  await click('返回列表');
  expect(pager().textContent).toContain('第2页');
});

it('联邦注册局的固定系统管理员空岗出现在任职下拉，不能当成在任人员免职',async()=>{
  await openExternalForm();
  const choices=host.querySelector<HTMLSelectElement>('[aria-label="目标岗位"]')!;
  expect(vacantAdministrator.assignments).toHaveLength(0);
  expect([...choices.options].filter(option=>option.value===poster.code).map(option=>option.text)).toEqual([poster.name]);
  expect(()=>buildChange(vacantAdministrator,'remove',candidate)).toThrow('该人员没有此岗位的有效任职');
  expect(buildChange(vacantAdministrator,'appoint',candidate))
    .toEqual({kind:'administrator',person:candidate.personCid});
});

it('首签后确认只保存决定，取消不保存',async()=>{
  await openExternalForm();
  expect(buttons('确认')[0].disabled).toBe(true);
  expect(fixture.roles.every(text=>host.textContent?.includes(text))).toBe(true);
  mocks.scan.mockResolvedValueOnce({accountId:'wallet-a',signature:'fixture-a'});
  await click('扫码签名');
  expect(writes()).toHaveLength(0);
  expect(buttons('确认')[0].disabled).toBe(false);
  await click('确认');
  const [saved]=writes();
  expect(saved.approvals).toHaveLength(1);
  expect(saved.submission).toBeUndefined();
  expect(writes().filter(row=>row.submission)).toHaveLength(fixture.firstApproval.submissions);
  expect(writes()).toHaveLength(1);
});

it('同一弹窗双签后仍须确认，确认仅发送一次已签交易',async()=>{
  await openExternalForm();
  mocks.scan.mockResolvedValueOnce({accountId:'wallet-a',signature:'fixture-a'});
  await click('扫码签名',0);
  await click('扫码签名',1);
  expect(writes()).toHaveLength(0);
  expect(mocks.scan).toHaveBeenCalledTimes(3);
  expect(buttons('确认')[0].disabled).toBe(false);
  await click('确认');
  expect(writes()).toHaveLength(fixture.finalReceipt.submissions);
  expect(writes()[0].submission.requestId).toBe('fixture-transaction');
  expect(writes()[0].approvals.map((row:typeof proof)=>row.roleCode)).toEqual(['LR','PRESIDENT']);
});

it('另一登录会话在详情补签后直接提交原决定',async()=>{
  const actorB={...auth,personCid:second,accountId:'wallet-b',roleCodes:['PRESIDENT']};
  const record={decision,approvals:[proof]};
  await act(async()=>root.render(<DecisionForm auth={actorB} record={record} onClose={vi.fn()} onSaved={async()=>{}}/>));
  expect(buttons('扫码签名')[0].disabled).toBe(true);
  await click('扫码签名',1);
  expect(writes()).toHaveLength(1);
  expect(writes()[0].decision).toEqual(decision);
  expect(writes()[0].approvals[0]).toEqual(proof);
  expect(writes()[0].submission.requestId).toBe('fixture-transaction');
});

it('未获最终回执不能显示生效，免职必须匹配在任人员',()=>{
  expect(decisionStatus({decision,approvals:[proof]},0)).toBe(fixture.firstApproval.status);
  expect(decisionStatus({decision,approvals:[proof],requestId:'fixture'})).toBe('提交待确认');
  expect(decisionStatus({decision,approvals:[proof],requestId:'fixture',txHash:'fixture'})).toBe('提交待确认');
  expect(decisionStatus({decision,approvals:[proof],txHash:'fixture',blockNumber:42})).toBe(fixture.finalReceipt.status);
  expect(()=>buildChange(vacantAdministrator,'remove',candidate)).toThrow('该人员没有此岗位的有效任职');
});


it('已完成首签但取消时不创建决定',async()=>{
  const onClose = vi.fn();
  await openExternalForm(onClose);
  mocks.scan.mockResolvedValueOnce({accountId:'wallet-a',signature:'fixture-a'});
  await click('扫码签名');
  await click('取消');
  expect(onClose).toHaveBeenCalledTimes(1);
  expect(host.textContent).not.toContain('放弃填写？');
  expect(writes()).toHaveLength(0);
});
