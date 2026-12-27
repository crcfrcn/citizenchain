// 按后端工作台清单展示司法操作、机构资料和记录。 / Display judicial operations, institutional information and records according to the back-end workbench list.

import { RolesView } from '@citizenchain/onstate-platform/institutions/RolesView';
import { AssignmentsView } from '@citizenchain/onstate-platform/institutions/AssignmentsView';
import { DirectoryCard } from '@citizenchain/onstate-platform/controls/cardStyles';
import { RepresentativeView } from '@citizenchain/onstate-platform/institutions/RepresentativeView';
import { InstitutionDetailNavLayout } from '@citizenchain/onstate-platform/workspace/DetailLayout';
import type { AdminAuth } from "@citizenchain/onstate-platform/authentication/types";
import { AccountManageSection, InstitutionCitizenPay } from "@citizenchain/onstate-platform/accounts/AccountManageSection";
import { WorkspaceShell } from "@citizenchain/onstate-platform/workspace/WorkspaceShell";
import { OwnInstitutionInfoPanel, type OwnInstitutionInfoProps } from "@citizenchain/onstate-platform/institutions/InfoPanel";
import { AuditOutlined, TeamOutlined } from "@ant-design/icons";
import { Button, Empty, Space } from "antd";

// 司法院工作台。非注册局机构不复用注册局 tab,统一按操作 / 显示 / 记录组织。 / The workbench of the Judicial Court. Non-registry institutions do not reuse the registry tab, and organize according to operation/display/record.








export type JudicialWorkspaceProps = {
  auth: AdminAuth;
};

export function JudicialWorkspace({ auth }: JudicialWorkspaceProps) {
  const workspace = auth.workspace;
  if (!workspace) return null;
  return (
    <WorkspaceShell
      workspace={workspace}
      operations={
        // 账户管理归本机构在册管理员;司法类操作入口叠加显示。 / Account management belongs to the registered administrator of the institution; the entrance of judicial operation is superimposed and displayed.
        <InstitutionDetailNavLayout items={[
          {key:'accounts',label:'账户管理',content:<AccountManageSection auth={auth}/>},
          {key:'citizenpay',label:'公民付',content:<InstitutionCitizenPay auth={auth}/>},
    {key:'roles',label:'岗位管理',content:<RolesView auth={auth} cidNumber={auth.institutionCidNumber}/>},
          {key:'assignments',label:'任职管理',content:<AssignmentsView auth={auth} cidNumber={auth.institutionCidNumber}/>},
          {key:'judicial',label:'司法业务',content:<JudicialOperations auth={auth}/>},
        ]}/>
      }
      display={<JudicialDisplay auth={auth} />}
      records={<JudicialRecords />}
    />
  );
}

// 司法显示页只展示当前机构资料。 / The judicial display page only shows the current institutional information.



export function JudicialDisplay({ auth }: OwnInstitutionInfoProps) {
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <OwnInstitutionInfoPanel auth={auth} frame={DirectoryCard}><RepresentativeView auth={auth} cidNumber={auth.institutionCidNumber} embedded/></OwnInstitutionInfoPanel>
    </div>
  );
}

// 司法院操作页。当前只挂载已由后端能力位开放的司法类操作入口。 / The operation page of the judicial court. At present, only the judicial operation entrance that has been opened by the back-end capability is mounted.





export type JudicialOperationsProps = {
  auth: AdminAuth;
};

export function JudicialOperations({ auth }: JudicialOperationsProps) {
  const actions = auth.workspace?.workspace_sections
    .find((section) => section.workspace_section === 'operations')
    ?.workspace_actions.filter(action => action.action === 'sign_legislation') ?? [];

  if (actions.length === 0) {
    return <Empty description="暂无可执行操作" />;
  }

  return (
    <Space wrap>
      {actions.map((action) => {
        const icon = action.action === 'sign_legislation' ? <AuditOutlined /> : <TeamOutlined />;
        return (
          <Button
            key={action.action}
            icon={icon}
            disabled={!action.enabled}
            type={action.enabled ? 'primary' : 'default'}
          >
            {action.title}
          </Button>
        );
      })}
    </Space>
  );
}

// 司法院记录页。链上操作记录接入前只保留工作台分区位置。 / The record page of the Court of Justice. Only the workbench partition position is reserved before the on-chain operation record is accessed.



export function JudicialRecords() {
  return <Empty description="暂无记录" />;
}
