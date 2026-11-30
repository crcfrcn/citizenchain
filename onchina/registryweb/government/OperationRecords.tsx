// 查询并展示机构操作审计记录及结构化详情。 / Query and display the audit records and structured details of the agency's operation.

import { IdentityCidText } from '@gmb/onchina-platform/codes/identityCid';
// 机构操作记录共享组件。公权、注册局、教育和私权机构详情页统一复用。 / Institutional operation record sharing component. The details pages of public rights, registration bureaus, education and private rights institutions are reused uniformly.

import React, { useEffect, useState } from 'react';
import { Alert, Button, Card, Table, Typography } from 'antd';
import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import {
  PARTNERSHIP_KIND_LABEL,
  PRIVATE_TYPE_LABEL,
  SUBJECT_PROPERTY_LABEL,
} from '@gmb/onchina-platform/institutions/labels';
import {
  useInstitutionCodeLabels,
  type InstitutionCodeLabelMap,
} from '@gmb/onchina-platform/institutions/institutionLabels';
import { adminRequest } from '@gmb/onchina-platform/http';
import { tryEncodeCc58 } from '@gmb/onchina-platform/codes/cc58';
import { normalizeNoticeText } from '@gmb/onchina-platform/controls/notice';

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
  cidFullName: '机构全称',
  oldCidFullName: '原机构全称',
  newCidFullName: '新机构全称',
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

interface Props {
  auth: AdminAuth;
  cidNumber: string;
}

export const OperationRecords: React.FC<Props> = ({ auth, cidNumber }) => {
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
