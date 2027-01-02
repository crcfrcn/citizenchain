// 机构管理工作台。

import { RolesView, AssignmentsView, RepresentativeInformation, getOwnInstitution, getGovernanceState, InstitutionCategoryLabel,
  PRIVATE_TYPE_LABEL, PARTNERSHIP_KIND_LABEL, useInstitutionCodeLabels, type GovernanceState, type Institution } from '../../../node/frontend/on/orgs';
import type { CitizenPayLoader } from '../../src/frontend/main';
import { Alert, Button, ConfigProvider, Descriptions, Spin } from 'antd';
import { useEffect, useState } from 'react';
import { AuthProvider, useAdminLoginSession, useAuth, useAuthContext, usePasskeyRegistration } from "../../../node/frontend/on/auth";
import type { AdminAuth, AdminIdentifyResult } from "../../../node/frontend/on/auth";
import { AccountManageSection, InstitutionFundsPanel } from "../../../node/frontend/on/accounts";

import { LoginPage, LoginView } from '../../../node/frontend/on/login';
import { request } from '../../../node/frontend/on/http';
import { IdentityCidText } from '../../../node/frontend/client/cid';
import ErrorBoundary, { cidTheme, notice, PlatformBrand, WorkbenchHeader, WorkbenchSession, WorkspaceTabs, workspaceContentStyle } from '../../../node/frontend/on/controls';
import { DirectoryCard } from '../../src/frontend/cards';
import { StaffPeople, StaffRoles } from './staff';

// 机构管理的本机构工作台。 / The current institution's management workbench.
//
// 本页面只展示当前登录机构自身信息与已授权模块，不提供注册局使用的省市筛选、 / This page only shows the current login institution's own information and authorized modules, and does not provide provincial and municipal screening used by the registration bureau,
// 私权机构目录或其它机构详情入口。所有写权限仍由后端按准确身份CID号 独立校验。 / Directory of private rights institutions or the entrance to the details of other institutions. All write permissions are still independently verified by the back-end according to the exact identity CID number.

export type PrivateInstitutionWorkspaceProps = {
  auth: AdminAuth;
  loadCitizenPay: CitizenPayLoader;
};

function PrivateCitizenPay({ auth, loadCitizenPay }: PrivateInstitutionWorkspaceProps) {
  const [attempt, setAttempt] = useState(0);
  const [content, setContent] = useState<{
    panel?: Awaited<ReturnType<CitizenPayLoader>>;
    failed?: boolean;
  }>({});
  useEffect(() => {
    let current = true;
    void loadCitizenPay(attempt > 0).then(panel => {
      if (current) setContent({ panel });
    }).catch(error => {
      if (current) {
        console.error('装载机构公民付失败', error);
        setContent({ failed: true });
      }
    });
    return () => { current = false; };
  }, [attempt, loadCitizenPay]);

  const Panel = content.panel;
  const unavailable = <Alert type="error" showIcon message="公民付暂不可用" action={
    <Button size="small" onClick={() => {
      setContent({});
      setAttempt(value => value + 1);
    }}>重试</Button>
  }/>;
  if (Panel) return <ErrorBoundary key={attempt} fallback={<DirectoryCard title="公民付">{unavailable}</DirectoryCard>}>
    <Panel accessToken={auth.accessToken} institutionAuth={auth} frame={DirectoryCard}/>
  </ErrorBoundary>;
  return <DirectoryCard title="公民付">{content.failed ? unavailable :
    <div role="status" aria-label="正在加载公民付"><Spin/></div>}</DirectoryCard>;
}

function PrivateInstitutionInfo({ auth }: { auth: AdminAuth }) {
  const [institution, setInstitution] = useState<Institution>();
  const [failed, setFailed] = useState(false);
  const [representative, setRepresentative] = useState<GovernanceState['representative']>();
  const [representativeFailed, setRepresentativeFailed] = useState(false);
  const codes = useInstitutionCodeLabels();
  useEffect(() => {
    let active = true;
    setInstitution(undefined);
    setFailed(false);
    setRepresentative(undefined);
    setRepresentativeFailed(false);
    // 只读取当前会话的本机构，避免把旧机构资料带入新会话。
    getOwnInstitution(auth)
      .then(({ institution: detail }) => { if (active) setInstitution(detail); })
      .catch(() => { if (active) setFailed(true); });
    getGovernanceState(auth, auth.institutionCidNumber)
      .then(({ cidNumber, representative: current }) => {
        if (!active) return;
        if (cidNumber === auth.institutionCidNumber) setRepresentative(current ?? null);
        else setRepresentativeFailed(true);
      })
      .catch(() => { if (active) setRepresentativeFailed(true); });
    return () => { active = false; };
  }, [auth]);

  const code = institution?.institutionCode || auth.institutionCode;
  const scope = institution ? [institution.provinceName, institution.cityName, institution.townName]
    : [auth.scopeProvinceName, auth.scopeCityName, auth.scopeTownName];
  const photo = representative && institution?.cidNumber === auth.institutionCidNumber
    && institution.legalRepresentative?.cid_number === representative.personCid ? institution : null;
  return <DirectoryCard title="机构管理">
    {failed ? <Alert type="error" message="暂无法读取机构信息"/> : <Spin spinning={!institution}>
      <Descriptions bordered column={{ xs: 1, sm: 2, lg: 3 }} layout="horizontal"
        styles={{ content: { overflowWrap: 'anywhere' } }}>
        <Descriptions.Item label="机构全称">{institution?.fullName || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构简称">{institution?.shortName || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构码">{codes[code] ? `${codes[code]}（${code}）` : code || '—'}</Descriptions.Item>
        <Descriptions.Item label="中文全称">{institution?.fullNameZh || '—'}</Descriptions.Item>
        <Descriptions.Item label="中文简称">{institution?.shortNameZh || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构类别">{institution ? InstitutionCategoryLabel[institution.category] : '—'}</Descriptions.Item>
        <Descriptions.Item label="英文全称">{institution?.fullNameEn || '—'}</Descriptions.Item>
        <Descriptions.Item label="英文简称">{institution?.shortNameEn || '—'}</Descriptions.Item>
        <Descriptions.Item label="主体状态">{institution?.status === 'ACTIVE' ? '正常' : institution?.status === 'REVOKED' ? '已注销' : '—'}</Descriptions.Item>
        <Descriptions.Item label="身份CID号"><IdentityCidText value={institution?.cidNumber || auth.institutionCidNumber}/></Descriptions.Item>
        <Descriptions.Item label="盈利属性">{institution?.p1 === '0' ? '非盈利' : institution?.p1 === '1' ? '盈利' : '—'}</Descriptions.Item>
        <Descriptions.Item label="辖区">{scope.filter(Boolean).join(' / ') || '全国'}</Descriptions.Item>
        {institution?.privateType && <Descriptions.Item label="私权类型">{PRIVATE_TYPE_LABEL[institution.privateType]}</Descriptions.Item>}
        {institution?.hasLegalPersonality != null && <Descriptions.Item label="法人资格">{institution.hasLegalPersonality ? '具有法人资格' : '不具有法人资格'}</Descriptions.Item>}
        {institution?.partnershipKind && <Descriptions.Item label="合伙类型">{PARTNERSHIP_KIND_LABEL[institution.partnershipKind]}</Descriptions.Item>}
        {institution?.parentCidNumber && <Descriptions.Item label="所属法人身份CID号"><IdentityCidText value={institution.parentCidNumber}/></Descriptions.Item>}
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

export function PrivateInstitutionWorkspace({ auth, loadCitizenPay }: PrivateInstitutionWorkspaceProps) {
  const [active, setActive] = useState('workbench');
  if (auth.workspace?.workspace_kind !== 'private') return null;

  const cidNumber = auth.institutionCidNumber;
  const tabs = [
    { key: 'workbench', title: '工作台', content: <InstitutionFundsPanel auth={auth} cidNumber={cidNumber} layout="governance" frame={DirectoryCard}>
      <Descriptions bordered items={[{ key: 'cid', label: '机构 CID', children: <IdentityCidText value={cidNumber}/> }]}/>
    </InstitutionFundsPanel> },
    { key: 'citizenpay', title: '公民付', content: <PrivateCitizenPay auth={auth} loadCitizenPay={loadCitizenPay}/> },
    { key: 'accounts', title: '账户管理', content: <AccountManageSection auth={auth} frame={DirectoryCard}/> },
    { key: 'roles', title: '岗位管理', content: <>
      <StaffRoles auth={auth} cidNumber={cidNumber}/>
      <RolesView auth={auth} cidNumber={cidNumber} frame={DirectoryCard}/>
    </> },
    { key: 'staff', title: '人员管理', content: <StaffPeople auth={auth} cidNumber={cidNumber}/> },
    { key: 'assignments', title: '任职管理', content: <AssignmentsView auth={auth} cidNumber={cidNumber} frame={DirectoryCard}/> },
    { key: 'information', title: '机构管理', content: <PrivateInstitutionInfo auth={auth}/> },
  ];

  return <WorkspaceTabs label="机构管理工作台" tabs={tabs} active={active} onChange={setActive}>
    {key => key === active && tabs.find(tab => tab.key === key)?.content}
  </WorkspaceTabs>;
}

function PrivateLogin({ loadCitizenPay, moduleName }: { loadCitizenPay: CitizenPayLoader; moduleName: string }) {
  const { auth } = useAuth();
  const { logout } = useAuthContext();
  const acceptLogin = useAdminLoginSession();
  const { busy, register } = usePasskeyRegistration();
  if (!auth) return <LoginPage brand={<PlatformBrand platform="链上应用平台" moduleName={moduleName} />} actions={<a href="/register">注册</a>}>
    <LoginView<AdminIdentifyResult> request={request} onAdminLogin={acceptLogin} report={notice}
      renderCandidateCid={cid => <IdentityCidText value={cid} />}
      preferredInstitutionCid={new URLSearchParams(window.location.search).get("institutionCid") ?? undefined} />
  </LoginPage>;
  const institution = auth.shortName?.trim() || moduleName;
  const family = auth.familyName?.trim();
  const given = auth.givenName?.trim();
  const name = family && given ? family + given : '匿名用户';
  return <ConfigProvider theme={cidTheme}><section className="onapp-private-workspace" style={{
    boxSizing: 'border-box', height: '100dvh', display: 'flex', flexDirection: 'column',
    overflow: 'hidden', background: 'linear-gradient(145deg, #0f172a, #134e4a 42%, #0f766e)',
    fontFamily: cidTheme.token?.fontFamily,
  }}>
    <WorkbenchHeader platform="链上应用平台" moduleName={moduleName}>
      <WorkbenchSession institution={institution} name={name} onLogout={logout} />
    </WorkbenchHeader>
    <div style={workspaceContentStyle}>
      {auth.setupRequired
        ? <Button type="primary" loading={busy} onClick={() => void register()}>设置密钥</Button>
        : <PrivateInstitutionWorkspace key={auth.accessToken} auth={auth} loadCitizenPay={loadCitizenPay}/>}
    </div>
  </section></ConfigProvider>;
}

export function PrivateApplication({ loadCitizenPay, moduleName }: { loadCitizenPay: CitizenPayLoader; moduleName: string }) {
  return <AuthProvider><PrivateLogin loadCitizenPay={loadCitizenPay} moduleName={moduleName} /></AuthProvider>;
}
