// 定义管理员登录身份、令牌及后端工作台能力的前端类型。 / Define the front-end type of administrator login identity, token and back-end workbench capabilities.

import type { CapabilitySet } from '../workspace/modules';
import type { InstitutionWorkspace } from '../workspace/types';

export type TokenAdminAuth = {
  bindingRevision: string;
  personCid: string;
  roleCode: string;
  /** 服务端会话阶段；未完成首次密钥设置时不得进入业务工作台。 / Server session stage; do not enter the business workbench when the initial key setting is not completed. */
  setupRequired: boolean;
  accessToken: string;
  accountId: string;
  /** 当前会话绑定的准确机构 CID；由后端根据激活节点绑定派生。 / The accurate mechanism of the current session binding CID; derived from the back-end binding according to the activation node. */
  institutionCidNumber: string;
  /** 所属机构码(3/4 字符文本,如 FRG/CREG)。 / Affiliated institution code (3/4 character text, such as FRG/CREG). */
  institutionCode: string;
  /** 行政层级标签(NATIONAL/PROVINCE/CITY/TOWN);私权法人/非法人为空。 / ADMINISTRATIVE LEVEL LABEL (NATIONAL/PROVINCE/CITY/TOWN); PRIVATE LEGAL PERSON/ILLEGAL PERSON IS EMPTY. */
  adminLevel?: string | null;
  /** 机构能力位(后端单源下发);前端据此渲染工作台入口。 / Institutional capability position (back-end single source issuance); the front-end renders the entrance of the workbench accordingly. */
  capabilities?: CapabilitySet;
  /** 当前机构工作台清单,用于按机构类型挂载 UI。 / The current institutional workbench list is used to mount UI by institutional type. */
  workspace?: InstitutionWorkspace;
  /** 管理员姓、名与链上管理员记录保持同名；页面仅在展示时合并。 / The administrator's surname and first name remain the same as the administrator record on the chain; the page is only merged when displayed. */
  familyName: string;
  givenName: string;
  scopeProvinceName?: string | null;
  /** 市级及以下机构所属的市。 / The city to which the institutions at the municipal level and below belong. */
  scopeCityName?: string | null;
  /** 镇级机构所属的镇。 / The town to which the town-level institution belongs. */
  scopeTownName?: string | null;
  /** 当前管理员所属机构简称,字段名与 subjects.cid_short_name 保持唯一命名。 / The abbreviation of the current administrator's institution, the field name and subjects.cid_short_name are uniquely named. */
  cidShortName?: string | null;
};

export type AdminAuth = TokenAdminAuth;

export function isTokenAuth(auth: AdminAuth): auth is TokenAdminAuth {
  return 'accessToken' in auth;
}
