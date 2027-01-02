import { OperationModal, RoleSelect, roleOption, type RoleOption } from '@citizenchain/onstate-platform/controls/modalStack';
import { getGovernanceState } from '@citizenchain/onstate-platform/institutions/governance';
import React from 'react';
import { Tag, Alert, Button, Spin, Switch, Divider, Input, InputNumber, Space, Typography, message, Table, Select } from 'antd';
import { useEffect, useState, useMemo } from 'react';
import type { AdminAuth } from '@citizenchain/onstate-platform/authentication/types';
import { ApiError } from '@citizenchain/onstate-platform/http';
import { getLaw, proposeLegislation, listMyLaws, getProposalState, ProposalTallyPanel, getProposable } from './proposals';
import type { LawChapter, LawView, LawActionInput, LawArticle, LawClause, LawSection, ProposeLawInput, LegProposalState, ProposableCandidate } from './proposals';
import { submitChainSign, useChainSign } from '@citizenchain/onstate-platform/qr/useChainSign';
import type { ColumnsType } from 'antd/es/table';

// 呈现法律生效状态标签并导出共用层级和表决标签。 / Present the legal effective status label and export the common hierarchy and voting label.


import { DirectoryCard, DirectoryPager, DirectorySearch, directoryListStyle, useDirectoryCursor, useDirectorySize } from '@citizenchain/onstate-platform/controls/cardStyles';
import { tierLabel, voteTypeLabel } from './proposals';
import leftArrow from '../../../assets/icons/left.svg?url';

const backArrow = <img src={leftArrow} width={12} height={12} alt="" aria-hidden="true" />;


export { tierLabel, voteTypeLabel } from './proposals';

/** 法律状态 → 语义色 Tag(0 待生效 / 1 生效 / 2 废止)。 / Legal status → Semetic color Tag (0 to take effect / 1 to take effect / 2 to be abolished). */
export function statusTag(status: number): React.ReactNode {
  switch (status) {
    case 0:
      return <Tag color="gold">待生效</Tag>;
    case 1:
      return <Tag color="green">生效中</Tag>;
    case 2:
      return <Tag color="default">已废止</Tag>;
    default:
      return <Tag>—</Tag>;
  }
}

// 只读展示法律章节条款、版本和双语宪法正文。 / Provide a read-only display of law chapters, sections, articles, clauses, versions, and the bilingual constitution text.


interface Props {
  auth: AdminAuth;
  lawId: number;
  onBack: () => void;
}

/** 双语取值:开启英文且有英文则显示英文,否则中文。 / Bilingual value: English is turned on and English is displayed if there is English, otherwise it is Chinese. */
function text(
  zh: string,
  en: string | null | undefined,
  showEn: boolean,
): string {
  return showEn && en ? en : zh;
}

function heading(
  zh: string,
  en: string | null | undefined,
  showEn: boolean,
  fallback: string,
): string {
  const value = text(zh, en, showEn).trim();
  return value || fallback;
}

function formatTimestamp(ms: number): string {
  if (!ms) {
    return "立即生效";
  }
  return new Intl.DateTimeFormat("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(ms));
}

function versionName(law: LawView, version: number, showEn: boolean): string {
  if (version === law.version) {
    const label = text(
      law.versionTitle ?? "",
      law.versionTitleEn,
      showEn,
    ).trim();
    if (label) {
      return label;
    }
  }
  return `v${version}`;
}

function versionText(law: LawView, showEn: boolean): string {
  const tags = [
    `${showEn ? "Display" : "展示"} ${versionName(law, law.version, showEn)}`,
  ];
  if (law.effectiveVersion) {
    tags.push(
      `${showEn ? "Effective" : "生效"} ${versionName(law, law.effectiveVersion, showEn)}`,
    );
  }
  if (law.pendingVersion) {
    tags.push(
      `${showEn ? "Pending" : "待生效"} ${versionName(law, law.pendingVersion, showEn)}`,
    );
  }
  return tags.join(" · ");
}

function immutableTag(showEn: boolean) {
  return (
    <Tag
      color="error"
      style={{
        alignItems: "center",
        display: "inline-flex",
        fontSize: showEn ? 11 : 10,
        lineHeight: "16px",
        marginInlineEnd: 0,
        marginInlineStart: 8,
        paddingInline: 6,
        transform: "translateY(-1px)",
        verticalAlign: "middle",
      }}
    >
      {showEn ? "Immutable Clause" : "不可修改条款"}
    </Tag>
  );
}

/** 章>节>条>款 编辑体渲染。 / Chapter>section>Article>section Edit rendering. */
function renderChapter(
  chapter: LawChapter,
  showEn: boolean,
  immutableArticles: Set<number>,
) {
  return (
    <section key={chapter.number} style={{ marginBottom: 24 }}>
      <h2 style={{ fontSize: 18, fontWeight: 700, margin: "16px 0 8px" }}>
        {heading(
          chapter.title,
          chapter.titleEn,
          showEn,
          showEn ? `Chapter ${chapter.number}` : `第${chapter.number}章`,
        )}
      </h2>
      {chapter.sections.map((section) => (
        <div key={section.number} style={{ marginLeft: 12 }}>
          <h3 style={{ fontSize: 15, fontWeight: 600, margin: "10px 0 6px" }}>
            {heading(
              section.title,
              section.titleEn,
              showEn,
              showEn ? `Section ${section.number}` : `第${section.number}节`,
            )}
          </h3>
          {section.articles.map((article) => (
            <div key={article.number} style={{ marginBottom: 12 }}>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 8,
                  fontWeight: 600,
                }}
              >
                <span>
                  {heading(
                    article.title,
                    article.titleEn,
                    showEn,
                    showEn
                      ? `Article ${article.number}`
                      : `第${article.number}条`,
                  )}
                  {immutableArticles.has(article.number) &&
                    immutableTag(showEn)}
                </span>
              </div>
              {article.body && (
                <p style={{ margin: "4px 0", lineHeight: 1.7 }}>
                  {text(article.body, article.bodyEn, showEn)}
                </p>
              )}
              {article.clauses.map((clause) => (
                <p
                  key={clause.number}
                  style={{
                    marginLeft: 16,
                    lineHeight: 1.7,
                    color: "rgba(0,0,0,0.75)",
                  }}
                >
                  {text(clause.text, clause.textEn, showEn)}
                </p>
              ))}
            </div>
          ))}
        </div>
      ))}
    </section>
  );
}

/** 法律详情只读视图。 / Read-only view of legal details. */
export function LawDetailView({ auth, lawId, onBack }: Props) {
  const [law, setLaw] = useState<LawView | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [showEn, setShowEn] = useState(false);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    getLaw(auth, lawId)
      .then((data) => {
        if (!cancelled) {
          setLaw(data);
          setLoading(false);
        }
      })
      .catch((e: unknown) => {
        if (!cancelled) {
          setError(e instanceof Error ? e.message : "加载法律详情失败");
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [auth.accessToken, lawId]);

  if (loading) {
    return <Spin />;
  }
  if (error) {
    return (
      <div>
        <Button type="link" icon={backArrow} style={{ paddingLeft: 0 }} onClick={onBack}>
          返回法律列表
        </Button>
        <Alert type="error" message={error} showIcon />
      </div>
    );
  }
  if (!law) {
    return null;
  }

  const bilingual = !!law.titleEn;
  const immutableArticles = new Set(law.immutableArticleNumbers);

  return (
    <div>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
        }}
      >
        <Button type="link" icon={backArrow} style={{ paddingLeft: 0 }} onClick={onBack}>
          返回法律列表
        </Button>
        {bilingual && (
          <span style={{ fontSize: 13, color: "rgba(0,0,0,0.55)" }}>
            中文 <Switch size="small" checked={showEn} onChange={setShowEn} />{" "}
            English
          </span>
        )}
      </div>

      <header style={{ marginBottom: 16 }}>
        <h1 style={{ fontSize: 24, fontWeight: 700, margin: "4px 0" }}>
          {law.title}
        </h1>
        {law.titleEn && (
          <div style={{ color: "rgba(0,0,0,0.55)", fontSize: 14 }}>
            {law.titleEn}
          </div>
        )}
        <div
          style={{
            marginTop: 8,
            display: "flex",
            gap: 12,
            alignItems: "center",
            color: "rgba(0,0,0,0.65)",
          }}
        >
          <span>{tierLabel(law.tier)}</span>
          <span>{voteTypeLabel(law.voteType)}</span>
          {statusTag(law.status)}
          <span>{versionText(law, showEn)}</span>
          <span>生效时间 {formatTimestamp(law.effectiveAt)}</span>
        </div>
      </header>

      <article>
        {law.chapters.map((chapter) =>
          renderChapter(chapter, showEn, immutableArticles),
        )}
      </article>
    </div>
  );
}

// 编辑结构化法律案及元字段，并进入统一链签名准备流程。 / Edit structured legislative proposals and metadata, then enter the unified chain-signing preparation flow.


interface LawEditorModalProps {
  open: boolean;
  auth: AdminAuth;
  lawAction: LawActionInput;
  tier: number;
  voteType: number;
  onClose: () => void;
}

const ACTION_LABEL: Record<LawActionInput, string> = {
  enact: '立法',
  amend: '修法',
  repeal: '废法',
};

const emptyClause = (n: number): LawClause => ({ number: n, text: '', textEn: null });
const emptyArticle = (n: number): LawArticle => ({
  number: n,
  title: '',
  titleEn: null,
  body: '',
  bodyEn: null,
  clauses: [],
});
const emptySection = (n: number): LawSection => ({ number: n, title: '', titleEn: null, articles: [] });
const emptyChapter = (n: number): LawChapter => ({ number: n, title: '', titleEn: null, sections: [] });

const toLocalDateTimeValue = (ms: number): string => {
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) {
    return '';
  }
  const local = new Date(date.getTime() - date.getTimezoneOffset() * 60_000);
  return local.toISOString().slice(0, 16);
};

const fromLocalDateTimeValue = (value: string): number => {
  const ms = new Date(value).getTime();
  return Number.isFinite(ms) ? ms : 0;
};

const blockStyle = (indent: number): React.CSSProperties => ({
  marginLeft: indent,
  marginTop: 8,
  paddingLeft: 12,
  borderLeft: '2px solid #e5e7eb',
});

export function LawEditorModal({ open, auth, lawAction, tier, voteType, onClose }: LawEditorModalProps) {
  const [title, setTitle] = useState('');
  const [selectedRole, setSelectedRole] = useState('');
  const [roles, setRoles] = useState<RoleOption[]>();
  const [roleError, setRoleError] = useState(false);
  const proposerRoleCode = roles?.length === 1 ? roles[0].value
    : roles?.some(role => role.value === selectedRole) ? selectedRole : '';
  useEffect(() => {
    let live = true;
    setSelectedRole('');
    setRoles(undefined);
    setRoleError(false);
    if (open) void getGovernanceState(auth, auth.institutionCidNumber).then(state => {
      if (!live) return;
      const actionCode = { enact: 0, amend: 1, repeal: 2 }[lawAction];
      setRoles(state.cidNumber !== auth.institutionCidNumber ? [] : state.roles.filter(role =>
        role.active && auth.roleCodes.includes(role.roleCode)
        && role.assignments.some(row => row.effective && row.personCid === auth.personCid)
        && role.permissions.some(permission => permission.moduleTag === 'leg-yuan'
          && permission.actionCode === actionCode && permission.operation === 'PROPOSE'))
        .map(role => roleOption(role.roleCode, role.roleName)));
    }).catch(() => { if (live) { setRoles([]); setRoleError(true); } });
    return () => { live = false; };
  }, [auth, open, lawAction]);
  const [titleEn, setTitleEn] = useState('');
  const [effectiveAt, setEffectiveAt] = useState<number>(() => Date.now());
  const [lawId, setLawId] = useState<number | null>(null);
  const [chapters, setChapters] = useState<LawChapter[]>([]);
  const [submitting, setSubmitting] = useState(false);
  const { signChain, chainSignModal } = useChainSign('立法提案链交易签名');

  const needsLawId = lawAction === 'amend' || lawAction === 'repeal';
  const needsChapters = lawAction === 'enact' || lawAction === 'amend';

  /** 嵌套章节的不可变更新:克隆草稿 → 就地改 → 整体替换。 / Immorable update of nested chapters: clone draft → change in place → replace as a whole. */
  const mutate = (fn: (draft: LawChapter[]) => void) =>
    setChapters((prev) => {
      const draft = structuredClone(prev) as LawChapter[];
      fn(draft);
      return draft;
    });

  const buildInput = (): ProposeLawInput => ({
    lawAction,
    proposerRoleCode: proposerRoleCode.trim(),
    tier,
    voteType,
    title,
    titleEn: titleEn || null,
    chapters: needsChapters ? chapters : [],
    effectiveAt,
    lawId: needsLawId ? lawId : null,
  });

  const submit = async () => {
    if (!proposerRoleCode || submitting) return;
    setSubmitting(true);
    try {
      const prepared = await proposeLegislation(auth, buildInput());
      const signed = await signChain(prepared.requestId, prepared.signRequest);
      const submitted = await submitChainSign(
        auth,
        prepared.requestId,
        signed.accountId,
        signed.signature,
      );
      message.success(`立法提案交易已提交：${submitted.txHash}`);
      onClose();
    } catch (e: unknown) {
      message.error(e instanceof Error ? e.message : '发起提案失败');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <>
    <OperationModal
      open={open}
      title={`${ACTION_LABEL[lawAction]}(${voteTypeLabel(voteType)})`}
      onCancel={onClose}
      onOk={submit}
      okText="发起提案"
      confirmLoading={submitting}
      okButtonProps={{ disabled: !proposerRoleCode }}
      width={860}
      destroyOnHidden
    >
      <Space direction="vertical" style={{ width: '100%' }} size="small">
        {roleError ? <Alert type="error" message="无法读取立法发起岗位" /> : roles
          ? <RoleSelect label="发起岗位" options={roles} value={proposerRoleCode} onChange={setSelectedRole} disabled={submitting} />
          : <Spin size="small" />}
        <Input addonBefore="法律标题" value={title} onChange={(e) => setTitle(e.target.value)} />
        <Input
          addonBefore="英文标题"
          value={titleEn}
          onChange={(e) => setTitleEn(e.target.value)}
          placeholder="宪法必填;普通法可空"
        />
        {needsLawId && (
          <Space>
            <span>目标法律 ID:</span>
            <InputNumber min={0} value={lawId ?? undefined} onChange={(v) => setLawId(v ?? null)} />
          </Space>
        )}
        {needsChapters && (
          <Space>
            <span>生效时间:</span>
            <Input
              type="datetime-local"
              value={toLocalDateTimeValue(effectiveAt)}
              onChange={(e) => setEffectiveAt(fromLocalDateTimeValue(e.target.value))}
              style={{ width: 220 }}
            />
          </Space>
        )}
      </Space>

      {needsChapters && (
        <>
          <Divider orientation="left" style={{ margin: '12px 0' }}>
            正文(章 &gt; 节 &gt; 条 &gt; 款)
          </Divider>
          {chapters.map((chapter, ci) => (
            <div key={ci} style={blockStyle(0)}>
              <Space wrap style={{ width: '100%' }}>
                <Typography.Text strong>章序 {chapter.number}</Typography.Text>
                <Input
                  style={{ width: 200 }}
                  placeholder="章名"
                  value={chapter.title}
                  onChange={(e) => mutate((d) => { d[ci].title = e.target.value; })}
                />
                <Button size="small" onClick={() => mutate((d) => d[ci].sections.push(emptySection(d[ci].sections.length + 1)))}>
                  + 节
                </Button>
                <Button size="small" danger onClick={() => mutate((d) => { d.splice(ci, 1); })}>
                  删章
                </Button>
              </Space>

              {chapter.sections.map((section, si) => (
                <div key={si} style={blockStyle(12)}>
                  <Space wrap>
                    <Typography.Text>节序 {section.number}</Typography.Text>
                    <Input
                      style={{ width: 180 }}
                      placeholder="节名"
                      value={section.title}
                      onChange={(e) => mutate((d) => { d[ci].sections[si].title = e.target.value; })}
                    />
                    <Button size="small" onClick={() => mutate((d) => d[ci].sections[si].articles.push(emptyArticle(d[ci].sections[si].articles.length + 1)))}>
                      + 条
                    </Button>
                    <Button size="small" danger onClick={() => mutate((d) => { d[ci].sections.splice(si, 1); })}>
                      删节
                    </Button>
                  </Space>

                  {section.articles.map((article, ai) => (
                    <div key={ai} style={blockStyle(12)}>
                      <Space wrap>
                        <Typography.Text>条序 {article.number}</Typography.Text>
                        <Input
                          style={{ width: 160 }}
                          placeholder="条标题"
                          value={article.title}
                          onChange={(e) => mutate((d) => { d[ci].sections[si].articles[ai].title = e.target.value; })}
                        />
                        <Button size="small" onClick={() => mutate((d) => d[ci].sections[si].articles[ai].clauses.push(emptyClause(d[ci].sections[si].articles[ai].clauses.length + 1)))}>
                          + 款
                        </Button>
                        <Button size="small" danger onClick={() => mutate((d) => { d[ci].sections[si].articles.splice(ai, 1); })}>
                          删条
                        </Button>
                      </Space>
                      <Input.TextArea
                        style={{ marginTop: 4 }}
                        rows={2}
                        placeholder="条正文"
                        value={article.body}
                        onChange={(e) => mutate((d) => { d[ci].sections[si].articles[ai].body = e.target.value; })}
                      />
                      {article.clauses.map((clause, li) => (
                        <div key={li} style={blockStyle(12)}>
                          <Space style={{ width: '100%' }}>
                            <Typography.Text type="secondary">款序 {clause.number}</Typography.Text>
                            <Input
                              style={{ width: 360 }}
                              placeholder="款正文"
                              value={clause.text}
                              onChange={(e) => mutate((d) => { d[ci].sections[si].articles[ai].clauses[li].text = e.target.value; })}
                            />
                            <Button size="small" danger onClick={() => mutate((d) => { d[ci].sections[si].articles[ai].clauses.splice(li, 1); })}>
                              删
                            </Button>
                          </Space>
                        </div>
                      ))}
                    </div>
                  ))}
                </div>
              ))}
            </div>
          ))}
          <Button style={{ marginTop: 8 }} onClick={() => mutate((d) => d.push(emptyChapter(d.length + 1)))}>
            + 添加章
          </Button>
        </>
      )}
    </OperationModal>
      {chainSignModal}
    </>
  );
}

// 查询当前机构范围的法律列表并打开只读详情。 / Query the list of laws within the scope of the current institution and open the read-only details.


interface LawListTableProps {
  auth: AdminAuth;
  onOpen: (lawId: number) => void;
}

function versionLabel(row: LawView): string {
  const currentName = row.versionTitle?.trim() || `v${row.version}`;
  const nameOf = (version: number) =>
    version === row.version ? currentName : `v${version}`;
  const parts = [currentName];
  if (row.effectiveVersion) {
    parts.push(`生效 ${nameOf(row.effectiveVersion)}`);
  }
  if (row.pendingVersion) {
    parts.push(`待生效 ${nameOf(row.pendingVersion)}`);
  }
  return parts.join(" / ");
}

/** 本级法律列表表格。 / The list of laws at this level. */
export function LawListTable({ auth, onOpen }: LawListTableProps) {
  const [rows, setRows] = useState<LawView[]>([]);
  const [search, setSearch] = useState('');
  const [keyword, setKeyword] = useState('');
  const { frame, size } = useDirectorySize();
  const pager = useDirectoryCursor<number>(JSON.stringify([auth.accessToken, keyword, size]));
  const offset = pager.cursor ?? 0;
  const matching = rows.filter(row => row.title.toLowerCase().includes(keyword.toLowerCase()));
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    listMyLaws(auth)
      .then((data) => {
        if (!cancelled) {
          setRows(data);
          setLoading(false);
        }
      })
      .catch((e: unknown) => {
        if (!cancelled) {
          setError(e instanceof Error ? e.message : "加载法律列表失败");
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [
    auth.accessToken,
    auth.institutionCode,
    auth.scopeProvinceName,
    auth.scopeCityName,
  ]);

  const columns = useMemo<ColumnsType<LawView>>(
    () => [
      {
        title: "法律名称",
        dataIndex: "title",
        key: "title",
        render: (title: string) => (
          <span style={{ fontWeight: 600 }}>{title}</span>
        ),
      },
      { title: "层级", key: "tier", render: (_, row) => tierLabel(row.tier) },
      {
        title: "表决类型",
        key: "voteType",
        render: (_, row) => voteTypeLabel(row.voteType),
      },
      {
        title: "状态",
        key: "status",
        render: (_, row) => statusTag(row.status),
      },
      { title: "版本", key: "version", render: (_, row) => versionLabel(row) },
    ],
    [],
  );

  if (error) {
    return <DirectoryCard title="本级法律"><Alert type="error" message={error} showIcon /></DirectoryCard>;
  }

  return (
    <DirectoryCard title="本级法律" actions={<DirectorySearch label="查询本级法律" placeholder="请输入法律名称查询"
      value={search} onChange={setSearch} onSearch={value => { setKeyword(value); pager.first(); }} />}>
    <div ref={frame} style={directoryListStyle}>
    <Table<LawView> className="onstate-directory-table" tableLayout="fixed"
      rowKey={(row) => row.lawId}
      loading={loading}
      dataSource={matching.slice(offset, offset + size)}
      columns={columns}
      pagination={false}
      onRow={(row) => ({
        onClick: () => onOpen(row.lawId),
        style: { cursor: "pointer" },
      })}
      locale={{ emptyText: "本级暂无法律" }}
    />
    <DirectoryPager page={pager.page} first={pager.first} previous={pager.previous} busy={loading}
      next={offset + size < matching.length ? () => pager.next(offset + size) : undefined} />
    </div>
    </DirectoryCard>
  );
}

// 按提案编号读取并展示链上阶段、代表机构和计票进度。 / Read and display the on-chain stage, representative agency and vote counting progress according to the proposal number.


interface ProposalProgressViewProps {
  auth: AdminAuth;
}

export function ProposalProgressView({ auth }: ProposalProgressViewProps) {
  const [proposalId, setProposalId] = useState<string | null>(null);
  const [queriedId, setQueriedId] = useState<string | null>(null);
  const [state, setState] = useState<LegProposalState | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const query = async () => {
    if (proposalId === null) {
      return;
    }
    setLoading(true);
    setError(null);
    setState(null);
    setQueriedId(null);
    try {
      const result = await getProposalState(auth, proposalId);
      setState(result);
      setQueriedId(proposalId);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : '查询提案进度失败');
    } finally {
      setLoading(false);
    }
  };

  // 机构表决和公告详情继续核对。暂时失败时暂停展示，恢复后继续刷新。
  const shouldRefresh = state != null && (state.announcementEnd != null
    || ([10, 12, 13, 15].includes(state.stage) && (state.status === 0 || state.status === 1)));
  useEffect(() => {
    if (queriedId === null || !shouldRefresh) return;
    let active = true;
    let pending = false;
    const timer = setInterval(async () => {
      if (pending) return;
      pending = true;
      try {
        const result = await getProposalState(auth, queriedId);
        if (active) {
          setState(result);
          setError(null);
        }
      } catch (e) {
        if (!active) return;
        if (e instanceof ApiError && [401, 403, 404, 410].includes(e.status)) {
          setState(null);
          setQueriedId(null);
        }
        setError(e instanceof Error ? e.message : '查询提案进度失败');
      } finally {
        pending = false;
      }
    }, 5000);
    return () => { active = false; clearInterval(timer); };
  }, [auth, queriedId, shouldRefresh]);

  return (
    <div>
      <Space wrap>
        <span>提案 ID:</span>
        <InputNumber<string>
          stringMode
          min="0"
          value={proposalId ?? undefined}
          onChange={(v) => setProposalId(v ?? null)}
        />
        <Button onClick={query} loading={loading} disabled={proposalId === null}>
          查询进度
        </Button>
      </Space>

      {error && <Alert style={{ marginTop: 12 }} type="error" message={error} showIcon />}
      {loading && (
        <div style={{ marginTop: 12 }}>
          <Spin />
        </div>
      )}

      {state && !error && (
        <div style={{ marginTop: 16 }}>
          <ProposalTallyPanel state={state} />
        </div>
      )}
    </div>
  );
}

// 按后端候选呈现可发起法律动作和表决类型，打开对应编辑器。 / According to the back-end candidate to present the types of legal actions and voting that can be initiated, and open the corresponding editor.


interface ProposeMenuProps {
  auth: AdminAuth;
}

interface EditorTarget {
  lawAction: LawActionInput;
  tier: number;
  voteType: number;
}

export function ProposeMenu({ auth }: ProposeMenuProps) {
  const [candidates, setCandidates] = useState<ProposableCandidate[]>([]);
  const [voteType, setVoteType] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [editor, setEditor] = useState<EditorTarget | null>(null);

  useEffect(() => {
    let cancelled = false;
    getProposable(auth)
      .then((data) => {
        if (cancelled) return;
        setCandidates(data);
        const law = data.find((c) => c.category === 'law');
        if (law && law.voteTypes.length > 0) {
          setVoteType(law.voteTypes[0]);
        }
      })
      .catch((e: unknown) => {
        if (!cancelled) {
          setError(e instanceof Error ? e.message : '加载发起候选失败');
        }
      });
    return () => {
      cancelled = true;
    };
  }, [auth.accessToken, auth.institutionCode]);

  const lawCandidate = candidates.find((c) => c.category === 'law');

  if (error) {
    return <Alert type="error" message={error} showIcon />;
  }
  if (!lawCandidate) {
    return <div style={{ color: 'rgba(0,0,0,0.45)' }}>本机构无可发起的法律案类型。</div>;
  }

  const openEditor = (lawAction: LawActionInput) => {
    if (voteType === null) {
      return;
    }
    setEditor({ lawAction, tier: lawCandidate.tier, voteType });
  };

  return (
    <div>
      <Space wrap>
        <span>表决类型:</span>
        <Select
          style={{ width: 160 }}
          value={voteType ?? undefined}
          onChange={setVoteType}
          options={lawCandidate.voteTypes.map((vt) => ({ value: vt, label: voteTypeLabel(vt) }))}
        />
        <Button type="primary" disabled={voteType === null} onClick={() => openEditor('enact')}>
          发起立法
        </Button>
        <Button disabled={voteType === null} onClick={() => openEditor('amend')}>
          发起修法
        </Button>
        <Button danger disabled={voteType === null} onClick={() => openEditor('repeal')}>
          发起废法
        </Button>
      </Space>
      {editor && (
        <LawEditorModal
          open
          auth={auth}
          lawAction={editor.lawAction}
          tier={editor.tier}
          voteType={editor.voteType}
          onClose={() => setEditor(null)}
        />
      )}
    </div>
  );
}
