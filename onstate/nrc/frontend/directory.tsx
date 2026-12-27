import {
  AccountManageSection, DirectoryCard, GovernanceCitizenPay, OwnInstitutionInfoPanel, RolesView, IdentityCidText,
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
  if (!info) return <p role="status">正在读取机构资料</p>;
  if (info.error) return <p role="alert">{info.error}</p>;
  const data = info.data;
  if (!data) return null;
  switch (tab) {
    case 'citizenpay': {
      const pay = data.accounts.find(account => account.accountKind === 'pay');
      return <DirectoryCard title="公民付">{pay?.accountId
        ? <p>机构公民付账户 <code>{pay.accountId}</code></p> : <p>本机构无公民付账户</p>}</DirectoryCard>;
    }
    case 'accounts': return <ul>{data.accounts.map(account =>
      <li key={account.accountId ?? account.accountName}>{account.accountName}　{account.accountId}　{account.balanceFen ?? '—'} 分</li>)}</ul>;
    case 'roles': return <ul>{data.roles.map(role => <li key={role.roleCode}>{role.roleName}　{role.seats} 席</li>)}</ul>;
    case 'information': return <>
      <p>国家储委会　机构 CID <IdentityCidText value={cid} /></p>
      {data.representative && <p>法定代表人　{data.representative.familyName}{data.representative.givenName}</p>}
    </>;
  }
}
