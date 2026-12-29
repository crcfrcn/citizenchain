// 按后端工作台清单展示司法操作、机构资料和记录。 / Display judicial operations, institutional information and records according to the back-end workbench list.

import { RolesView } from '@citizenchain/onstate-platform/institutions/RolesView';
import { AssignmentsView } from '@citizenchain/onstate-platform/institutions/AssignmentsView';
import { DirectoryCard } from '@citizenchain/onstate-platform/controls/cardStyles';
import { RepresentativeInformation } from '@citizenchain/onstate-platform/institutions/RepresentativeView';
import { getGovernanceState, getOwnInstitution, InstitutionCategoryLabel } from '@citizenchain/onstate-platform/institutions/governance';
import { IdentityCidText } from '@citizenchain/onstate-platform/codes/identityCid';
import { useEffect, useState } from 'react';
import { InstitutionDetailNavLayout } from '@citizenchain/onstate-platform/workspace/DetailLayout';
import type { AdminAuth } from "@citizenchain/onstate-platform/authentication/types";
import { AccountManageSection, InstitutionCitizenPay } from "@citizenchain/onstate-platform/accounts/AccountManageSection";
import { WorkspaceShell } from "@citizenchain/onstate-platform/workspace/WorkspaceShell";
import type { OwnInstitutionInfoProps } from "@citizenchain/onstate-platform/institutions/InfoPanel";
import { AuditOutlined, TeamOutlined } from "@ant-design/icons";
import { Alert, Button, Descriptions, Empty, Space, Spin } from "antd";

// 司法院工作台。非注册局机构不复用注册局 tab,统一按操作 / 显示 / 记录组织。 / The workbench of the Judicial Court. Non-registry institutions do not reuse the registry tab, and organize according to operation/display/record.








export type JudicialWorkspaceProps = {
  auth: AdminAuth;
};

export function JudicialWorkspace({ auth }: JudicialWorkspaceProps) {
  const workspace = auth.workspace;
  if (!workspace) return null;
  return (
    <WorkspaceShell
      workspace={workspace} displayTitle="机构管理"
      operations={
        // 账户管理归本机构在册管理员;司法类操作入口叠加显示。 / Account management belongs to the registered administrator of the institution; the entrance of judicial operation is superimposed and displayed.
        <InstitutionDetailNavLayout items={[
          {key:'accounts',label:'账户管理',content:<AccountManageSection auth={auth} title="账户管理"/>},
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



type Institution = Awaited<ReturnType<typeof getOwnInstitution>>['institution'];
type Representative = Awaited<ReturnType<typeof getGovernanceState>>['representative'];

export function JudicialDisplay({ auth }: OwnInstitutionInfoProps) {
  const [institution, setInstitution] = useState<Institution>();
  const [failed, setFailed] = useState(false);
  const [representative, setRepresentative] = useState<Representative | null>();
  const [representativeFailed, setRepresentativeFailed] = useState(false);
  useEffect(() => {
    let active = true;
    setInstitution(undefined);
    setFailed(false);
    setRepresentative(undefined);
    setRepresentativeFailed(false);
    getOwnInstitution(auth)
      .then(({ institution: detail }) => { if (active) setInstitution(detail); })
      .catch(() => { if (active) setFailed(true); });
    getGovernanceState(auth, auth.institutionCidNumber)
      .then(({ representative: current }) => { if (active) setRepresentative(current ?? null); })
      .catch(() => { if (active) setRepresentativeFailed(true); });
    return () => { active = false; };
  }, [auth]);

  const scope = institution ? [institution.provinceName, institution.cityName, institution.townName]
    : [auth.scopeProvinceName, auth.scopeCityName, auth.scopeTownName];
  const status = institution?.status;
  // 照片须同时对应当前机构与链上在任法代。
  const photo = representative && institution?.cidNumber === auth.institutionCidNumber
    && institution.legalRepresentative?.cid_number === representative.personCid ? institution : undefined;
  return <DirectoryCard title="机构管理">
    {failed ? <Alert type="error" message="暂无法读取机构信息"/> : <Spin spinning={!institution}>
      <Descriptions bordered column={3} layout="horizontal" styles={{ content: { overflowWrap:'anywhere' } }}>
        <Descriptions.Item label="机构全称">{institution?.fullName || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构简称">{institution?.shortName || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构码">{institution?.institutionCode || auth.institutionCode}</Descriptions.Item>
        <Descriptions.Item label="中文全称">{institution?.fullNameZh || '—'}</Descriptions.Item>
        <Descriptions.Item label="中文简称">{institution?.shortNameZh || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构类别">{institution?.category ? InstitutionCategoryLabel[institution.category] : '—'}</Descriptions.Item>
        <Descriptions.Item label="英文全称">{institution?.fullNameEn || '—'}</Descriptions.Item>
        <Descriptions.Item label="英文简称">{institution?.shortNameEn || '—'}</Descriptions.Item>
        <Descriptions.Item label="主体状态">{status === 'ACTIVE' ? '正常' : status === 'REVOKED' ? '已注销' : status || '—'}</Descriptions.Item>
        <Descriptions.Item label="身份CID号"><IdentityCidText value={institution?.cidNumber || auth.institutionCidNumber}/></Descriptions.Item>
        <Descriptions.Item label="盈利属性">{institution?.p1 === '0' ? '非盈利' : institution?.p1 === '1' ? '盈利' : '—'}</Descriptions.Item>
        <Descriptions.Item label="辖区">{scope.filter(Boolean).join(' / ') || '全国'}</Descriptions.Item>
      </Descriptions>
    </Spin>}
    <section aria-label="法定代表人" style={{ marginTop: 24 }}>
      <h2 style={{ margin: '0 0 16px', fontSize: 16 }}>法定代表人</h2>
      {representativeFailed ? <Alert type="error" message="暂无法读取法定代表人"/> :
        <Spin spinning={representative === undefined}>
          <RepresentativeInformation auth={auth} current={representative} photo={photo}/>
        </Spin>}
    </section>
  </DirectoryCard>;
}

// 司法院操作页。当前只挂载已由后端能力位开放的司法类操作入口。 / The operation page of the judicial court. At present, only the judicial operation entrance that has been opened by the back-end capability is mounted.





export type JudicialOperationsProps = {
  auth: AdminAuth;
};

export function JudicialOperations({ auth }: JudicialOperationsProps) {
  const actions = auth.workspace?.workspace_sections
    .find((section) => section.workspace_section === 'operations')
    ?.workspace_actions.filter(action => action.action === 'sign_legislation') ?? [];

  return (
    <DirectoryCard title="司法业务" actions={<InstitutionCitizenPay auth={auth} transfer />}>
    <Space wrap>
      {!actions.length && <Empty description="暂无可执行操作" />}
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
    </DirectoryCard>
  );
}

// 司法院记录页。链上操作记录接入前只保留工作台分区位置。 / The record page of the Court of Justice. Only the workbench partition position is reserved before the on-chain operation record is accessed.



export function JudicialRecords() {
  return <Empty description="暂无记录" />;
}
