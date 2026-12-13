// 私权机构工作台。

import { RolesView } from '@gmb/onchina-platform/institutions/RolesView';
import { AssignmentsView } from '@gmb/onchina-platform/institutions/AssignmentsView';
import { RepresentativeView } from '@gmb/onchina-platform/institutions/RepresentativeView';
import { InstitutionDetailNavLayout } from '@gmb/onchina-platform/workspace/DetailLayout';
import { Empty } from "antd";
import type { AdminAuth } from "@gmb/onchina-platform/authentication/types";
import { AccountManageSection, InstitutionCitizenPay } from "@gmb/onchina-platform/accounts/AccountManageSection";
import { OwnInstitutionInfoPanel } from "@gmb/onchina-platform/institutions/InfoPanel";
import { WorkspaceShell } from "@gmb/onchina-platform/workspace/WorkspaceShell";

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
    {key:'citizenpay',label:'公民付',content:<InstitutionCitizenPay auth={auth}/>},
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
