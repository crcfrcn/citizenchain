import type React from 'react';
import { useEffect, useState } from 'react';
import { Button, Card, Input, Space } from 'antd';
import { PlusOutlined, SearchOutlined } from '@ant-design/icons';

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
  /* 注册局列表、详情和内层页签共用公民页三边留白。外框的间距由工作区提供。 */
  [data-registry-workspace] {
    --detail-inset: ${WORKSPACE_INSET}px;
  }
  [data-registry-workspace] .ant-card > .ant-card-body {
    padding-inline: ${WORKSPACE_INSET}px;
    padding-block-end: ${WORKSPACE_INSET}px;
  }
  [data-registry-content] > :last-child {
    flex: 1 0 auto;
  }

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
  title: React.ReactNode;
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

export function DirectoryPager({ page, busy, first, previous, next, header = false }: {
  page: number;
  busy?: boolean;
  first: () => void;
  previous: () => void;
  next?: () => void;
  header?: boolean;
}) {
  return <Space data-directory-pager style={header ? undefined : { marginTop: 'auto', paddingTop: WORKSPACE_INSET, justifyContent: 'flex-end', width: '100%' }} wrap>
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

// 链上中国向通用业务视图交付本工作台的底框与目录控件。
export const workspaceLayout = {
  Frame: DirectoryCard,
  Search: DirectorySearch,
  Pager: DirectoryPager,
  listStyle: directoryListStyle,
  tableClass: 'onstate-directory-table',
  surfaceClass: 'onstate-list-surface',
  inset: WORKSPACE_INSET,
  usePageSize: useDirectorySize,
  usePageCursor: useDirectoryCursor,
};
