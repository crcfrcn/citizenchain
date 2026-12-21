// 私权机构工作台。

import { RolesView, AssignmentsView, RepresentativeView, OwnInstitutionInfoPanel } from '../../../onstate/platform/frontend/orgs';
import { InstitutionDetailNavLayout, WorkspaceShell } from '../../../onstate/platform/frontend/workspace';
import { ApplicationCitizenPayPanel as CitizenPayPanel } from '../../../onstate/platform/frontend/modules';
import { Empty, Button } from "antd";
import { AuthProvider, useAdminLoginSession, useAuth, useAuthContext, usePasskeyRegistration } from "../../../onstate/platform/frontend/auth";
import type { AdminAuth, AdminIdentifyResult } from "../../../onstate/platform/frontend/auth";
import { AccountManageSection } from "../../../onstate/platform/frontend/accounts";

import { LoginView } from '../../../node/frontend/desktop/login';
import { request } from '../../../onstate/platform/frontend/http';
import { IdentityCidText } from '../../../onstate/platform/frontend/codes';
import { notice } from '../../../onstate/platform/frontend/controls';

// 私权机构本机构工作台。 / The workbench of the private power institution.
//
// 本页面只展示当前登录机构自身信息与已授权模块，不提供注册局使用的省市筛选、 / This page only shows the current login institution's own information and authorized modules, and does not provide provincial and municipal screening used by the registration bureau,
// 私权机构目录或其它机构详情入口。所有写权限仍由后端按准确身份CID号 独立校验。 / Directory of private rights institutions or the entrance to the details of other institutions. All write permissions are still independently verified by the back-end according to the exact identity CID number.

export type PrivateInstitutionWorkspaceProps = {
  auth: AdminAuth;
};

function PrivateOperations({ auth }: PrivateInstitutionWorkspaceProps) {
  return <InstitutionDetailNavLayout items={[
    {key:'accounts',label:'账户管理',content:<AccountManageSection auth={auth}/>},
    {key:'citizenpay',label:'公民付',content:<CitizenPayPanel key={auth.accessToken} accessToken={auth.accessToken} institutionAuth={auth}/>},
    {key:'roles',label:'岗位管理',content:<RolesView auth={auth} cidNumber={auth.institutionCidNumber}/>},
    {key:'assignments',label:'任职管理',content:<AssignmentsView auth={auth} cidNumber={auth.institutionCidNumber}/>},
    {key:'representative',label:'法定代表人',content:<RepresentativeView auth={auth} cidNumber={auth.institutionCidNumber}/>},
  ]}/>;
}

function PrivateDisplay({ auth }: PrivateInstitutionWorkspaceProps) {
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <OwnInstitutionInfoPanel auth={auth} />
    </div>
  );
}

function PrivateRecords() {
  return <Empty description="当前机构暂无操作记录" />;
}

export function PrivateInstitutionWorkspace({ auth }: PrivateInstitutionWorkspaceProps) {
  if (!auth.workspace || auth.workspace.workspace_kind !== 'private') return null;
  return (
    <WorkspaceShell
      workspace={auth.workspace}
      operations={<PrivateOperations auth={auth} />}
      display={<PrivateDisplay auth={auth} />}
      records={<PrivateRecords />}
    />
  );
}

function PrivateLogin() {
  const { auth } = useAuth();
  const { logout } = useAuthContext();
  const acceptLogin = useAdminLoginSession();
  const { busy, register } = usePasskeyRegistration();
  if (!auth) return <section className="onapp-scan-page">
    <header><h1>私权机构</h1><a href="/register">注册</a></header>
    <LoginView<AdminIdentifyResult> request={request} onAdminLogin={acceptLogin} report={notice}
      renderCandidateCid={cid => <IdentityCidText value={cid} />}
      preferredInstitutionCid={new URLSearchParams(window.location.search).get("institutionCid") ?? undefined} />
  </section>;
  if (auth.setupRequired) {
    return <><h1>私权机构</h1><Button type="primary" loading={busy} onClick={() => void register()}>设置密钥</Button>
      <Button onClick={logout}>退出</Button></>;
  }
  return <><h1>私权机构</h1><Button onClick={logout}>退出</Button><PrivateInstitutionWorkspace auth={auth}/></>;
}

export function PrivateApplication() {
  return <AuthProvider><PrivateLogin /></AuthProvider>;
}
