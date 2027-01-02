import { cloneElement, isValidElement, useEffect, useState } from 'react';
import { Alert, Button, Descriptions, Spin, Table } from "antd";
import {
  AccountManageSection, DirectoryCard, GovernanceCitizenPay, GovernanceTransactionDialog, InstitutionAccountCreate, RolesView, IdentityCidText, formatBalance, tryEncodeCc58,
  DirectOperationDialogs, RepresentativeInformation, getOwnInstitution, useGovernancePublicRead, type AdminAuth, type PublicInstitutionDetail,
} from '@citizenchain/onstate-platform';
import type { PaginationProps } from 'antd';
import leftArrow from '../../../assets/icons/left.svg?url';
import rightArrow from '../../../assets/icons/right.svg?url';

const backArrow = <img src={leftArrow} width={12} height={12} alt="" aria-hidden="true" />;
// 双向翻页和跳页复用原按钮，只换方向图标。
const renderPage: PaginationProps['itemRender'] = (_page, type, button) => {
  if (!isValidElement(button)) return button;
  if (type === 'prev' || type === 'jump-prev') return cloneElement(button, undefined, backArrow);
  if (type === 'next' || type === 'jump-next') return cloneElement(button, undefined, <img src={rightArrow} width={16} height={16} alt="" aria-hidden="true" />);
  return button;
};


type DirectoryTab = 'citizenpay' | 'accounts' | 'roles' | 'information';

/** 公民付、账户、岗位和机构信息按入口装配，委员或董事名单由任职页另行读取。 */
export function InstitutionDirectory({ base, cid, tab, auth }: {
  base: string; cid: string; tab: DirectoryTab; auth?: AdminAuth;
}) {
  const [creating, setCreating] = useState(false);
  const [addingRole, setAddingRole] = useState(false);
  const [photo, setPhoto] = useState<{ auth: AdminAuth; institution: Awaited<ReturnType<typeof getOwnInstitution>>['institution'] }>();
  useEffect(() => {
    if (tab !== 'information' || !auth || auth.institutionCidNumber !== cid) return;
    let live = true;
    void getOwnInstitution(auth).then(({ institution }) => {
      if (live) setPhoto({ auth, institution });
    }).catch(() => {});
    return () => { live = false; };
  }, [auth, cid, tab]);
  const [revision, setRevision] = useState(0);
  const info = useGovernancePublicRead<PublicInstitutionDetail>(base, auth && tab !== 'information' ? null
    : new URLSearchParams({view: 'institution', cid}).toString(), revision, true);
  if (auth) {
    switch (tab) {
      case 'citizenpay': return <GovernanceCitizenPay auth={auth} />;
      case 'accounts': return <DirectOperationDialogs.Provider value><AccountManageSection auth={auth} frame={DirectoryCard} title="账户管理" /></DirectOperationDialogs.Provider>;
      case 'roles': return <DirectOperationDialogs.Provider value><RolesView auth={auth} cidNumber={cid} frame={DirectoryCard} addLabel="添加" /></DirectOperationDialogs.Provider>;
    }
  }
  const titles = { citizenpay: '公民付', accounts: '账户管理', roles: '岗位管理', information: '机构管理' };
  if (!info?.data) return <DirectoryCard title={titles[tab]}>{info?.error
    ? <Alert type="error" showIcon message={info.error} />
    : <Spin tip="正在读取机构资料"><div style={{ minHeight: 80 }} /></Spin>}</DirectoryCard>;
  const data = info.data;
  switch (tab) {
    case 'citizenpay': {
      const pay = data.accounts.find(account => account.accountKind === 'pay');
      return <DirectoryCard title={titles[tab]}>{pay?.accountId
        ? <Descriptions bordered column={1} items={[
          { key: 'name', label: '账户名称', children: pay.accountName },
          { key: 'account', label: '机构公民付账户', children: <code style={{ overflowWrap: 'anywhere' }}>{tryEncodeCc58(pay.accountId)}</code> },
          { key: 'balance', label: '账户余额', children: pay.balanceFen == null ? '—' : formatBalance(pay.balanceFen) },
        ]} /> : <Alert type="info" showIcon message="本机构无公民付账户" />}</DirectoryCard>;
    }
    case 'accounts': return <DirectoryCard title={titles[tab]} actions={<Button type="primary" autoInsertSpace={false} onClick={() => setCreating(true)}>增加</Button>}>
      {creating && <DirectOperationDialogs.Provider value><GovernanceTransactionDialog base={base} module="nrc" cid={cid} operation={{ key:'account', title:'增加自定义账户' }}
        onClose={() => setCreating(false)} onRecorded={() => setRevision(value => value + 1)}
        authorizedContent={signer => <InstitutionAccountCreate auth={signer} cid={cid} name={data.institution?.fullName || cid}
          onClose={() => setCreating(false)} onCreated={() => setRevision(value => value + 1)} />} /></DirectOperationDialogs.Provider>}
      <Table className="onstate-directory-table" size="middle" rowKey={row => row.accountId ?? row.accountName}
        dataSource={data.accounts} scroll={{ x: 770 }} pagination={{ pageSize: 10, hideOnSinglePage: true, itemRender: renderPage }} columns={[
          { title: '账户名称', dataIndex: 'accountName', width: 250, align: 'center' },
          { title: '账户地址', align: 'center', render: (_, row) => row.accountId
            ? <code style={{ overflowWrap: 'anywhere' }}>{tryEncodeCc58(row.accountId)}</code> : '—' },
          { title: '账户余额', align: 'right', width: 250,
            onHeaderCell: () => ({ style: { textAlign: 'center' } }),
            render: (_, row) => row.balanceFen == null ? '—' : formatBalance(row.balanceFen) },
        ]} />
    </DirectoryCard>;
    case 'roles': return <DirectoryCard title={titles[tab]} actions={<Button type="primary" autoInsertSpace={false} onClick={() => setAddingRole(true)}>添加</Button>}>
      {addingRole && <DirectOperationDialogs.Provider value>
        <GovernanceTransactionDialog base={base} module="nrc" cid={cid} operation={{ key: 'role', title: '添加岗位' }}
          inlineAuthorized onClose={() => setAddingRole(false)} onRecorded={() => setRevision(value => value + 1)}
          authorizedContent={signer => <RolesView auth={signer} cidNumber={cid} onCreateClose={() => setAddingRole(false)}
            onCreated={() => setRevision(value => value + 1)} />} />
      </DirectOperationDialogs.Provider>}
      <Table className="onstate-directory-table" size="middle" rowKey="roleCode" dataSource={data.roles}
        scroll={{ x: 520 }} pagination={{ pageSize: 10, hideOnSinglePage: true, itemRender: renderPage }} columns={[
          { title: '岗位名称', dataIndex: 'roleName', align: 'center' },
          { title: '岗位代码', dataIndex: 'roleCode', align: 'center' },
          { title: '席位', dataIndex: 'seats', align: 'center' },
          { title: '有效任职', align: 'center', render: (_, row) => row.assignments.filter(person => person.effective).length },
          { title: '状态', align: 'center', render: (_, row) => row.active == null ? '—' : row.active ? '启用' : '停用' },
        ]} />
    </DirectoryCard>;
    case 'information': {
      const institution = data.institution;
      const representative = data.representative;
      const current = representative?.personCid ? { ...representative, personCid: representative.personCid } : null;
      const record = auth && photo?.auth === auth ? photo.institution : undefined;
      const portrait = current && record?.cidNumber === cid && record.legalRepresentative?.cid_number === current.personCid ? record : null;
      return <DirectoryCard title={titles[tab]}>
        <Descriptions bordered column={3} layout="horizontal" styles={{ content: { overflowWrap: 'anywhere' } }} items={[
          { key: 'full', label: '机构全称', children: institution?.fullName || '国家储委会' },
          { key: 'short', label: '机构简称', children: institution?.shortName || '—' },
          { key: 'code', label: '机构码', children: '国家储委会（' + (institution?.code || 'NRC') + '）' },
          { key: 'zh', label: '中文全称', children: institution?.fullNameZh || '—' },
          { key: 'zh-short', label: '中文简称', children: institution?.shortNameZh || '—' },
          { key: 'category', label: '机构类别', children: institution?.category || '—' },
          { key: 'en', label: '英文全称', children: institution?.fullNameEn || '—' },
          { key: 'en-short', label: '英文简称', children: institution?.shortNameEn || '—' },
          { key: 'status', label: '主体状态', children: institution?.status || '—' },
          { key: 'cid', label: '身份CID号', children: <IdentityCidText value={cid} /> },
          { key: 'profit', label: '盈利属性', children: institution?.profit || '—' },
          { key: 'province', label: '辖区', children: institution?.province || '全国' },
        ]} />
        <section aria-label="法定代表人" style={{ marginTop: 24 }}>
          <h2 style={{ margin: '0 0 16px', fontSize: 16 }}>法定代表人</h2>
          <DirectOperationDialogs.Provider value><RepresentativeInformation auth={auth} current={current} photo={portrait} /></DirectOperationDialogs.Provider>
        </section>
      </DirectoryCard>;
    }
  }
}
