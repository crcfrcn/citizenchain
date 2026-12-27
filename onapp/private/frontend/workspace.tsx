// 私权机构工作台。

import { RolesView, AssignmentsView, RepresentativeView, getOwnInstitution, InstitutionCategoryLabel,
  PRIVATE_TYPE_LABEL, PARTNERSHIP_KIND_LABEL, useInstitutionCodeLabels, type Institution } from '../../../node/frontend/on/orgs';
import type { CitizenPayLoader } from '../../src/frontend/main';
import { Alert, Button, ConfigProvider, Descriptions, Spin } from 'antd';
import { useEffect, useId, useState } from 'react';
import { AuthProvider, useAdminLoginSession, useAuth, useAuthContext, usePasskeyRegistration } from "../../../node/frontend/on/auth";
import type { AdminAuth, AdminIdentifyResult } from "../../../node/frontend/on/auth";
import { AccountManageSection, InstitutionFundsPanel } from "../../../node/frontend/on/accounts";

import { LoginPage, LoginView } from '../../../node/frontend/on/login';
import { request } from '../../../node/frontend/on/http';
import { IdentityCidText } from '../../../node/frontend/client/cid';
import { cidTheme, notice, PlatformBrand } from '../../../node/frontend/on/controls';
import { DirectoryCard, WORKSPACE_INSET } from '../../src/frontend/cards';

// 私权机构本机构工作台。 / The workbench of the private power institution.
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
  if (Panel) return <Panel accessToken={auth.accessToken} institutionAuth={auth} frame={DirectoryCard}/>;
  return <DirectoryCard title="公民付">{content.failed ? <Alert type="error" showIcon message="公民付暂不可用" action={
    <Button size="small" onClick={() => {
      setContent({});
      setAttempt(value => value + 1);
    }}>重试</Button>
  }/> : <div role="status" aria-label="正在加载公民付"><Spin/></div>}</DirectoryCard>;
}

function PrivateInstitutionInfo({ auth }: { auth: AdminAuth }) {
  const [institution, setInstitution] = useState<Institution>();
  const [failed, setFailed] = useState(false);
  const codes = useInstitutionCodeLabels();
  useEffect(() => {
    let active = true;
    setInstitution(undefined);
    setFailed(false);
    // 只读取当前会话的本机构，避免把旧机构资料带入新会话。
    getOwnInstitution(auth)
      .then(({ institution: detail }) => { if (active) setInstitution(detail); })
      .catch(() => { if (active) setFailed(true); });
    return () => { active = false; };
  }, [auth]);

  const code = institution?.institutionCode || auth.institutionCode;
  const scope = institution ? [institution.provinceName, institution.cityName, institution.townName]
    : [auth.scopeProvinceName, auth.scopeCityName, auth.scopeTownName];
  return <DirectoryCard title="本机构信息">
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
    <RepresentativeView auth={auth} cidNumber={auth.institutionCidNumber} institution={institution} embedded/>
  </DirectoryCard>;
}

export function PrivateInstitutionWorkspace({ auth, loadCitizenPay }: PrivateInstitutionWorkspaceProps) {
  const [active, setActive] = useState('home');
  const id = useId();
  if (auth.workspace?.workspace_kind !== 'private') return null;

  const cidNumber = auth.institutionCidNumber;
  const tabs = [
    { key: 'home', label: '首页', content: <DirectoryCard title="首页"><Descriptions bordered items={[
      { key: 'cid', label: '机构 CID', children: <IdentityCidText value={cidNumber}/> },
    ]}/></DirectoryCard> },
    { key: 'citizenpay', label: '公民付', content: <PrivateCitizenPay auth={auth} loadCitizenPay={loadCitizenPay}/> },
    { key: 'accounts', label: '账户管理', content: <AccountManageSection auth={auth} frame={DirectoryCard}/> },
    { key: 'governance', label: '机构治理', content: <InstitutionFundsPanel auth={auth} cidNumber={cidNumber} layout="governance" frame={DirectoryCard}/> },
    { key: 'roles', label: '岗位管理', content: <RolesView auth={auth} cidNumber={cidNumber} frame={DirectoryCard}/> },
    { key: 'assignments', label: '任职管理', content: <AssignmentsView auth={auth} cidNumber={cidNumber} frame={DirectoryCard}/> },
    { key: 'information', label: '机构信息', content: <PrivateInstitutionInfo auth={auth}/> },
  ];

  return <div style={{ height: '100%', display: 'flex', flexDirection: 'column', minHeight: 0 }}>
    <div role="tablist" aria-label="私权机构工作台" style={{
      display: 'flex', gap: 6, marginBottom: 20, padding: '8px 12px', width: 'fit-content',
      background: 'rgba(255,255,255,0.08)', border: '1px solid rgba(255,255,255,0.1)',
      backdropFilter: 'blur(12px)', borderRadius: 14, flexWrap: 'wrap', flexShrink: 0,
    }}>
      {tabs.map((tab, index) => {
        const selected = tab.key === active;
        return <button key={tab.key} type="button" role="tab" id={id + '-' + tab.key}
          aria-selected={selected} aria-controls={id + '-panel-' + tab.key}
          tabIndex={selected ? 0 : -1} onClick={() => setActive(tab.key)}
          onKeyDown={event => {
            let next: number;
            switch (event.key) {
              case 'ArrowLeft': next = (index + tabs.length - 1) % tabs.length; break;
              case 'ArrowRight': next = (index + 1) % tabs.length; break;
              case 'Home': next = 0; break;
              case 'End': next = tabs.length - 1; break;
              default: return;
            }
            event.preventDefault();
            const key = tabs[next].key;
            event.currentTarget.ownerDocument.getElementById(id + '-' + key)?.focus();
            setActive(key);
          }}
          style={{
            padding: '8px 20px', borderRadius: 10, border: 'none', cursor: 'pointer',
            fontSize: 14, fontWeight: 500, transition: 'all 0.2s ease',
            background: selected ? 'linear-gradient(135deg, #0d9488, #0f766e)' : 'transparent',
            color: selected ? '#fff' : 'rgba(255,255,255,0.7)',
            boxShadow: selected ? '0 2px 8px rgba(13,148,136,0.35)' : undefined,
          }}
        >{tab.label}</button>;
      })}
    </div>
    {tabs.map(tab => <div key={tab.key} id={id + '-panel-' + tab.key} role="tabpanel"
      aria-labelledby={id + '-' + tab.key} hidden={tab.key !== active} data-workspace-panel
      style={{ flex: 1, minHeight: 0, minWidth: 0, overflow: 'auto' }}>
      {tab.key === active && tab.content}
    </div>)}
  </div>;
}

function PrivateLogin({ loadCitizenPay }: { loadCitizenPay: CitizenPayLoader }) {
  const { auth } = useAuth();
  const { logout } = useAuthContext();
  const acceptLogin = useAdminLoginSession();
  const { busy, register } = usePasskeyRegistration();
  if (!auth) return <LoginPage brand={<PlatformBrand platform="链上应用平台" moduleName="私权机构" />} actions={<a href="/register">注册</a>}>
    <LoginView<AdminIdentifyResult> request={request} onAdminLogin={acceptLogin} report={notice}
      renderCandidateCid={cid => <IdentityCidText value={cid} />}
      preferredInstitutionCid={new URLSearchParams(window.location.search).get("institutionCid") ?? undefined} />
  </LoginPage>;
  const institution = auth.shortName?.trim() || '私权机构';
  const family = auth.familyName?.trim();
  const given = auth.givenName?.trim();
  const name = family && given ? family + given : '匿名用户';
  return <ConfigProvider theme={cidTheme}><section className="onapp-private-workspace" style={{
    boxSizing: 'border-box', height: '100dvh', display: 'flex', flexDirection: 'column',
    overflow: 'hidden', background: 'linear-gradient(145deg, #0f172a, #134e4a 42%, #0f766e)',
    fontFamily: cidTheme.token?.fontFamily,
  }}>
    <header style={{
      display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap',
      boxSizing: 'border-box', minHeight: 72, gap: 12, padding: '6px clamp(12px, 4vw, 32px)', color: 'white', background: 'rgba(13,148,136,0.7)',
    }}>
      <PlatformBrand platform="链上应用平台" moduleName="私权机构" />
      <div className="citizen-platform-header-actions">
        <span style={{
          display: 'inline-flex', alignItems: 'center', gap: 8, fontSize: 14, fontWeight: 500,
          padding: '6px 16px', background: 'rgba(255,255,255,0.12)',
          border: '1px solid rgba(255,255,255,0.15)', borderRadius: 8,
        }}><span>{institution}</span><span aria-hidden="true">·</span><span>{name}</span></span>
        <Button size="small" danger style={{
          background: 'rgba(255,255,255,0.1)', borderColor: 'rgba(255,255,255,0.25)',
          color: '#fca5a5', fontWeight: 500, borderRadius: 8,
        }} onClick={logout}>退出</Button>
      </div>
    </header>
    <div style={{ padding: WORKSPACE_INSET, flex: 1, minHeight: 0, minWidth: 0 }}>
      {auth.setupRequired
        ? <Button type="primary" loading={busy} onClick={() => void register()}>设置密钥</Button>
        : <PrivateInstitutionWorkspace key={auth.accessToken} auth={auth} loadCitizenPay={loadCitizenPay}/>}
    </div>
  </section></ConfigProvider>;
}

export function PrivateApplication({ loadCitizenPay }: { loadCitizenPay: CitizenPayLoader }) {
  return <AuthProvider><PrivateLogin loadCitizenPay={loadCitizenPay} /></AuthProvider>;
}
