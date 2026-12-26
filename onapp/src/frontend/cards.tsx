// 个人与私权工作台独立提供模块所需的底框、查询和分页界面。
import { useEffect, useState, type CSSProperties, type ReactNode } from 'react';
import { Button, Card, Input, Space } from 'antd';
import { PlusOutlined, SearchOutlined } from '@ant-design/icons';

export const WORKSPACE_INSET = 24;
const pageLimit = 10;

export function DirectoryCard({ title, actions, children }: {
  title: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
}) {
  return <Card className="onapp-directory-card" variant="borderless" title={title} extra={actions}
    style={{ minHeight: '100%', borderRadius: 16, display: 'flex', flexDirection: 'column', minWidth: 0,
      background: 'rgba(255,255,255,0.92)', backdropFilter: 'blur(16px)',
      border: '1px solid rgba(255,255,255,0.6)', boxShadow: '0 4px 24px rgba(0,0,0,0.06)' }}
    styles={{ header: { borderLeft: '3px solid #0d9488', borderBottom: '1px solid #e5e7eb',
      paddingLeft: 20, fontWeight: 600, marginBottom: 0 }, extra: { minWidth: 0 },
      body: { padding: WORKSPACE_INSET, ...directoryListStyle } }}>
    {children}
  </Card>;
}

export const directoryListStyle: CSSProperties = {
  display: 'flex', flexDirection: 'column', flex: 1, minWidth: 0, minHeight: 0,
};

export const directoryStyles = `
  .onapp-directory-card .ant-table-wrapper {
    min-width: 0;
  }
`;

export function useDirectorySize() {
  const [element, frame] = useState<HTMLDivElement | null>(null);
  const [size, setSize] = useState(10);
  useEffect(() => {
    if (!element) return;
    const panel = element.closest<HTMLElement>('[data-workspace-panel]');
    const measure = () => {
      if (!element.getClientRects().length) return;
      const bottom = panel?.getBoundingClientRect().bottom ?? window.innerHeight;
      const table = element.querySelector('.ant-table-wrapper') ?? element;
      const top = table.getBoundingClientRect().top + (panel?.scrollTop ?? 0);
      const rowHeight = 40;
      const pager = element.querySelector<HTMLElement>('[data-directory-pager]');
      const reserve = rowHeight + (pager?.offsetHeight || rowHeight + WORKSPACE_INSET) + WORKSPACE_INSET;
      setSize(Math.max(1, Math.min(100, Math.floor((bottom - top - reserve) / rowHeight))));
    };
    const observer = typeof ResizeObserver === 'function' ? new ResizeObserver(measure) : undefined;
    observer?.observe(element);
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
  const [state, setState] = useState<{ key: string; cursors: Cursor[] }>({ key, cursors: [] });
  const cursors = state.key === key ? state.cursors : [];
  useEffect(() => {
    setState(current => current.key === key ? current : { key, cursors: [] });
  }, [key]);
  return {
    page: cursors.length + 1,
    cursor: cursors.at(-1),
    first: () => setState({ key, cursors: [] }),
    previous: () => setState({ key, cursors: cursors.slice(0, -1) }),
    next: (cursor: Cursor) => setState(current => {
      const trail = current.key === key ? current.cursors : [];
      if (trail.length !== cursors.length || trail.length >= pageLimit - 1) return current;
      return { key, cursors: [...trail, cursor] };
    }),
  };
}

export function DirectoryPager({ page, busy, first, previous, next, header }: {
  page: number;
  busy?: boolean;
  first: () => void;
  previous: () => void;
  next?: () => void;
  header?: boolean;
}) {
  return <Space data-directory-pager wrap
    style={header ? undefined : { width: '100%', justifyContent: 'flex-end', marginTop: 'auto', paddingTop: WORKSPACE_INSET }}>
    <Button disabled={busy || page === 1} onClick={first}>首页</Button>
    <Button disabled={busy || page === 1} onClick={previous}>上一页</Button>
    <span aria-live="polite">第{page}页</span>
    <Button disabled={busy || page >= pageLimit || !next} onClick={next}>下一页</Button>
  </Space>;
}

export function DirectorySearch({ label, placeholder, value, onChange, onSearch, disabled, onCreate, createDisabled }: {
  label: string;
  placeholder: string;
  value: string;
  onChange: (value: string) => void;
  onSearch: (value: string) => void;
  disabled?: boolean;
  onCreate?: () => void;
  createDisabled?: boolean;
}) {
  return <Space wrap>
    <Input.Search aria-label={label} placeholder={placeholder} value={value} allowClear
      disabled={disabled} style={{ width: 460, maxWidth: 'min(100%, 65vw)' }}
      onChange={event => {
        onChange(event.target.value);
        if (!event.target.value) onSearch('');
      }}
      onSearch={(text, _event, info) => {
        if (info?.source !== 'clear') onSearch(text.trim());
      }}
      enterButton={<SearchOutlined aria-label="搜索" />} />
    {onCreate && <Button type="primary" icon={<PlusOutlined />} disabled={createDisabled} onClick={onCreate}>新增</Button>}
  </Space>;
}

export const workspaceLayout = {
  Frame: DirectoryCard,
  Search: DirectorySearch,
  Pager: DirectoryPager,
  listStyle: directoryListStyle,
  tableClass: 'onapp-directory-table',
  surfaceClass: 'onapp-list-surface',
  inset: WORKSPACE_INSET,
  usePageSize: useDirectorySize,
  usePageCursor: useDirectoryCursor,
};
