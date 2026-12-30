// 模块共用的主机登录页和自主登记挂载。
import { lazy, Suspense, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Alert, ConfigProvider } from 'antd';
import { LoginPage, LoginView } from '../../../node/frontend/on/login';
import { SigningExchange } from '../../../node/frontend/on/qr';
import SelfRegistration, { type SelfRegistrationApi } from './self';
import * as react from 'react';
import * as react_jsx_runtime from 'react/jsx-runtime';
import * as antd from 'antd';
import * as ant_design_icons from '@ant-design/icons';
import { loadModuleView, request as payRequest } from '../../../node/frontend/on/http';
import { passkeySubmitHeaders, type AdminAuth } from '../../../node/frontend/on/auth';
import { decodeCc58, encodeCc58 } from '../../../node/frontend/on/codes';
import { useChainSign, SigningQr, WalletAddressInput } from '../../../node/frontend/on/signing';
import { DirectoryCard, DirectoryPager, DirectorySearch, directoryListStyle, useDirectoryCursor, useDirectorySize, directoryStyles, workspaceLayout } from './cards';
import { AmountInput, OperationAction, OperationModal, RoleSelect, roleOption, WorkbenchLayout } from '../../../node/frontend/on/controls';
import { StaffManagement, type StaffLabels } from './staff';

declare const __ONAPP_PRIVATE__: boolean;
declare const __ONAPP_PERSONAL__: boolean;
declare const __ONAPP_BUILD_MODULE__: string;
// 公民付只装载模块产物，复用当前页面的 React、会话和扫码组件。
if (__ONAPP_PRIVATE__ || __ONAPP_PERSONAL__) {
  globalThis.OnStateModules = Object.create(null);
  globalThis.OnStatePlatform = Object.freeze({
    react, react_jsx_runtime, antd, ant_design_icons, request: payRequest, passkeySubmitHeaders,
    decodeCc58, encodeCc58, useChainSign, SigningQr, DirectoryCard, DirectoryPager, DirectorySearch,
    directoryListStyle, useDirectoryCursor, useDirectorySize, AmountInput, OperationAction, OperationModal,
    RoleSelect, roleOption, WalletAddressInput,
  });
}

type CitizenPayProps = {
  accessToken: string;
  institutionAuth?: AdminAuth;
  personalView?: 'account' | 'receipts';
  frame?: typeof DirectoryCard;
};

// 链上应用统一选择公民付清单，个人和私权工作台共享这个装载入口。
function loadCitizenPay(retry = false) {
  return loadModuleView<CitizenPayProps>('/api/onapp/host/citizenpay-manifest', 'citizenpay', 'CitizenPayPanel', retry);
}

export type CitizenPayLoader = typeof loadCitizenPay;

function Workspace({children}: {children: react.ReactNode}) {
  return <WorkbenchLayout.Provider value={workspaceLayout}><style>{directoryStyles}</style>{children}</WorkbenchLayout.Provider>;
}

const PrivateApplication = __ONAPP_PRIVATE__
  ? lazy(() => import('../../private/frontend/workspace').then(module => ({ default: module.PrivateApplication })))
  : null;

const PersonalApplication = __ONAPP_PERSONAL__
  ? lazy(() => import('../../personal/frontend/workspace').then(module => ({ default: module.PersonalApplication })))
  : null;

// 独立产物只装入对应登录页；整包按当前模块选择。版式和背景归各自模块。
const tuyuLoginPages = {
  tuyufood: !__ONAPP_BUILD_MODULE__ || __ONAPP_BUILD_MODULE__ === 'tuyufood' ? lazy(() => import('../../tuyufood/frontend/login')) : undefined,
  tuyuhotel: !__ONAPP_BUILD_MODULE__ || __ONAPP_BUILD_MODULE__ === 'tuyuhotel' ? lazy(() => import('../../tuyuhotel/frontend/login')) : undefined,
  tuyuticket: !__ONAPP_BUILD_MODULE__ || __ONAPP_BUILD_MODULE__ === 'tuyuticket' ? lazy(() => import('../../tuyuticket/frontend/login')) : undefined,
  tuyutour: !__ONAPP_BUILD_MODULE__ || __ONAPP_BUILD_MODULE__ === 'tuyutour' ? lazy(() => import('../../tuyutour/frontend/login')) : undefined,
  tuyufactory: !__ONAPP_BUILD_MODULE__ || __ONAPP_BUILD_MODULE__ === 'tuyufactory' ? lazy(() => import('../../tuyufactory/frontend/login')) : undefined,
};

type Boot = { moduleId: string; name: string; signed: boolean; workbench: string; staff: StaffLabels; links: [string,string][] };
type Choice = { code: string; label: string };
type Kind = Choice & { branch: boolean; chooseProfit: boolean };

async function request<T>(path: string, data?: unknown, signal?: AbortSignal): Promise<T> {
  const response = await fetch(path, data === undefined ? { signal } : {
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
  checkTradeName: (name, signal) => request(query('/api/onapp/registration/check-trade-name', {name}), undefined, signal),
  cities: province => request(query('/api/onapp/registration/cities', {province})),
  cityRegistry: (province, city) => request(query('/api/onapp/registration/city-registry', {province,city})),
  representative: wallet => request(query('/api/onapp/registration/representative', {wallet})),
  administrator: wallet => request(query('/api/onapp/registration/administrator', {wallet})),
  approval: input => request('/api/onapp/registration/approval', input),
  prepare: input => request('/api/onapp/registration/prepare', input),
  submit: (requestId, response) => request('/api/onapp/registration/submit', {requestId,response}),
  status: requestId => request(`/api/onapp/registration/status/${encodeURIComponent(requestId)}`),
};

type RegistrationChoices = { kinds: Kind[]; provinces: Choice[]; minimumAdministrators: number };

function Screen() {
  const signingUp=location.pathname==='/register';
  const managingStaff=location.pathname==='/staff';
  const [boot,setBoot]=useState<Boot>();
  const [choices,setChoices]=useState<RegistrationChoices>();
  const [error,setError]=useState('');
  useEffect(()=>{
    let active=true;
    request<Boot>('/api/onapp/host/boot').then(result=>{if(active)setBoot(result);}).catch(cause=>{if(active)setError(String(cause));});
    if(signingUp)request<RegistrationChoices>('/api/onapp/registration/choices')
      .then(result=>{
        if (!Number.isSafeInteger(result.minimumAdministrators) || result.minimumAdministrators < 1) {
          throw new Error('无法读取自主注册选项');
        }
        if(active)setChoices(result);
      }).catch(cause=>{if(active)setError(String(cause));});
    return()=>{active=false;};
  },[signingUp]);
  const tuyuLogin = boot && Object.hasOwn(tuyuLoginPages, boot.moduleId)
    ? tuyuLoginPages[boot.moduleId as keyof typeof tuyuLoginPages]
    : undefined;
  const MerchantLoginPage = tuyuLogin ?? LoginPage;
  const workspace = boot?.moduleId === 'personal' || boot?.moduleId === 'private';
  const parameters = new URLSearchParams(location.search);
  const login = (cid?: string) => query('/login', cid ? { institutionCid: cid } : {});
  return <ConfigProvider><main className={signingUp ? 'registration-page' : undefined}>
    {error && <Alert type="error" message={error}/>}
    {PrivateApplication && boot && !signingUp && boot.moduleId === 'private' &&
      <Suspense fallback={null}><Workspace><PrivateApplication loadCitizenPay={loadCitizenPay}/></Workspace></Suspense>}
    {PersonalApplication && boot && !signingUp && boot.moduleId === 'personal' &&
      <Suspense fallback={null}><Workspace><PersonalApplication loadCitizenPay={loadCitizenPay}/></Workspace></Suspense>}
    {boot && !signingUp && !managingStaff && !workspace && <Suspense fallback={null}>
      <MerchantLoginPage title={tuyuLogin ? `${boot.name}管理系统` : boot.name} actions={!tuyuLogin && <>
        {boot.signed && <a href={boot.workbench}>进入工作台</a>}
        {boot.signed && boot.links.map(([label,path]) => <a key={path} href={path}>{label}</a>)}
        <a href="/register">注册</a>
        <a href="/staff">员工设备</a>
      </>}>
        <LoginView preferredInstitutionCid={parameters.get('institutionCid') ?? undefined}
          onMerchantLogin={path => {
            if (path === boot.workbench) location.assign(parameters.get('next') === 'staff' ? '/staff' : path);
          }} />
      </MerchantLoginPage>
    </Suspense>}
    {boot && managingStaff && !workspace && <h1>{boot.name}</h1>}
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
        minimumAdministrators={choices.minimumAdministrators} renderSign={(wire, onSigned) => <SigningExchange key={wire} wire={wire} accept={onSigned}/>}
        onFinalized={receipt => { location.assign(login(receipt.institutionCid)); }}/>}
    </>}
  </main></ConfigProvider>;
}

const root=document.getElementById('root');
if(root) createRoot(root).render(<Screen/>);
