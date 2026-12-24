import React from 'react';
import { Button, Card, Input, message, Modal, Space, unstableSetRender } from 'antd';
import { PlusOutlined, SearchOutlined } from '@ant-design/icons';
import { createElement, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { IdentityCidText } from './codes';
type ArgsProps = Parameters<typeof message.open>[0];
import type { ModalFuncProps, ThemeConfig } from 'antd';
import { ApiError, AuthExpiredError } from './http';

// 捕获组件渲染异常并呈现可恢复的错误界面。 / Capture component rendering anomalies and present a recoverable error interface.


type Props = {
  children: React.ReactNode;
};

type State = {
  hasError: boolean;
  message: string;
};

export default class ErrorBoundary extends React.Component<Props, State> {
  constructor(props: Props) {
    super(props);
    this.state = { hasError: false, message: '' };
  }

  static getDerivedStateFromError(error: unknown): State {
    const message = error instanceof Error ? error.message : 'Unknown error';
    return { hasError: true, message };
  }

  componentDidCatch(error: unknown) {
    // 尽量减少输出，避免泄露敏感的运行时细节。 / Keep output minimal to avoid leaking sensitive runtime details.
    console.error('UI render failure', error);
  }

  render() {
    if (this.state.hasError) {
      return (
        <div style={{ padding: 24, fontFamily: 'sans-serif' }}>
          <h2>页面渲染失败</h2>
          <p>请刷新页面并重新登录。</p>
          <p style={{ color: '#666' }}>{this.state.message}</p>
        </div>
      );
    }
    return this.props.children;
  }
}

// 统一管理端卡片布局和样式参数。 / Unified management of card layout and style parameters.


/** 业务卡片统一毛玻璃风格,放在独立模块避免业务视图反向 import App.tsx 形成循环依赖。 / The business card is unified in the fur glass style and placed in an independent module to avoid the reverse import App.tsx of the business view to form a circular dependency. */
export const glassCardStyle: React.CSSProperties = {
  background: 'rgba(255,255,255,0.92)',
  backdropFilter: 'blur(16px)',
  borderRadius: 16,
  boxShadow: '0 4px 24px rgba(0,0,0,0.06)',
  border: '1px solid rgba(255,255,255,0.6)'
};

/** Card title 左侧 teal 竖条 + 加粗,供各业务一级目录复用。 / Card title left teal vertical bar + bold, for the reuse of the first-level catalog of each business. */
export const glassCardHeadStyle: React.CSSProperties = {
  borderBottom: '1px solid #e5e7eb',
  borderLeft: '3px solid #0d9488',
  paddingLeft: 20,
  fontWeight: 600
};

export const directoryActionStyle: React.CSSProperties = {
  display: 'flex', flexWrap: 'wrap', gap: 8, justifyContent: 'flex-end',
  alignItems: 'center', minWidth: 0,
};

export const WORKSPACE_INSET = 24;
const ROW_HEIGHT = 40;
const LAST_PAGE = 10;

export const emptyCollectionStyles = `
  .ant-table-tbody > .ant-table-placeholder,
  .ant-table:has(> .ant-table-container > :is(.ant-table-body, .ant-table-content) > table > .ant-table-tbody > .ant-table-placeholder),
  .ant-list-empty-text {
    display: none;
  }
  .ant-list.ant-list-empty {
    border-color: transparent;
    background: transparent;
  }
  :is(.ant-table-wrapper, .ant-list) > .ant-spin-nested-loading > .ant-spin-blur {
    min-height: 40px;
  }
`;

export function renderEmptyCollection(component?: string) {
  return component === 'Table' || component === 'List' ? <></> : null;
}

export const directoryStyles = `
  .onstate-citizenpay-tabs,
  .onstate-citizenpay-tabs > .ant-tabs-content-holder,
  .onstate-citizenpay-tabs > .ant-tabs-content-holder > .ant-tabs-content,
  .onstate-citizenpay-tabs > .ant-tabs-content-holder > .ant-tabs-content > .ant-tabs-tabpane-active {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .onstate-directory-table,
  .onstate-list-surface {
    flex: 1 0 auto;
    min-width: 0;
  }
  :is(.onstate-directory-table, .onstate-list-surface).ant-table-wrapper,
  :is(.onstate-directory-table, .onstate-list-surface).ant-table-wrapper .ant-spin-nested-loading,
  :is(.onstate-directory-table, .onstate-list-surface).ant-table-wrapper .ant-spin-container {
    display: flex;
    flex: 1 0 auto;
    flex-direction: column;
    min-width: 0;
  }
  :is(.onstate-directory-table, .onstate-list-surface) .ant-table,
  .onstate-list-surface.ant-list {
    flex: 1 0 auto;
    background: #fff;
    border: 1px solid #e5e7eb;
    border-radius: 8px;
  }
  .onstate-list-surface .ant-table-pagination.ant-pagination {
    margin-block: ${WORKSPACE_INSET}px 0;
  }
  .onstate-directory-table .ant-table-thead > tr > th,
  .onstate-directory-table .ant-table-tbody > tr.ant-table-row > td {
    box-sizing: border-box;
    height: ${ROW_HEIGHT}px;
    padding-block: 0 !important;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .onstate-directory-table .ant-table-tbody > tr.ant-table-row > td .ant-btn {
    vertical-align: middle;
  }
`;

export function DirectoryCard({ title, actions, children }: {
  title: string;
  actions?: React.ReactNode;
  children: React.ReactNode;
}) {
  return <Card className="onstate-directory-card" title={title} extra={actions} variant="borderless"
    style={{ ...glassCardStyle, minHeight: '100%', display: 'flex', flexDirection: 'column' }}
    styles={{ header: { ...glassCardHeadStyle, marginBottom: 0 }, extra: { minWidth: 0 }, body: {
      flex: 1, display: 'flex', flexDirection: 'column', minWidth: 0, padding: WORKSPACE_INSET,
    } }}>{children}</Card>;
}

export const directoryListStyle: React.CSSProperties = {
  flex: 1, display: 'flex', flexDirection: 'column', minWidth: 0, minHeight: 0,
};

export function useDirectorySize() {
  const [element, frame] = useState<HTMLDivElement | null>(null);
  const [size, setSize] = useState(10);
  useEffect(() => {
    if (!element) return;
    const measure = () => {
      if (!element.getClientRects().length) return;
      const panel = element.closest<HTMLElement>('[data-workspace-panel]');
      const bottom = panel?.getBoundingClientRect().bottom ?? window.innerHeight;
      const top = (element.querySelector('.onstate-directory-table') ?? element).getBoundingClientRect().top + (panel?.scrollTop ?? 0);
      // 分页区高度已含白框和按钮之间的间距，与卡片内边距使用同一值。
      const footer = element.querySelector<HTMLElement>('[data-directory-pager]');
      const reserve = ROW_HEIGHT + (footer?.offsetHeight || ROW_HEIGHT + WORKSPACE_INSET) + WORKSPACE_INSET;
      setSize(Math.max(1, Math.min(100, Math.floor((bottom - top - reserve) / ROW_HEIGHT))));
    };
    const observer = typeof ResizeObserver === 'function' ? new ResizeObserver(measure) : undefined;
    observer?.observe(element);
    const panel = element.closest<HTMLElement>('[data-workspace-panel]');
    if (panel) observer?.observe(panel);
    window.addEventListener('resize', measure);
    measure();
    return () => {
      observer?.disconnect();
      window.removeEventListener('resize', measure);
    };
  }, [element]);
  return { frame, size };
}

export function useDirectoryCursor<Cursor>(key: string) {
  const [state, setState] = useState<{ key: string; trail: Cursor[] }>({ key, trail: [] });
  const trail = state.key === key ? state.trail : [];
  useEffect(() => {
    setState(current => current.key === key ? current : { key, trail: [] });
  }, [key]);

  return {
    page: trail.length + 1,
    cursor: trail.at(-1),
    first: () => setState({ key, trail: [] }),
    previous: () => setState({ key, trail: trail.slice(0, -1) }),
    next: (cursor: Cursor) => setState(current => {
      const entries = current.key === key ? current.trail : [];
      if (entries.length >= LAST_PAGE - 1 || entries.length !== trail.length) return current;
      return { key, trail: [...entries, cursor] };
    }),
  };
}

export function DirectoryPager({ page, busy, first, previous, next }: {
  page: number;
  busy?: boolean;
  first: () => void;
  previous: () => void;
  next?: () => void;
}) {
  return <Space data-directory-pager style={{ marginTop: 'auto', paddingTop: WORKSPACE_INSET, justifyContent: 'flex-end', width: '100%' }} wrap>
    <Button disabled={busy || page <= 1} onClick={first}>首页</Button>
    <Button disabled={busy || page <= 1} onClick={previous}>上一页</Button>
    <span aria-live="polite">第{page}页</span>
    <Button disabled={busy || page >= LAST_PAGE || !next} onClick={next}>下一页</Button>
  </Space>;
}

export function DirectorySearch({ label, placeholder, value, onChange, onSearch, disabled, onCreate, createDisabled }: {
  label: string;
  placeholder: string;
  value: string;
  onChange: (value: string) => void;
  onSearch: (keyword: string) => void;
  disabled?: boolean;
  onCreate?: () => void;
  createDisabled?: boolean;
}) {
  return (
    <div style={directoryActionStyle}>
      <Input.Search aria-label={label} placeholder={placeholder} value={value} allowClear
        disabled={disabled} style={{ width: 460, maxWidth: 'min(100%, 65vw)' }}
        onChange={event => {
          const next = event.target.value;
          onChange(next);
          if (!next) onSearch('');
        }}
        onSearch={(keyword, _event, info) => {
          if (info?.source !== 'clear') onSearch(keyword.trim());
        }}
        enterButton={<SearchOutlined aria-label="搜索" />}
      />
      {onCreate && <Button type="primary" icon={<PlusOutlined />} disabled={createDisabled} onClick={onCreate}>新增</Button>}
    </div>
  );
}

// 定义业务弹窗及钱包签名弹窗的层叠顺序。 / Define the cascading order of business pop-up windows and wallet signature pop-up windows.

export const CID_MODAL_Z_INDEX = {
  business: 1000,
  accountScan: 1600,
  securitySignature: 3000,
} as const;

// 统一规范用户提示及API错误文案，控制重复提示。 / Uniformly standardize user prompts and API error copywriting, and control repeated prompts.


// Ant Design 官方微应用方案：React 19 的静态提示与弹窗使用 createRoot。 / Ant Design official micro-application scheme: React 19's static prompts and pop-up windows use createRoot.
const roots = new WeakMap<Element | DocumentFragment, Root>();
unstableSetRender((node, container) => {
  const root = roots.get(container) ?? createRoot(container);
  roots.set(container, root);
  root.render(node);
  return async () => {
    await new Promise(resolve => setTimeout(resolve, 0));
    root.unmount();
    roots.delete(container);
  };
});


const NOTICE_KEY = 'cid-global-notice';
const DUPLICATE_WINDOW_MS = 1200;

let lastNotice: { type: ArgsProps['type']; content: string; at: number } | null = null;

message.config({
  maxCount: 1,
  duration: 2.4,
});

export const notice = {
  success(content: unknown, fallback = '操作成功') {
    show('success', normalizeNoticeText(content, fallback));
  },
  info(content: unknown, fallback = '操作已取消') {
    show('info', normalizeNoticeText(content, fallback));
  },
  warning(content: unknown, fallback = '请检查输入内容') {
    show('warning', normalizeNoticeText(content, fallback));
  },
  error(error: unknown, fallback = '操作失败') {
    const text = normalizeNoticeText(error, fallback);
    if (isCancelText(text)) {
      show('info', text);
      return;
    }
    show('error', text);
  },
  confirm(config: ModalFuncProps) {
    return Modal.confirm({
      okText: '确定',
      cancelText: '取消',
      ...config,
    });
  },
  warningModal(config: ModalFuncProps) {
    return Modal.warning({
      okText: '知道了',
      ...config,
    });
  },
  destroy() {
    message.destroy();
  },
};

export function normalizeNoticeText(input: unknown, fallback = '操作失败'): string {
  const raw = extractMessage(input, fallback).trim();
  if (!raw) return fallback;
  return translateKnownMessage(raw, fallback);
}

function show(type: ArgsProps['type'], content: string) {
  const now = Date.now();
  if (
    lastNotice &&
    lastNotice.type === type &&
    lastNotice.content === content &&
    now - lastNotice.at < DUPLICATE_WINDOW_MS
  ) {
    return;
  }
  lastNotice = { type, content, at: now };
  message.destroy();
  message.open({ key: NOTICE_KEY, type, content: createElement(IdentityCidText, { value: content, systemText: true }) });
}

function extractMessage(input: unknown, fallback: string): string {
  if (typeof input === 'string') return input;
  if (input instanceof AuthExpiredError) return '登录已过期，请重新登录';
  if (input instanceof ApiError) return apiErrorText(input, fallback);
  if (input instanceof DOMException) return domExceptionText(input, fallback);
  if (input instanceof Error) return input.message || fallback;
  if (input && typeof input === 'object' && 'message' in input) {
    const messageValue = (input as { message?: unknown }).message;
    if (typeof messageValue === 'string') return messageValue;
  }
  return fallback;
}

function apiErrorText(error: ApiError, fallback: string): string {
  // 登录前业务拒绝保留真实原因；会话过期只由 AuthExpiredError 表达。
  if (error.status === 401) return translateKnownMessage(error.message, fallback);
  // 参数提取器的非业务错误没有 code，不能把英文解析原文作为用户提示。 / The non-business error of the parameter extractor does not have a code, and the original English parsing cannot be used as a user prompt.
  if (error.status === 400 && error.code === undefined) return '请求参数错误，请重试或联系管理员';
  // 403 既可能是通用权限不足,也可能是精确的跨省/跨市业务原因。 / 403 It may be both the lack of general permissions or the exact reason for cross-provincial/cross-city business.
  // 后端已返回中文业务原因时优先展示,避免统一映射盖住真实问题。 / When the back-end has returned to the Chinese business reason, it will be displayed first to avoid the unified mapping covering the real problem.
  if (error.status === 403 && error.message && !isGenericForbiddenText(error.message)) {
    return translateKnownMessage(error.message, fallback);
  }
  if (error.errorCode) {
    const mapped = translateErrorCode(error.errorCode);
    if (mapped) return mapped;
  }
  return error.message || fallback;
}

function isGenericForbiddenText(message: string): boolean {
  const lower = message.trim().toLowerCase();
  return !lower || lower === 'forbidden' || lower === 'permission denied';
}

function domExceptionText(error: DOMException, fallback: string): string {
  if (error.name === 'NotAllowedError') return '浏览器拒绝该操作或操作已取消';
  if (error.name === 'AbortError') return '操作已取消';
  if (error.name === 'SecurityError') return '当前页面不允许该操作';
  if (error.name === 'NotSupportedError') return '当前浏览器不支持该操作';
  return error.message || fallback;
}

function translateErrorCode(code: string): string | null {
  const map: Record<string, string> = {
    ONSTATE_PASSKEY_SETUP_REQUIRED: '请先完成 Passkey 密钥设置',
    ONSTATE_ADMIN_SECURITY_GRANT_REQUIRED: '请先完成扫码签名确认',
    ONSTATE_AUTH_FORBIDDEN: '权限不足，无法执行该操作',
    ONSTATE_AUTH_UNAUTHORIZED: '请先登录管理员账户',
    ONSTATE_REQUEST_INVALID: '请求内容不正确，请检查后重试',
    ONSTATE_RESOURCE_NOT_FOUND: '数据不存在',
    ONSTATE_RESOURCE_CONFLICT: '数据状态冲突，请刷新后重试',
    ONSTATE_RESOURCE_EXPIRED: '请求已过期，请重新操作',
    ONSTATE_RATE_LIMITED: '请求过于频繁，请稍后重试',
    ONSTATE_SERVICE_UNAVAILABLE: '服务暂不可用，请稍后重试',
    ONSTATE_LOGIN_CAMERA_UNSUPPORTED: '当前浏览器不支持摄像头扫码，请更换新版浏览器',
    ONSTATE_LOGIN_CAMERA_INSECURE_CONTEXT: '当前页面不是 HTTPS 安全环境，无法使用摄像头',
    ONSTATE_LOGIN_CAMERA_PERMISSION_DENIED: '摄像头权限被拒绝，请在浏览器中允许摄像头权限',
    ONSTATE_LOGIN_CAMERA_OPEN_FAILED: '无法打开摄像头，请检查摄像头权限或设备占用',
    ONSTATE_LOGIN_QR_PARSE_FAILED: '签名二维码解析失败，请重新扫码',
    ONSTATE_LOGIN_QR_NOT_RESPONSE: '扫到的不是登录签名响应二维码',
    ONSTATE_LOGIN_QR_MISSING_FIELD: '签名二维码缺少必要字段，请重新扫码',
    ONSTATE_LOGIN_QR_BAD_PROTO: '二维码协议不正确，请使用新版公民钱包扫码',
    ONSTATE_LOGIN_DESKTOP_GOVERNANCE_UNSUPPORTED: '国家储委会、省储委会、省储行使用节点桌面端管理，不支持登录链上中国平台',
    ONSTATE_LOGIN_PERSONAL_MULTISIG_UNSUPPORTED: '个人多签账户不支持登录链上中国平台',
    ONSTATE_LOGIN_QR_BAD_KIND: '二维码类型不正确，请扫描公民钱包生成的签名响应',
    ONSTATE_LOGIN_QR_BAD_PUBKEY: '签名账户格式无效',
    ONSTATE_LOGIN_QR_BAD_SIGNATURE: '签名格式无效',
    ONSTATE_LOGIN_WALLET_CODE_INVALID:
      '管理员账户码无效，请在公民钱包「账户详情」右上角二维码重新扫描',
    ONSTATE_LOGIN_ORIGIN_REQUIRED: '登录来源缺失，请刷新页面后重试',
    ONSTATE_LOGIN_SESSION_REQUIRED: '登录会话缺失，请刷新页面后重试',
    ONSTATE_LOGIN_DOMAIN_REQUIRED: '登录域名缺失，请使用节点显示的链上中国 HTTPS 入口访问',
    ONSTATE_LOGIN_CHALLENGE_CREATE_FAILED: '登录请求保存失败，请稍后重试',
    ONSTATE_LOGIN_REQUEST_INVALID: '登录请求内容不完整，请重新扫码',
    ONSTATE_LOGIN_RESULT_PARAM_REQUIRED: '登录轮询参数缺失，请刷新页面后重试',
    ONSTATE_LOGIN_CHALLENGE_NOT_FOUND: '登录二维码不存在或已失效，请重新扫描管理员账户码',
    ONSTATE_LOGIN_CHALLENGE_CONSUMED: '登录二维码已使用，请重新扫描管理员账户码',
    ONSTATE_LOGIN_SESSION_MISMATCH: '登录会话不匹配，请关闭多余页面后重新扫描管理员账户码',
    ONSTATE_LOGIN_CHALLENGE_EXPIRED: '登录二维码已过期，请重新扫描管理员账户码',
    ONSTATE_LOGIN_SIGNER_MISMATCH: '签名账户和登录目标账户不一致',
    ONSTATE_LOGIN_SIGNATURE_VERIFY_FAILED: '签名验签失败，请重新扫码签名',
    ONSTATE_LOGIN_COMPLETE_FAILED: '登录签名响应处理失败，请查看服务日志',
    ONSTATE_LOGIN_RESULT_SAVE_FAILED: '登录结果保存失败，请稍后重试',
    ONSTATE_LOGIN_RESULT_QUERY_FAILED: '查询登录结果失败，请稍后重试',
    ONSTATE_LOGIN_USER_NOT_ONCHAIN: '该二维码没有链上用户，请更换账户后重试。',
    ONSTATE_LOGIN_CHAIN_UNREACHABLE: '无法连接区块链节点，请确认节点已启动并同步',
    ONSTATE_LOGIN_NODE_BINDING_REQUIRED: '请先确认本节点绑定机构',
    ONSTATE_LOGIN_NODE_BINDING_MISSING: '本节点尚未绑定机构，请重新扫码登录并确认绑定',
    ONSTATE_LOGIN_NODE_BINDING_INVALID: '节点机构绑定状态异常，无法登录',
    ONSTATE_LOGIN_NODE_BINDING_QUERY_FAILED: '节点机构绑定状态查询失败，请稍后重试',
    ONSTATE_LOGIN_NODE_BINDING_ALREADY_INACTIVE: '节点机构绑定已解除，请重新扫码登录',
    ONSTATE_LOGIN_NODE_BINDING_CHALLENGE_NOT_FOUND: '节点机构绑定请求不存在，请重新扫码登录',
    ONSTATE_LOGIN_NODE_BINDING_CHALLENGE_CONSUMED: '节点机构绑定请求已使用，请重新扫码登录',
    ONSTATE_LOGIN_NODE_BINDING_CHALLENGE_EXPIRED: '节点机构绑定请求已过期，请重新扫码登录',
    ONSTATE_LOGIN_NODE_BINDING_REQUEST_INVALID: '节点机构绑定请求不完整，请重新扫码登录',
    ONSTATE_LOGIN_NODE_BINDING_CANDIDATE_NOT_FOUND: '所选机构不在本次登录候选中，请重新扫码登录',
    ONSTATE_LOGIN_NODE_BINDING_ADMIN_MISMATCH: '当前管理员已不属于所选机构，无法绑定本节点',
    ONSTATE_LOGIN_STATE_ERROR: '登录状态读写失败，请稍后重试',
    ONSTATE_LOGIN_SCOPE_UNAVAILABLE:
      '无法确定该管理员的行政作用域，登录被拒绝。重试无效，请核对该机构的 CID 与省市编码',
    ONSTATE_BIND_SIGNATURE_VERIFY_FAILED: '签名验签失败，请重新扫码签名',
    ONSTATE_REGISTRY_MAIN_ACCOUNT_MISSING: '当前注册局缺少机构主账户绑定，请重新登录绑定本节点或检查链上投影',
  };
  return map[code] ?? null;
}

function translateKnownMessage(raw: string, fallback: string): string {
  const text = raw.trim();
  const lower = text.toLowerCase();
  const exact = KNOWN_ENGLISH_MESSAGES[lower];
  if (exact) return exact;

  if (lower.includes('aborterror')) return '操作已取消';
  if (lower.includes('networkerror') || lower.includes('failed to fetch')) {
    return '无法连接服务器，请检查网络或服务状态';
  }
  if (lower.startsWith('request failed')) return fallback;
  if (lower.endsWith(' is required')) return requiredFieldText(lower);
  if (lower.startsWith('invalid ')) return invalidFieldText(lower);
  if (lower.startsWith('unknown ')) return unknownFieldText(lower);
  if (lower.includes(' query failed')) return '查询失败，请稍后重试';
  if (lower.includes(' create failed')) return '创建失败，请稍后重试';
  if (lower.includes(' update failed')) return '更新失败，请稍后重试';
  if (lower.includes(' delete failed')) return '删除失败，请稍后重试';
  if (lower.includes('write file failed')) return '文件写入失败';
  if (lower.includes('create dir failed')) return '目录创建失败';
  if (lower.includes('file not found')) return '文件不存在';

  // 最后兜底。用户可见提示不允许裸露后端英文原文。 / Final fallback: user-visible messages must not expose raw English text from the backend.
  if (isPlainEnglishLike(text)) return fallback || '操作失败';

  return text || fallback;
}

function isCancelText(text: string): boolean {
  return text.includes('已取消') || text.includes('操作已取消');
}

const KNOWN_ENGLISH_MESSAGES: Record<string, string> = {
  'security grant required': '请先完成扫码签名确认',
  'citizen wallet confirmation required first': '请先完成公民钱包确认',
  'admin auth required': '请先登录管理员账户',
  'federal admin required': '需要联邦注册局管理员权限',
  'initial federal admin required': '需要初始联邦注册局管理员权限',
  'province scope required': '缺少省级权限范围',
  'admin province scope missing': '管理员省级权限范围缺失，无法登录',
  'admin city scope missing': '缺少管理员市级权限范围',
  'city out of scope': '城市超出当前管理员权限范围',
  'out of admin scope': '超出当前管理员权限范围',
  'rate limit exceeded': '请求过于频繁，请稍后重试',
  'sign request not found': '登录二维码不存在或已失效，请重新扫描管理员账户码',
  'sign request already consumed': '登录二维码已使用，请重新扫描管理员账户码',
  'sign request session mismatch': '登录会话不匹配，请关闭多余页面后重新扫描管理员账户码',
  'sign request expired': '登录二维码已过期，请重新扫描管理员账户码',
  'account_id must match targeted account_id': '签名账户和登录目标账户不一致',
  'signature verify failed': '签名验签失败，请重新扫码签名',
  'login signature verify failed': '签名验签失败，请重新扫码签名',
  'desktop governance institution is not supported by OnState': '国家储委会、省储委会、省储行使用节点桌面端管理，不支持登录链上中国平台',
  'personal multisig is not supported by OnState': '个人多签账户不支持登录链上中国平台',
  'chain unreachable': '无法连接区块链节点，请确认节点已启动并同步',
  'node binding required': '请先确认本节点绑定机构',
  'node binding missing': '本节点尚未绑定机构，请重新扫码登录并确认绑定',
  'node binding invalid': '节点机构绑定状态异常，无法登录',
  'node binding query failed': '节点机构绑定状态查询失败，请稍后重试',
  'node binding already inactive': '节点机构绑定已解除，请重新扫码登录',
  'node binding challenge not found': '节点机构绑定请求不存在，请重新扫码登录',
  'node binding challenge already consumed': '节点机构绑定请求已使用，请重新扫码登录',
  'node binding challenge expired': '节点机构绑定请求已过期，请重新扫码登录',
  'binding_challenge_id and candidate_id are required': '节点机构绑定请求不完整，请重新扫码登录',
  'selected institution candidate not found': '所选机构不在本次登录候选中，请重新扫码登录',
  'admin no longer belongs to selected institution': '当前管理员已不属于所选机构，无法绑定本节点',
  'login state error': '登录状态读写失败，请稍后重试',
  'build login qr signature failed': '登录二维码签发失败，请检查节点平台配置',
  'binding not vote eligible': '该公民不具备投票资格',
  'binding not found': '未找到公民档案',
  'citizen not vote eligible': '该公民不具备投票资格',
  'citizen archive not found': '未找到公民档案',
  'citizen record not found': '未找到公民记录',
  'citizen record is not bound': '公民档案不完整',
  'citizen status is stale': '公民状态已过期，请重新同步',
  'account_id already bound': '该钱包账户已绑定其他 CID',
  'challenge expired': '签名请求已过期，请重新操作',
  'invalid signature hex': '签名格式无效',
  'institution not found': '机构不存在',
  'account not found': '账户不存在',
  'document not found': '资料不存在',
  'invalid target status': '目标状态无效',
  'field too long': '字段长度超出限制',
  'reason too long': '原因长度超出限制',
  'file is empty': '文件为空',
  'invalid doc_type': '资料类型无效',
  'invalid page cursor': '分页游标无效',
};

const FIELD_LABELS: Record<string, string> = {
  address: '地址',
  accountId: '账户 ID',
  identityCode: '身份CID号',
  name: '名称',
  province: '省份',
  city: '城市',
  institution: '机构',
  fullName: '机构全称',
  cidNumber: '身份CID号',
  file: '文件',
  domain: '域名',
  origin: '来源',
  sessionId: '会话',
  identityQr: '身份二维码',
  signature: '签名',
  payloadHash: '载荷哈希',
  bindNonce: '绑定随机数',
  bindingSeed: '绑定种子',
};

function requiredFieldText(lower: string): string {
  const field = lower.replace(/ is required$/, '').trim();
  const label = FIELD_LABELS[field];
  return label ? `请填写${label}` : '请填写必填项';
}

function invalidFieldText(lower: string): string {
  const field = lower.replace(/^invalid /, '').trim();
  const label = FIELD_LABELS[field];
  return label ? `${label}无效` : '输入内容无效';
}

function unknownFieldText(lower: string): string {
  const field = lower.replace(/^unknown /, '').trim();
  const label = FIELD_LABELS[field];
  return label ? `${label}不存在` : '数据不存在';
}

function isPlainEnglishLike(text: string): boolean {
  return /[A-Za-z]/.test(text) && !/[\u4e00-\u9fff]/.test(text);
}

// 定义管理端组件主题和视觉参数。 / Define the theme and visual parameters of the management component.


export const cidTheme: ThemeConfig = {
  token: {
    colorPrimary: '#0d9488',
    colorSuccess: '#15803d',
    colorWarning: '#d97706',
    colorError: '#dc2626',
    controlHeight: 40,
    borderRadius: 10,
    fontSize: 14,
    colorBgContainer: '#ffffff',
    fontFamily:
      '-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Noto Sans SC", "PingFang SC", "Microsoft YaHei", sans-serif'
  },
  components: {
    Button: {
      paddingInline: 24,
      fontWeight: 500
    },
    Card: {
      paddingLG: 32
    },
    Table: {
      headerBg: '#f0fdfa',
      headerColor: '#134e4a',
      headerSplitColor: '#ccfbf1',
      rowHoverBg: '#f0fdfa',
      borderColor: '#e5e7eb'
    },
    Modal: {
      titleFontSize: 18,
      borderRadiusLG: 16
    }
  }
};
