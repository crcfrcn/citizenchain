import React from 'react';
import { Button, Input, message, Modal, Space, theme, unstableSetRender } from 'antd';
import { createContext, createElement, useContext, useEffect, useId, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { IdentityCidText } from '../client/cid';
import { formatAmount } from '../client/format';
import constitutionFlag from '../../../assets/icons/constitution.png';
import leftArrow from '../../../assets/icons/left.svg?url';
import rightArrow from '../../../assets/icons/right.svg?url';
type ArgsProps = Parameters<typeof message.open>[0];
import type { ModalFuncProps, ModalProps, ThemeConfig } from 'antd';
import { ApiError, AuthExpiredError } from './http';

const OperationHeader = createContext<HTMLElement | null | undefined>(undefined);

/** 表单自己拥有主动作与校验，弹窗只决定它在标题栏中的位置。 */
export function OperationAction({ children, active = true }: { children: React.ReactNode; active?: boolean }) {
  const header = useContext(OperationHeader);
  if (!active) return null;
  return header === undefined ? children : header ? createPortal(children, header) : null;
}

export type RoleOption = { value: string; label: string };
const roleNames = new Map([
  ['LR', '法定代表人'], ['PRESIDENT', '总统'], ['SYSTEM_ADINISTRATOR', '系统管理员'],
  ['ACCOUNT_ADMINISTRATOR', '账户管理员'], ['COMMITTEE_MEMBER', '委员'], ['DIRECTOR', '董事'],
  ['SENATOR', '参议员'], ['REPRESENTATIVE', '众议员'], ['CHIEF_JUSTICE', '首席大法官'],
  ['JUSTICE', '大法官'], ['CONSTITUTION_GUARD', '护宪大法官'],
  ['FEDERAL_REGISTRY_COMMISSIONER', '联邦注册局专员'], ['CITY_REGISTRY_COMMISSIONER', '市注册局专员'],
]);

export function roleOption(value: string, name?: string | null): RoleOption {
  return { value, label: name && name !== value ? name : roleNames.get(value) ?? '岗位名称不可用' };
}

/** 单个有效岗位只读展示；岗位码只提交给操作处理器。 */
export function RoleSelect({ label, options, value, onChange, disabled, name }: {
  label: string; options: readonly RoleOption[]; value?: string; onChange?: (value: string) => void;
  disabled?: boolean; name?: string;
}) {
  if (!options.length) return <span>{label}：无可用岗位</span>;
  if (options.length === 1) return <span>{label}：{options[0].label}
    {name && <input type="hidden" name={name} value={options[0].value} />}</span>;
  return <label>{label}<select aria-label={label} name={name} required disabled={disabled}
    value={onChange ? value ?? '' : undefined} defaultValue={onChange ? undefined : ''}
    onChange={event => onChange?.(event.target.value)}>
    <option value="" disabled>选择岗位</option>
    {options.map(role => <option key={role.value} value={role.value}>{role.label}</option>)}
  </select></label>;
}

/** 只格式化输入显示，调用者始终收到不带千分号的十进制字符串。 */
export function AmountInput({ value, onChange, integer = false, ...props }: Omit<React.ComponentProps<typeof Input>, 'value' | 'onChange' | 'inputMode'> & {
  value?: string; onChange?: (value: string) => void; integer?: boolean;
}) {
  const [draft, setDraft] = useState('');
  return <Input {...props} inputMode={integer ? 'numeric' : 'decimal'} value={formatAmount(value ?? draft) ?? ''} onChange={event => {
    const next = event.target.value.replace(/,/g, '');
    if (!(integer ? /^\d*$/u : /^\d*(?:\.\d{0,2})?$/u).test(next)) return;
    if (value === undefined) setDraft(next);
    onChange?.(next);
  }} />;
}

export const DirectOperationDialogs = createContext(false);

/** 左侧取消、居中标题、右侧主动作，表单正文独立滚动。 */
export function OperationModal({ title, open, onCancel, onOk, okText = '确认', cancelText = '取消',
  okButtonProps, cancelButtonProps, action, dismissible = false, busy = false, guardDraft = !dismissible, draftChanged = false,
  confirmLoading = false, directCancel, styles, children, ...rest }: Omit<ModalProps,
  'footer' | 'closable' | 'maskClosable' | 'keyboard' | 'onCancel' | 'onOk'> & {
  onCancel: () => void; onOk?: () => void; action?: React.ReactNode;
  dismissible?: boolean; busy?: boolean; guardDraft?: boolean; draftChanged?: boolean; directCancel?: boolean;
}) {
  const inherited = useContext(DirectOperationDialogs);
  const direct = directCancel ?? inherited;
  const { token } = theme.useToken();
  const [header, setHeader] = useState<HTMLDivElement | null>(null);
  const [discard, setDiscard] = useState(false);
  const dirty = useRef(false);
  const locked = busy || confirmLoading;
  useEffect(() => {
    if (!open) { dirty.current = false; setDiscard(false); }
  }, [open]);
  const close = () => { dirty.current = false; setDiscard(false); onCancel(); };
  const cancel = () => {
    if (locked) return;
    if (direct) close();
    else if (discard) setDiscard(false);
    else if (guardDraft && (dirty.current || draftChanged)) setDiscard(true);
    else close();
  };
  return <Modal {...rest} open={open} footer={null} closable={false}
    maskClosable={dismissible && !locked} keyboard={dismissible && !locked} onCancel={dismissible ? cancel : undefined}
    styles={{ ...styles, content: { ...styles?.content, overflow: 'hidden' },
      header: direct ? { ...styles?.header, borderBottom: `1px solid ${token.colorBorderSecondary}`, paddingBottom: 10, marginBottom: 14 } : styles?.header,
      body: { maxHeight: 'calc(100dvh - 160px)', overflow: 'auto', ...styles?.body } }}
    title={<div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr) minmax(0, 2fr) minmax(0, 1fr)',
      alignItems: 'center', gap: '8px', minHeight: 32 }}>
      <div style={{ justifySelf: 'start' }}><Button {...cancelButtonProps} autoInsertSpace={false} icon={discard ? <BackArrow /> : cancelButtonProps?.icon}
        disabled={locked || cancelButtonProps?.disabled} onClick={cancel}>{discard ? '继续填写' : cancelText}</Button></div>
      <div data-operation-title style={{ textAlign: 'center', overflowWrap: 'anywhere' }}>{discard ? '放弃填写？' : title}</div>
      <div style={{ justifySelf: 'end', display: 'flex', justifyContent: 'flex-end', minWidth: 0 }}>
        {discard ? <Button danger type="primary" autoInsertSpace={false} onClick={close}>放弃</Button>
          : <>{action ?? (onOk && <Button {...okButtonProps} type="primary" autoInsertSpace={false}
            disabled={busy || okButtonProps?.disabled} loading={confirmLoading} onClick={onOk}>{okText}</Button>)}
            <div ref={setHeader} /></>}
      </div>
    </div>}>
    {direct ? <OperationHeader.Provider value={header}>{children}</OperationHeader.Provider> : <>
    {discard && <p>已填写的内容将清除。</p>}
    <div hidden={discard} onInputCapture={() => { dirty.current = true; }} onChangeCapture={() => { dirty.current = true; }}
      onClickCapture={event => {
        if (event.target instanceof Element && event.target.closest('[role="option"], .ant-select-item-option, .ant-picker-cell-inner')) {
          dirty.current = true;
        }
      }}>
      <OperationHeader.Provider value={discard ? null : header}>{children}</OperationHeader.Provider>
    </div>
    </>}
  </Modal>;
}

// 捕获组件渲染异常并呈现可恢复的错误界面。 / Capture component rendering anomalies and present a recoverable error interface.


type Props = {
  children: React.ReactNode;
  fallback?: React.ReactNode;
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
      if (this.props.fallback !== undefined) return this.props.fallback;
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

type PlatformBrandProps = {
  platform: '链上中国平台' | '链上应用平台';
  moduleName?: string;
};

/** 两个浏览器平台共用页头标识；模块名由当前入口提供。 */
export function PlatformBrand({ platform, moduleName }: PlatformBrandProps) {
  const flagCanvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const image = new Image();
    image.onload = () => {
      const canvas = flagCanvas.current;
      const context = canvas?.getContext('2d');
      if (!canvas || !context) return;
      // 国旗中央标识的原图裁切范围。红底像素以透明度零写回。
      context.drawImage(image, 451, 243, 322, 322, 0, 0, canvas.width, canvas.height);
      const symbol = context.getImageData(0, 0, canvas.width, canvas.height);
      const pixels = symbol.data;
      for (let i = 0; i < pixels.length; i += 4) {
        const light = Math.min(pixels[i + 1], pixels[i + 2]);
        pixels[i + 3] = Math.max(0, Math.min(255, (light - 64) * 255 / 178));
        pixels[i] = pixels[i + 1] = pixels[i + 2] = 255;
      }
      context.putImageData(symbol, 0, 0);
    };
    image.src = constitutionFlag;
    return () => { image.onload = null; };
  }, []);
  return <div className="citizen-platform-brand" data-platform-brand>
    <style>{`
      .citizen-platform-brand { display: flex; align-items: center; gap: 16px; min-width: 0; color: #fff; }
      .citizen-platform-flag {
        display: grid; place-items: center; flex: none; box-sizing: border-box; width: 44px; height: 44px;
        border-radius: 10px; border: 1px solid rgb(255 255 255 / 25%);
        background: rgb(255 255 255 / 18%); color: #fff; font-size: 22px;
      }
      .citizen-platform-flag canvas { display: block; width: 1.18em; height: auto; }
      .citizen-platform-brand-text { min-width: 0; line-height: 1.2; }
      .citizen-platform-brand .citizen-platform-country {
        margin: 0; color: #fff; font-size: 20px; line-height: 1.2; font-weight: 700;
        letter-spacing: 2px; overflow-wrap: anywhere;
      }
      .citizen-platform-label {
        position: relative; top: 2px;
        display: flex; align-items: flex-start; flex-wrap: wrap; gap: 2px 7px; margin-top: 3px;
        color: rgb(255 255 255 / 80%); font-size: 13px; letter-spacing: 2px; line-height: 1.25;
      }
      .citizen-platform-module {
        max-width: 100%; padding: 2px 5px; border-radius: 999px; background: rgb(204 251 241 / 20%);
        color: #fff; font-size: 10px; font-weight: 600; letter-spacing: 0; line-height: 1.2;
        overflow-wrap: anywhere; transform: translateY(-2px);
      }
      .citizen-platform-header-actions { display: flex; align-items: center; flex: none; gap: 12px; }
      @media (max-width: 560px) {
        .citizen-platform-brand { gap: 8px; }
        .citizen-platform-flag { width: 32px; height: 32px; font-size: 17px; }
        .citizen-platform-brand .citizen-platform-country { font-size: 14px; letter-spacing: 0; }
        .citizen-platform-label { gap: 1px 5px; font-size: 11px; letter-spacing: 0; }
        .citizen-platform-module { padding: 2px 4px; font-size: 9px; }
        .citizen-platform-header-actions { flex: 0 1 auto; gap: 6px; min-width: 0; }
        .citizen-platform-header-actions > :first-child { min-width: 0; overflow-wrap: anywhere; }
        .citizen-platform-header-actions > button { flex: none; }
      }
    `}</style>
    <span className="citizen-platform-flag" data-platform-flag aria-hidden="true">
      <canvas ref={flagCanvas} width={322} height={322} data-national-flag data-flag-source={constitutionFlag} />
    </span>
    <div className="citizen-platform-brand-text">
      <h1 className="citizen-platform-country" data-platform-country>中华民族联邦共和国</h1>
      <div className="citizen-platform-label">
        <span data-platform-name>{platform}</span>
        {moduleName && <span className="citizen-platform-module" data-platform-module>{moduleName}</span>}
      </div>
    </div>
  </div>;
}

type DirectoryPagerProps = {
  page: number;
  busy?: boolean;
  first: () => void;
  previous: () => void;
  next?: () => void;
  header?: boolean;
  pageLimit?: number;
};

/** 返回图标取自公民链资源包，按钮或链接保留自己的可访问名称。 */
export function BackArrow() {
  return <img src={leftArrow} width={12} height={12} alt="" aria-hidden="true" style={{ verticalAlign: 'middle' }} />;
}

export function DirectoryPager({ page, busy, first, previous, next, header = false, pageLimit = 10 }: DirectoryPagerProps) {
  return <Space data-directory-pager wrap
    style={header ? undefined : { marginTop: 'auto', paddingTop: 24, justifyContent: 'flex-end', width: '100%' }}>
    <Button icon={<BackArrow />} autoInsertSpace={false} disabled={busy || page <= 1} onClick={first}>首页</Button>
    <Button icon={<BackArrow />} autoInsertSpace={false} disabled={busy || page <= 1} onClick={previous}>上一页</Button>
    <span aria-live="polite">第{page}页</span>
    <Button icon={<img src={rightArrow} width={16} height={16} alt="" aria-hidden="true" />} iconPosition="end"
      autoInsertSpace={false} disabled={busy || page >= pageLimit || !next} onClick={next}>下一页</Button>
  </Space>;
}

/** 机构任职名单在本地按二十条分页，切换机构或岗位时从第一页开始。 */
export function useAssignmentPage(count: number, key?: string) {
  const [stored, setStored] = useState({ key, page: 1 });
  const pageLimit = Math.max(1, Math.ceil(count / 20));
  const page = Math.min(stored.key === key ? stored.page : 1, pageLimit);
  const go = (page: number) => setStored({ key, page });
  return {
    start: (page - 1) * 20,
    end: page * 20,
    pagination: { page, pageLimit, first: () => go(1), previous: () => go(page - 1),
      next: page < pageLimit ? () => go(page + 1) : undefined },
  };
}

// 业务视图由宿主提供展示组件，节点声明组合契约。
export type PanelFrame = React.ComponentType<{
  title: React.ReactNode;
  actions?: React.ReactNode;
  children: React.ReactNode;
}>;

type ViewLayout = {
  Frame: PanelFrame;
  Search: React.ComponentType<{
    label: string;
    placeholder: string;
    value: string;
    onChange: (value: string) => void;
    onSearch: (keyword: string) => void;
    disabled?: boolean;
    onCreate?: () => void;
    createDisabled?: boolean;
  }>;
  Pager: React.ComponentType<DirectoryPagerProps>;
  listStyle: React.CSSProperties;
  tableClass: string;
  surfaceClass: string;
  inset: number;
  usePageSize: () => { frame: React.RefCallback<HTMLDivElement>; size: number };
  usePageCursor: <Cursor>(key: string) => {
    page: number;
    cursor?: Cursor;
    first: () => void;
    previous: () => void;
    next: (cursor: Cursor) => void;
  };
};

/** 两个平台的工作台共用状态栏与内容区尺寸。 */
export function WorkbenchHeader({ platform, moduleName, children }: PlatformBrandProps & { children?: React.ReactNode }) {
  return <header style={{
    position: 'relative', zIndex: 1, boxSizing: 'border-box', height: 72, flexShrink: 0,
    display: 'flex', alignItems: 'center', justifyContent: 'space-between',
    paddingInline: 'clamp(12px, 4vw, 32px)', gap: 12, lineHeight: 1.2,
    background: 'linear-gradient(135deg, rgba(13,148,136,0.7), rgba(15,118,110,0.8))',
    backdropFilter: 'blur(12px)', borderBottom: '1px solid rgba(255,255,255,0.15)',
    boxShadow: '0 2px 16px rgba(0,0,0,0.12)',
  }}>
    <PlatformBrand platform={platform} moduleName={moduleName} />
    {children}
  </header>;
}

export function WorkbenchSession({ institution, name, onLogout }: {
  institution?: string; name: string; onLogout(): void;
}) {
  return <div className="citizen-platform-header-actions">
    <span style={{
      color: '#fff', display: 'inline-flex', alignItems: 'center', gap: 8,
      fontSize: 14, fontWeight: 500, padding: '6px 16px', borderRadius: 8,
      background: 'rgba(255,255,255,0.12)', border: '1px solid rgba(255,255,255,0.15)',
    }}>
      {institution && <><span>{institution}</span><span aria-hidden="true">·</span></>}
      <span>{name}</span>
    </span>
    <Button size="small" danger onClick={onLogout} style={{
      background: 'rgba(255,255,255,0.1)', borderColor: 'rgba(255,255,255,0.25)',
      color: '#fca5a5', fontWeight: 500, borderRadius: 8,
    }}>退出</Button>
  </div>;
}

export const workspaceContentStyle: React.CSSProperties = {
  flex: 1, minHeight: 0, minWidth: 0, boxSizing: 'border-box', padding: '16px 24px 24px', overflow: 'auto',
};

// 个人和机构共用顶层横向导航。 / Share the top-level tab bar between personal and institution workspaces.
export function WorkspaceTabs<Key extends string>({ label, tabs, active, onChange, children }: {
  label: string;
  tabs: readonly { key: Key; title: string; icon?: React.ReactNode }[];
  active: Key;
  onChange: (key: Key) => void;
  children: (key: Key) => React.ReactNode;
}) {
  const id = useId();
  return (
    <div style={{ height: '100%', display: 'flex', flexDirection: 'column', minHeight: 0 }}>
      <div role="tablist" aria-label={label} style={{
        display: 'flex', gap: 6, marginBottom: 20, padding: '8px 12px',
        background: 'rgba(255,255,255,0.08)', backdropFilter: 'blur(12px)',
        borderRadius: 14, border: '1px solid rgba(255,255,255,0.1)',
        boxSizing: 'border-box', width: 'fit-content', maxWidth: '100%', flexWrap: 'wrap', flexShrink: 0,
      }}>
        {tabs.map((tab, index) => {
          const selected = active === tab.key;
          return <button
            key={tab.key}
            id={id + '-' + tab.key}
            type="button"
            role="tab"
            aria-selected={selected}
            aria-controls={id + '-panel-' + tab.key}
            tabIndex={selected ? 0 : -1}
            onClick={() => onChange(tab.key)}
            onKeyDown={event => {
              let next: number;
              switch (event.key) {
                case 'ArrowLeft': next = (index + tabs.length - 1) % tabs.length; break;
                case 'ArrowRight': next = (index + 1) % tabs.length; break;
                case 'Home': next = 0; break;
                case 'End': next = tabs.length - 1; break;
                default: return;
              }
              event.preventDefault();
              const target = tabs[next];
              event.currentTarget.ownerDocument.getElementById(id + '-' + target.key)?.focus();
              onChange(target.key);
            }}
            style={{
              padding: '8px 20px', borderRadius: 10, border: 'none', cursor: 'pointer',
              fontFamily: 'inherit', fontSize: 14, fontWeight: 500, lineHeight: 1.15, transition: 'all 0.2s ease',
              background: selected ? 'linear-gradient(135deg, #0d9488, #0f766e)' : 'transparent',
              color: selected ? '#fff' : 'rgba(255,255,255,0.7)',
              boxShadow: selected ? '0 2px 8px rgba(13,148,136,0.35)' : undefined,
            }}
          >{tab.icon && <span style={{ display: 'inline-flex', verticalAlign: 'middle', marginInlineEnd: 6,
            filter: 'brightness(0) invert(1)', opacity: selected ? 1 : 0.7 }}>{tab.icon}</span>}{tab.title}</button>;
        })}
      </div>
      {tabs.map(tab => <div key={tab.key} id={id + '-panel-' + tab.key} role="tabpanel"
        data-workspace-panel style={{ flex: 1, minHeight: 0, minWidth: 0, overflow: 'auto' }}
        aria-labelledby={id + '-' + tab.key} aria-hidden={tab.key !== active} hidden={tab.key !== active}>
        {children(tab.key)}
      </div>)}
    </div>
  );
}

export const WorkbenchLayout = createContext<ViewLayout | null>(null);

export function useWorkbenchLayout() {
  const layout = useContext(WorkbenchLayout);
  if (!layout) throw new Error('工作台未提供页面布局');
  return layout;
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
