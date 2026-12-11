// 定义清算行候选、账户余额和机构查询的公开类型。 / Define the public types of clearing bank candidates, account balances and institutional inquiries.

import type { InstitutionRoleInfo } from "./assignments";


// 清算行机构身份只读 DTO，与 Tauri 后端 node/institution/src/types.rs 对齐。 / Read-only clearing-bank institution DTOs, aligned with node/institution/src/types.rs in the Tauri backend.

export type EligibleClearingBankCandidate = {
  cidNumber: string;
  fullName: string;
  refProperty: string;
  subType?: string | null;
  parentCidNumber?: string | null;
  parentFullName?: string | null;
  parentRefProperty?: string | null;
  provinceName: string;
  cityName: string;
  mainAccountId?: string | null;
  payAccountId?: string | null;
};

export type AccountWithBalance = {
  accountName: string;
  /** 唯一账户 ID（小写 0x + 64 位十六进制）。 / Unique account ID (small 0x + 64 hexadecimal). */
  accountId: string;
  /** 本对象只返回 accountId，不单独返回展示地址。 / This object returns accountId without a separate display address. */
  /** `System::Account[address].data.free + reserved` 总余额，最小单位"分"。 / `System::Account[address].data.free + reserved` total balance, the minimum unit is "points". */
  balanceFen: string;
  /** 协议账户类别：main/fee/stake/safety_fund/he/named。 / Protocol account kind: main/fee/stake/safety_fund/he/named. */
  accountKind: 'main' | 'pay' | 'stake' | 'safety_fund' | 'he' | 'named';
  canClose: boolean;
};

export type InstitutionDetail = {
  cidNumber: string;
  fullName: string;
  /** 机构码（CID institution_code，[u8;4] 序列化为数字数组）。 / Institution code (CID institution_code, [u8;4] serialized into a digital array). */
  institutionCode: number[];

  mainAccountInfo: AccountWithBalance;
  payAccountInfo: AccountWithBalance;
  /** 主账户/公民付账户之外的其它账户(自定义初始账户)。 / Other accounts other than the main account / Citizen Pay account (customized initial account). */
  otherAccounts: AccountWithBalance[];

  threshold: number;
  /** 岗位及其人员任职。 / Positions and their personnel. */
  roles: InstitutionRoleInfo[];

  createdAt: number;
  accountCount: number;
};

export type InstitutionProposalItem = {
  proposalId: string;
  kindLabel: string;
  statusLabel: string;
  summary: string;
};

export type InstitutionProposalPage = {
  items: InstitutionProposalItem[];
  hasMore: boolean;
};
