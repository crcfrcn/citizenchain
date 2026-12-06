// 展示私权机构详情布局并提供基本资料编辑。 / Display the detailed layout of private institutions and provide basic information editing.

import { IdentityCidInput } from '@gmb/onchina-platform/controls/IdentityCidInput';
import { IdentityCidText } from '@gmb/onchina-platform/codes/identityCid';
import { RolesView } from '@gmb/onchina-platform/institutions/RolesView';
import { AssignmentsView } from '@gmb/onchina-platform/institutions/AssignmentsView';
import { RepresentativeView } from '@gmb/onchina-platform/institutions/RepresentativeView';
import React, { useEffect, useState } from 'react';
import { Alert, AutoComplete, Button, Card, Descriptions, Form, Space, Spin, Tag } from 'antd';
import { SearchOutlined } from '@ant-design/icons';
import { type AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { EDUCATION_TYPE_LABEL, PARTNERSHIP_KIND_LABEL, PRIVATE_TYPE_LABEL } from '@gmb/onchina-platform/institutions/labels';
import { useInstitutionCodeLabels } from '@gmb/onchina-platform/institutions/institutionLabels';
import { type InstitutionDetail, type ParentInstitutionRow, searchParentInstitutions, updateInstitution } from './api';
import { AccountList } from '@gmb/onchina-platform/accounts/AccountList';
import { DocsLibrary } from '@gmb/onchina-platform/documents/Library';
import { notice } from '@gmb/onchina-platform/controls/notice';
import { InstitutionDetailNavLayout } from '@gmb/onchina-platform/workspace/DetailLayout';
import { OperationRecords } from '../government/OperationRecords';
import { InstitutionConfigurationPanel } from '../controls/Configuration';
// 私权机构详情页布局 — 共享详情壳承载标题、左侧 tab 和右侧业务内容。 / Private organization details page layout - the shared detail shell carries the title, the left tab and the right business content.
//
// 机构信息共用两列线框表；只在需挂靠时编辑所属法人，法代资料归独立子页。
// 创建者角色中文映射(与列表页保持一致)。 / Chinese mapping of the creator role (consistent with the list page).
const CREATOR_INSTITUTION_LABEL: Record<string, string> = {
  FEDERAL_REGISTRY: '联邦注册局管理员',
  CITY_REGISTRY: '市注册局管理员',
};

interface Props {
  auth: AdminAuth;
  detail: InstitutionDetail;
  canWrite: boolean;
  loading: boolean;
  onReload: () => void;
  onBack?: () => void;
  backLabel?: string;
}

interface InfoFormValues {
  parentCidNumber?: string;
}

const informationCell: React.CSSProperties = {
  height: 40, boxSizing: 'border-box', padding: '8px 16px', fontSize: 14,
  lineHeight: '20px', verticalAlign: 'middle',
};

function informationValue(value?: string | null, cid = false) {
  const text = value?.trim() || '-';
  return <span title={text} style={{ display: 'block', height: 20, lineHeight: '20px', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
    {cid ? <IdentityCidText value={text} /> : text}
  </span>;
}

// 所有机构先使用同一通用字段顺序，再追加实际适用的类型字段。
export function InstitutionInfoTable({ detail, parentName, showParent = false }: {
  detail: InstitutionDetail; parentName?: string; showParent?: boolean;
}) {
  const inst = detail.institution;
  const institutionLabels = useInstitutionCodeLabels();
  const creatorName = `${detail.creatorFamilyName ?? ''}${detail.creatorGivenName ?? ''}`;
  const creatorRole = detail.creatorInstitutionCode
    ? CREATOR_INSTITUTION_LABEL[detail.creatorInstitutionCode] ?? detail.creatorInstitutionCode : '';
  const creator = creatorName && creatorRole ? `${creatorName}（${creatorRole}）` : creatorName || creatorRole;
  const status = inst.status === 'ACTIVE' ? '正常' : inst.status === 'REVOKED' ? '已注销' : '-';
  const fields: [string, React.ReactNode][] = [
    ['身份CID号', informationValue(inst.cidNumber, true)],
    ['主体状态', <Tag style={{ height: 20, lineHeight: '18px', margin: 0 }} color={inst.status === 'ACTIVE' ? 'green' : 'red'}>{status}</Tag>],
    ['机构全称', informationValue(inst.fullName)],
    ['机构简称', informationValue(inst.shortName)],
    ['机构类型', informationValue(institutionLabels[inst.institutionCode] || inst.institutionCode)],
    ['创建时间', informationValue(inst.createdAt ? new Date(inst.createdAt).toLocaleString('zh-CN') : undefined)],
    ['行政区', informationValue([inst.provinceName, inst.cityName, inst.townName].filter(Boolean).join('／'))],
    ['盈利属性', informationValue(inst.p1 === '0' ? '非盈利' : inst.p1 === '1' ? '盈利' : undefined)],
    ['中文全称', informationValue(inst.fullNameZh)],
    ['中文简称', informationValue(inst.shortNameZh)],
    ['英文全称', informationValue(inst.fullNameEn)],
    ['英文简称', informationValue(inst.shortNameEn)],
    ['创建用户', informationValue(creator)],
  ];
  if (inst.educationType) fields.push(['教育分类', informationValue(EDUCATION_TYPE_LABEL[inst.educationType] || inst.educationType)]);
  if (inst.privateType) fields.push(['私权类型', informationValue(PRIVATE_TYPE_LABEL[inst.privateType] || inst.privateType)]);
  if (inst.hasLegalPersonality != null) fields.push(['法人资格', informationValue(inst.hasLegalPersonality ? '有法人资格' : '无法人资格')]);
  if (inst.partnershipKind) fields.push(['合伙类型', informationValue(PARTNERSHIP_KIND_LABEL[inst.partnershipKind] || inst.partnershipKind)]);
  if (showParent) fields.push(['所属法人名称', informationValue(parentName)], ['所属法人CID', informationValue(inst.parentCidNumber, true)]);
  return <>
    <style>{`.institution-information.ant-descriptions-bordered > .ant-descriptions-view > table { table-layout: fixed; } .institution-information .ant-descriptions-row { height: 40px; }`}</style>
    <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 24, alignItems: 'start' }}>
      {[0, 1].map(column => <Descriptions key={column} className="institution-information" column={1} size="small" bordered
        style={{ minWidth: 0 }} styles={{ label: { ...informationCell, width: 120, minWidth: 120, maxWidth: 120 }, content: { ...informationCell, overflow: 'hidden' } }}>
        {fields.filter((_, index) => index % 2 === column).map(([label, value]) => <Descriptions.Item key={label} label={label}>{value}</Descriptions.Item>)}
      </Descriptions>)}
    </div>
  </>;
}

export const PrivateDetailLayout: React.FC<Props> = ({
  auth,
  detail,
  canWrite,
  loading,
  onReload,
  onBack,
  backLabel,
}) => {
  const inst = detail.institution;
  const accounts = detail.accounts;
  // ── 右板块:编辑/只读切换 ── / ── Right plate: edit/read-only switch ──
  const [editing, setEditing] = useState(false);
  const [form] = Form.useForm<InfoFormValues>();
  const [savingInfo, setSavingInfo] = useState(false);

  // 与后端requires_parent一致：仅UNIN挂靠，个体经营和无限合伙不显示所属法人。
  const requiresParent = inst.institutionCode === 'UNIN';
  const needsCompletion = requiresParent && !inst.parentCidNumber;

  // ── 需挂靠非法人所属法人搜索 ── / ── Need to rely on the search of the legal person to which the unincorporated person belongs ──
  const [parentSearchOpts, setParentSearchOpts] = useState<ParentInstitutionRow[]>([]);
  const [parentSearching, setParentSearching] = useState(false);
  // 当前选中的法人(用于展示已选项全称;首次进入若 inst.parent_cid_number 有值,也要一次性拿到显示名) / The currently selected legal person (used to display the selected full name; if inst.parent_cid_number is valuable for the first time, you also need to get the display name at once)
  const [selectedParent, setSelectedParent] = useState<ParentInstitutionRow | null>(null);

  // detail 变更 → 需挂靠的非法人若有 parent_cid_number,则拉一次展示全称。 / Detail change → If the non-legal person to be dependent has parent_cid_number, pull it once to display the full name.
  useEffect(() => {
    if (!requiresParent || !inst.parentCidNumber) {
      setSelectedParent(null);
      return;
    }
    // 用 cid_number 自身作为查询词反查 full/short(传机构自身落位省市,既有挂靠必然满足地域规则) / Use cid_number itself as a query word to reverse full/short (the transmission institution itself is located in the province and city, and the existing dependency must meet the geographical rules)
    let cancelled = false;
    searchParentInstitutions(auth, inst.parentCidNumber, {
      fInstitution: inst.institutionCode,
      provinceName: inst.provinceName,
      cityName: inst.cityName,
    })
      .then((rows) => {
        if (cancelled) return;
        const hit = rows.find((r) => r.cidNumber === inst.parentCidNumber);
        setSelectedParent(hit ?? null);
      })
      .catch(() => {
        if (!cancelled) setSelectedParent(null);
      });
    return () => {
      cancelled = true;
    };
  }, [requiresParent, inst.parentCidNumber, auth.accessToken]);

  // 搜索(仅在用户点击搜索图标时触发,不自动 onSearch) / Search (only triggered when the user clicks on the search icon, not automatically onSearch)
  const onParentSearch = async (value: string) => {
    const q = value.trim();
    if (!q) {
      notice.warning('请先输入身份CID号、机构全称或机构简称');
      setParentSearchOpts([]);
      return;
    }
    setParentSearching(true);
    try {
      // 改挂与创建同源:后端按 onchina/platform/institutions/subjects_unincorporated_org.rs 地域规则预过滤候选父级 / Change and create the same source: back-end pre-filter candidate parent according to onchina/platform/institutions/subjects_unincorporated_org.rs geographical rules
      const rows = await searchParentInstitutions(auth, q, {
        fInstitution: inst.institutionCode,
        provinceName: inst.provinceName,
        cityName: inst.cityName,
      });
      setParentSearchOpts(rows);
      if (rows.length === 0) {
        notice.info('未找到匹配的法人机构');
      }
    } catch (err) {
      notice.error(err, '');
      setParentSearchOpts([]);
    } finally {
      setParentSearching(false);
    }
  };

  const triggerParentSearch = () => {
    if (parentSearching) return;
    const q = (form.getFieldValue('parentCidNumber') ?? '') as string;
    onParentSearch(q);
  };

  // 重读、编辑及取消只重置本页可编辑的所属法人，不携带法代和照片草稿。
  useEffect(() => {
    setEditing(false);
    form.setFieldsValue({ parentCidNumber: inst.parentCidNumber ?? undefined });
  }, [inst.cidNumber, inst.parentCidNumber]);

  const onClickEdit = () => {
    form.setFieldsValue({ parentCidNumber: inst.parentCidNumber ?? undefined });
    setEditing(true);
  };
  const onClickCancel = () => {
    setEditing(false);
    form.setFieldsValue({ parentCidNumber: inst.parentCidNumber ?? undefined });
  };

  const onSaveInfo = async (values: InfoFormValues) => {
    if (!requiresParent || !canWrite) return;
    const parentCidNumber = values.parentCidNumber?.trim();
    if (!parentCidNumber) {
      notice.error('请选择所属法人机构');
      return;
    }
    setSavingInfo(true);
    try {
      // 沿用原会话和一次Passkey，只提交本页字段，不回传旧法代及照片。
      await updateInstitution(auth, inst.cidNumber, { parentCidNumber });
      notice.success('机构信息已保存');
      setEditing(false);
      onReload();
    } catch (err) {
      notice.error(err, '保存失败');
    } finally {
      setSavingInfo(false);
    }
  };

  const titleText = inst.fullName || '(未设置全称)';
  const rightExtra = canWrite && requiresParent ? (
    !editing ? (
      <Button type="primary" onClick={onClickEdit}>
        编辑
      </Button>
    ) : (
      <Space>
        <Button onClick={onClickCancel}>取消</Button>
        <Button
          type="primary"
          loading={savingInfo}
          onClick={() => form.submit()}
          style={{ backgroundColor: '#52c41a', borderColor: '#52c41a' }}
        >
          保存
        </Button>
      </Space>
    )
  ) : null;

  const institutionInfoSection = (
    <Card title={<span style={{ fontSize: 18, fontWeight: 600 }}>机构信息</span>} extra={rightExtra}>
      <InstitutionInfoTable detail={detail} parentName={selectedParent?.fullName} showParent={requiresParent} />
      {needsCompletion && canWrite && !editing && <Alert type="warning" showIcon message="请完善所属法人" style={{ marginTop: 12 }} />}
      {editing && <Form<InfoFormValues> form={form} layout="vertical" onFinish={onSaveInfo}
        initialValues={{ parentCidNumber: inst.parentCidNumber ?? undefined }} style={{ marginTop: 16 }}>
                    <Form.Item
                      label="所属法人"
                      name="parentCidNumber"
                      rules={[{ required: true, message: '请选择所属法人机构' }]}
	                      extra="输入身份CID号、机构全称或机构简称后点击右侧搜索图标,从下拉结果中选择;必须是私法人(S)或公法人(G)"
                    >
                      <AutoComplete
                        // 不提供 onSearch → 用户输入时不自动请求,仅点搜索图标触发 / No onSearch → No automatic request when the user enters, only click the search icon to trigger
                        filterOption={false}
                        notFoundContent={null}
                        options={parentSearchOpts.map((r) => ({
                          value: r.cidNumber,
                          label: (
                            <div>
                              <div style={{ fontWeight: 500 }}>{r.fullName}</div>
                              <div style={{ fontSize: 11, color: '#888' }}>
                                <IdentityCidText value={r.cidNumber} /> · {r.subjectProperty} · {r.provinceName}/{r.cityName}
                              </div>
                            </div>
                          ),
                        }))}
                      >
                        <IdentityCidInput
	                          placeholder="输入身份CID号、机构全称或机构简称后点击右侧搜索图标"
                          suffix={
                            <span
                              style={{
                                cursor: parentSearching ? 'default' : 'pointer',
                                color: parentSearching ? '#999' : '#1890ff',
                              }}
                              onClick={triggerParentSearch}
                              title="搜索法人机构"
                            >
                              {parentSearching ? <Spin size="small" /> : <SearchOutlined />}
                            </span>
                          }
                        />
                      </AutoComplete>
                    </Form.Item>
      </Form>}
    </Card>
  );

  const accountListSection = (
      // 注册局详情页账户列表只读:能看不能增删,增删归机构自己的工作台。 / The account list on the details page of the registry is read-only: it can be seen and cannot be added or deleted. The addition and deletion belongs to the agency's own workbench.
      <Card type="inner" title={`账户列表(${accounts.length})`}>
        <AccountList accounts={accounts} loading={loading} canDelete={false} />
      </Card>
  );

  const governanceSection = <InstitutionConfigurationPanel auth={auth} cidNumber={inst.cidNumber} canWrite={canWrite} onSubmitted={onReload} />;

  return (
    <>
      <InstitutionDetailNavLayout
        backAction={onBack ? { label: backLabel ?? '返回列表', onClick: onBack } : undefined}
        title={titleText}
        subtitle={<IdentityCidText value={`身份CID号：${inst.cidNumber}`} />}
        status={
          <Tag color={inst.status === 'ACTIVE' ? 'green' : 'red'}>
            {inst.status === 'ACTIVE' ? '正常' : '已注销'}
          </Tag>
        }
        items={[
          { key: 'info', label: '机构信息', content: institutionInfoSection },
          ...(canWrite
            ? [{ key: 'governance', label: '机构治理', content: governanceSection }]
            : []),
          {key:'roles',label:'岗位管理',content:<RolesView auth={auth} cidNumber={inst.cidNumber} canWrite={canWrite}/>},
          {key:'assignments',label:'任职管理',content:<AssignmentsView auth={auth} cidNumber={inst.cidNumber} canWrite={canWrite}/>},
          {key:'representative',label:'法定代表人',content:<RepresentativeView auth={auth} cidNumber={inst.cidNumber} canWrite={canWrite} institution={inst}/>},
          { key: 'accounts', label: '账户列表', badge: accounts.length, content: accountListSection },
          {
            key: 'documents',
            label: '资料库',
            content: (
              <DocsLibrary
                auth={auth}
                cidNumber={inst.cidNumber}
                canWrite={canWrite}
              />
            ),
          },
          {
            key: 'operations',
            label: '操作记录',
            content: <OperationRecords auth={auth} cidNumber={inst.cidNumber} />,
          },
        ]}
      />
    </>
  );
};
