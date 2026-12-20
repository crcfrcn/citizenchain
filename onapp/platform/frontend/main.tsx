// 模块共用的主机登录页和自主登记挂载。
import { lazy, Suspense, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Alert, Button, ConfigProvider, Input, Space } from 'antd';
import { createQrAssembler, ScannerView, SigningQr } from '@gmb/protocol';
import SelfRegistration, { type SelfRegistrationApi } from './self';
import * as SharedSDK from '../../../onstate/platform/frontend/index';
import { StaffManagement, type StaffLabels } from './staff';

declare const __ONAPP_PRIVATE__: boolean;
declare const __ONAPP_PERSONAL__: boolean;
// 公民付只装载模块产物，复用当前页面的 React、会话和扫码组件。
if (__ONAPP_PRIVATE__ || __ONAPP_PERSONAL__) {
  globalThis.OnStateModules = Object.create(null);
  globalThis.OnStatePlatform = Object.freeze({ ...SharedSDK });
}

const PrivateApplication = __ONAPP_PRIVATE__
  ? lazy(() => import('../../private/frontend/workspace').then(module => ({ default: module.PrivateApplication })))
  : null;

const PersonalApplication = __ONAPP_PERSONAL__
  ? lazy(() => import('../../personal/frontend/workspace').then(module => ({ default: module.PersonalApplication })))
  : null;

type Boot = { moduleId: string; name: string; signed: boolean; workbench: string; staff: StaffLabels; links: [string,string][] };
type Choice = { code: string; label: string };
type Kind = Choice & { branch: boolean; chooseProfit: boolean };
type Challenge = { requestId: string; signRequest: string };

async function request<T>(path: string, data?: unknown): Promise<T> {
  const response = await fetch(path, data === undefined ? {} : {
    method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(data),
  });
  const result = await response.json();
  if (!response.ok) throw new Error(result.message ?? '操作失败');
  return result;
}

const query = (path: string, fields: Record<string, string>) => {
  const search = new URLSearchParams(fields).toString();
  return search ? `${path}?${search}` : path;
};
const registration: SelfRegistrationApi = {
  cities: province => request(query('/api/registration/cities', {province})),
  cityRegistry: (province, city) => request(query('/api/registration/city-registry', {province,city})),
  parent: cid => request(query('/api/registration/parent', {cid})),
  representative: cid => request(query('/api/registration/representative', {cid})),
  administrator: cid => request(query('/api/registration/administrator', {cid})),
  approval: input => request('/api/registration/approval', input),
  prepare: input => request('/api/registration/prepare', input),
  submit: (requestId, response) => request('/api/registration/submit', {requestId,response}),
  status: requestId => request(`/api/registration/status/${encodeURIComponent(requestId)}`),
};

function Scan({accept}: {accept: (raw:string)=>void}) {
  const [active,setActive]=useState(false);
  const [error,setError]=useState('');
  useEffect(() => () => assembler.close(), []);
  const [assembler]=useState(()=>createQrAssembler(()=>{}));
  return <>
    <Button onClick={()=>{setError('');setActive(value=>!value);}}>{active?'关闭摄像头':'打开摄像头'}</Button>
    {error&&<Alert type="error" message={error}/>}
    {active&&<ScannerView active onFailure={failure=>{setError(failure.message);setActive(false);}}
      onRawValue={async raw=>{
        try {
          const data=await assembler(raw);
          if(data===null)return false;
          setActive(false);
          accept(data);
        } catch(cause){setError(String(cause));setActive(false);}
      }}/>}
  </>;
}

function Exchange({wire, accept}: {wire:string;accept:(raw:string)=>void}) {
  const [response, setResponse]=useState('');
  return <Space direction="vertical">
    <SigningQr value={wire}/>
    <Scan accept={accept}/>
    <label>签名回执<Input.TextArea value={response} onChange={event=>setResponse(event.currentTarget.value)}/></label>
    <Button disabled={!response.trim()} onClick={()=>accept(response.trim())}>提交签名</Button>
  </Space>;
}

function Login({boot}: {boot:Boot}) {
  const [cid,setCid]=useState(new URLSearchParams(location.search).get('institutionCid')??'');
  const manageStaff=new URLSearchParams(location.search).get('next')==='staff';
  const [wallet,setWallet]=useState('');
  const [challenge,setChallenge]=useState<Challenge>();
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState('');
  async function begin() {
    setBusy(true);setError('');
    try {setChallenge(await request('/api/onapp/challenge',{institutionCid:cid.trim(),walletCode:wallet.trim()}));}
    catch(cause){setError(String(cause));} finally{setBusy(false);}
  }
  async function login(response:string){
    if(!challenge||busy)return;
    setBusy(true);setError('');
    try {
      const receipt=await request<{path:string}>('/api/onapp/login',{requestId:challenge.requestId,response});
      if(receipt.path===boot.workbench) location.assign(manageStaff?'/staff':receipt.path);
    } catch(cause){setError(String(cause));} finally{setBusy(false);}
  }
  return <Space direction="vertical" size="middle">
    {error&&<Alert type="error" message={error}/>}
    {boot.signed&&<a href={boot.workbench}>进入工作台</a>}
    {boot.signed&&boot.links.map(([label,path])=><a key={path} href={path}>{label}</a>)}
    {!challenge ? <>
      <label>机构 CID<Input value={cid} onChange={event=>setCid(event.currentTarget.value)}/></label>
      <label>钱包码<Input.TextArea value={wallet} onChange={event=>setWallet(event.currentTarget.value)}/></label>
      <Scan accept={setWallet}/>
      <Button type="primary" loading={busy} disabled={!cid.trim()||!wallet.trim()} onClick={()=>void begin()}>登录</Button>
    </> : <Exchange wire={challenge.signRequest} accept={response=>{ void login(response); }}/>}
    <a href="/register">注册</a>
    <a href="/staff">员工设备</a>
  </Space>;
}

type RegistrationChoices = { kinds: Kind[]; provinces: Choice[]; minimumAdministrators: number };

function Screen() {
  const signingUp=location.pathname==='/register';
  const managingStaff=location.pathname==='/staff';
  const [boot,setBoot]=useState<Boot>();
  const [choices,setChoices]=useState<RegistrationChoices>();
  const [error,setError]=useState('');
  useEffect(()=>{
    let active=true;
    request<Boot>('/api/onapp/boot').then(result=>{if(active)setBoot(result);}).catch(cause=>{if(active)setError(String(cause));});
    if(signingUp)request<RegistrationChoices>('/api/registration/choices')
      .then(result=>{
        if (!Number.isSafeInteger(result.minimumAdministrators) || result.minimumAdministrators < 1) {
          throw new Error('无法读取自主注册选项');
        }
        if(active)setChoices(result);
      }).catch(cause=>{if(active)setError(String(cause));});
    return()=>{active=false;};
  },[signingUp]);
  const workspace = boot?.moduleId === 'personal' || boot?.moduleId === 'private';
  const login = (cid?: string) => query('/login', cid ? { institutionCid: cid } : {});
  return <ConfigProvider><main className={signingUp ? 'registration-page' : undefined}>
    {!signingUp && boot && !workspace && <h1>{boot.name}</h1>}
    {error && <Alert type="error" message={error}/>}
    {PrivateApplication && boot && !signingUp && boot.moduleId === 'private' &&
      <Suspense fallback={null}><PrivateApplication/></Suspense>}
    {PersonalApplication && boot && !signingUp && boot.moduleId === 'personal' &&
      <Suspense fallback={null}><PersonalApplication/></Suspense>}
    {boot && !signingUp && !managingStaff && !workspace && <Login boot={boot}/>}
    {boot && managingStaff && !workspace && (boot.signed
      ? <StaffManagement labels={boot.staff} workbench={boot.workbench}/>
      : <a href="/login?next=staff">登录机构主机</a>)}
    {boot && signingUp && <>
      <header className="registration-header">
        <a href={login()}>← 返回登录</a>
        <h1 id="registration-title">自主注册机构</h1>
        <span>私权机构</span>
      </header>
      {choices && <SelfRegistration moduleId={boot.moduleId} api={registration} kinds={choices.kinds} provinces={choices.provinces}
        minimumAdministrators={choices.minimumAdministrators} renderSign={(wire, onSigned) => <Exchange key={wire} wire={wire} accept={onSigned}/>}
        onFinalized={receipt => { location.assign(login(receipt.institutionCid)); }}/>}
    </>}
  </main></ConfigProvider>;
}

const root=document.getElementById('root');
if(root) createRoot(root).render(<Screen/>);
