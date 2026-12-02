import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 一张卡片展示一个岗位中的一个人员CID任职，不合并为独立人员名单。 / A card shows the CID position of a person in a position, which is not in line with the list of independent personnel.
import type {ReactNode} from 'react';
import type {AssignmentRow} from './assignments';
import {IdentityCidText} from '../client/identityCid';
import {accountIdToCc58} from '../client/cc58';
import {formatBalance} from '../client/format';
export function InstitutionAssignmentCard({assignment:a,index,balanceFen,action,status,className}:{assignment:AssignmentRow;index?:number;balanceFen?:string|null;action?:ReactNode;status?:ReactNode;className?:string}){
  useTranslation();
 const day=(n:number)=>n?new Date(n*86400000).toISOString().slice(0,10):'—';
 return <div className={`institution-assignment-card ${className??''}`}>
  <div className="institution-assignment-header"><strong>{index?`${index}. `:''}{a.roleName} · {`${a.familyName}${a.givenName}`.trim()||t("姓名未填写")}</strong>{action??status}</div>
  <p>{t("席位容量：")}{a.seats}{t("；任职状态：")}{a.effective?t("有效"):a.active?t("未生效或已到期"):t("已结束")}</p>
  <p>{t("任期：")}{a.termRequired?t("{{v0}} 至 {{v1}}", {v0: day(a.termStart), v1: day(a.termEnd)}):t("无固定任期")}</p>
  <p>{t("来源：")}{t(a.assignmentSourceLabel ?? '')}</p>
  <p>{t("账户余额：")}{balanceFen!=null?formatBalance(balanceFen):'—'}</p>
  <p>{t("身份CID号：")}<IdentityCidText value={a.personCid}/></p>
  <p>{t("绑定账户：")}{a.accountId?<code>{accountIdToCc58(a.accountId)}</code>:t("无有效绑定")}</p>
 </div>;
}
