import React from 'react';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import type { ChainSignPrepare } from '@citizenchain/onstate-platform/qr/useChainSign';
import { adminRequest } from '@citizenchain/onstate-platform/http';
import { passkeySubmitHeaders } from '@citizenchain/onstate-platform/authentication/security';
import { Progress, Space, Steps, Tag, Button, Card, Input, InputNumber, message, Descriptions, Spin, Alert, Empty } from 'antd';
import { useEffect, useState } from 'react';
import { DirectoryCard, glassCardStyle, glassCardHeadStyle } from '@citizenchain/onstate-platform/controls/cardStyles';
import { LawListTable, LawDetailView, ProposeMenu, ProposalProgressView } from './laws';
import { submitChainSign, useChainSign } from '@citizenchain/onstate-platform/qr/useChainSign';
import { AccountManageSection, InstitutionFundsPanel, InstitutionCitizenPay } from '@citizenchain/onstate-platform/accounts/AccountManageSection';

import { AssignmentsView } from '@citizenchain/onstate-platform/institutions/AssignmentsView';
import { RepresentativeInformation } from '@citizenchain/onstate-platform/institutions/RepresentativeView';
import { IdentityCidText } from '@citizenchain/onstate-platform/codes/identityCid';
import { getOwnInstitution, getGovernanceState, InstitutionCategoryLabel } from '@citizenchain/onstate-platform/institutions/governance';
import { RolesView, WorkspaceShell } from '@citizenchain/onstate-platform/workspace/WorkspaceShell';
import { InstitutionDetailNavLayout } from '@citizenchain/onstate-platform/workspace/DetailLayout';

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
  WAIT_PRESIDENT: 15,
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

/** 本机构可发起的提案候选(发起菜单单源自后端 /api/onstate/legislation/proposable)。 / Proposal candidates that can be initiated by this institution (the initiation menu comes from the back-end /api/onstate/legislation/proposable). */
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
  announcementEnd?: number | null;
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

// 统一立法层级、表决类型和代表规则的文本标签。 / Text labels that unify the legislative hierarchy, voting types and representative rules.

export function tierLabel(tier: number): string {
  switch (tier) {
    case 0:
      return '宪法';
    case 1:
      return '国家';
    case 2:
      return '省';
    case 3:
      return '市';
    default:
      return '—';
  }
}

/** 表决类型(0 常规 / 1 常规教育 / 2 重要 / 3 重要教育 / 4 特别)。 / Type of voting (0 regular / 1 regular education / 2 important / 3 important education / 4 special). */
export function voteTypeLabel(voteType: number): string {
  switch (voteType) {
    case 0:
      return '常规案';
    case 1:
      return '常规教育案';
    case 2:
      return '重要案';
    case 3:
      return '重要教育案';
    case 4:
      return '特别案';
    default:
      return '—';
  }
}

/** 投票引擎三类强类型数学规则，不包含教育等立法业务分类。 / The three types of strong type mathematical rules of voting engines do not include legislative business classifications such as education. */
export function representativeRuleLabel(rule: number): string {
  switch (rule) {
    case 0: return '常规规则';
    case 1: return '重要规则';
    case 2: return '特别规则';
    default: return `未知规则(${rule})`;
  }
}

// 调用法律和表决接口，取得统一签名准备及链上进度数据。 / Call law and voting APIs to obtain unified signing preparation and on-chain progress data.


/** GET 本机构可发起的提案候选(category×tier×voteTypes)。 / GET Proposal candidates (category×tier×voteTypes) that can be launched by this institution. */
export async function getProposable(auth: AdminAuth): Promise<ProposableCandidate[]> {
  return adminRequest<ProposableCandidate[]>('/api/onstate/legislation/proposable', auth);
}

/** GET 本级已生效/在册法律列表(层级由调用方传入，地域取会话)。 / GET This level has taken effect/in the list of registered laws (the level is passed by the caller, and the region takes the session). */
export async function listLaws(
  auth: AdminAuth,
  tier: number,
): Promise<LawView[]> {
  return adminRequest<LawView[]>(
    `/api/onstate/legislation/laws?tier=${tier}`,
    auth,
  );
}

/** GET 本节点绑定机构层级/辖区的法律(会话派生 scope,前端不传码)。 / GET This node binds the law of the hierarchy/jurisdiction of the institution (sesage derivation scope, front-end does not transmit code). */
export async function listMyLaws(auth: AdminAuth): Promise<LawView[]> {
  return adminRequest<LawView[]>('/api/onstate/legislation/laws/mine', auth);
}

/** GET 单部法律办理端展示版本全文。 / GET single legal processing terminal display version full text. */
export async function getLaw(auth: AdminAuth, lawId: number): Promise<LawView> {
  return adminRequest<LawView>(`/api/onstate/legislation/laws/${lawId}`, auth);
}

/** GET 提案进度只读投影。 / GET the read-only projection of proposal progress. */
export async function getProposalState(
  auth: AdminAuth,
  proposalId: string,
): Promise<LegProposalState> {
  return adminRequest<LegProposalState>(`/api/onstate/legislation/proposals/${proposalId}`, auth);
}

/** POST 发起法律案，先完成一次Passkey，再返回原统一链签名准备结果。 / POST a legislative proposal, complete one Passkey check first, then return the original unified chain-signing preparation result. */
export async function proposeLegislation(
  auth: AdminAuth,
  input: ProposeLawInput,
): Promise<ChainSignPrepare> {
  return adminRequest<ChainSignPrepare>('/api/onstate/legislation/propose', auth, {
    method: 'POST',
    headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
    body: JSON.stringify(input),
  });
}

/** POST 当前代表机构表决，先完成一次Passkey，再返回原统一链签名准备结果。 / POST the current representative institution's vote, complete one Passkey check first, then return the original unified chain-signing preparation result. */
export async function castRepresentativeVote(
  auth: AdminAuth,
  proposalId: string,
  voterRoleCode: string,
  approve: boolean,
): Promise<ChainSignPrepare> {
  return adminRequest<ChainSignPrepare>('/api/onstate/legislation/representative-vote', auth, {
    method: 'POST',
    headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
    body: JSON.stringify({ proposalId, voterRoleCode, approve }),
  });
}

// 定义提案阶段和状态展示，计算只读赞成率及语义标签。 / Define the proposal stage and status display, and calculate the read-only approval rate and semantic labels.

export const STAGES: { value: number; label: string }[] = [
  { value: 10, label: '代表机构表决' },
  { value: 11, label: '立法公投' },
  { value: 12, label: '行政签署' },
  { value: LEG_STAGE.WAIT_PRESIDENT, label: '等待总统签署' },
  { value: 13, label: '三人会签' },
  { value: 14, label: '护宪终审' },
];

/** 提案状态 → 文案 + 语义色(对齐链端 STATUS_*)。 / Proposal status → copywriting + semantic color (align the chain end STATUS_*). */
export function statusTag(status: number): { text: string; color: string } {
  switch (status) {
    case 0:
      return { text: '投票中', color: 'blue' };
    case 1:
      return { text: '通过', color: 'green' };
    case 2:
      return { text: '否决', color: 'red' };
    case 3:
      return { text: '已执行', color: 'green' };
    case 4:
      return { text: '执行失败', color: 'volcano' };
    default:
      return { text: '—', color: 'default' };
  }
}

/** 赞成率(百分比;无票为 0)。 / Approval rate (percentage; 0 without votes). */
export function approvalPercent(yes: number, no: number): number {
  const total = yes + no;
  return total === 0 ? 0 : Math.round((yes / total) * 100);
}

// 只读呈现提案阶段、规则、代表机构及链上计票结果。 / Read-only presentation of the proposal stage, rules, representative institutions and on-chain voting results.


interface Props {
  state: LegProposalState;
}

export function ProposalTallyPanel({ state }: Props) {
  const stageIndex = STAGES.findIndex((s) => s.value === state.stage);
  const status = statusTag(state.status);

  return (
    <div>
      <Space wrap style={{ marginBottom: 12 }}>
        <Tag color={status.color}>{status.text}</Tag>
        <span>表决规则:{representativeRuleLabel(state.representativeRule)}</span>
        <span>当前代表机构:第 {state.currentBody + 1} 个</span>
        {state.announcementEnd != null && <span>公告截止区块 {state.announcementEnd}</span>}
        {state.needsGuard && <Tag color="volcano">需护宪终审</Tag>}
        {state.representativeRule === 2 && <Tag color="gold">特别案公投</Tag>}
      </Space>

      <Steps
        size="small"
        current={stageIndex < 0 ? 0 : stageIndex}
        items={STAGES.map((s) => ({ title: s.label }))}
      />

      <div style={{ marginTop: 16 }}>
        <div>
          当前代表机构计票(赞成 {state.representativeTally.yes} / 反对 {state.representativeTally.no}):
        </div>
        <Progress percent={approvalPercent(state.representativeTally.yes, state.representativeTally.no)} />
        {state.representativeRule === 2 && (
          <>
            <div style={{ marginTop: 8 }}>
              公投计票(赞成 {state.referendumTally.yes} / 反对 {state.referendumTally.no}):
            </div>
            <Progress
              percent={approvalPercent(state.referendumTally.yes, state.referendumTally.no)}
            />
          </>
        )}
      </div>
    </div>
  );
}

// 组合立法提案操作、代表表决和进度展示界面。 / Combine legislative proposal operation, representative voting and progress display interface.


// 立法与表决操作端页面壳(Phase 2B)。立法机构管理员登录后的入口: / Legislative and voting operation terminal page shell (Phase 2B). The entrance after the administrator of the legislature logs in:
// 顶部院身份 + 立法角色,下方按能力位分区(本级法律 / 发起提案 / 表决与进度)占位,2C–2F 逐块接入。 / The top court identity + legislative role, and the lower one is occupied by capacity (law at this level / initiating proposals / voting and progress), and 2C–2F block-by-block access.
// 视觉复用注册局同款 glassCard 毛玻璃卡片,与控制台其它模块一致。 / Visually reuse the same glassCard of the registry, which is consistent with other modules of the console.


interface LegislationViewProps {
  auth: AdminAuth;
}

/** 行政层级标签 → 中文。 / Administrative level label → Chinese. */
function LegislationViewTierLabel(level?: string | null): string {
  switch (level) {
    case 'NATIONAL':
      return '国家级';
    case 'PROVINCE':
      return '省级';
    case 'CITY':
      return '市级';
    default:
      return '—';
  }
}

/** 由能力位派生立法角色文案(单源自后端能力位下发,前端只镜像展示)。 / Legislative role copywriting derived from the ability position (the single is sent from the back-end ability position, and the front-end is only mirrored). */
function roleTag(auth: AdminAuth): { text: string; color: string } {
  const canPropose = !!auth.capabilities?.canProposeLegislation;
  const canVote = !!auth.capabilities?.canCastRepresentativeVote;
  if (canPropose && canVote) {
    return { text: '发起机构 · 发起 + 代表机构表决', color: 'geekblue' };
  }
  if (!canPropose && canVote) {
    return { text: '复议/终审机构 · 只参加代表机构表决', color: 'purple' };
  }
  if (canPropose && !canVote) {
    return { text: '提案机构 · 向表决院提案', color: 'green' };
  }
  return { text: '只读', color: 'default' };
}

/** 当前代表机构表决；后端再次按机构角色校验。 / At present, the representative agency votes; the back-end checks again according to the role of the institution. */
function RepresentativeVotePanel({ auth }: LegislationViewProps) {
  const [proposalId, setProposalId] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const { signChain, chainSignModal } = useChainSign('代表机构表决链交易签名');

  const vote = async (approve: boolean) => {
    if (proposalId === null) return;
    setSubmitting(true);
    try {
      const prepared = await castRepresentativeVote(
        auth,
        proposalId,
        '',
        approve,
      );
      const signed = await signChain(prepared.requestId, prepared.signRequest);
      const submitted = await submitChainSign(
        auth,
        prepared.requestId,
        signed.accountId,
        signed.signature,
      );
      message.success(`表决交易已提交：${submitted.txHash}`);
    } catch (error: unknown) {
      message.error(error instanceof Error ? error.message : '表决提交失败');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div>
      <Space wrap>
        <span>提案 ID:</span>
        <InputNumber<string>
          stringMode
          min="0"
          value={proposalId ?? undefined}
          onChange={(value) => setProposalId(value ?? null)}
        />
        <Button
          type="primary"
          loading={submitting}
          disabled={proposalId === null}
          onClick={() => vote(true)}
        >
          赞成
        </Button>
        <Button
          danger
          loading={submitting}
          disabled={proposalId === null}
          onClick={() => vote(false)}
        >
          反对
        </Button>
      </Space>
      {chainSignModal}
    </div>
  );
}

/** 立法与表决操作端页面壳。 / Legislative and voting operation terminal page shell. */
export function LegislationView({ auth, showCitizenPay = false }: LegislationViewProps & { showCitizenPay?: boolean }) {
  const [selectedLawId, setSelectedLawId] = useState<number | null>(null);
  const role = roleTag(auth);
  const scope =
    [auth.scopeProvinceName, auth.scopeCityName].filter(Boolean).join(' · ') || '全国';
  const canPropose = !!auth.capabilities?.canProposeLegislation;
  const canVote = !!auth.capabilities?.canCastRepresentativeVote;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16, minWidth: 0 }}>
      <InstitutionFundsPanel auth={auth} cidNumber={auth.institutionCidNumber} layout="governance"
        workbenchActions={showCitizenPay && <InstitutionCitizenPay auth={auth} transfer />}/>
      <Card
        style={glassCardStyle}
        headStyle={glassCardHeadStyle}
        title={
          <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
            <span style={{ fontSize: 20, fontWeight: 700 }}>
              {auth.shortName ?? auth.institutionCode}
            </span>
            <Tag color={role.color}>{role.text}</Tag>
          </div>
        }
      >
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 24, color: 'rgba(0,0,0,0.65)' }}>
          <span>层级:{LegislationViewTierLabel(auth.adminLevel)}</span>
          <span>辖区:{scope}</span>
          <span>机构码:{auth.institutionCode}</span>
        </div>
      </Card>

      {selectedLawId === null ? (
          <LawListTable auth={auth} onOpen={setSelectedLawId} />
      ) : (
        <Card style={glassCardStyle} headStyle={glassCardHeadStyle} title="本级法律">
          <LawDetailView
            auth={auth}
            lawId={selectedLawId}
            onBack={() => setSelectedLawId(null)}
          />
        </Card>
      )}

      {canPropose && (
        <Card style={glassCardStyle} headStyle={glassCardHeadStyle} title="发起提案">
          <ProposeMenu auth={auth} />
        </Card>
      )}

      <Card style={{ ...glassCardStyle, flex: 1 }} headStyle={glassCardHeadStyle} title="表决与进度">
        {canVote && <RepresentativeVotePanel auth={auth} />}
        <div style={{ marginTop: canVote ? 16 : 0 }}>
          <ProposalProgressView auth={auth} />
        </div>
      </Card>
    </div>
  );
}

// 立法与表决前端模块导出入口(数据层 + 后续 operator/display 界面)。 / Legislative and voting front-end module export entrance (data layer + follow-up operator/display interface).


export { DisplayScreen } from "./display";

/** 本机构立法工作台。外部机构只装配独立的立法业务页。 */
export function LegislationWorkspace({ auth }: LegislationViewProps) {
  if (!auth.workspace || auth.workspace.workspace_kind !== 'legislation' || !auth.capabilities?.canViewLegislation) return null;
  return <WorkspaceShell workspace={auth.workspace} displayTitle="机构管理"
    operations={<InstitutionDetailNavLayout items={[
      { key: 'workbench', label: '工作台', content: <LegislationView auth={auth} showCitizenPay /> },
      { key: 'citizenpay', label: '公民付', content: <InstitutionCitizenPay auth={auth} /> },
      { key: 'accounts', label: '账户管理', content: <AccountManageSection auth={auth} frame={DirectoryCard} title="账户管理" /> },
      { key: 'roles', label: '岗位管理', content: <RolesView auth={auth} cidNumber={auth.institutionCidNumber} /> },
      { key: 'assignments', label: '任职管理', content: <AssignmentsView auth={auth} cidNumber={auth.institutionCidNumber} /> },
    ]} />}
    display={<LegislationInstitution auth={auth} />} records={<Empty description="暂无记录" />} />;
}

type Institution = Awaited<ReturnType<typeof getOwnInstitution>>['institution'];
type Representative = Awaited<ReturnType<typeof getGovernanceState>>['representative'];

function LegislationInstitution({ auth }: { auth: AdminAuth }) {
  const [institution, setInstitution] = useState<Institution>();
  const [failed, setFailed] = useState(false);
  const [representative, setRepresentative] = useState<Representative | null>();
  const [representativeFailed, setRepresentativeFailed] = useState(false);
  useEffect(() => {
    let active = true;
    setInstitution(undefined);
    setFailed(false);
    setRepresentative(undefined);
    setRepresentativeFailed(false);
    getOwnInstitution(auth)
      .then(({ institution: detail }) => { if (active) setInstitution(detail); })
      .catch(() => { if (active) setFailed(true); });
    getGovernanceState(auth, auth.institutionCidNumber)
      .then(({ representative: current }) => { if (active) setRepresentative(current ?? null); })
      .catch(() => { if (active) setRepresentativeFailed(true); });
    return () => { active = false; };
  }, [auth]);

  const scope = institution ? [institution.provinceName, institution.cityName, institution.townName]
    : [auth.scopeProvinceName, auth.scopeCityName, auth.scopeTownName];
  const status = institution?.status;
  // 照片须同时对应当前机构与链上在任法代。
  const photo = representative && institution?.cidNumber === auth.institutionCidNumber
    && institution.legalRepresentative?.cid_number === representative.personCid ? institution : undefined;
  return <DirectoryCard title="机构管理">
    {failed ? <Alert type="error" message="暂无法读取机构信息"/> : <Spin spinning={!institution}>
      <Descriptions bordered column={3} layout="horizontal" styles={{ content: { overflowWrap:'anywhere' } }}>
        <Descriptions.Item label="机构全称">{institution?.fullName || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构简称">{institution?.shortName || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构码">{institution?.institutionCode || auth.institutionCode}</Descriptions.Item>
        <Descriptions.Item label="中文全称">{institution?.fullNameZh || '—'}</Descriptions.Item>
        <Descriptions.Item label="中文简称">{institution?.shortNameZh || '—'}</Descriptions.Item>
        <Descriptions.Item label="机构类别">{institution?.category ? InstitutionCategoryLabel[institution.category] : '—'}</Descriptions.Item>
        <Descriptions.Item label="英文全称">{institution?.fullNameEn || '—'}</Descriptions.Item>
        <Descriptions.Item label="英文简称">{institution?.shortNameEn || '—'}</Descriptions.Item>
        <Descriptions.Item label="主体状态">{status === 'ACTIVE' ? '正常' : status === 'REVOKED' ? '已注销' : status || '—'}</Descriptions.Item>
        <Descriptions.Item label="身份CID号"><IdentityCidText value={institution?.cidNumber || auth.institutionCidNumber}/></Descriptions.Item>
        <Descriptions.Item label="盈利属性">{institution?.p1 === '0' ? '非盈利' : institution?.p1 === '1' ? '盈利' : '—'}</Descriptions.Item>
        <Descriptions.Item label="辖区">{scope.filter(Boolean).join(' / ') || '全国'}</Descriptions.Item>
      </Descriptions>
    </Spin>}
    <section aria-label="法定代表人" style={{ marginTop: 24 }}>
      <h2 style={{ margin: '0 0 16px', fontSize: 16 }}>法定代表人</h2>
      {representativeFailed ? <Alert type="error" message="暂无法读取法定代表人"/> :
        <Spin spinning={representative === undefined}>
          <RepresentativeInformation auth={auth} current={representative} photo={photo}/>
        </Spin>}
    </section>
  </DirectoryCard>;
}
