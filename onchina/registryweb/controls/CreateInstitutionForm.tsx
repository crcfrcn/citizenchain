// 提供机构登记共用表单，处理名称、属主及法定代表人输入。 / Provide the shared form for institutional registration, and process the input of the name, owner and legal representative.

import { IdentityCidInput } from '@gmb/onchina-platform/controls/IdentityCidInput';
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

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { AutoComplete, Button, Col, Form, Input, Modal, Row, Select } from 'antd';
import { SearchOutlined } from '@ant-design/icons';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { listCidTowns, type CidCityItem, type CidTownItem } from '@gmb/onchina-platform/codes/api';
import { loadCachedCidCities } from '@gmb/onchina-platform/codes/cache';
import type {
  CreateInstitutionInput,
  CreateInstitutionOutput,
  EducationType,
  ParentInstitutionRow,
  PartnershipKind,
  PrivateType,
  SearchParentsOptions,
} from '@gmb/onchina-platform/institutions/api';
import {
  computeEducationInstitutionCode,
  EDUCATION_INSTITUTION_CODE_LABEL,
  inheritedP1,
  institutionChoicesFor,
  locksForCategory,
  p1LocksForSubject,
  privateRuleFor,
  PRIVATE_TYPE_LABEL,
  SCHOOL_EDUCATION_TYPE_OPTIONS,
  SUBJECT_PROPERTY_LABEL,
  type CreateFormCategory,
} from '@gmb/onchina-platform/institutions/labels';
import { notice } from '@gmb/onchina-platform/controls/notice';
import { submitChainSign, useChainSign } from '@gmb/onchina-platform/qr/useChainSign';
import { lookupRegistrationPerson, type checkFullName, type NameField, type RegistrationPerson } from './institutionRegistrationApi';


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
