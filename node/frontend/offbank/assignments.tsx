import {useEffect,useState} from 'react';
import {rolesApi} from '../institution/roles';
import {assignmentRows,type InstitutionRoleInfo} from '../institution/assignments';
import {InstitutionBackButton} from '../institution';
import {IdentityCidText} from '../client/cid';
import {accountIdToCc58} from '../client/cc58';
import {formatBalance} from '../client/format';

// 人员按岗位列卡，兼任者在每个岗位各显示一张。
export function OffbankAssignmentsPage({roles,onBack}:{roles:InstitutionRoleInfo[];onBack:()=>void}){
  const rows=assignmentRows(roles.filter(role=>['LR','SYSTEM_ADINISTRATOR','ACCOUNT_ADMINISTRATOR'].includes(role.roleCode)))
    .filter(row=>row.effective);
  const accounts=[...new Set(rows.flatMap(row=>row.accountId?[row.accountId]:[]))].join('|');
  const [balances,setBalances]=useState<Record<string,string|null>>({});
  const [error,setError]=useState('');
  useEffect(()=>{
    let active=true;
    setBalances({});setError('');
    if(accounts)rolesApi.getAccountBalances(accounts.split('|'))
      .then(result=>{if(active)setBalances(result);})
      .catch(()=>{if(active)setError('余额读取失败');});
    return ()=>{active=false;};
  },[accounts]);
  const day=(n:number)=>n?new Date(n*86400000).toISOString().slice(0,10).replace(/-/g,'/'):'—';

  return <div className="governance-section institution-roster">
    <InstitutionBackButton onBack={onBack}/>
    <div className="admin-list-header"><h2>人员列表</h2><span className="admin-list-summary">共 {rows.length} 人</span></div>
    {error&&<p role="alert">{error}</p>}
    <div className="institution-admin-list-grid">
      {rows.map((a,index)=>{
        const balance=a.accountId?balances[a.accountId]:null;
        return <div key={a.roleCode+':'+a.personCid} className="metric-card institution-assignment-card">
          <div className="institution-assignment-top">
            <span className="admin-card-index">{index+1}</span>
            <div className="institution-assignment-person">
              <span className="institution-assignment-role">{a.roleName}</span>
              <span className="institution-assignment-dot" aria-hidden="true"/>
              <span className="institution-assignment-name">{`${a.familyName}${a.givenName}`.trim()||'未填写'}</span>
            </div>
          </div>
          <div className="institution-assignment-account">
            <div className="institution-assignment-list-row">
              <div className="institution-assignment-field"><span className="institution-assignment-label">来源:</span><span className="institution-assignment-value">{a.assignmentSourceLabel||'—'}</span></div>
              <div className="institution-assignment-field"><span className="institution-assignment-label">任期:</span><span className="institution-assignment-value">{a.termRequired?`${day(a.termStart)}-${day(a.termEnd)}`:'无固定任期'}</span></div>
            </div>
            <div className="institution-assignment-field"><span className="institution-assignment-label">账户余额:</span><span className="institution-assignment-value">{balance!=null?formatBalance(balance):'—'}</span></div>
            <div className="institution-assignment-field"><span className="institution-assignment-label">身份CID号:</span><span className="institution-assignment-value"><IdentityCidText value={a.personCid}/></span></div>
            <div className="institution-assignment-field"><span className="institution-assignment-label">绑定主账户:</span><span className="institution-assignment-value">{a.accountId?accountIdToCc58(a.accountId):'无有效绑定'}</span></div>
          </div>
        </div>;
      })}
    </div>
  </div>;
}
