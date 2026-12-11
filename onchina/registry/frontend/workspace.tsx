import { useCallback, useEffect, useState } from 'react';
import { Alert, Button, Card, Space, Spin, Table } from 'antd';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import type { InstitutionDetail, InstitutionListRow, PrivateType } from '@gmb/onchina-platform/institutions/api';
import { IdentityCidText } from '@gmb/onchina-platform/codes/identityCid';
import { useScope, normalizeScopeProvinceName } from '@gmb/onchina-platform/authorization/useScope';
import { isSubordinateRegistry, isTier1Registry, TIER2_REGISTRY_CODE } from '@gmb/onchina-platform/authorization/registryTier';
import { getFederalRegistry, listOfficialInstitutions, GovDetailPage, GovView, PrivateShell, EducationView } from './orgs';
import type { CapabilitySet } from '@gmb/onchina-platform/authentication/Context';
import type { CidMetaResult } from '@gmb/onchina-platform/codes/api';
import { loadCachedCidMeta } from '@gmb/onchina-platform/codes/cache';
import { notice } from '@gmb/onchina-platform/controls/notice';
import { CitizensView } from './citizens';
import { AddressManageView } from './address';
import { moduleView } from '@gmb/onchina-platform/workspace/modules';

// 注册局机构浏览只读机构资料；岗位、任职和法代均进入统一详情页。 / The registrar's institution browser displays institution records read-only; roles, appointments, and legal representatives use the unified detail page.


type Props = { auth: AdminAuth; mode: 'city-registry' | 'federal-registry' };

export function RegistryView(props: Props) {
  const { auth, mode } = props;
  const context = JSON.stringify([auth.accessToken, auth.accountId, auth.institutionCidNumber, auth.scopeProvinceName, auth.scopeCityName, auth.scopeTownName, mode]);
  return <RegistryPanel key={context} {...props}/>;
}

function RegistryPanel({ auth, mode }: Props) {
  const scope = useScope(auth);
  const [federal, setFederal] = useState<InstitutionDetail | null>(null);
  const [selected, setSelected] = useState<InstitutionListRow | null>(null);
  const [rows, setRows] = useState<InstitutionListRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [reloadCount, setReloadCount] = useState(0);
  const [cursors, setCursors] = useState<(string | null)[]>([null]);
  const [next, setNext] = useState<string | null>(null);
  const cursor = cursors[cursors.length - 1];
  const ownCity = isSubordinateRegistry(auth.institutionCode);
  const reload = () => setReloadCount(value => value + 1);
  const loadFederal = useCallback(() => federal ? Promise.resolve(federal) : getFederalRegistry(auth), [auth, federal]);

  useEffect(() => {
    if (mode !== 'federal-registry') return;
    let cancelled = false; setLoading(true); setError(null);
    getFederalRegistry(auth).then(value => { if (!cancelled) setFederal(value); })
      .catch(failure => { if (!cancelled) setError(failure instanceof Error ? failure.message : String(failure)); })
      .finally(() => { if (!cancelled) setLoading(false); });
    return () => { cancelled = true; };
  }, [auth, mode, reloadCount]);

  useEffect(() => {
    if (mode !== 'city-registry' || ownCity || selected) return;
    let cancelled = false; setLoading(true); setError(null); setRows([]); setNext(null);
    // 范围与分页仍由机构目录后端核验，不以人员钱包或本地名单定位机构。 / The scope and paging are still verified by the back-end of the institutional directory, and the institution is not located by personnel wallet or local list.
    listOfficialInstitutions(auth, { institutionCode: TIER2_REGISTRY_CODE, provinceName: normalizeScopeProvinceName(auth.scopeProvinceName) ?? undefined,
      cityName: scope.lockedCityName ?? undefined, cursor, pageSize: 20 }).then(page => {
      if (cancelled) return;
      if (page.items.some(row => row.institutionCode !== TIER2_REGISTRY_CODE)) throw new Error('机构目录返回了非市注册局资料');
      if (page.has_more && !page.next_cursor) throw new Error('机构目录分页游标缺失');
      setRows(page.items); setNext(page.has_more ? page.next_cursor! : null);
    }).catch(failure => { if (!cancelled) setError(failure instanceof Error ? failure.message : String(failure)); })
      .finally(() => { if (!cancelled) setLoading(false); });
    return () => { cancelled = true; };
  }, [auth, mode, ownCity, selected, scope.lockedCityName, cursor, reloadCount]);

  if (mode === 'federal-registry') {
    if (error) return <Alert type="error" message="联邦注册局读取失败" description={error} action={<Button onClick={reload}>重试</Button>}/>;
    if (!federal) return <Spin tip="读取联邦注册局"><div style={{ minHeight: 80 }}/></Spin>;
    return <GovDetailPage auth={auth} cidNumber={federal.institution.cidNumber} loadDetail={loadFederal} canWrite={scope.canWrite && isTier1Registry(auth.institutionCode)}/>;
  }
  if (ownCity) return <GovDetailPage auth={auth} cidNumber={auth.institutionCidNumber} canWrite={scope.canWrite}/>;
  if (selected) return <GovDetailPage auth={auth} cidNumber={selected.cidNumber} canWrite={scope.canWriteCity(selected.provinceName, selected.cityName)} onBack={() => setSelected(null)} backLabel="返回市注册局"/>;
  return <Card title="市注册局">
    {error ? <Alert type="error" message="市注册局读取失败" description={error} action={<Button onClick={reload}>重试</Button>}/> : <Table rowKey="cidNumber" loading={loading} dataSource={rows} pagination={false}
      onRow={row => ({ onClick: () => setSelected(row), style: { cursor: 'pointer' } })} columns={[
        { title: '身份CID号', render: (_, row) => <IdentityCidText value={row.cidNumber}/> },
        { title: '机构名称', render: (_, row) => row.fullName || row.shortName || '-' },
        { title: '行政区', render: (_, row) => [row.provinceName, row.cityName, row.townName].filter(Boolean).join(' / ') || '-' },
      ]}/>}
    <Space style={{ marginTop: 12 }}>
      <Button disabled={loading || cursors.length === 1} onClick={() => setCursors(value => value.slice(0, -1))}>上一页</Button>
      <span>第 {cursors.length} 页</span>
      <Button disabled={loading || !!error || !next} onClick={() => { if (next) setCursors(value => [...value, next]); }}>下一页</Button>
    </Space>
  </Card>;
}

// 根据注册局工作台清单组织公民及机构办理页面。 / Organize the processing page of citizens and institutions according to the list of workbenches of the Registration Bureau.


const LegislationView = (props: { auth: AdminAuth }) => { const View = moduleView<{ auth: AdminAuth }>('legislation', 'LegislationView'); return <View {...props} />; };

// 注册局工作台挂载层。私权目录是注册局登记与管理入口，不是私权机构自己的工作台。 / Registry workbench mounting layer. The private rights catalog is the entrance to the registration and management of the registry, not the workbench of the private rights institution itself.

type ActiveView =
  | 'citizens'
  | 'gov'
  | 'private-sole'
  | 'private-partnership'
  | 'private-company'
  | 'private-corporation'
  | 'private-welfare'
  | 'private-association'
  | 'education'
  | 'address'
  | 'city-registry'
  | 'federal-registry'
  | 'legislation';

export type RegistryWorkspaceProps = {
  auth: AdminAuth;
  capabilities: CapabilitySet;
  cidMeta: CidMetaResult | null;
  setCidMeta: (next: CidMetaResult | null) => void;
};

function privateTypeForView(view: ActiveView): PrivateType | null {
  switch (view) {
    case 'private-sole':
      return 'SOLE';
    case 'private-partnership':
      return 'PARTNERSHIP';
    case 'private-company':
      return 'COMPANY';
    case 'private-corporation':
      return 'CORPORATION';
    case 'private-welfare':
      return 'WELFARE';
    case 'private-association':
      return 'ASSOCIATION';
    default:
      return null;
  }
}

function firstBusinessView(capabilities: CapabilitySet): ActiveView | null {
  if (capabilities.canViewCitizens) return 'citizens';
  if (capabilities.canViewInstitutions) return 'gov';
  if (capabilities.canViewPrivate) return 'private-sole';
  if (capabilities.canViewEducation) return 'education';
  if (capabilities.canViewCityRegistry) return 'city-registry';
  if (capabilities.canViewFederalRegistry) return 'federal-registry';
  if (capabilities.canViewLegislation) return 'legislation';
  return null;
}

export function RegistryWorkspace({
  auth,
  capabilities,
  cidMeta,
  setCidMeta,
}: RegistryWorkspaceProps) {
  const [selection, setSelection] = useState<{
    accountId: string; institutionCidNumber: string; view: ActiveView;
  } | null>(null);
  const [viewResetToken, setViewResetToken] = useState(0);

  const loadCidMetaForInstitutions = async () => {
    if (cidMeta) return;
    try {
      const meta = await loadCachedCidMeta(auth);
      setCidMeta(meta);
    } catch (err) {
      notice.error(err, '');
    }
  };

  const switchView = async (view: ActiveView, options?: { loadCidMeta?: boolean }) => {
    setSelection({ accountId: auth.accountId, institutionCidNumber: auth.institutionCidNumber, view });
    setViewResetToken((v) => v + 1);
    if (options?.loadCidMeta) await loadCidMetaForInstitutions();
  };

  const tabs = ([
    { key: 'citizens' as const, title: '公民', visible: capabilities.canViewCitizens, onClick: () => switchView('citizens') },
    { key: 'private-sole' as const, title: '个体经营', visible: capabilities.canViewPrivate, onClick: () => switchView('private-sole', { loadCidMeta: true }) },
    { key: 'private-partnership' as const, title: '合伙企业', visible: capabilities.canViewPrivate, onClick: () => switchView('private-partnership', { loadCidMeta: true }) },
    { key: 'private-company' as const, title: '股权公司', visible: capabilities.canViewPrivate, onClick: () => switchView('private-company', { loadCidMeta: true }) },
    { key: 'private-corporation' as const, title: '股份公司', visible: capabilities.canViewPrivate, onClick: () => switchView('private-corporation', { loadCidMeta: true }) },
    { key: 'private-welfare' as const, title: '公益组织', visible: capabilities.canViewPrivate, onClick: () => switchView('private-welfare', { loadCidMeta: true }) },
    { key: 'private-association' as const, title: '注册协会', visible: capabilities.canViewPrivate, onClick: () => switchView('private-association', { loadCidMeta: true }) },
    {
      key: 'education' as const,
      title: '教育机构',
      visible: capabilities.canViewEducation,
      onClick: () => switchView('education', { loadCidMeta: true }),
    },
    {
      key: 'gov' as const,
      title: '公权机构',
      visible: capabilities.canViewInstitutions,
      onClick: () => switchView('gov', { loadCidMeta: true }),
    },
    { key: 'address' as const, title: '地址库', visible: capabilities.canViewInstitutions, onClick: () => switchView('address') },
    { key: 'legislation' as const, title: '立法与表决', visible: capabilities.canViewLegislation, onClick: () => switchView('legislation') },
    { key: 'city-registry' as const, title: '市注册局', visible: capabilities.canViewCityRegistry, onClick: () => switchView('city-registry') },
    { key: 'federal-registry' as const, title: '联邦注册局', visible: capabilities.canViewFederalRegistry, onClick: () => switchView('federal-registry') },
  ] as const).filter((tab) => tab.visible);
  // 首次密钥设置由宿主路由统一守卫；业务页只消费后端能力。 / The first key setting is guarded by the host routing; the business page only consumes back-end capabilities.
  const defaultView = firstBusinessView(capabilities);
  const selectedView = selection?.accountId === auth.accountId
    && selection.institutionCidNumber === auth.institutionCidNumber ? selection.view : null;
  const activeView = tabs.some(tab => tab.key === selectedView) ? selectedView
    : tabs.find(tab => tab.key === defaultView)?.key ?? tabs[0]?.key ?? null;
  if (!activeView) return <Alert type="info" showIcon message="当前身份没有可访问的工作台入口" />;
  const routedPrivateType = privateTypeForView(activeView);

  return (
    <>
      <div
        style={{
          display: 'flex', gap: 6, marginBottom: 20, padding: '8px 12px',
          background: 'rgba(255,255,255,0.08)', backdropFilter: 'blur(12px)',
          borderRadius: 14, border: '1px solid rgba(255,255,255,0.1)',
          width: 'fit-content', flexWrap: 'wrap',
        }}
      >
        {tabs.map((tab) => (
            <button
              key={tab.key}
              onClick={tab.onClick}
              style={{
                padding: '8px 20px',
                borderRadius: 10,
                border: 'none',
                cursor: 'pointer',
                fontSize: 14,
                fontWeight: 500,
                transition: 'all 0.2s ease',
                ...(activeView === tab.key
                  ? {
                      background: 'linear-gradient(135deg, #0d9488, #0f766e)',
                      color: '#fff',
                      boxShadow: '0 2px 8px rgba(13,148,136,0.35)',
                    }
                  : { background: 'transparent', color: 'rgba(255,255,255,0.7)' }),
              }}
            >
              {tab.title}
            </button>
          ))}
      </div>

      {activeView === 'gov' && capabilities.canManageInstitutions ? (
        <GovView key={`gov-${viewResetToken}`} auth={auth} cidMeta={cidMeta} resetToken={viewResetToken} />
      ) : routedPrivateType && capabilities.canViewPrivate ? (
        <PrivateShell
          key={`${activeView}-${viewResetToken}`}
          auth={auth}
          cidMeta={cidMeta}
          privateType={routedPrivateType}
        />
      ) : activeView === 'education' && capabilities.canViewEducation ? (
        <EducationView key={`education-${viewResetToken}`} auth={auth} cidMeta={cidMeta} />
      ) : activeView === 'address' && capabilities.canViewInstitutions ? (
        <AddressManageView key={`address-${viewResetToken}`} auth={auth} />

      ) : activeView === 'city-registry' && capabilities.canViewCityRegistry ? (
        <RegistryView key={`city-registry-${viewResetToken}`} auth={auth} mode="city-registry" />
      ) : activeView === 'federal-registry' && capabilities.canViewFederalRegistry ? (
        <RegistryView key={`federal-registry-${viewResetToken}`} auth={auth} mode="federal-registry" />
      ) : activeView === 'legislation' && capabilities.canViewLegislation ? (
        <LegislationView key={`legislation-${viewResetToken}`} auth={auth} />
      ) : (
        activeView === 'citizens' && capabilities.canViewCitizens
          ? <CitizensView />
          : <Alert type="info" showIcon message="当前身份没有可访问的工作台入口" />
      )}
    </>
  );
}
