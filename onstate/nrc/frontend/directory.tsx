import { Alert, Descriptions, Spin, Table } from "antd";
import {
  AccountManageSection, DirectoryCard, GovernanceCitizenPay, OwnInstitutionInfoPanel, RolesView, IdentityCidText, formatBalance, tryEncodeCc58,
  useGovernancePublicRead, type AdminAuth, type PublicInstitutionDetail,
} from '@citizenchain/onstate-platform';

type DirectoryTab = 'citizenpay' | 'accounts' | 'roles' | 'information';

/** 公民付、账户、岗位和机构信息按入口装配，委员或董事名单由任职页另行读取。 */
export function InstitutionDirectory({ base, cid, tab, auth }: {
  base: string; cid: string; tab: DirectoryTab; auth?: AdminAuth;
}) {
  const info = useGovernancePublicRead<PublicInstitutionDetail>(base, auth ? null
    : new URLSearchParams({view: 'institution', cid}).toString());
  if (auth) {
    switch (tab) {
      case 'citizenpay': return <GovernanceCitizenPay auth={auth} />;
      case 'accounts': return <AccountManageSection auth={auth} frame={DirectoryCard} />;
      case 'roles': return <RolesView auth={auth} cidNumber={cid} frame={DirectoryCard} />;
      case 'information': return <OwnInstitutionInfoPanel auth={auth} frame={DirectoryCard} />;
    }
  }
  const titles = { citizenpay: '公民付', accounts: '账户管理', roles: '岗位管理', information: '本机构信息' };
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
    case 'accounts': return <DirectoryCard title={titles[tab]}>
      <Table className="onstate-directory-table" size="middle" rowKey={row => row.accountId ?? row.accountName}
        dataSource={data.accounts} scroll={{ x: 560 }} pagination={{ pageSize: 10, hideOnSinglePage: true }} columns={[
          { title: '账户名称', dataIndex: 'accountName', width: 160 },
          { title: '账户地址', render: (_, row) => row.accountId
            ? <code style={{ overflowWrap: 'anywhere' }}>{tryEncodeCc58(row.accountId)}</code> : '—' },
          { title: '账户余额', align: 'right', width: 130,
            render: (_, row) => row.balanceFen == null ? '—' : formatBalance(row.balanceFen) },
        ]} />
    </DirectoryCard>;
    case 'roles': return <DirectoryCard title={titles[tab]}>
      <Table className="onstate-directory-table" size="middle" rowKey="roleCode" dataSource={data.roles}
        scroll={{ x: 520 }} pagination={{ pageSize: 10, hideOnSinglePage: true }} columns={[
          { title: '岗位名称', dataIndex: 'roleName' },
          { title: '岗位代码', dataIndex: 'roleCode' },
          { title: '席位', dataIndex: 'seats', align: 'right' },
          { title: '有效任职', align: 'right', render: (_, row) => row.assignments.filter(person => person.effective).length },
          { title: '状态', render: (_, row) => row.active == null ? '—' : row.active ? '启用' : '停用' },
        ]} />
    </DirectoryCard>;
    case 'information': {
      const institution = data.institution;
      const representative = data.representative;
      const columns = { xs: 1, sm: 2, lg: 3 };
      return <DirectoryCard title={titles[tab]}>
        <Descriptions bordered column={columns} items={[
          { key: 'full', label: '机构全称', children: institution?.fullName || '国家储委会' },
          { key: 'short', label: '机构简称', children: institution?.shortName || '—' },
          { key: 'code', label: '机构码', children: institution?.code || 'NRC' },
          { key: 'zh', label: '中文全称', children: institution?.fullNameZh || '—' },
          { key: 'zh-short', label: '中文简称', children: institution?.shortNameZh || '—' },
          { key: 'province', label: '辖区', children: institution?.province || '全国' },
          { key: 'en', label: '英文全称', children: institution?.fullNameEn || '—' },
          { key: 'en-short', label: '英文简称', children: institution?.shortNameEn || '—' },
          { key: 'cid', label: '身份CID号', children: <IdentityCidText value={cid} /> },
        ]} />
        <section aria-label="法定代表人" style={{ marginTop: 24 }}>
          <h3 style={{ margin: '0 0 16px' }}>法定代表人</h3>
          <Descriptions bordered column={columns} items={[
            { key: 'name', label: '姓名', children: representative ? representative.familyName + representative.givenName : '—' },
            { key: 'cid', label: '身份CID号', children: representative?.personCid
              ? <IdentityCidText value={representative.personCid} /> : '—' },
          ]} />
        </section>
      </DirectoryCard>;
    }
  }
}
