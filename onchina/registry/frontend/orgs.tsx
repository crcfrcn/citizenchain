import React from 'react';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { adminRequest, ApiError } from '@gmb/onchina-platform/http';
import { passkeySubmitHeaders } from '@gmb/onchina-platform/authentication/security';
import { getGovernanceState, governanceProposers, institutionRegistrationMatches, registrationActorRole, prepareInstitutionGovernance, buildInstitutionConfiguration, dateFromDay, dayFromDate, institutionRegistrationPermissions, permissionLabel } from '@gmb/onchina-platform/institutions/governance';
import type { GovernanceState, InstitutionRegistrationInput, PrepareInstitutionChainOutput, InstitutionGovernanceAssignmentTargetInput, InstitutionGovernanceRoleMutationInput } from '@gmb/onchina-platform/institutions/governance';
import { submitChainSign, useChainSign } from '@gmb/onchina-platform/qr/useChainSign';
import type { ChainSignResult } from '@gmb/onchina-platform/qr/useChainSign';
import { IdentityCidInput } from '@gmb/onchina-platform/controls/IdentityCidInput';
import { IdentityCidText } from '@gmb/onchina-platform/codes/identityCid';
import { useEffect, useRef, useState, useMemo, useCallback } from 'react';
import { Alert, Button, Checkbox, Descriptions, Form, Input, InputNumber, Modal, Select, Space, Spin, Typography, AutoComplete, Col, Row, Card, Tag, Table } from 'antd';
import { notice, normalizeNoticeText } from '@gmb/onchina-platform/controls/notice';
import { CID_MODAL_Z_INDEX } from '@gmb/onchina-platform/controls/modalStack';
import { InstitutionAccountTabs, InstitutionFundsPanel } from '@gmb/onchina-platform/accounts/AccountManageSection';
import { SearchOutlined } from '@ant-design/icons';
import { listCidTowns } from '@gmb/onchina-platform/codes/api';
import type { CidCityItem, CidTownItem, CidMetaResult } from '@gmb/onchina-platform/codes/api';
import { loadCachedCidCities, institutionDetailCacheKey, readCachedInstitutionDetail, writeCachedInstitutionDetail } from '@gmb/onchina-platform/codes/cache';
import type { CreateInstitutionInput, CreateInstitutionOutput, EducationType, ParentInstitutionRow, PartnershipKind, PrivateType, SearchParentsOptions, InstitutionDetail, InstitutionListRow, LegalRepresentativePhoto, PageResult, ListInstitutionsQuery, InstitutionCategory, Institution, UpdateInstitutionInput } from '@gmb/onchina-platform/institutions/api';
import { computeEducationInstitutionCode, EDUCATION_INSTITUTION_CODE_LABEL, inheritedP1, institutionChoicesFor, locksForCategory, p1LocksForSubject, privateRuleFor, PRIVATE_TYPE_LABEL, SCHOOL_EDUCATION_TYPE_OPTIONS, SUBJECT_PROPERTY_LABEL, PARTNERSHIP_KIND_LABEL, EDUCATION_TYPE_LABEL } from '@gmb/onchina-platform/institutions/labels';
import type { CreateFormCategory } from '@gmb/onchina-platform/institutions/labels';
import { buildInstitutionCreatePayload } from '@gmb/onchina-platform/institutions/api';
import { RolesView } from '@gmb/onchina-platform/institutions/RolesView';
import { AssignmentsView } from '@gmb/onchina-platform/institutions/AssignmentsView';
import { RepresentativeView } from '@gmb/onchina-platform/institutions/RepresentativeView';
import { AccountList } from '@gmb/onchina-platform/accounts/AccountList';
import { DocsLibrary } from '@gmb/onchina-platform/documents/Library';
import { InstitutionDetailNavLayout } from '@gmb/onchina-platform/workspace/DetailLayout';
import type { ColumnsType } from 'antd/es/table';
import { useInstitutionCodeLabels } from '@gmb/onchina-platform/institutions/institutionLabels';
import { isSubordinateRegistry } from '@gmb/onchina-platform/authorization/registryTier';
import { useScope } from '@gmb/onchina-platform/authorization/useScope';
import { glassCardStyle, glassCardHeadStyle } from '@gmb/onchina-platform/controls/cardStyles';
import type { InstitutionCodeLabelMap } from '@gmb/onchina-platform/institutions/institutionLabels';
import { tryEncodeCc58 } from '@gmb/onchina-platform/codes/cc58';

// 读取注册局链上资料，准备正常岗位配置并关联原签名回执。 / Read the information on the chain of the registry, prepare the normal job configuration and link the original signature receipt.


/** 岗位入口拒绝退休的钱包载荷，包含已签回执；拒绝发生在认证和广播之前。 / The wallet load that refuses to retire at the entrance of the post includes the receipt that has been signed back; the refusal occurs before certification and broadcasting. */
function ensureRoleInput(input: InstitutionRegistrationInput): void {
  const personRows = [...(input?.assignmentChanges ?? []).flatMap(c => c.assignments), ...(input?.roleMutations ?? []).flatMap(m => m.assignments ?? [])];
  if (personRows.some(a => !a.personCid || 'accountId' in a) || input?.roleMutations?.some(m => m.mutation === 'CREATE' && (!Number.isInteger(m.seats) || m.seats! < 1))) throw new Error('岗位配置只接受人员CID任职和明确席位');
  const fields = ['cidNumber', 'expectedStateHash', 'actorRoleCode', 'initialThreshold', 'roleMutations', 'assignmentChanges'];
  if (!input || typeof input !== 'object' || Object.keys(input).some(key => !fields.includes(key)) ||
      !(input.roleMutations?.length || input.assignmentChanges?.length)) throw new Error('岗位配置不接收管理员钱包或名单变更');
}

/** 正常岗位配置沿用一次Passkey认证和原链签名提交流程。 / The normal job configuration follows the password authentication and the original chain signature submission process. */
export async function prepareRegisterInstitutionRoles(
  auth: AdminAuth,
  input: InstitutionRegistrationInput,
  signal?: AbortSignal,
): Promise<PrepareInstitutionChainOutput> {
  ensureRoleInput(input);
  if (!/^0x[0-9a-f]{64}$/.test(input.expectedStateHash ?? '')) throw new Error('请刷新并核对机构岗位配置状态');
  const headers = await passkeySubmitHeaders(auth, { 'content-type': 'application/json' });
  signal?.throwIfAborted();
  return adminRequest<PrepareInstitutionChainOutput>('/api/admin/institution/roles/register/prepare', auth, {
    method: 'POST', headers, signal,
    body: JSON.stringify(input),
  });
}

/** 只保存已签名会话的恢复所需字段；重试使用同一请求和签名，不重新prepare。 / Only save the fields required to restore the signed session; try to use the same request and signature again without re-prepare. */
export type InstitutionRegistrationMode = 'registration' | 'governance';
export type PendingInstitutionRegistration = { mode: InstitutionRegistrationMode; personCid:string; walletEpoch:string; roleCode:string; actorInstitutionCid:string; requestId: string; cidNumber: string; accountId: string; signature: string; expected: InstitutionRegistrationInput; reviewedBlockNumber: number };
function receiptKey(auth: AdminAuth, cid: string, mode: InstitutionRegistrationMode): string {
  return `institution-registration:${auth.personCid}:${auth.institutionCidNumber}:${auth.roleCode}:${cid}:${mode}`;
}
export function readRegistrationReceipt(auth: AdminAuth, cid: string, mode: InstitutionRegistrationMode = 'registration'): PendingInstitutionRegistration | null {
  try {
    const value = JSON.parse(sessionStorage.getItem(receiptKey(auth, cid, mode)) ?? 'null') as PendingInstitutionRegistration | null;
    if (value) ensureRoleInput(value.expected);
    if (!value || value.mode !== mode || value.cidNumber !== cid || value.expected?.cidNumber !== cid || !Number.isSafeInteger(value.reviewedBlockNumber) || value.personCid !== auth.personCid || value.roleCode !== auth.roleCode || value.actorInstitutionCid !== auth.institutionCidNumber || !value.walletEpoch ||
      !/^institution-governance-[a-zA-Z0-9-]+$/.test(value.requestId) || !/^0x[0-9a-fA-F]{128}$/.test(value.signature)) return null;
    return value;
  } catch { return null; }
}
export function saveRegistrationReceipt(auth: AdminAuth, cid: string, value: PendingInstitutionRegistration | null, mode: InstitutionRegistrationMode = 'registration'): void {
  if (value) ensureRoleInput(value.expected);
  // 缓存失败不改变链签会话和内存中的原签名；服务端仍保留可恢复的提交记录。 / Caching failure does not change the original signature in the chain signature session and memory; the server still retains the recoverable submission record.
  try { if (value) sessionStorage.setItem(receiptKey(auth, cid, mode), JSON.stringify(value)); else sessionStorage.removeItem(receiptKey(auth, cid, mode)); } catch { /* 浏览器可禁用存储。 / The browser can disable storage. */ }
}


/** 统一机构登记提交和恢复；UI只负责收集明确变更及展示钱包二维码。 / Unified institutional registration, submission and recovery; UI is only responsible for collecting and displaying the QR code of the wallet for clear changes. */
export async function runInstitutionRegistration({ auth, cidNumber, input, pending, sign, remember, check, signal, mode = 'registration' }: {
  auth: AdminAuth; cidNumber: string; input: InstitutionRegistrationInput | null;
  pending: PendingInstitutionRegistration | null;
  sign: (requestId: string, request: string) => Promise<ChainSignResult>;
  remember: (receipt: PendingInstitutionRegistration | null) => void;
  check: () => void; signal?: AbortSignal; mode?: InstitutionRegistrationMode;
}): Promise<{ recovered: boolean; state: GovernanceState }> {
  check();
  if (input) ensureRoleInput(input);
  if (pending) ensureRoleInput(pending.expected);
  let receipt = pending;
  if (!receipt) {
    if (!input || input.cidNumber !== cidNumber) throw new Error('登记目标与当前页面不一致');
    const fresh = await getGovernanceState(auth, cidNumber); check();
    if (fresh.cidNumber !== cidNumber || fresh.registrationStateHash !== input.expectedStateHash) throw new Error('机构状态已变化，请刷新后重新核对签名');
    registrationActorRole(mode === 'governance' ? { ...fresh, registrationRoles: governanceProposers(auth, fresh).map(role => ({ roleCode: role.roleCode, roleName: role.roleName })) } : fresh, input.actorRoleCode);
    if (mode === 'governance' && auth.institutionCidNumber !== cidNumber) throw new Error('只能发起本机构治理');
    const prepared = mode === 'registration' ? await prepareRegisterInstitutionRoles(auth, input, signal) : await prepareInstitutionGovernance(auth, {
      cidNumber, proposerRoleCode: input.actorRoleCode!,
      assignmentChanges: input.assignmentChanges,
    }, signal); check();
    if (prepared.cidNumber !== cidNumber || !Number.isFinite(prepared.expiresAt) || !prepared.requestId || !prepared.signRequest || prepared.expiresAt * 1000 <= Date.now()) throw new Error('签名请求目标不匹配或已过期');
    const signed = await sign(prepared.requestId, prepared.signRequest); check();
    if (signed.accountId.toLowerCase() !== auth.accountId.toLowerCase() || !/^0x[0-9a-fA-F]{128}$/.test(signed.signature)) throw new Error('签名钱包或签名格式与当前管理员不一致');
    receipt = { mode, personCid:auth.personCid,walletEpoch:auth.walletEpoch,roleCode:auth.roleCode,actorInstitutionCid:auth.institutionCidNumber, requestId: prepared.requestId, cidNumber, accountId: signed.accountId, signature: signed.signature,
      expected: structuredClone(input), reviewedBlockNumber: fresh.blockNumber };
    remember(receipt);
  }
  if (receipt.mode !== mode || receipt.cidNumber !== cidNumber || receipt.expected.cidNumber !== cidNumber || receipt.personCid !== auth.personCid || receipt.roleCode !== auth.roleCode || receipt.actorInstitutionCid !== auth.institutionCidNumber) throw new Error('原签名会话不属于当前身份或目标');
  check();
  let result;
  try { result = await submitChainSign(auth, receipt.requestId, receipt.accountId, receipt.signature); }
  catch (error) {
    check();
    // 已完成会话可能已消费/清理。只有链上目标结果完全吻合才恢复为成功。 / The completed session may have been consumed/cleaned up. Only when the results of the on-chain target are completely consistent can they be restored to success.
    if (error instanceof ApiError && [404, 409].includes(error.status)) {
      const settled = await getGovernanceState(auth, cidNumber); check();
      if (settled.blockNumber > receipt.reviewedBlockNumber && institutionRegistrationMatches(settled, receipt.expected)) {
        remember(null); return { recovered: true, state: settled };
      }
    }
    if (error instanceof ApiError && [400, 403, 410, 422].includes(error.status)) remember(null);
    throw error;
  }
  check();
  // prepare已统一目标键；返回的目标必须与冻结载荷一致，空字段也拒绝。 / Prepare has unified the target key; the returned target must be consistent with the frozen load, and the empty field is also rejected.
  if (result.purpose !== (mode === 'governance' ? 'INSTITUTION_GOVERNANCE' : 'INSTITUTION_REGISTER_ROLES') || result.cidNumber !== cidNumber || !result.txHash || !Number.isSafeInteger(result.blockNumber) || result.blockNumber! < 0) throw new Error('提交结果尚未确认，请恢复原会话');
  const settled = await getGovernanceState(auth, cidNumber); check();
  if (settled.blockNumber < result.blockNumber! || settled.blockNumber <= receipt.reviewedBlockNumber || (mode === 'registration' && !institutionRegistrationMatches(settled, receipt.expected))) throw new Error('链上登记结果尚未核对，请恢复原会话');
  remember(null); return { recovered: false, state: settled };
}

export type NameField = 'fullName' | 'fullNameZh' | 'fullNameEn';

export function checkFullName(
  auth: AdminAuth,
  fullName: string,
  subjectProperty?: string,
  cityName?: string,
  field: NameField = 'fullName',
  signal?: AbortSignal,
): Promise<{ exists: boolean }> {
  const params = new URLSearchParams({ fullName, field });
  if (subjectProperty) params.set('subjectProperty', subjectProperty);
  if (cityName) params.set('cityName', cityName);
  return adminRequest(`/api/institutions/check-cid-full-name?${params}`, auth, { signal });
}

export type RegistrationPerson = {
  cidNumber: string;
  familyName: string | null;
  givenName: string | null;
};

export function lookupRegistrationPerson(
  auth: AdminAuth,
  person: { cidNumber: string; institution: string; provinceName: string; cityName: string; townName?: string; parentCidNumber?: string },
  signal: AbortSignal,
): Promise<RegistrationPerson> {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(person)) {
    if (value?.trim()) params.set(key, value.trim());
  }
  return adminRequest(`/api/admin/institutions/registration/person?${params}`, auth, { signal });
}

// 首次岗位治理配置；不提供管理员钱包维护或名单编辑。 / First-time job governance configuration; administrator wallet maintenance or list editing is not provided.


type Role = { name: string; term: boolean; seats?:number; permissions: string[]; assignments: InstitutionGovernanceAssignmentTargetInput[] };

/** 沿用现有正常岗位配置合同；人员CID和席位字段在Runtime落地后统一接入。 / Follow the existing normal post allocation contract; personnel CID and seat fields are accessed uniformly after Runtime lands. */
export function InstitutionConfigurationModal({ auth, cidNumber, open, onClose, onSubmitted }: {
  auth: AdminAuth; cidNumber: string; open: boolean; onClose: () => void; onSubmitted: () => void | Promise<void>;
}) {
  const [snapshot, setSnapshot] = useState<GovernanceState | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const [roles, setRoles] = useState<Role[]>([]);
  const [threshold, setThreshold] = useState<number>();
  const [actorRole, setActorRole] = useState<string>();
  const [review, setReview] = useState<InstitutionRegistrationInput | null>(null);
  const [pending, setPending] = useState<PendingInstitutionRegistration | null>(null);
  const pendingRef = useRef<PendingInstitutionRegistration | null>(null);
  const [busy, setBusy] = useState(false);
  const [closedRecovery, setClosedRecovery] = useState(false);
  const context = `${auth.accessToken}|${auth.personCid}|${auth.walletEpoch}|${auth.accountId}|${auth.institutionCidNumber}|${auth.roleCode}|${cidNumber}|${open}`;
  const current = useRef(context); current.current = context;
  const operation = useRef<AbortController | null>(null);
  const { signChain, chainSignModal } = useChainSign('首次岗位治理配置签名');
  const reload = () => { setReview(null); setRevision(r => r + 1); };

  useEffect(() => {
    setRoles([]); setThreshold(undefined); setActorRole(undefined); setReview(null); setBusy(false); setClosedRecovery(false);
    const receipt = open ? readRegistrationReceipt(auth, cidNumber) : null;
    pendingRef.current = receipt; setPending(receipt);
    return () => { operation.current?.abort(); };
  }, [context]);
  useEffect(() => {
    setSnapshot(null); setError(null);
    if (!open) { setLoading(false); return; }
    let cancelled = false; setLoading(true);
    getGovernanceState(auth, cidNumber).then(value => {
      if (cancelled) return;
      if (value.cidNumber !== cidNumber || !value.registrationStateHash || value.governanceThreshold === undefined || !value.registrationRoles) throw new Error('岗位配置链状态未就绪');
      setSnapshot(value);
    }).catch(failure => { if (!cancelled) setError(failure instanceof Error ? failure.message : String(failure)); })
      .finally(() => { if (!cancelled) setLoading(false); });
    return () => { cancelled = true; };
  }, [context, revision]);

  const candidates = snapshot?.registrationRoles ?? [];
  const permissionOptions = snapshot ? institutionRegistrationPermissions(snapshot) : [];
  const remember = (receipt: PendingInstitutionRegistration | null) => {
    pendingRef.current = receipt; setPending(receipt); saveRegistrationReceipt(auth, cidNumber, receipt);
  };
  const buildReview = () => {
    if (!snapshot || snapshot.cidNumber !== cidNumber) return;
    try {
      const mutations: InstitutionGovernanceRoleMutationInput[] = roles.map(role => ({ mutation: 'CREATE', roleName: role.name.trim(), termRequired: role.term, seats:role.seats,
        permissions: role.permissions.map(key => {
          const option = permissionOptions.find(option => option.value === key);
          if (!option) throw new Error('请选择有效的业务权限');
          return option.permission;
        }), assignments: role.assignments }));
      setReview(buildInstitutionConfiguration(snapshot, { initialRoles: mutations, initialThreshold: threshold }, actorRole ?? auth.roleCode));
    } catch (failure) { notice.error(failure, '岗位配置校验失败'); }
  };
  const submit = async () => {
    if (busy || (operation.current && !operation.current.signal.aborted) || (!review && !pendingRef.current)) return;
    const owner = context; const controller = new AbortController(); operation.current = controller;
    const check = () => { controller.signal.throwIfAborted(); if (current.current !== owner) throw new Error('办理身份或页面目标已变化'); };
    setBusy(true);
    try {
      const result = await runInstitutionRegistration({ auth, cidNumber, input: review, pending: pendingRef.current, sign: signChain, remember, check, signal: controller.signal });
      check(); setReview(null); notice.success(result.recovered ? '岗位配置结果已恢复核对' : '首次岗位治理配置已在链上确认');
      onClose(); await onSubmitted();
    } catch (failure) {
      if (controller.signal.aborted || current.current !== owner) return;
      if (!pendingRef.current) reload();
      if (pendingRef.current && failure instanceof ApiError && (failure.status === 404 || failure.status === 409 && failure.message.includes('已被消费'))) setClosedRecovery(true);
      notice.error(failure, pendingRef.current ? '结果未确认，保留原签名供恢复' : '岗位配置未完成');
    } finally { if (operation.current === controller) { operation.current = null; if (current.current === owner) setBusy(false); } }
  };
  // 已签的正常岗位配置只恢复原会话；页面切换或冲突不会自动重签。 / The signed normal job configuration only restores the original session; page switching or conflict will not be automatically re-signed.
  const recheck = async () => {
    if (busy) return;
    const owner = context; setBusy(true);
    try {
      const fresh = await getGovernanceState(auth, cidNumber);
      if (current.current !== owner || fresh.cidNumber !== cidNumber) return;
      remember(null); setClosedRecovery(false); setReview(null); setSnapshot(fresh);
      setRoles([]); setThreshold(undefined); setActorRole(undefined); onClose(); await onSubmitted();
    } catch (failure) { if (current.current === owner) notice.error(failure, '读取当前岗位配置失败'); }
    finally { if (current.current === owner) setBusy(false); }
  };
  const renderAssignments = (role: Role, roleIndex: number) => <Space direction="vertical" style={{ width: '100%' }}>
    {role.assignments.map((row, index) => {
      const update = (patch: Partial<InstitutionGovernanceAssignmentTargetInput>) => setRoles(roles.map((r, i) => i === roleIndex ? { ...r, assignments: r.assignments.map((a, n) => n === index ? { ...a, ...patch } : a) } : r));
      return <Space key={index} wrap>
        <IdentityCidInput aria-label={`任职人员${index + 1}`} placeholder="完整人员CID" style={{ minWidth: 320 }} value={row.personCid} onChange={e => update({personCid:e.target.value})}/>

        {role.term && <><Input aria-label={`任期开始${index + 1}`} type="date" value={dateFromDay(row.termStart)} onChange={e => { try { update({ termStart: e.target.value ? dayFromDate(e.target.value) : 0 }); } catch (failure) { notice.error(failure); } }}/>
          <Input aria-label={`任期结束${index + 1}`} type="date" value={dateFromDay(row.termEnd)} onChange={e => { try { update({ termEnd: e.target.value ? dayFromDate(e.target.value) : 0 }); } catch (failure) { notice.error(failure); } }}/></>}
        <Button danger onClick={() => setRoles(roles.map((r, i) => i === roleIndex ? { ...r, assignments: r.assignments.filter((_, n) => n !== index) } : r))}>移除此任职</Button>
      </Space>;
    })}
    <Button onClick={() => setRoles(roles.map((r, i) => i === roleIndex ? { ...r, assignments: [...r.assignments, { personCid: '', termStart: 0, termEnd: 0 }] } : r))}>添加任职人员</Button>
  </Space>;
  return <>
    <Modal title={pending ? '恢复首次岗位治理配置' : '首次岗位治理配置'} open={open} width={900} destroyOnClose
      onCancel={() => { if (!busy) onClose(); }} closable={!busy} maskClosable={!busy} zIndex={CID_MODAL_Z_INDEX.business}
      footer={<Space><Button disabled={busy} onClick={onClose}>关闭</Button>
        {pending ? <>{closedRecovery && <Button disabled={busy} onClick={() => void recheck()}>重新核对当前岗位</Button>}<Button type="primary" loading={busy} onClick={() => void submit()}>恢复原会话结果</Button></> : review ? <>
          <Button disabled={busy} onClick={() => setReview(null)}>返回修改</Button><Button type="primary" loading={busy} onClick={() => void submit()}>确认并签名上链</Button>
        </> : <Button type="primary" disabled={!snapshot || loading || !!error || !candidates.length} onClick={buildReview}>核对岗位配置</Button>}
      </Space>}>
      <Typography.Paragraph>目标机构身份CID号：<IdentityCidText value={cidNumber}/></Typography.Paragraph>
      {pending ? <Alert type="info" showIcon message="已有岗位配置签名会话待恢复" description="恢复使用原请求和原签名，不重新准备或重复签名。"/> : <>
        {loading && <Spin tip="读取岗位配置"><div style={{ minHeight: 60 }}/></Spin>}
        {error && <Alert type="error" message="岗位配置读取失败" description={error} action={<Button onClick={reload}>重试</Button>}/>}
        {snapshot && !loading && <>
          {candidates.length === 1 ? <Typography.Paragraph>办理岗位：{candidates[0].roleName}</Typography.Paragraph> : <Form.Item label="办理岗位">
            <Select aria-label="办理岗位" placeholder="请选择办理岗位名称" value={actorRole} disabled={!!review} onChange={setActorRole} options={candidates.map(r => ({ value: r.roleCode, label: r.roleName }))}/></Form.Item>}
          {!candidates.length && <Alert type="warning" message="当前身份没有有效的登记办理岗位"/>}
          {review ? <><Descriptions column={1} bordered size="small"><Descriptions.Item label="机构阈值">{review.initialThreshold}</Descriptions.Item></Descriptions>
            {(review.roleMutations ?? []).map((role, index) => <Typography.Paragraph key={index}>创建岗位：{role.roleName}；席位：{role.seats}；权限：{role.permissions?.map(permissionLabel).join('、')}；任职：{role.assignments?.map(a => `${a.personCid} ${role.termRequired ? `${dateFromDay(a.termStart)}至${dateFromDay(a.termEnd)}` : '无任期'}`).join('、')}</Typography.Paragraph>)}</> : <>
            <Alert type="info" message="首次配置须明确岗位权限、任职和机构阈值"/>
            {roles.map((role, index) => <div key={index} style={{ marginTop: 16 }}>
              <Form.Item label="岗位名称"><Input aria-label={`岗位名称${index + 1}`} value={role.name} onChange={e => setRoles(roles.map((r, i) => i === index ? { ...r, name: e.target.value } : r))}/></Form.Item>
              <Form.Item label="席位数量"><InputNumber aria-label={`岗位席位${index + 1}`} min={1} max={snapshot.maxSeats} precision={0} value={role.seats} onChange={value => setRoles(roles.map((r,i) => i === index ? {...r,seats:value ?? undefined} : r))}/></Form.Item>
              <Form.Item label="业务权限"><Select aria-label={`业务权限${index + 1}`} mode="multiple" style={{ width: '100%' }} value={role.permissions} options={permissionOptions} optionFilterProp="label" onChange={permissions => setRoles(roles.map((r, i) => i === index ? { ...r, permissions } : r))}/></Form.Item>
              <Checkbox checked={role.term} onChange={e => setRoles(roles.map((r, i) => i === index ? { ...r, term: e.target.checked, assignments: [] } : r))}>岗位要求任期</Checkbox>
              {renderAssignments(role, index)}<Button danger onClick={() => setRoles(roles.filter((_, i) => i !== index))}>移除此新岗位</Button>
            </div>)}
            <Button style={{ marginTop: 12 }} onClick={() => setRoles([...roles, { name: '', term: false, permissions: [], assignments: [] }])}>添加动态岗位</Button>
            <Form.Item label="初始治理阈值"><InputNumber aria-label="初始治理阈值" min={2} precision={0} value={threshold} onChange={value => setThreshold(value ?? undefined)}/></Form.Item>
          </>}
        </>}
      </>}
    </Modal>{chainSignModal}
  </>;
}

export function InstitutionConfigurationPanel({ auth, cidNumber, canWrite, onSubmitted }: {
  auth: AdminAuth; cidNumber: string; canWrite: boolean; onSubmitted: () => void;
}) {
  const [snapshot, setSnapshot] = useState<GovernanceState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    let cancelled = false; setSnapshot(null); setError(null); setOpen(false);
    getGovernanceState(auth, cidNumber).then(value => { if (!cancelled) setSnapshot(value); })
      .catch(failure => { if (!cancelled) setError(failure instanceof Error ? failure.message : String(failure)); });
    return () => { cancelled = true; };
  }, [auth.accessToken, auth.accountId, auth.institutionCidNumber, cidNumber, revision]);
  return <>
    <InstitutionFundsPanel auth={auth} cidNumber={cidNumber} canWrite={canWrite} layout="governance"
      initialConfiguration={{
        disabled: !canWrite || !snapshot?.registrationRoles?.length || snapshot.governanceThreshold !== null,
        loading: !snapshot && !error,
        onClick: () => setOpen(true),
      }}>
      {error && <Alert type="error" message="岗位链状态读取失败" description={error} action={<Button onClick={() => setRevision(r => r + 1)}>重试</Button>}/>}
    </InstitutionFundsPanel>
    {open && <InstitutionConfigurationModal key={`${auth.accessToken}|${auth.personCid}|${auth.walletEpoch}|${auth.accountId}|${auth.institutionCidNumber}|${auth.roleCode}|${cidNumber}`} auth={auth} cidNumber={cidNumber} open
      onClose={() => setOpen(false)} onSubmitted={() => { setRevision(r => r + 1); onSubmitted(); }}/>}
  </>;
}

// 提供机构登记共用表单，处理名称、属主及法定代表人输入。 / Provide the shared form for institutional registration, and process the input of the name, owner and legal representative.


// 机构新增弹窗共享表单(私权/公权/教育三入口共用)。 / Institutions add pop-up window sharing forms (private rights/public rights/education three entrances shared).
// 当前只保留待第 6 步复用的资料录入界面；提交按钮固定关闭，任何入口都不能生成 / At present, only the data entry interface to be reused in step 6 is reserved; the submit button is fixedly closed, and any entrance cannot be generated.
// 已删除的 PublicEntity/PrivateEntity call 5。新业务模块接入时必须同时提交岗位、权限、 / Deleted PublicEntity/PrivateEntity call 5. When accessing the new business module, you must submit the position, permission,
// 任职和投票规则，再重新开放提交。 / The appointment and voting rules will be reopened for submission.
//
// 主体属性统一联动(与后端号码生成器/subjects/unincorporated_org 同源): / Unified linkage of main attributes (same source as the back-end number generator/subjects/unincorporated_org):
//   G → 盈利属性锁死非盈利;公权入口建公权机构(ZF/LF/SF/JC)、教育入口建公立学校(JY),全称必填 / G → Profit attributes lock non-profit; public power entrance to build public power institutions (ZF/LF/SF/JC), education entrance to build public schools (JY), full name required
//   S → 私权类型规则锁定 T2/P1;教育私立学校全称必填 / S → Private rights type rules pinned T2/P1; Education private school full name required
//   F → 个体经营/无限合伙是独立非法人;分校等从属非法人必须选择所属法人, / F → Self-employed/unlimited partnership is an independent and unincorporated person; subordinate illegal persons such as branches must choose the legal person to which they belong,
//       搜索范围由后端按地域规则预过滤(分校→本市学校本部;公权→本市市级/本省省级/国家级) / The search scope is pre-filtered by the back-end according to geographical rules (branch school → school headquarters in the city; public power → municipal level/provincial provincial level/national level)


interface FormValues {
  representativeFamilyName: string;
  representativeGivenName: string;
  representativePersonCid: string;
  firstGovernanceMember?: string;
  secondGovernanceMember?: string;
  firstGovernanceFamilyName?: string;
  firstGovernanceGivenName?: string;
  secondGovernanceFamilyName?: string;
  secondGovernanceGivenName?: string;

  subjectProperty: string;
  p1: string;
  provinceName: string;
  cityName: string;
  townName?: string;
  institution: string;
  educationType?: EducationType;
  privateType?: PrivateType;
  partnershipKind?: PartnershipKind;
  /** 私权/教育机构/手动公权机构创建时必填全称。 / The full name is required when creating private rights/educational institutions/manual public rights institutions. */
  fullName?: string;
  /** 私权/教育机构/手动公权机构创建时必填简称。 / The abbreviation required when creating private rights/educational institutions/manual public rights institutions. */
  shortName?: string;
  fullNameZh?: string;
  shortNameZh?: string;
  fullNameEn?: string;
  shortNameEn?: string;
  /** 需挂靠的非法人必填;个体经营/无限合伙不接受所属法人。 / Non-legal persons who need to be relied on are required to fill in; self-employment/unlimited partnership do not accept affiliated legal persons. */
  parentCidNumber?: string;

}

const PERSON_ROWS = [
  { cid: 'representativePersonCid', family: 'representativeFamilyName', given: 'representativeGivenName', label: '法定代表人' },
  { cid: 'firstGovernanceMember', family: 'firstGovernanceFamilyName', given: 'firstGovernanceGivenName', label: '第一名初始治理人员' },
  { cid: 'secondGovernanceMember', family: 'secondGovernanceFamilyName', given: 'secondGovernanceGivenName', label: '第二名初始治理人员' },
] as const;
type PersonRow = typeof PERSON_ROWS[number];
type PersonCidField = PersonRow['cid'];
type PersonCheck = { loading?: boolean; person?: RegistrationPerson; error?: string };
type NameCheck = { name: string; status: 'checking' | 'available' | 'duplicate' | 'error'; message?: string };
const FULL_NAME_FIELDS: NameField[] = ['fullName', 'fullNameZh', 'fullNameEn'];

function SearchSuffix({ label, loading, onSearch }: { label: string; loading?: boolean; onSearch: () => void }) {
  return <Button type="text" size="small" htmlType="button" aria-label={label} title={label}
    icon={<SearchOutlined />} loading={loading} onClick={onSearch} />;
}

type CreateInstitution = (
  auth: AdminAuth,
  input: CreateInstitutionInput,
) => Promise<CreateInstitutionOutput>;

type SearchParentInstitutions = (
  auth: AdminAuth,
  q: string,
  opts: SearchParentsOptions,
) => Promise<ParentInstitutionRow[]>;

export interface CreateInstitutionFormProps {
  auth: AdminAuth;
  category: CreateFormCategory;
  privateType?: PrivateType;
  open: boolean;
  lockedProvinceName: string | null;
  lockedCityName: string | null;
  checkFullName: typeof checkFullName;
  createInstitution: CreateInstitution;
  searchParentInstitutions: SearchParentInstitutions;
  onCancel: () => void;
  onCreated: (result: CreateInstitutionOutput) => void;
}

export const CreateInstitutionForm: React.FC<CreateInstitutionFormProps> = ({
  auth,
  category,
  privateType,
  open,
  lockedProvinceName,
  lockedCityName,
  checkFullName,
  createInstitution,
  searchParentInstitutions,
  onCancel,
  onCreated,
}) => {
  const locks = locksForCategory(category);
  const [form] = Form.useForm<FormValues>();
  const { signChain, chainSignModal } = useChainSign('机构创建链交易签名');
  const [cities, setCities] = useState<CidCityItem[]>([]);
  const [towns, setTowns] = useState<CidTownItem[]>([]);
  const [citiesLoading, setCitiesLoading] = useState(false);
  const [townsLoading, setTownsLoading] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [nameChecks, setNameChecks] = useState<Partial<Record<NameField, NameCheck>>>({});
  const [personChecks, setPersonChecks] = useState<Partial<Record<PersonCidField, PersonCheck>>>({});
  const nameRequests = useRef<Partial<Record<NameField, AbortController>>>({});
  const personRequests = useRef<Partial<Record<PersonCidField, AbortController>>>({});

  const [currentSubjectProperty, setCurrentSubjectProperty] = useState<string>(
    locks.subjectPropertyChoices[0]?.value ?? '',
  );
  // 非法人(F)所属法人选择器状态:必须从搜索结果中选定真实父级 / Legal person (F) belongs to the legal person selector status: the real parent level must be selected from the search results
  const [selectedParent, setSelectedParent] = useState<ParentInstitutionRow | null>(null);
  const [parentOptions, setParentOptions] = useState<ParentInstitutionRow[]>([]);
  const [parentSearching, setParentSearching] = useState(false);

  const isPrivate = category === 'PRIVATE_INSTITUTION';
  const isGov = category === 'GOV_INSTITUTION';
  const isEducation = category === 'EDUCATION_FORM';
  const watchedPartnershipKind = Form.useWatch('partnershipKind', form) as PartnershipKind | undefined;
  const watchedEducationType = Form.useWatch('educationType', form) as EducationType | undefined;
  const watchedInstitution = Form.useWatch('institution', form) as string | undefined;
  const watchedProvinceName = Form.useWatch('provinceName', form) as string | undefined;
  const watchedCityName = Form.useWatch('cityName', form) as string | undefined;
  const privateRule = isPrivate && privateType
    ? privateRuleFor(privateType, watchedPartnershipKind)
    : null;
  const isF = currentSubjectProperty === 'F';
  const requiresParent = isF && !isPrivate;
  const isPublic = !isPrivate && (currentSubjectProperty === 'G' || (isF && selectedParent?.subjectProperty === 'G'));
  const showEducationType = isEducation && !isF;
  const requiresTown = isGov && currentSubjectProperty === 'G' && (watchedInstitution ?? '').startsWith('T');

  // 机构创建阶段直接写入全称和简称,字段只允许 full_name/short_name。 / The full name and abbreviation are directly written in the institution creation stage, and only full_name/short_name is allowed in the field.
  const collectNameInModal = isPrivate || isEducation || isGov;
  const nameLabel = isEducation ? '学校全称' : '机构全称';
  const shortNameLabel = isEducation ? '学校简称' : '机构简称';
  const nameFields = [
    { full: 'fullName', short: 'shortName', fullLabel: nameLabel, shortLabel: shortNameLabel, max: 30 },
    { full: 'fullNameZh', short: 'shortNameZh', fullLabel: '中文全称', shortLabel: '中文简称', max: 128 },
    { full: 'fullNameEn', short: 'shortNameEn', fullLabel: '英文全称', shortLabel: '英文简称', max: 128 },
  ] as const;
  const personRows = isF ? PERSON_ROWS.slice(0, 1) : PERSON_ROWS;

  const subjectPropertyChoices = privateRule
    ? [{
        value: privateRule.subjectProperty,
        label: SUBJECT_PROPERTY_LABEL[privateRule.subjectProperty] ?? privateRule.subjectProperty,
      }]
    : locks.subjectPropertyChoices;
  const instChoices = useMemo(() => {
    if (privateRule && privateType !== 'ASSOCIATION') {
      return [{ value: privateRule.institution, label: PRIVATE_TYPE_LABEL[privateRule.privateType] }];
    }
    // 教育入口的机构码按 subject_property×education_type 派生(大学 GUN/SUN vs 中小初学 GSCH/SFSC, / The institutional code of the education entrance is derived from subject_property×education_type (university GUN/SUN vs primary and secondary school GSCH/SFSC,
    // 分校 UNIN),保持可见的"机构"下拉与所选教育级别一致;提交时再以同一函数复算为准。 / Branch UNIN), keep the visible "institution" drop-down consistent with the selected education level; the same function calculation shall prevail when submitting.
    if (isEducation) {
      const code = computeEducationInstitutionCode(currentSubjectProperty, watchedEducationType);
      return [{ value: code, label: EDUCATION_INSTITUTION_CODE_LABEL[code] ?? code }];
    }
    return institutionChoicesFor(category, currentSubjectProperty);
  }, [category, currentSubjectProperty, privateRule, isEducation, watchedEducationType]);
  const visibleInstChoices = useMemo(() => {
    if (isGov && currentSubjectProperty === 'G' && lockedCityName === null) {
      const hasCityRegistry = instChoices.some((item) => item.value === 'CREG');
      return hasCityRegistry
        ? instChoices
        : [...instChoices, { value: 'CREG', label: '市注册局' }];
    }
    return instChoices.filter((item) => item.value !== 'CREG');
  }, [currentSubjectProperty, instChoices, isGov, lockedCityName]);
  const p1Locks = useMemo(() => {
    if (privateType === 'ASSOCIATION') {
      return {
        choices: [
          { value: '1', label: '盈利' },
          { value: '0', label: '非盈利' },
        ],
        value: undefined,
        locked: false,
      };
    }
    if (privateRule) {
      return {
        choices: [
          privateRule.p1 === '1'
            ? { value: '1', label: '盈利' }
            : { value: '0', label: '非盈利' },
        ],
        value: privateRule.p1,
        locked: true,
      };
    }
    return p1LocksForSubject(currentSubjectProperty, selectedParent);
  }, [currentSubjectProperty, selectedParent, privateRule, privateType]);

  const resetParentState = () => {
    setSelectedParent(null);
    setParentOptions([]);
  };

  useEffect(() => {
    if (!open) return;
    resetPersonChecks();
    const defaultPartnershipKind: PartnershipKind | undefined =
      privateType === 'PARTNERSHIP' ? 'GENERAL' : undefined;
    const defaultRule = privateType ? privateRuleFor(privateType, defaultPartnershipKind) : null;
    const defaultSubjectProperty = defaultRule?.subjectProperty ?? locks.subjectPropertyChoices[0]?.value ?? '';
    setCurrentSubjectProperty(defaultSubjectProperty);
    resetNameChecks();
    resetParentState();
    const defaultInstitution = defaultRule?.institution ?? institutionChoicesFor(category, defaultSubjectProperty)[0]?.value;
    const defaultEducationType = category === 'EDUCATION_FORM' && defaultSubjectProperty !== 'F'
      ? SCHOOL_EDUCATION_TYPE_OPTIONS[0]?.value as EducationType
      : undefined;
    const defaultCollectName = isPrivate || isEducation || isGov;
    form.setFieldsValue({
      subjectProperty: defaultSubjectProperty,
      p1: privateType === 'ASSOCIATION'
        ? undefined
        : defaultRule
          ? defaultRule.p1
          : p1LocksForSubject(defaultSubjectProperty, null).value,
      provinceName: lockedProvinceName ?? '',
      cityName: lockedCityName ?? '',
      townName: undefined,
      institution: defaultInstitution,
      educationType: defaultEducationType,
      privateType: privateType,
      partnershipKind: defaultPartnershipKind,
      fullName: defaultCollectName ? '' : undefined,
      shortName: defaultCollectName ? '' : undefined,
      fullNameZh: defaultCollectName ? '' : undefined,
      shortNameZh: defaultCollectName ? '' : undefined,
      fullNameEn: defaultCollectName ? '' : undefined,
      shortNameEn: defaultCollectName ? '' : undefined,

      parentCidNumber: undefined,
      representativePersonCid: '',
      firstGovernanceMember: '',
      secondGovernanceMember: '',
    });
    return () => {
      Object.values(nameRequests.current).forEach((request) => request.abort());
      Object.values(personRequests.current).forEach((request) => request.abort());
    };
  }, [open, category, privateType, lockedProvinceName, lockedCityName]);

  useEffect(() => {
    if (!open || !lockedProvinceName) return;
    let cancelled = false;
    setCitiesLoading(true);
    loadCachedCidCities(auth, lockedProvinceName)
      .then((rows) => {
        if (!cancelled) setCities(rows.filter((c) => c.cityCode !== '000'));
      })
      .catch((err) => {
        if (!cancelled) {
          setCities([]);
          notice.error(err, '');
        }
      })
      .finally(() => {
        if (!cancelled) setCitiesLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open, lockedProvinceName, auth.accessToken]);

  useEffect(() => {
    if (!open || !requiresTown) {
      setTowns([]);
      form.setFieldsValue({ townName: undefined });
      return;
    }
    const provinceName = (watchedProvinceName ?? '').trim();
    const cityName = (watchedCityName ?? '').trim();
    const cityCode = cities.find((c) => c.cityName === cityName)?.cityCode;
    if (!provinceName || !cityCode) {
      setTowns([]);
      form.setFieldsValue({ townName: undefined });
      return;
    }
    let cancelled = false;
    setTownsLoading(true);
    listCidTowns(auth, provinceName, cityCode)
      .then((rows) => {
        if (!cancelled) setTowns(rows);
      })
      .catch((err) => {
        if (!cancelled) {
          setTowns([]);
          notice.error(err, '');
        }
      })
      .finally(() => {
        if (!cancelled) setTownsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open, requiresTown, watchedProvinceName, watchedCityName, cities, auth.accessToken]);

  const onSubjectPropertyChange = (subjectProperty: string) => {
    setCurrentSubjectProperty(subjectProperty);
    resetPersonChecks();
    resetNameChecks();
    // 切主体属性必须重置所属法人与 p1(F 的 p1 是父级继承值,残留会提交旧值)。 / The main attribute must reset the legal person and p1 (P1 of F is the parent inheritance value, and the residue will submit the old value).
    resetParentState();
    const nextInstitution = institutionChoicesFor(category, subjectProperty)[0]?.value;
    const nextEducationType = isEducation && subjectProperty !== 'F'
      ? (form.getFieldValue('educationType') ?? SCHOOL_EDUCATION_TYPE_OPTIONS[0]?.value)
      : undefined;
    const collectName =
      isEducation || (isGov && subjectProperty === 'G');
    form.setFieldsValue({
      institution: nextInstitution,
      educationType: nextEducationType,
      p1: p1LocksForSubject(subjectProperty, null).value,
      parentCidNumber: undefined,
      townName: undefined,
      fullName: collectName ? (form.getFieldValue('fullName') ?? '') : undefined,
    });
  };

  // 教育级别变化(大学/中小初学)即重算机构码:G/S 在 GUN/SUN 与 GSCH/SFSC 间切换, / Education level change (university/first and secondary school) is to recalculate the institution code: G/S switches between GUN/SUN and GSCH/SFSC,
  // 保持可见的"机构"下拉值与提交派生一致(分校 F 不显示本字段)。 / Keep the visible "Institutional" drop-down value consistent with the submission derived (Branch F does not show this field).
  const onEducationTypeChange = (educationType: EducationType) => {
    resetPersonChecks();
    form.setFieldsValue({
      institution: computeEducationInstitutionCode(currentSubjectProperty, educationType),
    });
  };

  const onPartnershipKindChange = (kind: PartnershipKind) => {
    if (!privateType) return;
    const rule = privateRuleFor(privateType, kind);
    setCurrentSubjectProperty(rule.subjectProperty);
    resetNameChecks();
    resetPersonChecks();
    form.setFieldsValue({
      subjectProperty: rule.subjectProperty,
      p1: rule.p1,
      institution: rule.institution,
      partnershipKind: kind,
      parentCidNumber: undefined,
    });
    resetParentState();
  };

  // ── 所属法人搜索/选定(仅 F)──────────────────────────────── / ── Affiliated legal person search/selection (only F)──────────────────────────────

  const parentSearchOptions = (): SearchParentsOptions | null => {
    const provinceName = (form.getFieldValue('provinceName') ?? '').trim();
    const cityName = (form.getFieldValue('cityName') ?? '').trim();
    if (!provinceName || !cityName) {
      notice.warning('请先选择市,所属法人按落位省市过滤');
      return null;
    }
    return {
      fInstitution: (form.getFieldValue('institution') ?? '').trim(),
      provinceName:  provinceName,
      cityName:  cityName,
      // 公权入口只挂公法人;教育入口(分校)由后端按学校本部过滤。 / The entrance of public power is only a public legal person; the entrance of education (branch school) is filtered by the back end according to the school headquarters.
      parentProperty: isGov ? 'G' : undefined,
    };
  };

  const triggerParentSearch = async () => {
    const q = (form.getFieldValue('parentCidNumber') ?? '').trim();
    if (!q) {
      notice.warning('请先输入所属法人全称、简称或身份CID号关键字');
      return;
    }
    const opts = parentSearchOptions();
    if (!opts) return;
    setParentSearching(true);
    try {
      const rows = await searchParentInstitutions(auth, q, opts);
      setParentOptions(rows);
      if (rows.length === 0) {
        notice.info(isEducation ? '本市未找到可选的学校本部' : '未找到可选的所属法人');
      }
    } catch (err) {
      notice.error(err, '');
      setParentOptions([]);
    } finally {
      setParentSearching(false);
    }
  };

  const onParentSelect = (value: string) => {
    const row = parentOptions.find((r) => r.cidNumber === value);
    if (!row) return;
    setSelectedParent(row);
    resetPersonChecks();
    // 盈利属性附属于所属法人:选定父级即重算 p1(后端 unincorporated_org 同规则复核) / The profit attribute is attached to the legal person to which it belongs: select the parent level and recalculate p1 (back-end unincorporated_org and review with the same rules)
    form.setFieldsValue({ p1: inheritedP1(row.subjectProperty, row.p1) });
  };

  const onParentInputChange = (value: string) => {
    if (selectedParent && value !== selectedParent.cidNumber) {
      resetPersonChecks();
      setSelectedParent(null);
      form.setFieldsValue({ p1: undefined });
    }
  };

  const resetNameChecks = () => {
    Object.values(nameRequests.current).forEach((request) => request.abort());
    setNameChecks({});
  };

  const clearNameCheck = (field: NameField) => {
    nameRequests.current[field]?.abort();
    setNameChecks((checks) => ({ ...checks, [field]: undefined }));
  };

  const clearPerson = ({ cid, family, given }: PersonRow) => {
    personRequests.current[cid]?.abort();
    setPersonChecks((checks) => ({ ...checks, [cid]: undefined }));
    form.setFields([{ name: family, value: '', errors: [] }, { name: given, value: '', errors: [] }]);
  };

  const resetPersonChecks = () => {
    for (const row of PERSON_ROWS) clearPerson(row);
  };

  const onCheckFullName = async (field: NameField) => {
    const name = (form.getFieldValue(field) ?? '').trim();
    const label = nameFields.find((item) => item.full === field)?.fullLabel ?? '机构名称';
    const city = currentSubjectProperty === 'G' ? (form.getFieldValue('cityName') ?? '').trim() : undefined;
    if (!name || city === '') {
      notice.warning(!name ? `请先输入${label}` : '请先选择所在市');
      return;
    }
    clearNameCheck(field);
    const request = new AbortController();
    nameRequests.current[field] = request;
    setNameChecks((checks) => ({ ...checks, [field]: { name, status: 'checking' } }));
    try {
      const { exists } = await checkFullName(auth, name, currentSubjectProperty, city, field, request.signal);
      if (!request.signal.aborted) {
        setNameChecks((checks) => ({ ...checks, [field]: { name, status: exists ? 'duplicate' : 'available' } }));
      }
    } catch (error) {
      if (!request.signal.aborted) {
        setNameChecks((checks) => ({ ...checks, [field]: {
          name, status: 'error', message: error instanceof Error ? error.message : '名称查询失败',
        } }));
      }
    }
  };

  const onLookupPerson = async (row: PersonRow) => {
    const cidNumber = (form.getFieldValue(row.cid) ?? '').trim();
    const values = form.getFieldsValue();
    clearPerson(row);
    if (!cidNumber || !values.provinceName || !values.cityName || !values.institution
      || (requiresTown && !values.townName) || (requiresParent && !selectedParent)) {
      const error = !cidNumber ? '请先输入完整身份CID号' : '请先选齐机构类型与所在地，挂靠机构还需选择所属法人';
      setPersonChecks((checks) => ({ ...checks, [row.cid]: { error } }));
      return;
    }
    const request = new AbortController();
    personRequests.current[row.cid] = request;
    setPersonChecks((checks) => ({ ...checks, [row.cid]: { loading: true } }));
    try {
      const person = await lookupRegistrationPerson(auth, {
        cidNumber, institution: values.institution, provinceName: values.provinceName, cityName: values.cityName,
        townName: requiresTown ? values.townName : undefined, parentCidNumber: selectedParent?.cidNumber,
      }, request.signal);
      if (request.signal.aborted) return;
      if (person.cidNumber !== cidNumber || (isPublic && (!person.familyName || !person.givenName))) {
        throw new Error('查询结果与当前人员身份不符或姓名不完整');
      }
      form.setFields([
        { name: row.family, value: person.familyName ?? '', errors: [] },
        { name: row.given, value: person.givenName ?? '', errors: [] },
      ]);
      setPersonChecks((checks) => ({ ...checks, [row.cid]: { person } }));
    } catch (error) {
      if (!request.signal.aborted) {
        setPersonChecks((checks) => ({ ...checks, [row.cid]: {
          error: error instanceof Error ? error.message : '人员身份查询失败',
        } }));
      }
    }
  };

  // ── 提交 ───────────────────────────────────────────────── / ── Submit ──────────────────────────────────────────

  const onSubmit = async (values: FormValues) => {
    if (collectNameInModal && FULL_NAME_FIELDS.some((field) =>
      nameChecks[field]?.status !== 'available' || nameChecks[field]?.name !== (values[field] ?? '').trim()
    )) {
      notice.warning('请完成机构全称、中文全称和英文全称查重');
      return;
    }
    if (personRows.some((row) => personChecks[row.cid]?.person?.cidNumber !== (values[row.cid] ?? '').trim())) {
      notice.warning('请先搜索并核验所有任职人员的身份CID号');
      return;
    }
    if (requiresParent) {
      // 非法人必须从搜索结果中选定所属法人,手填未选定的不放行 / The legal person must select the legal person to which he belongs from the search results, and fill in the unselected ones by hand and will not be released.
      if (!selectedParent || selectedParent.cidNumber !== (values.parentCidNumber ?? '').trim()) {
        notice.warning('请从搜索结果中选择所属法人');
        return;
      }
    }
    // 教育入口的机构码不由下拉决定:按 subject_property×education_type 派生 / The institutional code of the education entrance is not determined by the drop-down: derived from subject_property×education_type
    //   本部 → GUN/SUN(大学)或 GSCH/SFSC(中小初学);分校(F)→ UNIN(挂学校本部)。 / HEADQUARTER → GUN/SUN (UNIVERSITIES) OR GSCH/SFSC (PRAMARY AND SECONDARY SCHOOLS); BRANCH SCHOOL (F) → UNIN (HUNG SCHOOL HEADQUARTERS).
    // 其余入口沿用表单 institution 值(私权由后端按 private_type 再覆盖)。 / The rest of the entrances follow the form institution value (private rights are re-overwritten by the back-end according to private_type).
    const institutionCode = isEducation
      ? computeEducationInstitutionCode(values.subjectProperty.trim(), values.educationType)
      : values.institution.trim();
    if (requiresTown && !(values.townName ?? '').trim()) {
      notice.warning('请选择镇');
      return;
    }
    setSubmitting(true);
    try {
      const result = await createInstitution(auth, {
        representativeFamilyName: values.representativeFamilyName.trim(),
        representativeGivenName: values.representativeGivenName.trim(),
        representativePersonCid: values.representativePersonCid.trim(),
        governanceMembers: ['F'].includes(values.subjectProperty)
          ? []
          : [values.firstGovernanceMember ?? '', values.secondGovernanceMember ?? ''],
        subjectProperty: values.subjectProperty.trim(),
        p1: values.p1?.trim(),
        provinceName: values.provinceName.trim(),
        cityName: values.cityName.trim(),
        townName: requiresTown ? (values.townName ?? '').trim() : undefined,
        institution: institutionCode,
        educationType: showEducationType ? values.educationType : undefined,
        fullName: collectNameInModal
          ? (values.fullName ?? '').trim()
          : undefined,
        shortName: collectNameInModal
          ? (values.shortName ?? '').trim()
          : undefined,
        fullNameZh: collectNameInModal ? (values.fullNameZh ?? '').trim() : undefined,
        shortNameZh: collectNameInModal ? (values.shortNameZh ?? '').trim() : undefined,
        fullNameEn: collectNameInModal ? (values.fullNameEn ?? '').trim() : undefined,
        shortNameEn: collectNameInModal ? (values.shortNameEn ?? '').trim() : undefined,
        parentCidNumber: requiresParent ? (values.parentCidNumber ?? '').trim() : undefined,
        privateType: isPrivate ? privateType : undefined,
        partnershipKind: isPrivate && privateType === 'PARTNERSHIP'
          ? values.partnershipKind
          : undefined,
      });
      const signed = await signChain(result.requestId, result.institutionCreateSignRequest);
      await submitChainSign(
        auth,
        result.requestId,
        signed.accountId,
        signed.signature,
      );
      if (isPrivate && privateType) {
        notice.success(`${PRIVATE_TYPE_LABEL[privateType]}已提交链上交易:${result.cidNumber}`);
      } else if (isEducation) {
        notice.success(`学校机构已提交链上交易:${result.cidNumber}`);
      } else if (collectNameInModal) {
        notice.success(`公权机构已提交链上交易:${result.cidNumber}`);
      } else {
        notice.success(`身份CID号 已提交链上交易:${result.cidNumber}`);
      }
      onCreated(result);
    } catch (err) {
      const raw = err instanceof Error ? err.message : '';
      const duplicate = raw === '机构全称已被使用' ? 'fullName'
        : raw === '中文全称已被使用' ? 'fullNameZh'
          : raw === '英文全称已被使用' ? 'fullNameEn' : undefined;
      if (duplicate) {
        setNameChecks((checks) => ({ ...checks, [duplicate]: { name: (values[duplicate] ?? '').trim(), status: 'duplicate' } }));
      }
      notice.error(err, '创建机构失败');
    } finally {
      setSubmitting(false);
    }
  };

  const subjectPropertyDisabled = isPrivate || subjectPropertyChoices.length === 1;
  const instDisabled = visibleInstChoices.length === 1;
  return (
    <>
    <Modal
      title={
        <div style={{ textAlign: 'center', width: '100%' }}>
          {isPrivate && privateType ? `新增${PRIVATE_TYPE_LABEL[privateType]}` : locks.modalTitle}
        </div>
      }
      open={open}
      onCancel={onCancel}
      footer={[
        <Button key="cancel" onClick={onCancel}>
          取消
        </Button>,
        <Button
          key="submit"
          type="primary"
          loading={submitting}
          onClick={() => form.submit()}
        >
          确认登记
        </Button>,
      ]}
      width={960}
      destroyOnClose
    >
      <Form form={form} layout="vertical" onFinish={onSubmit}>
        <Row gutter={16}>
          <Col xs={24} sm={8}>
            <Form.Item label="主体属性" name="subjectProperty" rules={[{ required: true }]}>
              <Select options={subjectPropertyChoices} disabled={subjectPropertyDisabled} onChange={onSubjectPropertyChange} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={8}>
            <Form.Item
              label="盈利属性"
              name="p1"
              rules={[
                {
                  required: true,
                  message: isF ? '盈利属性继承所属法人,请先选择所属法人' : '请选择盈利属性',
                },
              ]}
            >
              <Select
                options={p1Locks.choices}
                disabled={p1Locks.locked}
                placeholder={isF ? '由所属法人决定' : undefined}
              />
            </Form.Item>
          </Col>
          <Col xs={24} sm={8}>
            <Form.Item label="机构" name="institution" rules={[{ required: true }]}>
              <Select
                options={visibleInstChoices}
                disabled={instDisabled}
                onChange={() => {
                  form.setFieldsValue({ townName: undefined });
                  resetPersonChecks();
                }}
              />
            </Form.Item>
          </Col>
          <Col xs={24} sm={8}>
            <Form.Item label="所在省" name="provinceName" rules={[{ required: true }]}>
              <Input disabled />
            </Form.Item>
          </Col>
          <Col xs={24} sm={8}>
            <Form.Item label="所在市" name="cityName" rules={[{ required: true, message: '请选择所在市' }]}>
              <Select
                loading={citiesLoading}
                disabled={lockedCityName !== null}
                options={cities.map((c) => ({ label: c.cityName, value: c.cityName }))}
                placeholder="请选择市"
                onChange={() => {
                  // G 全称查重按市,所属法人搜索按落位省市;换市后两者都要重来。 / G The full name is checked by city, and the legal person searched by province and city; after changing the city, both should be done again.
                  form.setFieldsValue({ townName: undefined });
                  if (currentSubjectProperty === 'G') resetNameChecks();
                  resetPersonChecks();
                  if (isF && (selectedParent || parentOptions.length > 0)) {
                    resetParentState();
                    form.setFieldsValue({ parentCidNumber: undefined, p1: undefined });
                  }
                }}
              />
            </Form.Item>
          </Col>
          {requiresTown && (
            <Col xs={24} sm={8}>
              <Form.Item label="镇" name="townName" rules={[{ required: true, message: '请选择镇' }]}>
                <Select
                  loading={townsLoading}
                  options={towns.map((t) => ({ label: t.townName, value: t.townName }))}
                  placeholder="请选择镇"
                  onChange={resetPersonChecks}
                />
              </Form.Item>
            </Col>
          )}
          {isPrivate && privateType === 'PARTNERSHIP' && (
            <Col xs={24} sm={8}>
              <Form.Item label="合伙类型" name="partnershipKind" rules={[{ required: true }]}>
                <Select
                  options={[
                    { value: 'GENERAL', label: '无限合伙' },
                    { value: 'LIMITED', label: '有限合伙' },
                  ]}
                  onChange={onPartnershipKindChange}
                />
              </Form.Item>
            </Col>
          )}
          {showEducationType && (
            <Col xs={24} sm={8}>
              <Form.Item
                label="教育机构类型"
                name="educationType"
                rules={[{ required: true, message: '请选择教育机构类型' }]}
              >
                <Select
                  options={SCHOOL_EDUCATION_TYPE_OPTIONS}
                  onChange={onEducationTypeChange}
                />
              </Form.Item>
            </Col>
          )}
        </Row>
        {requiresParent && (
          <Row gutter={16}>
            <Col xs={24} sm={8}>
              <Form.Item
                label={isEducation ? '所属法人(学校本部)' : '所属法人'}
                name="parentCidNumber"
                rules={[{ required: true, message: '请选择所属法人' }]}
              >
                <AutoComplete
                  filterOption={false}
                  options={parentOptions.map((row) => ({
                    value: row.cidNumber,
                    label: `${row.fullName}(${SUBJECT_PROPERTY_LABEL[row.subjectProperty] ?? row.subjectProperty}) ${row.provinceName}/${row.cityName}`,
                  }))}
                  onSelect={onParentSelect}
                  onChange={onParentInputChange}
                >
                  <IdentityCidInput
                    placeholder="输入所属法人全称、简称或身份CID号后点击搜索"
                    suffix={<SearchSuffix label="搜索所属法人" loading={parentSearching} onSearch={triggerParentSearch} />}
                  />
                </AutoComplete>
              </Form.Item>
            </Col>
            <Col xs={12} sm={8}>
              <Form.Item label="所属法人名称"><Input readOnly value={selectedParent?.fullName ?? ''} /></Form.Item>
            </Col>
            <Col xs={12} sm={8}>
              <Form.Item label="所属法人所在地">
                <Input readOnly value={selectedParent ? [selectedParent.provinceName, selectedParent.cityName].filter(Boolean).join(' / ') : ''} />
              </Form.Item>
            </Col>
          </Row>
        )}
        {personRows.map((row) => {
          const check = personChecks[row.cid];
          return (
            <Row gutter={16} key={row.cid}>
              <Col xs={24} sm={8}>
                <Form.Item label={`${row.label}身份CID号`} name={row.cid}
                  rules={[{ required: true, whitespace: true }]}
                  validateStatus={check?.error ? 'error' : check?.person ? 'success' : undefined}
                  help={check?.error}>
                  <IdentityCidInput onChange={() => clearPerson(row)}
                    suffix={<SearchSuffix label={`查询${row.label}姓名`} loading={check?.loading} onSearch={() => onLookupPerson(row)} />} />
                </Form.Item>
              </Col>
              <Col xs={12} sm={8}>
                <Form.Item label={`${row.label}姓`} name={row.family}
                  rules={[{ required: !!check?.person, whitespace: true }]}>
                  <Input readOnly={isPublic || !check?.person || !!check.person.familyName} />
                </Form.Item>
              </Col>
              <Col xs={12} sm={8}>
                <Form.Item label={`${row.label}名`} name={row.given}
                  rules={[{ required: !!check?.person, whitespace: true }]}>
                  <Input readOnly={isPublic || !check?.person || !!check.person.givenName} />
                </Form.Item>
              </Col>
            </Row>
          );
        })}
        {collectNameInModal && nameFields.map(({ full, short, fullLabel, shortLabel, max }) => {
          const check = nameChecks[full];
          const message = check?.status === 'available' ? `${fullLabel}可用`
            : check?.status === 'duplicate' ? `${fullLabel}已被使用` : check?.message;
          const validation = { validator: async (_: unknown, value: string) => {
            if (new TextEncoder().encode(value?.trim() ?? '').length > 128) throw new Error('最多128字节');
          } };
          return (
            <Row gutter={16} key={full}>
              <Col xs={24} sm={12}>
                <Form.Item label={fullLabel} name={full}
                  rules={[{ required: true, whitespace: true, message: `请输入${fullLabel}` }, validation]}
                  validateStatus={check?.status === 'available' ? 'success'
                    : check?.status === 'duplicate' || check?.status === 'error' ? 'error' : undefined}
                  extra={message && <span aria-live="polite">{message}</span>}>
                  <Input maxLength={max} onChange={() => clearNameCheck(full)}
                    suffix={<SearchSuffix label={`检查${fullLabel}是否重名`}
                      loading={check?.status === 'checking'} onSearch={() => onCheckFullName(full)} />} />
                </Form.Item>
              </Col>
              <Col xs={24} sm={12}>
                <Form.Item label={shortLabel} name={short}
                  rules={[{ required: true, whitespace: true, message: `请输入${shortLabel}` }, validation]}>
                  <Input maxLength={max} />
                </Form.Item>
              </Col>
            </Row>
          );
        })}
      </Form>
    </Modal>
    {chainSignModal}
    </>
  );
};

// 调用公权目录、机构登记及法定代表人资料接口。 / Call the public authority directory, institutional registration and legal representative information interface.


// 公权机构前端 API。市公安局已折叠为普通公权机构,与自动公权目录同走 gov 模块。 / Front-end API of public authorities. The Municipal Public Security Bureau has been folded into an ordinary public authority and goes to the gov module with the automatic public authority catalog.
// 手动新增两能力:公权机构(G,ZF/LF/SF/JC,排除储备体系自动目录代码)+ 公权下属非法人(F,挂公法人); / Manually add two capabilities: public authority (G, ZF/LF/SF/JC, excluding the automatic catalog code of the reserve system) + non-legal persons under public authority (F, hanging public legal person);
// JY 教育机构归 education 模块。 / JY educational institutions belong to the education module.


export interface ListOfficialInstitutionQuery {
  provinceName?: string;
  cityName?: string;
  q?: string;
  /** 机构码精确过滤(单源,如市注册局=CREG);省略=不过滤。 / Accurate filtering of institutional code (single source, such as municipal registry = CREG); omission = no filtering. */
  institutionCode?: string;
  cursor?: string | null;
  pageSize?: number;
}

export async function listOfficialInstitutions(
  auth: AdminAuth,
  query?: ListOfficialInstitutionQuery,
): Promise<PageResult<InstitutionListRow>> {
  const params = new URLSearchParams();
  if (query?.provinceName) params.set('provinceName', query.provinceName);
  if (query?.cityName) params.set('cityName', query.cityName);
  if (query?.q && query.q.trim()) params.set('q', query.q.trim());
  if (query?.institutionCode && query.institutionCode.trim())
    params.set('institutionCode', query.institutionCode.trim());
  if (query?.cursor) params.set('cursor', query.cursor);
  if (query?.pageSize) params.set('pageSize', String(query.pageSize));
  const qs = params.toString();
  return adminRequest<PageResult<InstitutionListRow>>(
    qs ? `/api/institutions/gov?${qs}` : '/api/institutions/gov',
    auth,
  );
}


// 创建公权机构只返回最终链交易签名请求；管理员使用签名钱包签名由表单统一处理一次。 / The creation of a public authority agency only returns the final chain transaction signature request; the administrator uses the signature wallet to sign and is processed once by the form.
export async function createInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  const payload = buildInstitutionCreatePayload(input);
  return adminRequest<CreateInstitutionOutput>('/api/institutions/create', auth, {
    method: 'POST',
    headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
    body: JSON.stringify(payload),
  });
}

export async function uploadLegalRepresentativePhoto(
  auth: AdminAuth,
  file: File,
): Promise<LegalRepresentativePhoto> {
  const form = new FormData();
  form.append('file', file);
  return adminRequest<LegalRepresentativePhoto>(
    '/api/institutions/legal-representative/photo',
    auth,
    {
      method: 'POST', headers: await passkeySubmitHeaders(auth),
      body: form,
    },
  );
}

// 所属法人搜索(公权入口 parentProperty=G → 本市市级/本省省级/国家级公法人)。 / Search for affiliated legal persons (public authority entrance parentProperty=G → municipal/provincial/national public legal person).
// 后端按 onchina/platform/orgs.rs 规则预过滤,前端不再兜底过滤。 / The backend prefilters according to onchina/platform/orgs.rs; the frontend no longer applies fallback filtering.
export async function searchParentInstitutions(
  auth: AdminAuth,
  q: string,
  opts: SearchParentsOptions,
): Promise<ParentInstitutionRow[]> {
  const params = new URLSearchParams({ q });
  params.set('fInstitution', opts.fInstitution);
  params.set('provinceName', opts.provinceName);
  params.set('cityName', opts.cityName);
  if (opts.parentProperty) params.set('parentProperty', opts.parentProperty);
  return adminRequest<ParentInstitutionRow[]>(
    `/api/institutions/search-parents?${params.toString()}`,
    auth,
  );
}

export async function getInstitution(
  auth: AdminAuth,
  cidNumber: string,
): Promise<InstitutionDetail> {
  return adminRequest<InstitutionDetail>(
    `/api/institutions/${encodeURIComponent(cidNumber)}`,
    auth,
  );
}

/**
 * 联邦注册局机构详情(只读,绕过 scope)。 / Institutional details of the Federal Registry (read-only, bypass scope).
 * 联邦注册局是全国唯一机构(位于中枢省),其它联邦注册局管理员被普通 getInstitution 的 scope 拦截, / The Federal Registry is the only institution in the country (located in the central province). Other Federal Registry administrators are intercepted by the scope of ordinary getInstitution.
 * 故走专用只读接口。返回结构与 getInstitution 完全一致。 / Therefore, the dedicated read-only interface is used. The return structure is exactly the same as getInstitution.
 */
export async function getFederalRegistry(
  auth: AdminAuth,
): Promise<InstitutionDetail> {
  return adminRequest<InstitutionDetail>(
    '/api/institutions/federal-registry',
    auth,
  );
}

// 提供公法人及公权下属非法人机构的登记表单。 / Provide the registration form of public legal persons and non-incorporated institutions under public rights.


interface Props {
  auth: AdminAuth;
  open: boolean;
  lockedProvinceName: string | null;
  lockedCityName: string | null;
  onCancel: () => void;
  onCreated: (result: CreateInstitutionOutput) => void;
}

export const GovCreateModal: React.FC<Props> = (props) => (
  <CreateInstitutionForm
    {...props}
    category="GOV_INSTITUTION"
    checkFullName={checkFullName}
    createInstitution={createInstitution}
    searchParentInstitutions={searchParentInstitutions}
  />
);

// 调用私权机构查名、登记、列表及法定代表人照片接口。 / Call the interface of private authority to check the name, register, list and photo of the legal representative.


// 私权机构前端共用 API。六类私权机构必须在各自的 private_*_api.ts 中传入 routeSegment, / The front-end shared API of private rights institutions. Six types of private rights institutions must enter routeSegment in their respective private_*_api.ts,
// 本文件只负责封装共用 HTTP、查重、证件照、详情和参与主体共享接口。 / This document is only responsible for encapsulation and sharing HTTP, weighting, ID photos, details and participating subject sharing interfaces.


export type {
  CreateInstitutionInput,
  CreateInstitutionOutput,
  Institution,
  InstitutionCategory,
  InstitutionDetail,
  InstitutionListRow,
  LegalRepresentativePhoto,
  PageResult,
  ParentInstitutionRow,
  UpdateInstitutionInput,
} from '@gmb/onchina-platform/institutions/api';


// 创建私权机构只返回最终链交易签名请求；管理员使用签名钱包签名由表单统一处理一次。 / The creation of a private authority only returns the final chain transaction signature request; the administrator uses the signature wallet to sign and be processed by the form once.
export async function createPrivateInstitution(
  auth: AdminAuth,
  routeSegment: string,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  const payload = buildInstitutionCreatePayload(input);
  return adminRequest<CreateInstitutionOutput>(`/api/private/${routeSegment}`, auth, {
    method: 'POST',
    headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
    body: JSON.stringify(payload),
  });
}

export async function uploadPrivateLegalRepresentativePhoto(
  auth: AdminAuth,
  file: File,
): Promise<LegalRepresentativePhoto> {
  const form = new FormData();
  form.append('file', file);
  return adminRequest<LegalRepresentativePhoto>(
    '/api/institutions/legal-representative/photo',
    auth,
    {
      method: 'POST', headers: await passkeySubmitHeaders(auth),
      body: form,
    },
  );
}

export async function listPrivateInstitutions(
  auth: AdminAuth,
  routeSegment: string,
  query?: Omit<ListInstitutionsQuery, 'category'>,
): Promise<PageResult<InstitutionListRow>> {
  const params = new URLSearchParams();
  if (query?.privateType) params.set('privateType', query.privateType);
  if (query?.provinceName) params.set('provinceName', query.provinceName);
  if (query?.cityName) params.set('cityName', query.cityName);
  if (query?.q && query.q.trim()) params.set('q', query.q.trim());
  if (query?.cursor) params.set('cursor', query.cursor);
  if (query?.pageSize) params.set('pageSize', String(query.pageSize));
  return adminRequest<PageResult<InstitutionListRow>>(
    `/api/private/${routeSegment}?${params.toString()}`,
    auth,
  );
}

export async function getPrivateInstitution(
  auth: AdminAuth,
  cidNumber: string,
): Promise<InstitutionDetail> {
  return adminRequest<InstitutionDetail>(
    `/api/institutions/${encodeURIComponent(cidNumber)}`,
    auth,
  );
}

// 所属法人搜索。后端按 onchina/platform/orgs.rs 规则预过滤 / Search for affiliated legal persons. Back-end pre-filter according to the onchina/platform/orgs.rs rules
// (分校→本市学校本部;其它 F→私法人全国 ∪ 公法人按层级地域),前端不再兜底过滤。 / (branch campuses use school headquarters in the same city; other F subjects use private legal entities nationwide or public legal entities within the scope of their administrative level). The frontend no longer applies fallback filtering.
export async function searchPrivateParentInstitutions(
  auth: AdminAuth,
  q: string,
  opts: SearchParentsOptions,
): Promise<ParentInstitutionRow[]> {
  const params = new URLSearchParams({ q });
  params.set('fInstitution', opts.fInstitution);
  params.set('provinceName', opts.provinceName);
  params.set('cityName', opts.cityName);
  if (opts.parentProperty) params.set('parentProperty', opts.parentProperty);
  return adminRequest<ParentInstitutionRow[]>(
    `/api/institutions/search-parents?${params.toString()}`,
    auth,
  );
}

// 本地机构资料保存只消费一次Passkey，不创建冷签grant。 / Local institution data storage only consumes Passkey once, and does not create a cold signature grant.
export async function updateInstitution(
  auth: AdminAuth,
  cidNumber: string,
  input: UpdateInstitutionInput,
): Promise<Institution> {
  const headers = await passkeySubmitHeaders(auth, {
    'content-type': 'application/json',
  });
  return adminRequest<Institution>(
    `/api/institutions/${encodeURIComponent(cidNumber)}`,
    auth,
    {
      method: 'PATCH',
      headers,
      body: JSON.stringify(input),
    },
  );
}

// 查询并展示机构操作审计记录及结构化详情。 / Query and display the audit records and structured details of the agency's operation.


// 机构操作记录共享组件。公权、注册局、教育和私权机构详情页统一复用。 / Institutional operation record sharing component. The details pages of public rights, registration bureaus, education and private rights institutions are reused uniformly.


type AuditLogEntry = {
  seq: number;
  action: string;
  actorAccountId: string;
  targetCid?: string | null;
  /** 结构化事实字段(后端 append_audit_log 只存事实);旧文本行/异常值回退 string / Structured fact field (back-end append_audit_log only saves facts); old text line/abnormal value backstring */
  detail: Record<string, unknown> | string;
  createdAt: string;
};

// 审计日志操作类型中文映射(代码不上前端)。 / Audit log operation type Chinese mapping (the code is not on the front-end).
// 单一来源 = 后端 append_audit_log 各调用点的 action 字面量; / Single source = back-end append_audit_log action literal of each call point;
// 后端新增 action 必须同步补这里,未知值回退显示原标识兜底。 / Add every new backend action here at the same time; unknown values fall back to displaying the original identifier.
const AUDIT_ACTION_LABEL: Record<string, string> = {
  CITIZEN_CREATE: '注册局录入公民',
  CITIZEN_BIND: '历史公民绑定',
  PUBLIC_IDENTITY_SEARCH: '公开身份查询',
  APP_VOTERS_COUNT: 'App 选民人数查询',
  APP_VOTE_CREDENTIAL: 'App 投票凭证签发',
  INSTITUTION_CREATE: '创建机构',
  INSTITUTION_UPDATE: '编辑机构详情',
  INSTITUTION_ACCOUNT_CREATE: '新建账户',
  INSTITUTION_ACCOUNT_DELETE: '删除账户',
  INSTITUTION_DOCUMENT_UPLOAD: '上传资料',
  INSTITUTION_DOCUMENT_DOWNLOAD: '下载资料',
  INSTITUTION_DOCUMENT_DELETE: '删除资料',
};

const CATEGORY_LABEL: Record<string, string> = {
  GOV_INSTITUTION: '公权机构',
  PRIVATE_INSTITUTION: '私权机构',
  EDUCATION_FORM: '教育机构',
};

// 审计详情"事实字段"的人话翻译(代码不上前端)。 / Human translation of the "fact field" of the audit details (the code is not on the front-end).
// 后端 detail 只存结构化事实(键小写蛇形,值为系统原值),展示翻译全在这里。 / The back-end detail only stores structured facts (the key is lowercase and the value is the original value of the system), and the display translation is all here.
const AUDIT_DETAIL_KEY_LABEL: Record<string, string> = {
  city: '市',
  institution: '机构',
  fullName: '机构全称',
  oldFullName: '原机构全称',
  newFullName: '新机构全称',
  subjectProperty: '主体属性',
  category: '机构分类',
  privateType: '私权类型',
  partnershipKind: '合伙类型',
  parentCidNumber: '所属法人',
  oldParentCidNumber: '原所属法人',
  familyName: '姓',
  givenName: '名',
  representativeCid: '法定代表人身份CID号',
  accountName: '账户名称',
  docId: '资料ID',
  fileName: '文件名',
  docType: '资料类型',
  fileSize: '文件大小',
  found: '查询命中',
  requestId: '请求ID',
  actorIp: '来源IP',
  eligibleTotal: '选民总数',
  mode: '绑定方式',
  cidNumber: '身份CID号',
  proposalId: '提案ID',
  eligible: '有选举权',
  year: '年度',
  batch: '批次',
  result: '结果',
  message: '说明',
  status: '状态',
  reason: '原因',
  updates: '更新条数',
  releases: '解除绑定数',
  unmatchedBindings: '未匹配绑定数',
  unmatchedReleases: '未匹配解除数',
};

// 枚举值翻译:按键名选择值映射。机构代码(institution)改由后端单源标签在运行期解析(见 formatAuditDetailValue)。 / Enumeration value translation: key name selection value mapping. The institution code is resolved by the back-end single-source label during the runtime (see formatAuditDetailValue).
const AUDIT_DETAIL_VALUE_LABEL: Record<string, Record<string, string>> = {
  subjectProperty: SUBJECT_PROPERTY_LABEL,
  category: CATEGORY_LABEL,
  privateType: PRIVATE_TYPE_LABEL as Record<string, string>,
  partnershipKind: PARTNERSHIP_KIND_LABEL as Record<string, string>,
  status: {
    PENDING: '待安装',
    USED: '已使用',
    ACTIVE: '已启用',
    DISABLED: '已禁用',
    REVOKED: '已吊销',
  },
  mode: { create: '新增绑定', replace: '更换绑定' },
  result: { SUCCESS: '成功', FAILED: '失败' },
};

function formatAuditDetailValue(
  key: string,
  value: unknown,
  institutionLabels: InstitutionCodeLabelMap,
): string | null {
  if (value === null || value === undefined || value === '') return null;
  if (typeof value === 'boolean') return value ? '是' : '否';
  const text = String(value);
  if (key === 'institution') return institutionLabels[text] ?? text;
  return AUDIT_DETAIL_VALUE_LABEL[key]?.[text] ?? text;
}

/** 结构化事实 → 人话(「市：锦程市；机构：政府」);旧文本行原样兜底。 / Convert structured facts into readable text, such as City: Jincheng City; Institution: Government; fall back to legacy text lines unchanged. */
function formatAuditDetail(
  detail: AuditLogEntry['detail'],
  institutionLabels: InstitutionCodeLabelMap,
): string {
  if (typeof detail === 'string') return detail;
  if (!detail || typeof detail !== 'object') return '';
  const parts: string[] = [];
  for (const [key, value] of Object.entries(detail)) {
    const text = formatAuditDetailValue(key, value, institutionLabels);
    if (text === null) continue;
    parts.push(`${AUDIT_DETAIL_KEY_LABEL[key] ?? key}：${text}`);
  }
  return parts.join('；');
}

interface OperationRecordsProps {
  auth: AdminAuth;
  cidNumber: string;
}

export const OperationRecords: React.FC<OperationRecordsProps> = ({ auth, cidNumber }) => {
  const [rows, setRows] = useState<AuditLogEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [retry, setRetry] = useState(0);
  const institutionLabels = useInstitutionCodeLabels();

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    setRows([]);
    const params = new URLSearchParams({ targetCid: cidNumber, limit: '1000' });
    adminRequest<AuditLogEntry[]>(
      `/api/admin/audit-logs?${params.toString()}`,
      auth,
    )
      .then((next) => {
        if (!cancelled) setRows(next);
      })
      .catch((error) => {
        if (!cancelled) setError(normalizeNoticeText(error, '操作记录加载失败，请重试'));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [auth.accessToken, cidNumber, retry]);

  return (
    <Card type="inner" title={loading || error ? '操作记录' : `操作记录(${rows.length})`}>
      {error ? <Alert type="error" showIcon message={error}
        action={<Button onClick={() => setRetry(value => value + 1)}>重试</Button>} /> : <Table<AuditLogEntry>
        rowKey="seq"
        loading={loading}
        dataSource={rows}
        pagination={rows.length > 10 ? { pageSize: 10 } : false}
        columns={[
          {
            title: '操作',
            dataIndex: 'action',
            width: 160,
            render: (v: string) => AUDIT_ACTION_LABEL[v] || v,
          },
          {
            title: '操作者账户',
            dataIndex: 'actorAccountId',
            width: 240,
            // 账户给人看时优先转 CC58;完整显示不截断,允许换行。 / When the account is shown to people, the priority is transferred to CC58; the complete display is not truncated, and line breaks are allowed.
            render: (v: string) => (
              <Typography.Text style={{ fontSize: 12, fontFamily: 'monospace', wordBreak: 'break-all' }}>
                {tryEncodeCc58(v) || v}
              </Typography.Text>
            ),
          },
          {
            title: '详情',
            dataIndex: 'detail',
            ellipsis: true,
            render: (v: AuditLogEntry['detail']) => <IdentityCidText value={formatAuditDetail(v, institutionLabels)} systemText />,
          },
          {
            title: '时间',
            dataIndex: 'createdAt',
            width: 170,
            render: (v: string) => new Date(v).toLocaleString('zh-CN'),
          },
        ]}
      />}
    </Card>
  );
};

// 展示私权机构详情布局并提供基本资料编辑。 / Display the detailed layout of private institutions and provide basic information editing.


// 私权机构详情页布局 — 共享详情壳承载标题、左侧 tab 和右侧业务内容。 / Private organization details page layout - the shared detail shell carries the title, the left tab and the right business content.
//
// 机构信息共用两列线框表；只在需挂靠时编辑所属法人，法代资料归独立子页。
// 创建者角色中文映射(与列表页保持一致)。 / Chinese mapping of the creator role (consistent with the list page).
const CREATOR_INSTITUTION_LABEL: Record<string, string> = {
  FEDERAL_REGISTRY: '联邦注册局管理员',
  CITY_REGISTRY: '市注册局管理员',
};

interface PrivateDetailLayoutProps {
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

export const PrivateDetailLayout: React.FC<PrivateDetailLayoutProps> = ({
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
    searchPrivateParentInstitutions(auth, inst.parentCidNumber, {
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
      // 改挂与创建同源:后端按 onchina/platform/orgs.rs 地域规则预过滤候选父级 / Change and create the same source: back-end pre-filter candidate parent according to onchina/platform/orgs.rs geographical rules
      const rows = await searchPrivateParentInstitutions(auth, q, {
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
        <InstitutionAccountTabs auth={auth} cidNumber={inst.cidNumber}>
          <AccountList accounts={accounts} loading={loading} canDelete={false} />
        </InstitutionAccountTabs>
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

// 展示公权机构详情及其账户和资料入口。 / Display the details of public authorities and their accounts and information entrances.


// 机构详情页(调度器)。各类机构统一使用左侧导航详情布局; / Agency details page (scheduler). All kinds of institutions uniformly use the detailed layout of the left navigation;
// 私权机构仍由 PrivateDetailLayout 承接本模块独有编辑逻辑。 / Private rights institutions are still undertaken by PrivateDetailLayout's unique editing logic of this module.

interface GovDetailPageProps {
  auth: AdminAuth;
  cidNumber: string;
  canWrite: boolean;
  /** 不传则隐藏返回按钮(注册局机构直接进详情、或联邦注册局无上一级时)。 / If it is not transmitted, the return button is hidden (when the registry directly enters the details, or when the Federal Registry has no upper level). */
  onBack?: () => void;
  /** 返回按钮文案,默认「返回列表」。 / Return button copy, default "back to list". */
  backLabel?: string;
  /**
   * 详情数据加载覆盖。不传则走默认 getInstitution(auth, cidNumber)(带 scope 校验)。 / Detailed data loading overlay. If you don't pass, go to the default getInstitution(auth, cidNumber) (with scope verification).
   * 联邦注册局走 scope-bypass 的 getFederalRegistry,通过此 prop 注入。 / The Federal Registry goes to the scope-bypass getFederalRegistry and injects through this prop.
   */
  loadDetail?: () => Promise<InstitutionDetail>;
  /** 初始机构详情分区。 / The initial institutional details subdivision. */
  initialActiveKey?: string;
}

const SUBJECT_STATUS_LABEL: Record<string, string> = { ACTIVE: '正常', REVOKED: '已注销' };

export const GovDetailPage: React.FC<GovDetailPageProps> = ({ auth, cidNumber, canWrite, onBack, backLabel, loadDetail, initialActiveKey }) => {
  const detailCacheKey = institutionDetailCacheKey(auth, cidNumber);
  const [detail, setDetail] = useState<InstitutionDetail | null>(() =>
    readCachedInstitutionDetail(detailCacheKey),
  );
  const [loading, setLoading] = useState(false);


  const load = useCallback(() => {
    const cached = readCachedInstitutionDetail(detailCacheKey);
    if (cached) {
      setDetail(cached);
      setLoading(false);
    } else {
      setDetail(null);
      setLoading(true);
    }
    const fetchDetail = loadDetail ?? (() => getInstitution(auth, cidNumber));
    fetchDetail()
      .then((next) => {
        setDetail(next);
        writeCachedInstitutionDetail(detailCacheKey, next);
      })
      .catch(() => { /* 静默：后台刷新失败不弹窗 / Silent: No pop-up window when the background refresh fails */ })
      .finally(() => {
        if (!cached) setLoading(false);
      });
  }, [auth.accessToken, detailCacheKey, cidNumber, loadDetail]);

  useEffect(() => {
    load();
  }, [load]);

  const inst = detail?.institution;
  const accounts = detail?.accounts || [];
  const renderOfficialDetail = () => {
    if (!inst || !detail || inst.category === 'PRIVATE_INSTITUTION') return null;

    const institutionInfoSection = (
      <Card
        title={
          <span style={{ fontSize: 18, fontWeight: 600 }}>
            机构信息
          </span>
        }
      >
        <InstitutionInfoTable detail={detail} />
      </Card>
    );

    const accountListSection = (
      // 注册局详情页账户列表只读:能看不能增删,增删归机构自己的工作台。 / The account list on the details page of the registry is read-only: it can be seen and cannot be added or deleted. The addition and deletion belongs to the agency's own workbench.
      <Card type="inner" title={`账户列表(${accounts.length})`}>
        <InstitutionAccountTabs auth={auth} cidNumber={inst.cidNumber}>
          <AccountList accounts={accounts} loading={loading} canDelete={false} />
        </InstitutionAccountTabs>
      </Card>
    );

    return (
      <>
        <InstitutionDetailNavLayout
          backAction={onBack ? { label: backLabel ?? '返回列表', onClick: onBack } : undefined}
          title={inst.fullName ?? inst.shortName ?? '(未设置全称)'}
          subtitle={<IdentityCidText value={`身份CID号：${inst.cidNumber}`} />}
          status={
            <Tag color={inst.status === 'ACTIVE' ? 'green' : 'red'}>
              {SUBJECT_STATUS_LABEL[inst.status] || inst.status}
            </Tag>
          }
          items={[
            { key: 'info', label: '机构信息', content: institutionInfoSection },
            ...(canWrite
              ? [{
                  key: 'governance',
                  label: '机构治理',
                  content: (
                    <InstitutionConfigurationPanel
                      auth={auth}
                      cidNumber={inst.cidNumber}
                      canWrite={canWrite}
                      onSubmitted={load}
                    />
                  ),
                }]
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
          initialActiveKey={initialActiveKey}
        />
      </>
    );
  };

  return (
    <div>
      {loading && !inst && <Typography.Text type="secondary">加载中...</Typography.Text>}

      {inst && detail && (
        <>
          {/* ── 私权机构:保留独立编辑逻辑,接入共享左侧导航布局。 ── / ── Private authority: retain independent editing logic and access the shared left navigation layout. ── */}
          {inst.category === 'PRIVATE_INSTITUTION' ? (
            <PrivateDetailLayout
              auth={auth}
              detail={detail}
              canWrite={canWrite}
              loading={loading}
              onReload={load}
              onBack={onBack}
              backLabel={backLabel}
            />
          ) : renderOfficialDetail()}
        </>
      )}
    </div>
  );
};

// 展示公权机构目录、行政范围及状态标签。 / Display the catalog, administrative scope and status labels of public authorities.


// 公权机构列表。确定性目录,进入页面直接显示。 / List of public authorities. Determinitive directory, directly displayed on the page.


const GovListTableSUBJECT_STATUS_LABEL: Record<string, string> = {
  ACTIVE: '正常',
  REVOKED: '已注销',
};

function areaText(row: InstitutionListRow) {
  return [row.provinceName, row.cityName, row.townName].filter(Boolean).join('/') || '-';
}

function nameText(row: InstitutionListRow) {
  return row.fullName || row.shortName || '';
}

function statusTag(status: string | null | undefined, labels: Record<string, string>) {
  if (!status) return <Tag>-</Tag>;
  const color = status === 'ACTIVE' ? 'green' : 'red';
  return <Tag color={color}>{labels[status] || status}</Tag>;
}

interface GovListTableProps {
  auth: AdminAuth;
  provinceName: string;
  cityName: string;
  onSelectInstitution?: (cidNumber: string, canManage: boolean) => void;
  refreshKey?: number;
  searchQuery?: string;
}

export const GovListTable: React.FC<GovListTableProps> = ({
  auth,
  provinceName,
  cityName,
  onSelectInstitution,
  refreshKey,
  searchQuery,
}) => {
  const [rows, setRows] = useState<InstitutionListRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [chainUnavailable, setChainUnavailable] = useState(false);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [cursorStack, setCursorStack] = useState<string[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);
  const institutionLabels = useInstitutionCodeLabels();

  useEffect(() => {
    setCursor(null);
    setCursorStack([]);
  }, [auth.accessToken, provinceName, cityName, searchQuery, refreshKey]);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    listOfficialInstitutions(auth, {
      provinceName, cityName: cityName || undefined,
      q: searchQuery?.trim() ?? '', cursor, pageSize: 50,
    }).then(data => {
      if (cancelled) return;
      setRows(data.items);
      setNextCursor(data.next_cursor ?? null);
      setChainUnavailable(data.chain_unavailable === true);
    }).catch(error => {
      if (cancelled) return;
      setRows([]);
      setNextCursor(null);
      notice.error(error, '机构列表读取失败');
    }).finally(() => {
      if (!cancelled) setLoading(false);
    });
    return () => { cancelled = true; };
  }, [auth, provinceName, cityName, searchQuery, refreshKey, cursor]);

  const columns = useMemo<ColumnsType<InstitutionListRow>>(() => {
    return [
      {
        title: '序号',
        width: 70,
        align: 'center',
        render: (_v, _row, index) =>
          cursorStack.length * 50 + index + 1,
      },
      { title: '身份CID号', dataIndex: 'cidNumber', width: 260, align: 'center', render: (value: string) => <IdentityCidText value={value} /> },
      {
        title: '机构全称',
        width: 180,
        align: 'center',
        render: (_v, row) => nameText(row) || <span style={{ color: '#999' }}>(未设置全称)</span>,
      },
      { title: '行政区', width: 180, align: 'center', render: (_v, row) => areaText(row) },
      {
        title: '机构类型',
        dataIndex: 'institutionCode',
        width: 130,
        align: 'center',
        render: (v: string) => institutionLabels[v] || v,
      },
      {
        title: '状态',
        dataIndex: 'status',
        width: 100,
        align: 'center',
        render: (v: string) => statusTag(v, GovListTableSUBJECT_STATUS_LABEL),
      },
      { title: '注册局', dataIndex: 'registrarName', width: 170, align: 'center', render: (name, row) =>
        <>{name ?? '未记录'}{row.hasLocalRecord === false && <div>本局无档案</div>}</> },
      { title: '账户数', dataIndex: 'accountCount', width: 90, align: 'center' },
    ];
  }, [cursorStack.length, institutionLabels]);

  const onNextPage = () => {
    if (!nextCursor) return;
    setCursorStack(stack => [...stack, nextCursor]);
    setCursor(nextCursor);
  };

  const onPrevPage = () => {
    const stack = cursorStack.slice(0, -1);
    setCursorStack(stack);
    setCursor(stack.at(-1) ?? null);
  };

  return (
    <div>
      {chainUnavailable && <Alert type="warning" showIcon message="全国链上目录暂不可用" />}
      <Table<InstitutionListRow>
        rowKey={(r) => r.cidNumber}
        loading={loading}
        dataSource={rows.filter(row => !isSubordinateRegistry(row.institutionCode))}
        pagination={false}
        onRow={(row) => ({
          onClick: row.hasLocalRecord === false ? undefined : () => onSelectInstitution?.(row.cidNumber, row.canManageRegistration === true),
          style: onSelectInstitution && row.hasLocalRecord !== false ? { cursor: 'pointer' } : undefined,
        })}
        columns={columns}
      />
      <Space style={{ marginTop: 12 }} wrap>
        <Button disabled={loading || cursorStack.length === 0} onClick={onPrevPage}>上一页</Button>
        <Button disabled={loading || !nextCursor} onClick={onNextPage}>下一页</Button>
      </Space>
    </div>
  );
};

// 直接展示本局机构列表和全国公开机构搜索。 / Display the local list and nationwide institution search.


interface GovViewProps {
  auth: AdminAuth;
  cidMeta: CidMetaResult | null;
  resetToken?: number;
}

/** 可复用的 Card title 布局:左(可选返回) + 中间绝对居中标题 / Reusable Card title layout: left (optional return) + absolute center title in the middle */
export const GovView: React.FC<GovViewProps> = ({ auth, resetToken = 0 }) => {
  const scope = useScope(auth);
  const [selectedCidNumber, setSelectedCidNumber] = useState<string | null>(null);
  const [canManage, setCanManage] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const [refreshKey, setRefreshKey] = useState(0);
  const [searchInput, setSearchInput] = useState('');
  const [committedSearch, setCommittedSearch] = useState('');

  useEffect(() => {
    // 顶层 tab 切换必须打断详情页状态,避免停留在旧详情。 / The top tab switch must interrupt the state of the details page to avoid staying in the old details.
    setSelectedCidNumber(null);
    setCreateOpen(false);
    setSearchInput('');
    setCommittedSearch('');
  }, [auth.accountId, resetToken]);

  const lockedProvinceName = scope.lockedProvinceName;
  const lockedCityName = scope.lockedCityName;

  // 机构详情页由公权详情页组件接管,列表页自身只维护返回状态。 / The institutional details page is taken over by the public power details page component, and the list page itself only maintains the return status.
  if (selectedCidNumber) {
    return (
      <GovDetailPage
        auth={auth}
        cidNumber={selectedCidNumber}
        canWrite={scope.canWrite && canManage}
        onBack={() => {
          setSelectedCidNumber(null);
          setRefreshKey((k) => k + 1);
        }}
      />
    );
  }

  const extra = (
    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, justifyContent: 'flex-end' }}>
      <Input.Search
        aria-label="查询机构"
        placeholder="请输入机构名称或身份CID号查询"
        value={searchInput}
        allowClear
        style={{ width: 315, maxWidth: '65vw' }}
        onChange={event => {
          setSearchInput(event.target.value);
          if (!event.target.value) setCommittedSearch('');
        }}
        onSearch={value => setCommittedSearch(value.trim())}
        enterButton={<SearchOutlined aria-label="搜索" />}
      />
      {scope.canWrite && <Button type="primary" onClick={() => setCreateOpen(true)}>新增机构</Button>}
    </div>
  );

  return (
    <>
      <Card
        title="公权机构列表"
        extra={extra}
        bordered={false}
        style={glassCardStyle}
        headStyle={glassCardHeadStyle}
      >
        <GovListTable
          auth={auth}
          provinceName={lockedProvinceName ?? ''}
          cityName={lockedCityName ?? ''}
          refreshKey={refreshKey}
          searchQuery={committedSearch}
          onSelectInstitution={(cid, manageable) => {
            setCanManage(manageable);
            setSelectedCidNumber(cid);
          }}
        />
      </Card>

      <GovCreateModal
        auth={auth}
        open={createOpen}
        lockedProvinceName={lockedProvinceName}
        lockedCityName={lockedCityName}
        onCancel={() => setCreateOpen(false)}
        onCreated={(result) => {
          setCreateOpen(false);
          setCanManage(true);
          setRefreshKey((k) => k + 1);
          // 创建成功跳详情:G 公权机构只读查看,F 非法人补名称/查看所属法人 / Create successful jump details: G Public authority institution read-only view, F Incorporated person supplement name/view affiliated legal person
          if (result?.cidNumber) setSelectedCidNumber(result.cidNumber);
        }}
      />
    </>
  );
};

// 调用教育机构查名、登记、照片上传和所属法人搜索接口。 / Call the search interface of educational institutions to check names, register, upload photos and belong to legal persons.


// 教育机构前端 API。JY 教育机构统一从这里调用后端: / Front-end API of educational institutions. JY educational institutions call the back-end from here:
// 市详情确定性市公民教育委员会直接列表展示,学校和 F+JY 非法人教育机构按精确搜索返回。 / The city's details are determined by the direct list of the Municipal Civic Education Committee, and schools and F+JY unincorporated educational institutions are returned by precise search.



// 创建教育机构只返回最终链交易签名请求；管理员使用签名钱包签名由表单统一处理一次。 / The creation of educational institutions only returns the final chain transaction signature request; the administrator uses the signature wallet signature to be processed by the form once.
export async function createEducationInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  const payload = buildInstitutionCreatePayload(input);
  return adminRequest<CreateInstitutionOutput>('/api/institutions/create', auth, {
    method: 'POST',
    headers: await passkeySubmitHeaders(auth, { 'content-type': 'application/json' }),
    body: JSON.stringify(payload),
  });
}

export async function uploadEducationLegalRepresentativePhoto(
  auth: AdminAuth,
  file: File,
): Promise<LegalRepresentativePhoto> {
  const form = new FormData();
  form.append('file', file);
  return adminRequest<LegalRepresentativePhoto>(
    '/api/institutions/legal-representative/photo',
    auth,
    {
      method: 'POST', headers: await passkeySubmitHeaders(auth),
      body: form,
    },
  );
}

// 所属法人搜索(分校模式 f_institution=JY → 只返回本市学校本部)。 / Affiliated legal person search (branch model f_institution=JY → only return to the school headquarters of the city).
// 后端按 onchina/platform/orgs.rs 规则预过滤,前端不再兜底过滤。 / The backend prefilters according to onchina/platform/orgs.rs; the frontend no longer applies fallback filtering.
export async function searchEducationParentInstitutions(
  auth: AdminAuth,
  q: string,
  opts: SearchParentsOptions,
): Promise<ParentInstitutionRow[]> {
  const params = new URLSearchParams({ q });
  params.set('fInstitution', opts.fInstitution);
  params.set('provinceName', opts.provinceName);
  params.set('cityName', opts.cityName);
  if (opts.parentProperty) params.set('parentProperty', opts.parentProperty);
  return adminRequest<ParentInstitutionRow[]>(
    `/api/institutions/search-parents?${params.toString()}`,
    auth,
  );
}

export async function listEducationInstitutions(
  auth: AdminAuth,
  query?: Omit<ListInstitutionsQuery, 'category'>,
): Promise<PageResult<InstitutionListRow>> {
  const params = new URLSearchParams();
  // EDUCATION_FORM 是列表过滤维度(后端 InstitutionListFilter),不是存储 category / EDUCATION_FORM is a list filtering dimension (back-end InstitutionListFilter), not a storage category
  params.set('category', 'EDUCATION_FORM');
  if (query?.provinceName) params.set('provinceName', query.provinceName);
  if (query?.cityName) params.set('cityName', query.cityName);
  if (query?.q && query.q.trim()) params.set('q', query.q.trim());
  if (query?.cursor) params.set('cursor', query.cursor);
  if (query?.pageSize) params.set('pageSize', String(query.pageSize));
  return adminRequest<PageResult<InstitutionListRow>>(
    `/api/institutions/list?${params.toString()}`,
    auth,
  );
}

// 按公立、私立及分校规则提供教育机构登记表单。 / The registration form for educational institutions is provided according to the rules of public, private and branch schools.


interface EducationCreateModalProps {
  auth: AdminAuth;
  open: boolean;
  lockedProvinceName: string | null;
  lockedCityName: string | null;
  onCancel: () => void;
  onCreated: (result: CreateInstitutionOutput) => void;
}

export const EducationCreateModal: React.FC<EducationCreateModalProps> = (props) => (
  <CreateInstitutionForm
    {...props}
    category="EDUCATION_FORM"
    checkFullName={checkFullName}
    createInstitution={createEducationInstitution}
    searchParentInstitutions={searchEducationParentInstitutions}
  />
);

// 展示教育机构列表并打开选中机构详情。 / Display the list of educational institutions and open the details of the selected institutions.


interface EducationListTableProps {
  auth: AdminAuth;
  provinceName: string;
  cityName: string;
  onSelectInstitution?: (cidNumber: string, canManage: boolean) => void;
  refreshKey?: number;
  searchQuery?: string;
}

export const EducationListTable: React.FC<EducationListTableProps> = ({
  auth,
  provinceName,
  cityName,
  onSelectInstitution,
  refreshKey,
  searchQuery,
}) => {
  const [rows, setRows] = useState<InstitutionListRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [chainUnavailable, setChainUnavailable] = useState(false);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [cursorStack, setCursorStack] = useState<string[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);

  useEffect(() => {
    setCursor(null);
    setCursorStack([]);
  }, [auth.accessToken, provinceName, cityName, searchQuery, refreshKey]);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    listEducationInstitutions(auth, {
      provinceName, cityName: cityName || undefined,
      q: searchQuery?.trim() ?? '', cursor, pageSize: 50,
    }).then(data => {
      if (cancelled) return;
      setRows(data.items);
      setNextCursor(data.next_cursor ?? null);
      setChainUnavailable(data.chain_unavailable === true);
    }).catch(error => {
      if (cancelled) return;
      setRows([]);
      setNextCursor(null);
      notice.error(error, '机构列表读取失败');
    }).finally(() => {
      if (!cancelled) setLoading(false);
    });
    return () => { cancelled = true; };
  }, [auth, provinceName, cityName, searchQuery, refreshKey, cursor]);

  const columns = useMemo<ColumnsType<InstitutionListRow>>(
    () => [
      {
        title: '序号',
        width: 70,
        align: 'center',
        render: (_v, _row, index) => cursorStack.length * 50 + index + 1,
      },
      { title: '身份CID号', dataIndex: 'cidNumber', width: 260, align: 'center', render: (value: string) => <IdentityCidText value={value} /> },
      {
        title: '机构全称',
        dataIndex: 'fullName',
        width: 180,
        align: 'center',
        render: (v: string | null) =>
          v ? v : <span style={{ color: '#999' }}>(未设置全称,待完善)</span>,
      },
      {
        title: '教育分类',
        key: 'education_type',
        width: 150,
        align: 'center',
        render: (_v, r) =>
          r.educationType
            ? EDUCATION_TYPE_LABEL[r.educationType] ?? r.educationType
            : '分校',
      },
      {
        title: '主体属性',
        key: 'subject_property',
        width: 140,
        align: 'center',
        render: (_v, r) => (
          <span>
            {SUBJECT_PROPERTY_LABEL[r.subjectProperty] ?? r.subjectProperty}
            <Typography.Text type="secondary" style={{ marginLeft: 6, fontSize: 12 }}>
              ({r.p1 === '1' ? '盈利' : '非盈利'})
            </Typography.Text>
          </span>
        ),
      },
      { title: '省/市', render: (_v, r) => `${r.provinceName}/${r.cityName}`, width: 160, align: 'center' },
      { title: '注册局', dataIndex: 'registrarName', width: 170, align: 'center', render: (name, row) =>
        <>{name ?? '未记录'}{row.hasLocalRecord === false && <div>本局无档案</div>}</> },
      { title: '账户数', dataIndex: 'accountCount', width: 90, align: 'center' },
    ],
    [cursorStack.length],
  );

  const onNextPage = () => {
    if (!nextCursor) return;
    setCursorStack(stack => [...stack, nextCursor]);
    setCursor(nextCursor);
  };

  const onPrevPage = () => {
    const stack = cursorStack.slice(0, -1);
    setCursorStack(stack);
    setCursor(stack.at(-1) ?? null);
  };

  return (
    <div>
      {chainUnavailable && <Alert type="warning" showIcon message="全国链上目录暂不可用" />}
      <Table<InstitutionListRow>
        rowKey={(r) => r.cidNumber}
        loading={loading}
        dataSource={rows}
        pagination={false}
        onRow={(row) => ({
          onClick: row.hasLocalRecord === false ? undefined : () => onSelectInstitution?.(row.cidNumber, row.canManageRegistration === true),
          style: onSelectInstitution && row.hasLocalRecord !== false ? { cursor: 'pointer' } : undefined,
        })}
        columns={columns}
      />
      <Space style={{ marginTop: 12 }} wrap>
        <Button disabled={loading || cursorStack.length === 0} onClick={onPrevPage}>
          上一页
        </Button>
        <Button disabled={loading || !nextCursor} onClick={onNextPage}>
          下一页
        </Button>
      </Space>
    </div>
  );
};

// 直接展示本局机构列表和全国公开机构搜索。 / Display the local list and nationwide institution search.


interface EducationViewProps {
  auth: AdminAuth;
  cidMeta: CidMetaResult | null;
}

/** 可复用的 Card title 布局:左(可选返回) + 中间绝对居中标题 / Reusable Card title layout: left (optional return) + absolute center title in the middle */
export const EducationView: React.FC<EducationViewProps> = ({ auth }) => {
  const scope = useScope(auth);
  const [selectedCidNumber, setSelectedCidNumber] = useState<string | null>(null);
  const [canManage, setCanManage] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const [refreshKey, setRefreshKey] = useState(0);
  const [searchInput, setSearchInput] = useState('');
  const [committedSearch, setCommittedSearch] = useState('');

  const lockedProvinceName = scope.lockedProvinceName;
  const lockedCityName = scope.lockedCityName;

  // 机构详情页由公权详情页组件按存储 category 调度,列表页自身只维护返回状态。 / The details page of the institution is scheduled by the public power details page component according to the storage category, and the list page itself only maintains the return status.
  if (selectedCidNumber) {
    return (
      <GovDetailPage
        auth={auth}
        cidNumber={selectedCidNumber}
        canWrite={scope.canWrite && canManage}
        onBack={() => {
          setSelectedCidNumber(null);
          setRefreshKey((k) => k + 1);
        }}
      />
    );
  }

  const extra = (
    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, justifyContent: 'flex-end' }}>
      <Input.Search
        aria-label="查询机构"
        placeholder="请输入机构名称或身份CID号查询"
        value={searchInput}
        allowClear
        style={{ width: 315, maxWidth: '65vw' }}
        onChange={event => {
          setSearchInput(event.target.value);
          if (!event.target.value) setCommittedSearch('');
        }}
        onSearch={value => setCommittedSearch(value.trim())}
        enterButton={<SearchOutlined aria-label="搜索" />}
      />
      {scope.canWrite && <Button type="primary" onClick={() => setCreateOpen(true)}>新增机构</Button>}
    </div>
  );

  return (
    <>
      <Card
        title="教育机构列表"
        extra={extra}
        bordered={false}
        style={glassCardStyle}
        headStyle={glassCardHeadStyle}
      >
        <EducationListTable
          auth={auth}
          provinceName={lockedProvinceName ?? ''}
          cityName={lockedCityName ?? ''}
          refreshKey={refreshKey}
          searchQuery={committedSearch}
          onSelectInstitution={(cid, manageable) => {
            setCanManage(manageable);
            setSelectedCidNumber(cid);
          }}
        />
      </Card>

      <EducationCreateModal
        auth={auth}
        open={createOpen}
        lockedProvinceName={lockedProvinceName}
        lockedCityName={lockedCityName}
        onCancel={() => setCreateOpen(false)}
        onCreated={(result) => {
          setCreateOpen(false);
          setCanManage(true);
          setRefreshKey((k) => k + 1);
          // 创建成功直接跳详情页,继续维护账户和资料库。 / After successful creation, jump directly to the details page and continue to maintain the account and database.
          if (result?.cidNumber) {
            setSelectedCidNumber(result.cidNumber);
          }
        }}
      />
    </>
  );
};

// 根据六类私权机构规则提供登记弹窗并复用共用表单。 / Provide registration pop-up windows and reuse shared forms according to the rules of six types of private rights institutions.


interface PrivateCreateModalProps {
  auth: AdminAuth;
  open: boolean;
  lockedProvinceName: string | null;
  lockedCityName: string | null;
  privateType: PrivateType;
  createInstitution: (auth: AdminAuth, input: CreateInstitutionInput) => Promise<CreateInstitutionOutput>;
  onCancel: () => void;
  onCreated: (result: CreateInstitutionOutput) => void;
}

export const PrivateCreateModal: React.FC<PrivateCreateModalProps> = (props) => (
  <CreateInstitutionForm
    {...props}
    category="PRIVATE_INSTITUTION"
    privateType={props.privateType}
    checkFullName={checkFullName}
    createInstitution={props.createInstitution}
    searchParentInstitutions={searchPrivateParentInstitutions}
  />
);

// 将私权机构详情参数交给所属详情布局。 / Give the detailed parameters of the private authority to the detailed layout to which it belongs.


interface PrivateDetailPageProps {
  auth: AdminAuth;
  cidNumber: string;
  canWrite: boolean;
  onBack: () => void;
}


export const PrivateDetailPage: React.FC<PrivateDetailPageProps> = ({ auth, cidNumber, canWrite, onBack }) => {
  const detailCacheKey = institutionDetailCacheKey(auth, cidNumber);
  const [detail, setDetail] = useState<InstitutionDetail | null>(() =>
    readCachedInstitutionDetail(detailCacheKey),
  );
  const [loading, setLoading] = useState(false);

  const load = useCallback(() => {
    const cached = readCachedInstitutionDetail(detailCacheKey);
    if (cached) {
      setDetail(cached);
      setLoading(false);
    } else {
      setDetail(null);
      setLoading(true);
    }
    getPrivateInstitution(auth, cidNumber)
      .then((next) => {
        setDetail(next);
        writeCachedInstitutionDetail(detailCacheKey, next);
      })
      .catch(() => {
        // 详情后台刷新失败时保留缓存,避免切页时闪断。 / Keep the cache when the background refresh fails to avoid flashing when the page is cut.
      })
      .finally(() => {
        if (!cached) setLoading(false);
      });
  }, [auth.accessToken, detailCacheKey, cidNumber]);

  useEffect(() => {
    load();
  }, [load]);

  const inst = detail?.institution;

  return (
    <div>
      {loading && !inst && <Typography.Text type="secondary">加载中...</Typography.Text>}

      {inst && detail && (
        <PrivateDetailLayout
          auth={auth}
          detail={detail}
          canWrite={canWrite}
          loading={loading}
          onReload={load}
          onBack={onBack}
        />
      )}

    </div>
  );
};

// 展示当前私权类型的机构列表及详情入口。 / Display the list of institutions of the current types of private rights and the detailed entrance.


interface PrivateListTableProps {
  auth: AdminAuth;
  provinceName: string;
  cityName: string;
  privateType: PrivateType;
  listInstitutions: (auth: AdminAuth, query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  }) => Promise<PageResult<InstitutionListRow>>;
  onSelectInstitution?: (cidNumber: string, canManage: boolean) => void;
  refreshKey?: number;
  searchQuery?: string;
}

export const PrivateListTable: React.FC<PrivateListTableProps> = ({
  auth,
   provinceName,
   cityName,
  privateType,
  listInstitutions,
  onSelectInstitution,
  refreshKey,
  searchQuery,
}) => {
  const [rows, setRows] = useState<InstitutionListRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [chainUnavailable, setChainUnavailable] = useState(false);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [cursorStack, setCursorStack] = useState<string[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);

  useEffect(() => {
    setCursor(null);
    setCursorStack([]);
  }, [auth.accessToken, provinceName, cityName, searchQuery, refreshKey]);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    listInstitutions(auth, {
      provinceName, cityName: cityName || undefined,
      privateType,
      q: searchQuery?.trim() ?? '', cursor, pageSize: 50,
    }).then(data => {
      if (cancelled) return;
      setRows(data.items);
      setNextCursor(data.next_cursor ?? null);
      setChainUnavailable(data.chain_unavailable === true);
    }).catch(error => {
      if (cancelled) return;
      setRows([]);
      setNextCursor(null);
      notice.error(error, '机构列表读取失败');
    }).finally(() => {
      if (!cancelled) setLoading(false);
    });
    return () => { cancelled = true; };
  }, [auth, provinceName, cityName, searchQuery, refreshKey, cursor, privateType, listInstitutions]);

  const columns = useMemo<ColumnsType<InstitutionListRow>>(
    () => [
      {
        title: '序号',
        width: 70,
        align: 'center',
        render: (_v, _row, index) => cursorStack.length * 50 + index + 1,
      },
      { title: '身份CID号', dataIndex: 'cidNumber', width: 260, align: 'center', render: (value: string) => <IdentityCidText value={value} /> },
      {
        title: '机构全称',
        dataIndex: 'fullName',
        width: 180,
        align: 'center',
        render: (v: string | null) =>
          v ? v : <span style={{ color: '#999' }}>(未设置全称,待完善)</span>,
      },
      { title: '省/市', render: (_v, r) => `${r.provinceName}/${r.cityName}`, width: 160, align: 'center' },
      {
        title: '私权类型',
        key: 'private_type',
        width: 120,
        align: 'center',
        render: (_v, r) => r.privateType ? PRIVATE_TYPE_LABEL[r.privateType] : '',
      },
      {
        title: '法人资格',
        key: 'legal_personality',
        width: 110,
        align: 'center',
        render: (_v, r) => (
          <Tag color={r.hasLegalPersonality ? 'green' : 'default'}>
            {r.hasLegalPersonality ? '有法人资格' : '无法人资格'}
          </Tag>
        ),
      },
      { title: '注册局', dataIndex: 'registrarName', width: 170, align: 'center', render: (name, row) =>
        <>{name ?? '未记录'}{row.hasLocalRecord === false && <div>本局无档案</div>}</> },
      { title: '账户数', dataIndex: 'accountCount', width: 90, align: 'center' },
    ],
    [cursorStack.length],
  );

  const onNextPage = () => {
    if (!nextCursor) return;
    setCursorStack(stack => [...stack, nextCursor]);
    setCursor(nextCursor);
  };

  const onPrevPage = () => {
    const stack = cursorStack.slice(0, -1);
    setCursorStack(stack);
    setCursor(stack.at(-1) ?? null);
  };

  return (
    <div>
      {chainUnavailable && <Alert type="warning" showIcon message="全国链上目录暂不可用" />}
      <Table<InstitutionListRow>
        rowKey={(r) => r.cidNumber}
        loading={loading}
        dataSource={rows}
        pagination={false}
        onRow={(row) => ({
          onClick: row.hasLocalRecord === false ? undefined : () => onSelectInstitution?.(row.cidNumber, row.canManageRegistration === true),
          style: onSelectInstitution && row.hasLocalRecord !== false ? { cursor: 'pointer' } : undefined,
        })}
        columns={columns}
      />
      <Space style={{ marginTop: 12 }} wrap>
        <Button disabled={loading || cursorStack.length === 0} onClick={onPrevPage}>
          上一页
        </Button>
        <Button disabled={loading || !nextCursor} onClick={onNextPage}>
          下一页
        </Button>
      </Space>
    </div>
  );
};

// 按具体私权机构类型组合列表、创建和详情界面。 / Combine the list, creation and detail interface according to the specific type of private rights institutions.


// 单一私权类型页面壳。六类业务页面只把自己的 API 和类型配置传进来, / Single private rights type page shell. Six types of business pages only pass in their own API and type configurations,
// 这里负责同一种页面结构:搜索、列表、新增、进入详情。 / It is responsible for the same page structure here: search, list, add, and enter details.


export interface PrivateTypePageProps {
  auth: AdminAuth;
  provinceName: string;
  cityName: string;
  canWrite: boolean;
  privateType: PrivateType;
  title: string;
  createInstitution: (
    auth: AdminAuth,
    input: CreateInstitutionInput,
  ) => Promise<CreateInstitutionOutput>;
  listInstitutions: (auth: AdminAuth, query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  }) => Promise<PageResult<InstitutionListRow>>;
  onSelectInstitution: (cidNumber: string, canManage: boolean) => void;
}

export const PrivateTypePage: React.FC<PrivateTypePageProps> = ({
  auth,
   provinceName,
   cityName,
  canWrite,
  privateType,
  title,
  createInstitution,
  listInstitutions,
  onSelectInstitution,
}) => {
  const [createOpen, setCreateOpen] = useState(false);
  const [refreshKey, setRefreshKey] = useState(0);
  const [searchInput, setSearchInput] = useState('');
  const [committedSearch, setCommittedSearch] = useState('');

  const onSubmitSearch = () => {
    setCommittedSearch(searchInput.trim());
  };

  return (
    <>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, marginBottom: 12 }}>
        <strong>{title}</strong>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
          <IdentityCidInput
            value={searchInput}
            placeholder="请输入机构名称或身份CID号查询"
            allowClear
            style={{ width: 360, maxWidth: '42vw' }}
            onChange={(e) => {
              const v = e.target.value;
              setSearchInput(v);
              if (!v) setCommittedSearch('');
            }}
            onPressEnter={onSubmitSearch}
            suffix={
              <Button type="text" aria-label="搜索" onClick={onSubmitSearch} icon={<SearchOutlined />} />
            }
          />
          {canWrite && (
            <Button type="primary" onClick={() => setCreateOpen(true)}>
              + 新增{PRIVATE_TYPE_LABEL[privateType]}
            </Button>
          )}
        </div>
      </div>

      <PrivateListTable
        auth={auth}
        provinceName={provinceName}
        cityName={cityName}
        privateType={privateType}
        listInstitutions={listInstitutions}
        refreshKey={refreshKey}
        searchQuery={committedSearch}
        onSelectInstitution={onSelectInstitution}
      />

      <PrivateCreateModal
        auth={auth}
        open={createOpen}
        lockedProvinceName={provinceName || null}
        lockedCityName={cityName || null}
        privateType={privateType}
        createInstitution={createInstitution}
        onCancel={() => setCreateOpen(false)}
        onCreated={(result) => {
          setCreateOpen(false);
          setRefreshKey((k) => k + 1);
          if (result?.cidNumber) onSelectInstitution(result.cidNumber, true);
        }}
      />
    </>
  );
};

// 定义个体经营表单字段和页面，调用所属登记与列表接口。 / Define the fields and pages of the self-employed form, and call the affiliation registration and list interface.


// 个体经营页面。只承接个体经营列表、新增和进入详情。 / Self-employed page. Only undertake the list of self-employed businesses, new additions and entry details.


export type SolePageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const SolePage: React.FC<SolePageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={SOLE_PRIVATE_TYPE}
    title={SOLE_TITLE}
    createInstitution={createSoleInstitution}
    listInstitutions={listSoleInstitutions}
  />
);

// 个体经营 API。调用 `/api/private/sole`,不得回退到旧聚合接口。 / Self-employed API. Call `/api/private/sole`, and do not go back to the old aggregation interface.


export function createSoleInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, SOLE_ROUTE_SEGMENT, input);
}

export function listSoleInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, SOLE_ROUTE_SEGMENT, query);
}

// 个体经营前端类型边界。固定 `F + GT`,无法人资格。 / Self-employed front-end type boundary. Fixed `F + GT`, not qualified.


export const SOLE_PRIVATE_TYPE: PrivateType = 'SOLE';
export const SOLE_ROUTE_SEGMENT = 'sole';
export const SOLE_TITLE = '个体经营';

export interface SoleProfileFields {
  responsibleRole: 'RESPONSIBLE_PERSON';
  hasLegalPersonality: false;
  identityCode: 'GT';
}

// 定义合伙企业表单字段和页面，调用所属登记与列表接口。 / Define the fields and pages of the partnership form, and call the affiliation registration and list interface.


// 合伙企业页面。只承接合伙企业列表、新增和进入详情。 / Partnership page. Only undertake the list, addition and entry details of the partnership.


export type PartnershipPageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const PartnershipPage: React.FC<PartnershipPageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={PARTNERSHIP_PRIVATE_TYPE}
    title={PARTNERSHIP_TITLE}
    createInstitution={createPartnershipInstitution}
    listInstitutions={listPartnershipInstitutions}
  />
);

// 合伙企业 API。调用 `/api/private/partnership`,不得回退到旧聚合接口。 / Partnership API. Call `/api/private/partnership`, and do not go back to the old aggregation interface.


export function createPartnershipInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, PARTNERSHIP_ROUTE_SEGMENT, input);
}

export function listPartnershipInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, PARTNERSHIP_ROUTE_SEGMENT, query);
}

// 合伙企业前端类型边界。无限合伙=`F+GP`,有限合伙=`S+LP`。 / The front-end type boundary of the partnership. Unlimited partnership = `F+GP`, limited partnership = `S+LP`.


export const PARTNERSHIP_PRIVATE_TYPE: PrivateType = 'PARTNERSHIP';
export const PARTNERSHIP_ROUTE_SEGMENT = 'partnership';
export const PARTNERSHIP_TITLE = '合伙企业';

export const PARTNERSHIP_KIND_OPTIONS: Array<{ value: PartnershipKind; label: string }> = [
  { value: 'GENERAL', label: '无限合伙' },
  { value: 'LIMITED', label: '有限合伙' },
];

export interface PartnershipProfileFields {
  partnershipKind: PartnershipKind;
  identityCode: 'GP' | 'LP';
  partnerRoles: Array<'GENERAL_PARTNER' | 'LIMITED_PARTNER'>;
}

// 定义股权公司表单字段和页面，调用所属登记与列表接口。 / Define the form fields and pages of the equity company, and call the affiliation registration and list interface.


// 股权公司页面。只承接股权公司列表、新增和进入详情。 / Equity company page. Only undertake the list of equity companies, new additions and entry details.


export type CompanyPageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const CompanyPage: React.FC<CompanyPageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={COMPANY_PRIVATE_TYPE}
    title={COMPANY_TITLE}
    createInstitution={createCompanyInstitution}
    listInstitutions={listCompanyInstitutions}
  />
);

// 股权公司 API。调用 `/api/private/company`,不得回退到旧聚合接口。 / Equity company API. Call `/api/private/company`, and do not go back to the old aggregation interface.


export function createCompanyInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, COMPANY_ROUTE_SEGMENT, input);
}

export function listCompanyInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, COMPANY_ROUTE_SEGMENT, query);
}

// 股权公司前端类型边界。固定 `S + GQ`,管理股东和出资关系。 / The boundary of the front-end type of the equity company. Fix `S + GQ` to manage shareholder and capital contribution relationship.


export const COMPANY_PRIVATE_TYPE: PrivateType = 'COMPANY';
export const COMPANY_ROUTE_SEGMENT = 'company';
export const COMPANY_TITLE = '股权公司';

export interface CompanyProfileFields {
  identityCode: 'GQ';
  shareholderRole: 'EQUITY_SHAREHOLDER';
  hasLegalPersonality: true;
}

// 定义股份公司表单字段和页面，调用所属登记与列表接口。 / Define the form fields and pages of the joint stock company, and call the affiliation registration and list interface.


// 股份公司页面。只承接股份公司列表、新增和进入详情。 / The page of the joint stock company. Only undertake the list of joint stock companies, new additions and entry details.


export type CorporationPageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const CorporationPage: React.FC<CorporationPageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={CORPORATION_PRIVATE_TYPE}
    title={CORPORATION_TITLE}
    createInstitution={createCorporationInstitution}
    listInstitutions={listCorporationInstitutions}
  />
);

// 股份公司 API。调用 `/api/private/corporation`,不得回退到旧聚合接口。 / Joint stock company API. Call `/api/private/corporation`, and do not go back to the old aggregation interface.


export function createCorporationInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, CORPORATION_ROUTE_SEGMENT, input);
}

export function listCorporationInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, CORPORATION_ROUTE_SEGMENT, query);
}

// 股份公司前端类型边界。固定 `S + GF`,管理股份和股东关系。 / The front-end type boundary of the joint stock company. Fix `S + GF` to manage shares and shareholder relations.


export const CORPORATION_PRIVATE_TYPE: PrivateType = 'CORPORATION';
export const CORPORATION_ROUTE_SEGMENT = 'corporation';
export const CORPORATION_TITLE = '股份公司';

export interface CorporationProfileFields {
  identityCode: 'GF';
  equityUnitLabel: '股份';
  shareholderRole: 'SHAREHOLDER';
  hasLegalPersonality: true;
}

// 定义公益组织表单字段和页面，调用所属登记与列表接口。 / Define the form fields and pages of public welfare organizations, and call the affiliated registration and list interface.


// 公益组织页面。只承接公益组织列表、新增和进入详情。 / The page of the public welfare organization. Only undertake the list of public welfare organizations, new additions and entry details.


export type WelfarePageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const WelfarePage: React.FC<WelfarePageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={WELFARE_PRIVATE_TYPE}
    title={WELFARE_TITLE}
    createInstitution={createWelfareInstitution}
    listInstitutions={listWelfareInstitutions}
  />
);

// 公益组织 API。调用 `/api/private/welfare`,不得回退到旧聚合接口。 / Public welfare organization API. Call `/api/private/welfare` and do not go back to the old aggregation interface.


export function createWelfareInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, WELFARE_ROUTE_SEGMENT, input);
}

export function listWelfareInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, WELFARE_ROUTE_SEGMENT, query);
}

// 公益组织前端类型边界。固定 `S + GY`,非营利法人。 / Front-end type boundaries of public welfare organizations. Fixed `S + GY`, a non-profit legal person.


export const WELFARE_PRIVATE_TYPE: PrivateType = 'WELFARE';
export const WELFARE_ROUTE_SEGMENT = 'welfare';
export const WELFARE_TITLE = '公益组织';

export interface WelfareProfileFields {
  identityCode: 'GY';
  p1: '0';
  purposeLabel: '公益目的';
  hasLegalPersonality: true;
}

// 定义注册协会表单字段和页面，调用所属登记与列表接口。 / Define the form fields and pages of the registration association, and call the affiliation registration and list interface.


// 注册协会页面。只承接注册协会列表、新增和进入详情。 / Register the association page. Only undertake the list of registration associations, new additions and entry details.


export type AssociationPageProps = Omit<
  PrivateTypePageProps,
  'privateType' | 'title' | 'createInstitution' | 'listInstitutions'
>;

export const AssociationPage: React.FC<AssociationPageProps> = (props) => (
  <PrivateTypePage
    {...props}
    privateType={ASSOCIATION_PRIVATE_TYPE}
    title={ASSOCIATION_TITLE}
    createInstitution={createAssociationInstitution}
    listInstitutions={listAssociationInstitutions}
  />
);

// 注册协会 API。调用 `/api/private/association`,不得回退到旧聚合接口。 / Registered Association API. Call `/api/private/association` and do not go back to the old aggregation interface.


export function createAssociationInstitution(
  auth: AdminAuth,
  input: CreateInstitutionInput,
): Promise<CreateInstitutionOutput> {
  return createPrivateInstitution(auth, ASSOCIATION_ROUTE_SEGMENT, input);
}

export function listAssociationInstitutions(
  auth: AdminAuth,
  query: {
    provinceName: string;
    cityName?: string;
    privateType: PrivateType;
    q: string;
    cursor?: string | null;
    pageSize?: number;
  },
): Promise<PageResult<InstitutionListRow>> {
  return listPrivateInstitutions(auth, ASSOCIATION_ROUTE_SEGMENT, query);
}

// 注册协会前端类型边界。机构码固定为 SFAS，盈利属性由每个实例显式选择。 / The front-end type boundary of the registration association. The institutional code is fixed as SFAS, and the profit attribute is explicitly selected by each instance.


export const ASSOCIATION_PRIVATE_TYPE: PrivateType = 'ASSOCIATION';
export const ASSOCIATION_ROUTE_SEGMENT = 'association';
export const ASSOCIATION_TITLE = '注册协会';

export interface AssociationProfileFields {
  identityCode: 'AS';
  p1: '0' | '1';
  memberRole: 'MEMBER';
  hasLegalPersonality: true;
}

// 直接展示当前私权机构类型并打开详情。 / Display the current private institution type and open its details.


interface PrivateShellProps {
  auth: AdminAuth;
  cidMeta: CidMetaResult | null;
  privateType: PrivateType;
}

export const PrivateShell: React.FC<PrivateShellProps> = ({ auth, privateType }) => {
  const scope = useScope(auth);
  const [selectedCidNumber, setSelectedCidNumber] = useState<string | null>(null);

  const [canManage, setCanManage] = useState(false);
  if (selectedCidNumber) {
    return (
      <PrivateDetailPage
        auth={auth}
        cidNumber={selectedCidNumber}
        canWrite={scope.canWrite && canManage}
        onBack={() => setSelectedCidNumber(null)}
      />
    );
  }

    const commonProps = {
      auth,
      provinceName: scope.lockedProvinceName ?? '',
      cityName: scope.lockedCityName ?? '',
      canWrite: scope.canWrite,
      onSelectInstitution: (cidNumber: string, manageable: boolean) => {
        setCanManage(manageable);
        setSelectedCidNumber(cidNumber);
      },
    };
    const body =
      privateType === 'SOLE' ? (
        <SolePage {...commonProps} />
      ) : privateType === 'PARTNERSHIP' ? (
        <PartnershipPage {...commonProps} />
      ) : privateType === 'COMPANY' ? (
        <CompanyPage {...commonProps} />
      ) : privateType === 'CORPORATION' ? (
        <CorporationPage {...commonProps} />
      ) : privateType === 'WELFARE' ? (
        <WelfarePage {...commonProps} />
      ) : (
        <AssociationPage {...commonProps} />
      );

  return (
    <Card bordered={false} style={glassCardStyle} headStyle={glassCardHeadStyle}>
      {body}
    </Card>
  );
};
