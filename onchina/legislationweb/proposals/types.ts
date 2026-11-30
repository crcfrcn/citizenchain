// 定义与后端一致的法律提案、表决及进度数据类型。 / Define legal proposals, voting and progress data types consistent with the back-end.

export type ProposalCategory = 'law' | 'personnel' | 'budget';

/** 立法动作(对应 propose_enact/amend/repeal_law)。 / Legislative action (corresponding to propose_enact/amend/repeal_law). */
export type LawActionInput = 'enact' | 'amend' | 'repeal';

/** 法律层级(对齐链 Tier 枚举序号)。 / Legal hierarchy (align chain Tier enumeration serial number). */
export const LAW_TIER = {
  CONSTITUTION: 0,
  NATIONAL: 1,
  PROVINCIAL: 2,
  MUNICIPAL: 3,
} as const;

/** 表决类型(对齐链 VoteType 枚举序号)。 / Voting type (aligning chain VoteType enumeration serial number). */
export const VOTE_TYPE = {
  REGULAR: 0,
  REGULAR_EDUCATION: 1,
  MAJOR: 2,
  MAJOR_EDUCATION: 3,
  SPECIAL: 4,
} as const;

/** 法律状态(对齐链 LawStatus)。 / Legal status (alignment chain LawStatus). */
export const LAW_STATUS = {
  PENDING: 0,
  EFFECTIVE: 1,
  REPEALED: 2,
} as const;

/** 提案阶段(对齐链 STAGE_LEG_*)。 / Proposal stage (alignment chain STAGE_LEG_*). */
export const LEG_STAGE = {
  HOUSE: 10,
  REFERENDUM: 11,
  SIGN: 12,
  OVERRIDE: 13,
  GUARD: 14,
} as const;

/** 款(最末层正文)。 / (The last text). */
export interface LawClause {
  number: number;
  text: string;
  textEn?: string | null;
}

/** 条(目录 + 正文 + 款列表)。 / Article (table of contents + text + list of paragraphs). */
export interface LawArticle {
  number: number;
  title: string;
  titleEn?: string | null;
  body: string;
  bodyEn?: string | null;
  clauses: LawClause[];
}

/** 节(目录 + 条列表)。 / Section (table of contents + list of bars). */
export interface LawSection {
  number: number;
  title: string;
  titleEn?: string | null;
  articles: LawArticle[];
}

/** 章(目录 + 节列表)。 / Chapter (Table of Contents + Section List). */
export interface LawChapter {
  number: number;
  title: string;
  titleEn?: string | null;
  sections: LawSection[];
}

/** 立法代表机构引用；机构身份只保存 CID。 / Cited by legislative representative bodies; the identity of the institution is only kept in CID. */
export interface HouseRef {
  cidNumber: string;
}

/** 本机构可发起的提案候选(发起菜单单源自后端 /api/legislation/proposable)。 / Proposal candidates that can be initiated by this institution (the initiation menu comes from the back-end /api/legislation/proposable). */
export interface ProposableCandidate {
  category: ProposalCategory;
  tier: number;
  voteTypes: number[];
}

/** 法律只读视图(Law 主体 + 办理端展示版本全文)。 / Legal read-only view (Law subject + processing terminal display version full text). */
export interface LawView {
  lawId: number;
  version: number;
  versionTitle?: string | null;
  versionTitleEn?: string | null;
  effectiveVersion?: number | null;
  latestVersion: number;
  pendingVersion?: number | null;
  tier: number;
  region: { provinceCode: string; cityNumber: number };
  status: number;
  voteType: number;
  title: string;
  titleEn?: string | null;
  contentHash: string;
  proposalId: string;
  publishedAt: number;
  effectiveAt: number;
  houses: HouseRef[];
  /** 宪法不可修改条款号;普通法律为空。 / The constitution may not modify the clause number; the ordinary law is empty. */
  immutableArticleNumbers: number[];
  chapters: LawChapter[];
}

/** 发起法律案请求体(houses/executive/legislature 由后端按宪法路由解析,前端不传)。 / Initiate the legal case request body (houses/executive/legislature is parsed by the back-end according to the constitutional route, and the front-end does not transmit). */
export interface ProposeLawInput {
  lawAction: LawActionInput;
  /** 当前管理员用于发起该业务的机构岗位码。 / The institutional position code used by the current administrator to initiate the business. */
  proposerRoleCode: string;
  tier: number;
  voteType: number;
  title: string;
  titleEn?: string | null;
  /** 正文:章>节>条>款(立法/修法携带;废法为空)。 / Text: Chapter> Section> Article> Paragraph (Legislation/Law Amemment Carrying; Abolition of the Law is Empty). */
  chapters: LawChapter[];
  effectiveAt: number;
  /** 修法/废法目标法律 ID;立法为 null。 / The target law ID of law revision/repeal of the law; the legislation is null. */
  lawId?: number | null;
}

/** 计票(院内 u32 / 公投 u64,前端统一 number)。 / Vote counting (in-house u32 / referendum u64, front-end unified number). */
export interface VoteTally {
  yes: number;
  no: number;
}

/** 提案进度只读投影(不含计票判定,只搬运链上事实)。 / The progress of the proposal is read-only projection (excluding vote counting and judgment, only carrying the facts on the chain). */
export interface LegProposalState {
  proposalId: string;
  kind: number;
  stage: number;
  status: number;
  representativeRule: number;
  currentBody: number;
  voteProcedure: number;
  needsGuard: boolean;
  representativeBodies: HouseRef[];
  startBlock: number;
  endBlock: number;
  representativeTally: VoteTally;
  referendumTally: VoteTally;
}

// ── 任免案 / 预算案预留类型(Phase 4)── / ── Appointment and removal case / budget reservation type (Phase 4) ──
// 镜像后端 personnel/budget 子域 schema。对应业务模块尚未实现，当前仅锁 schema； / Mirror the back-end personnel/budget subdomain schema. The corresponding business module has not been implemented yet, and only the schema is locked at present;
// ProposeMenu 仅渲染 category==='law'，发起/表决 UI 待业务模块接入代表机构表决后增加。 / ProposeMenu only renders category==='law', and the initiation/poting UI is increased after the business module accesses the representative agency to vote.

/** 任免动作(对齐后端 PersonnelAction)。 / Appointment and dismissal action (align the back-end PersonnelAction). */
export type PersonnelActionInput = 'appoint' | 'dismiss' | 'replace';

/** 任免职书正文(预留)。 / The text of the appointment and dismissal letter (retared). */
export interface PersonnelDecision {
  action: PersonnelActionInput;
  officeInstitutionCode: string;
  officeTitle: string;
  officeSeat: number;
  nomineeCidNumber: string;
  nomineeName: string;
  termIndex: number;
  termYears: number;
  reason: string;
}

/** 发起任免案请求体(预留;houses 后端解析,不传前端)。 / Launch the request body of the appointment and dismissal case (retained; houses back-end analysis, no front-end transmission). */
export interface ProposePersonnelInput {
  tier: number;
  voteType: number;
  decision: PersonnelDecision;
}

/** 预算科目「目」(最末层,唯一携金额;金额单位分,u128 以 string 承载防 JS Number 精度丢失)。 / Budget account "item" (the last layer, the only amount; the amount unit is divided, u128 to carry string to prevent the loss of JS Number accuracy). */
export interface BudgetSubitem {
  code: string;
  name: string;
  revenue: string;
  expenditure: string;
}

/** 预算科目「项」(目录 + 目列表)。 / Budget account "item" (catalogue + list of items). */
export interface BudgetItem {
  code: string;
  name: string;
  subitems: BudgetSubitem[];
}

/** 预算科目「款」(目录 + 项列表)。 / Budget account "section" (catalogue + list of items). */
export interface BudgetSection {
  code: string;
  name: string;
  items: BudgetItem[];
}

/** 预算科目「类」(目录 + 款列表)。 / Budget account "class" (catalogue + item list). */
export interface BudgetClass {
  code: string;
  name: string;
  sections: BudgetSection[];
}

/** 预算总案(预留)。金额单位分,string 承载 u128。 / General budget (retared). The amount is divided into points, and the string carries u128. */
export interface BudgetPlan {
  budgetEntityCode: string;
  fiscalYear: number;
  categories: BudgetClass[];
  totalRevenue: string;
  totalExpenditure: string;
}

/** 发起预算案请求体(预留;houses 后端解析)。 / Launch the budget request body (reserted; houses back-end analysis). */
export interface ProposeBudgetInput {
  tier: number;
  voteType: number;
  plan: BudgetPlan;
}
