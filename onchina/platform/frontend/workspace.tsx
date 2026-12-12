import React from 'react';
import { useEffect, useMemo, useState, useRef } from 'react';
import { BankOutlined, IdcardOutlined, FolderOpenOutlined, HistoryOutlined, HomeOutlined, TeamOutlined, WalletOutlined, QrcodeOutlined } from '@ant-design/icons';
import type { ReactNode } from 'react';
import { Segmented, Typography, Empty, Alert, Button, Card, Select, Layout } from 'antd';
import { RolesView, AssignmentsView, RepresentativeView, OwnInstitutionInfoPanel } from './orgs';
import type { AdminAuth, CapabilitySet, PersonalAuth } from './auth';
import { AccountManageSection, InstitutionFundsPanel } from './accounts';
import { moduleEntries, moduleView, resolveModuleLanding, workspaceView, initializeModules } from './modules';
import { useAuth, usePasskeyRegistration, AuthProvider, writeStoredAuth, clearStoredAuth, adminLogout, checkAdminAuth, LoginView, checkPersonalAuth, personalLogout } from './auth';
import { notice } from './controls';
import type { CidMetaResult } from './codes';

// 机构工作台类型。字段名与后端 workspace DTO 保持 snake_case。 / Type of institutional workbench. The field name and the back-end workspace DTO maintain snake_case.

export type WorkspaceKind =
  | 'personal'
  | 'registry'
  | 'private'
  | 'judicial'
  | 'legislation'
  | 'public'
  | 'unincorporated';

/** 由后端按准确机构 CID 下发的实例级模块，前端不得按机构码自行推断。 / The instance-level module issued by the back-end according to the accurate institution CID, and the front-end shall not infer by itself according to the institution code. */
export type WorkspaceModule = string;

export type WorkspaceSectionKind = 'operations' | 'display' | 'records';

export type WorkspaceAction = string;

export type WorkspaceActionItem = {
  action: WorkspaceAction;
  title: string;
  enabled: boolean;
};

export type WorkspaceSection = {
  workspace_section: WorkspaceSectionKind;
  workspace_section_title: string;
  workspace_actions: WorkspaceActionItem[];
};

export type InstitutionWorkspace = {
  workspace_kind: WorkspaceKind;
  workspace_title: string;
  workspace_sections: WorkspaceSection[];
  workspace_modules: WorkspaceModule[];
};

// 提供机构详情页共享侧边导航和内容布局。 / Provide the agency details page to share side navigation and content layout.


export interface InstitutionDetailNavItem {
  key: string;
  label: string;
  content: React.ReactNode;
  badge?: React.ReactNode;
  icon?: React.ReactNode;
}

interface Props {
  items: InstitutionDetailNavItem[];
  backAction?: {
    label: string;
    onClick: () => void;
  };
  title?: React.ReactNode;
  subtitle?: React.ReactNode;
  status?: React.ReactNode;
  headerExtra?: React.ReactNode;
  /** 首屏默认选中的 section（须在 items 内,否则回退首项）。 / The section selected by default on the first screen (must be in items, otherwise the first item will be returned). */
  initialActiveKey?: string;
}

function defaultIcon(key: string) {
  switch (key) {
    case 'info':
      return <HomeOutlined />;
    case 'roles':
      return <BankOutlined />;
    case 'assignments':
      return <TeamOutlined />;
    case 'representative':
      return <IdcardOutlined />;
    case 'accounts':
      return <WalletOutlined />;
    case 'documents':
      return <FolderOpenOutlined />;
    case 'operations':
      return <HistoryOutlined />;
    default:
      return <BankOutlined />;
  }
}

export const InstitutionDetailNavLayout: React.FC<Props> = ({
  items,
  backAction,
  title,
  subtitle,
  status,
  headerExtra,
  initialActiveKey,
}) => {
  const availableItems = useMemo(
    () => items.filter((item) => item.content !== null && item.content !== undefined),
    [items],
  );
  const [activeKey, setActiveKey] = useState(() => {
    if (initialActiveKey && availableItems.some((item) => item.key === initialActiveKey)) {
      return initialActiveKey;
    }
    return availableItems[0]?.key ?? '';
  });

  useEffect(() => {
    if (!availableItems.some((item) => item.key === activeKey)) {
      setActiveKey(availableItems[0]?.key ?? '');
    }
  }, [activeKey, availableItems]);

  const activeItem = availableItems.find((item) => item.key === activeKey) ?? availableItems[0];

  if (!activeItem) return null;

  const navItemBase: React.CSSProperties = {
    width: '100%',
    minHeight: 48,
    padding: '0 14px 0 12px',
    border: '1px solid transparent',
    background: 'transparent',
    color: '#475569',
    fontSize: 14,
    fontWeight: 500,
    textAlign: 'left',
    cursor: 'pointer',
    transition: 'background 0.16s ease, color 0.16s ease, box-shadow 0.16s ease',
    borderRadius: 8,
    display: 'flex',
    alignItems: 'center',
    gap: 10,
  };

  return (
    <div
      style={{
        width: '100%',
        padding: 14,
        borderRadius: 18,
        background: 'linear-gradient(180deg, rgba(240,253,250,0.96), rgba(248,250,252,0.96))',
        border: '1px solid rgba(204,251,241,0.8)',
        boxShadow: '0 16px 36px rgba(15,118,110,0.10)',
      }}
    >
      {(title || subtitle || status || headerExtra) && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 16,
            padding: '8px 10px 18px',
          }}
        >
          <div style={{ minWidth: 0 }}>
            {title && (
              <TypographyTitle>
                {title}
              </TypographyTitle>
            )}
            {subtitle && (
              <div
                style={{
                  marginTop: 6,
                  color: '#64748b',
                  fontSize: 13,
                  wordBreak: 'break-all',
                }}
              >
                {subtitle}
              </div>
            )}
          </div>
          {(status || headerExtra) && (
            <div
              style={{
                flex: '0 0 auto',
                display: 'flex',
                alignItems: 'center',
                gap: 10,
              }}
            >
              {status}
              {headerExtra}
            </div>
          )}
        </div>
      )}

      <div
        style={{
          display: 'grid',
          gridTemplateColumns: '196px minmax(0, 1fr)',
          alignItems: 'stretch',
          width: '100%',
          overflowX: 'auto',
        }}
      >
        <aside
          style={{
            minWidth: 196,
            padding: '10px 0 10px 10px',
            background: 'rgba(226,232,240,0.42)',
            border: '1px solid #d7ede8',
            borderRight: 0,
            borderRadius: '14px 0 0 14px',
          }}
        >
          {backAction && (
            <button
              type="button"
              onClick={backAction.onClick}
              style={{
                ...navItemBase,
                marginBottom: 10,
                color: '#0f766e',
                background: 'rgba(13,148,136,0.10)',
              }}
            >
              <span style={{ width: 18, display: 'inline-flex', justifyContent: 'center' }}>
                ↩
              </span>
              <span>{backAction.label}</span>
            </button>
          )}
          {availableItems.map((item) => {
            const active = item.key === activeItem.key;
            return (
              <button
                key={item.key}
                type="button"
                onClick={() => setActiveKey(item.key)}
                style={{
                  ...navItemBase,
                  position: 'relative',
                  marginTop: 6,
                  marginRight: active ? -1 : 10,
                  background: active ? '#ffffff' : 'transparent',
                  borderColor: active ? '#d7ede8' : 'transparent',
                  borderRightColor: active ? '#ffffff' : 'transparent',
                  color: active ? '#0f766e' : '#475569',
                  borderRadius: active ? '10px 0 0 10px' : 10,
                  boxShadow: active ? '-3px 6px 18px rgba(15,118,110,0.10)' : 'none',
                }}
              >
                {active && (
                  <span
                    style={{
                      position: 'absolute',
                      left: 0,
                      top: 10,
                      bottom: 10,
                      width: 3,
                      borderRadius: 3,
                      background: '#0d9488',
                    }}
                  />
                )}
                <span
                  style={{
                    width: 22,
                    height: 22,
                    display: 'inline-flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    borderRadius: 6,
                    background: active ? 'rgba(13,148,136,0.12)' : 'rgba(100,116,139,0.10)',
                    color: active ? '#0f766e' : '#64748b',
                  }}
                >
                  {item.icon ?? defaultIcon(item.key)}
                </span>
                <span style={{ flex: '1 1 auto', minWidth: 0 }}>{item.label}</span>
                {item.badge && (
                  <span
                    style={{
                      flex: '0 0 auto',
                      minWidth: 24,
                      padding: '2px 7px',
                      borderRadius: 999,
                      background: active ? '#ccfbf1' : '#e2e8f0',
                      color: active ? '#0f766e' : '#64748b',
                      fontSize: 12,
                      textAlign: 'center',
                    }}
                  >
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}
        </aside>
        <section
          style={{
            minWidth: 0,
            padding: 18,
            border: '1px solid #d7ede8',
            background: '#ffffff',
            borderRadius: '0 14px 14px 0',
            boxShadow: '0 12px 28px rgba(15,23,42,0.06)',
          }}
        >
          {activeItem.content}
        </section>
      </div>
    </div>
  );
};

const TypographyTitle: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <div
    style={{
      color: '#0f172a',
      fontSize: 22,
      fontWeight: 700,
      lineHeight: 1.25,
      wordBreak: 'break-word',
    }}
  >
    {children}
  </div>
);

// 通用机构工作台壳:只负责三段式导航和区块挂载,业务内容由各机构工作台注入。 / General institutional workbench shell: only responsible for three-segment navigation and block mounting, and the business content is injected by the workbench of each institution.


export type WorkspaceShellProps = {
  workspace: InstitutionWorkspace;
  operations: ReactNode;
  display: ReactNode;
  records: ReactNode;
};

const sectionNodes: Record<WorkspaceSectionKind, keyof Pick<WorkspaceShellProps, 'operations' | 'display' | 'records'>> = {
  operations: 'operations',
  display: 'display',
  records: 'records',
};

export function WorkspaceShell({ workspace, operations, display, records }: WorkspaceShellProps) {
  const sections = useMemo(() => {
    return workspace.workspace_sections.length > 0
      ? workspace.workspace_sections
      : [
          { workspace_section: 'operations' as const, workspace_section_title: '操作', workspace_actions: [] },
          { workspace_section: 'display' as const, workspace_section_title: '显示', workspace_actions: [] },
          { workspace_section: 'records' as const, workspace_section_title: '记录', workspace_actions: [] },
        ];
  }, [workspace.workspace_sections]);
  const [activeSection, setActiveSection] = useState<WorkspaceSectionKind>(sections[0].workspace_section);

  useEffect(() => {
    setActiveSection(sections[0].workspace_section);
  }, [sections]);

  const bodyBySection = { operations, display, records };
  const activeNodeKey = sectionNodes[activeSection] ?? 'display';

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 16,
          flexWrap: 'wrap',
        }}
      >
        <Typography.Title level={3} style={{ margin: 0, color: '#ffffff' }}>
          {workspace.workspace_title}
        </Typography.Title>
        <Segmented
          value={activeSection}
          onChange={(value) => setActiveSection(value as WorkspaceSectionKind)}
          options={sections.map((section) => ({
            label: section.workspace_section_title,
            value: section.workspace_section,
          }))}
        />
      </div>
      <div>{bodyBySection[activeNodeKey]}</div>
    </div>
  );
}

// 按后端清单展示通用机构操作、资料和记录。 / Display the operations, data and records of general institutions according to the back-end list.


// 通用机构工作台。未落专属 UI 的机构先使用三段式通用壳。 / General institutional workbench. Institutions that have not dropped the exclusive UI should use the three-stage universal shell first.


export type GenericWorkspaceProps = {
  auth: AdminAuth;
  requestedModule?: string | null;
};

function GenericOperations({ auth, requestedModule }: GenericWorkspaceProps) {
  // 通用账户及岗位入口保留；内嵌业务页由实际模块声明提供，不编入模块名单。 / General accounts and post entrances are retained; the embedded business page is provided by the actual module declaration and is not included in the module list.
  const pages = moduleEntries(auth).filter(asset => !asset.workspace
    && resolveModuleLanding(auth, asset.id) === 'embedded').map(asset => {
    const View = moduleView<{ auth: AdminAuth }>(asset.id, asset.exports[0]);
    return { key: `module:${asset.id}`, label: asset.id, content: <View auth={auth} /> };
  });
  return <InstitutionDetailNavLayout initialActiveKey={requestedModule ? `module:${requestedModule}` : 'accounts'} items={[
    {key:'accounts',label:'账户管理',content:<AccountManageSection auth={auth}/>},
    {key:'governance',label:'机构治理',content:<InstitutionFundsPanel auth={auth} cidNumber={auth.institutionCidNumber} layout="governance"/>},
    {key:'roles',label:'岗位管理',content:<RolesView auth={auth} cidNumber={auth.institutionCidNumber}/>},
    {key:'assignments',label:'任职管理',content:<AssignmentsView auth={auth} cidNumber={auth.institutionCidNumber}/>},
    {key:'representative',label:'法定代表人',content:<RepresentativeView auth={auth} cidNumber={auth.institutionCidNumber}/>},
    ...pages,
  ]}/>;
}

function GenericDisplay({ auth }: GenericWorkspaceProps) {
  return <OwnInstitutionInfoPanel auth={auth} />;
}

function GenericRecords() {
  return <Empty description="暂无记录" />;
}

export function GenericWorkspace({ auth, requestedModule }: GenericWorkspaceProps) {
  const workspace = auth.workspace;
  if (!workspace) return null;
  return (
    <WorkspaceShell
      workspace={workspace}
      operations={<GenericOperations auth={auth} requestedModule={requestedModule} />}
      display={<GenericDisplay auth={auth} />}
      records={<GenericRecords />}
    />
  );
}

// 机构工作台路由。工作台类型由后端按准确机构 CID 下发，前端不得自行猜测权限。 / Organizational workbench routing. The workbench type is issued by the back-end according to the accurate organization CID, and the front-end is not allowed to guess the authority by itself.


export type WorkspaceRouterProps = {
  auth: AdminAuth;
  requestedModule?: string | null;
  capabilities: CapabilitySet;
  cidMeta: CidMetaResult | null;
  setCidMeta: (next: CidMetaResult | null) => void;
};

export function WorkspaceRouter({
  auth,
  requestedModule,
  capabilities,
  cidMeta,
  setCidMeta,
}: WorkspaceRouterProps) {
  const [selectedModule, setSelectedModule] = useState(requestedModule ?? null);
  useEffect(() => {
    setSelectedModule(requestedModule ?? null);
  }, [requestedModule, auth.accessToken, auth.institutionCidNumber]);
  if (!auth.workspace) {
    return <Alert type="error" showIcon message="后端未返回机构工作台，已拒绝加载页面" />;
  }
  // 未完成首次设置只显示原密钥设置入口，不能渲染业务页面。 / If the first setting is not completed, only the original key setting entrance will be displayed, and the business page cannot be rendered.
  if (auth.setupRequired) return <PasskeySetup />;
  const entries = moduleEntries(auth);
  // 切换机构、岗位或模块时销毁旧页面状态，不能沿用上一业务页的未提交内容。 / Destroy the old page status when switching institutions, positions or modules, and cannot follow the unsubmitted content of the previous business page.
  const workspaceKey = `${auth.institutionCidNumber}:${auth.personCid}:${auth.roleCodes.join()}:${auth.walletEpoch}:${selectedModule ?? ''}`;
  const selector = entries.length > 1 ? <Select
    aria-label="业务模块"
    value={selectedModule ?? ''}
    style={{ minWidth: 180, marginBottom: 16 }}
    options={[{ value: '', label: '默认工作台' }, ...entries.map(entry => ({ value: entry.id, label: entry.id }))]}
    onChange={value => setSelectedModule(value || null)}
  /> : null;
  if (selectedModule != null) {
    switch (resolveModuleLanding(auth, selectedModule)) {
      case 'unavailable':
        return <>{selector}<Alert type="error" showIcon message="所选模块未加载或已不可用" /></>;
      case 'forbidden':
        return <>{selector}<Alert type="error" showIcon message="当前登录身份无权访问所选模块" /></>;
      case 'embedded':
        return <>{selector}<GenericWorkspace key={workspaceKey} auth={auth} requestedModule={selectedModule} /></>;
      case 'workspace':
        break;
    }
  }

  const authWithWorkspace = auth;
  const RegisteredWorkspace = workspaceView<WorkspaceRouterProps>(authWithWorkspace, selectedModule ?? undefined);
  if (RegisteredWorkspace) {
    return (
      <>{selector}<RegisteredWorkspace
        key={workspaceKey}
        auth={authWithWorkspace}
        capabilities={capabilities}
        cidMeta={cidMeta}
        setCidMeta={setCidMeta}
      /></>
    );
  }
  // 原专属工作台缺失时继续拒绝加载，不能静默改为别的机构页面。 / If the original exclusive workbench is missing, it will continue to refuse to load, and it cannot be silently changed to another institutional page.
  if (['registry', 'judicial', 'private'].includes(auth.workspace.workspace_kind)) {
    throw new Error('所需模块未装载');
  }
  return <>{selector}<GenericWorkspace key={workspaceKey} auth={authWithWorkspace} /></>;
}

function PasskeySetup() {
  const { auth } = useAuth();
  const { busy, register, refresh } = usePasskeyRegistration();
  return <Card variant="borderless" title="请先设置 Passkey 密钥">
    <p>{auth?.shortName || '当前机构'} · {`${auth?.familyName ?? ''}${auth?.givenName ?? ''}` || '管理员'}</p>
    <p>首次登录必须完成密钥设置，设置成功后进入工作台。</p>
    <Button type="primary" loading={busy} onClick={() => void register()}>设置密钥</Button>
    <Button disabled={busy} onClick={() => void refresh().catch(error => notice.error(error, '密钥状态确认失败，请重试'))}>刷新状态</Button>
  </Card>;
}

// 装配管理员认证、页面布局和当前机构工作台。 / Assembly administrator certification, page layout and current institutional workbench.


const { Header, Content } = Layout;

/** Header 右上角管理员身份；姓名仍保留姓、名两个精确字段，渲染时才拼接。 / The administrator identity in the upper right corner of the header; the name still retains the two precise fields of surname and first name, and it is only spliced when rendering. */
function resolveHeaderAdminIdentity(auth: AdminAuth | null): { shortName: string; familyName: string; givenName: string } {
  if (!auth) return { shortName: '', familyName: '', givenName: '' };
  const shortName = typeof auth.shortName === 'string' ? auth.shortName.trim() : '';
  return { shortName, familyName: auth.familyName.trim(), givenName: auth.givenName.trim() };
}

function PersonalLanding({ auth }: { auth: PersonalAuth }) {
  try {
    const View = moduleView<{ auth: PersonalAuth }>('personal', 'PersonalWorkspace');
    return <View key={auth.accessToken} auth={auth} />;
  } catch {
    return <Alert type="error" showIcon message="个人工作台暂不可用" />;
  }
}

function AppInner() {
  const { auth, setAuth, personalAuth, setPersonalAuth, capabilities } = useAuth();
  const authRef = useRef(auth);
  authRef.current = auth;
  const requestedModule = new URLSearchParams(window.location.search).get('module');
  const [bootstrapping, setBootstrapping] = useState(true);
  const [cidMeta, setCidMeta] = useState<CidMetaResult | null>(null);

  useEffect(() => {
    setCidMeta(null);
  }, [auth?.accountId, auth?.institutionCode]);

  useEffect(() => {
    let cancelled = false;
    const bootstrap = async () => {
      // 复用原启动等待状态；资源失败由原错误边界处理，不改变登录凭证。 / Reuse the original startup waiting state; resource failure is handled by the original error boundary, and the login credentials are not changed.
      await initializeModules().catch(() => undefined);
      if (!auth) {
        if (personalAuth) {
          try {
            const checked = await checkPersonalAuth(personalAuth);
            if (!cancelled) setPersonalAuth({ ...checked, accessToken: personalAuth.accessToken });
          } catch {
            if (!cancelled) {
                setPersonalAuth(null);
            }
          }
        }
        if (!cancelled) setBootstrapping(false);
        return;
      }
      try {
        const checked = await checkAdminAuth(auth);
        // 启动核验期间退出或换会话，迟到结果不得恢复旧登录态。 / If you exit or change the session during the activation verification, you will not be allowed to return to the old login state if you are late.
        if (cancelled || authRef.current !== auth) return;
        const refreshedAuth: AdminAuth = {
          ...auth,
          walletEpoch: checked.walletEpoch,
          personCid: checked.personCid,
          roleCodes: checked.roleCodes,
          scopeProvinceNames: checked.scopeProvinceNames,
          setupRequired: checked.setupRequired,
          accountId: checked.accountId,
          institutionCidNumber: checked.institutionCidNumber,
          institutionCode: checked.institutionCode,
          adminLevel: checked.adminLevel ?? null,
          capabilities: checked.capabilities,
          workspace: checked.workspace ?? auth.workspace,
          familyName: checked.familyName,
          givenName: checked.givenName,
          scopeProvinceName: checked.scopeProvinceName ?? null,
          scopeCityName: checked.scopeCityName ?? null,
          scopeTownName: checked.scopeTownName ?? null,
          shortName: checked.shortName ?? null,
        };
        setAuth(refreshedAuth);
        writeStoredAuth(refreshedAuth);
      } catch {
        if (!cancelled && authRef.current === auth) {
          clearStoredAuth();
          setAuth(null);
        }
      } finally {
        if (!cancelled) setBootstrapping(false);
      }
    };
    bootstrap();
    return () => {
      cancelled = true;
    };
  }, []);

  const headerAdminIdentity = resolveHeaderAdminIdentity(auth);

  const onLogout = () => {
    // best-effort 通知后端销毁 session,不阻塞前端退出。 / Best-effort notifies the back-end to destroy the session without blocking the front-end exit.
    if (auth) void adminLogout(auth).catch(() => {});
    else if (personalAuth) void personalLogout(personalAuth).catch(() => {});
    setPersonalAuth(null);
    setAuth(null);
    clearStoredAuth();
    setCidMeta(null);
    notice.success('已退出登录');
  };

  return (
    <Layout
      style={{
        minHeight: '100vh',
        background: 'linear-gradient(145deg, #0f172a 0%, #134e4a 42%, #0f766e 100%)',
        backgroundAttachment: 'fixed',
        position: 'relative',
      }}
    >
      <Header
        style={{
          position: 'relative',
          zIndex: 1,
          background: 'linear-gradient(135deg, rgba(13,148,136,0.7) 0%, rgba(15,118,110,0.8) 100%)',
          backdropFilter: 'blur(12px)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          paddingInline: 32,
          height: 72,
          borderBottom: '1px solid rgba(255,255,255,0.15)',
          boxShadow: '0 2px 16px rgba(0,0,0,0.12)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 16 }}>
          <div
            style={{
              width: 44,
              height: 44,
              borderRadius: 10,
              background: 'rgba(255,255,255,0.18)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              fontSize: 22,
              border: '1px solid rgba(255,255,255,0.25)',
            }}
          >
            <QrcodeOutlined style={{ color: '#fff' }} />
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', lineHeight: 1.2 }}>
            <Typography.Text style={{ color: '#ffffff', fontSize: 20, fontWeight: 700, letterSpacing: 2 }}>
              中华民族联邦共和国
            </Typography.Text>
            <Typography.Text
              style={{
                color: 'rgba(255,255,255,0.8)',
                fontSize: 13,
                fontWeight: 500,
                letterSpacing: 4,
                marginTop: 2,
              }}
            >
              链上中国平台
            </Typography.Text>
          </div>
        </div>
        {(auth || personalAuth) && (
          <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
            <Typography.Text
              style={{
                color: '#ffffff',
                fontSize: 14,
                fontWeight: 500,
                background: 'rgba(255,255,255,0.12)',
                padding: '6px 16px',
                borderRadius: 8,
                border: '1px solid rgba(255,255,255,0.15)',
                display: 'inline-flex',
                alignItems: 'center',
                gap: 8,
              }}
            >
              {headerAdminIdentity.shortName && (
                <>
                  <span>{headerAdminIdentity.shortName}</span>
                  <span style={{ display: 'inline-flex', alignItems: 'center', justifyContent: 'center', lineHeight: 1 }}>
                    ·
                  </span>
                </>
              )}
              <span>
                {personalAuth?.cid ?? (`${headerAdminIdentity.familyName}${headerAdminIdentity.givenName}` || '暂未设置')}
              </span>
            </Typography.Text>
            <Button
              size="small"
              danger
              onClick={onLogout}
              style={{
                background: 'rgba(255,255,255,0.1)',
                borderColor: 'rgba(255,255,255,0.25)',
                color: '#fca5a5',
                fontWeight: 500,
                borderRadius: 8,
              }}
            >
              退出
            </Button>
          </div>
        )}
      </Header>

      {bootstrapping ? (
        <Content
          style={{
            position: 'relative',
            zIndex: 1,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 24,
          }}
        >
          <Card bordered={false} style={{ width: 520, maxWidth: '92vw' }} loading />
        </Content>
      ) : personalAuth ? (
        <Content style={{ position: 'relative', zIndex: 1, padding: '16px 24px 24px' }}>
          <PersonalLanding auth={personalAuth} />
        </Content>
      ) : !auth ? (
        <Content
          style={{
            position: 'relative',
            zIndex: 1,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 24,
            minHeight: 'calc(100vh - 72px)',
          }}
        >
          <LoginView onPersonalLogin={setPersonalAuth} />
        </Content>
      ) : (
        <Content style={{ position: 'relative', zIndex: 1, padding: '16px 24px 24px' }}>
          <WorkspaceRouter
            requestedModule={requestedModule}
            auth={auth}
            capabilities={capabilities}
            cidMeta={cidMeta}
            setCidMeta={setCidMeta}
          />
        </Content>
      )}
    </Layout>
  );
}

/**
 * AppOuter:只负责挂 <AuthProvider>。 / AppOuter: Only responsible for hanging <AuthProvider>.
 */
export default function App() {
  return (
    <AuthProvider>
      <AppInner />
    </AuthProvider>
  );
}
