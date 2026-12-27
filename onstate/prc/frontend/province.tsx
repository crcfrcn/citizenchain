import {useEffect, useId, useRef, useState} from 'react';
import type {PublicInstitution} from '@citizenchain/onstate-platform';

// 选择器由本模块管理，面板的底边对齐工作区的 24px 留白。
export function ProvincePicker({ institutions, cid, onChange }: {
  institutions: PublicInstitution[]; cid: string; onChange: (cid: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const picker = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const current = institutions.find(item => item.cid === cid);
  useEffect(() => {
    if (!open) return;
    function outside(event: PointerEvent) {
      if (event.target instanceof Node && !picker.current?.contains(event.target)) setOpen(false);
    }
    document.addEventListener('pointerdown', outside);
    return () => document.removeEventListener('pointerdown', outside);
  }, [open]);
  function close() {
    setOpen(false);
    trigger.current?.focus();
  }
  return <div className="prc-province-picker" ref={picker} onBlur={event => {
    if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) setOpen(false);
  }} onKeyDown={event => {
    if (event.key === 'Escape' && open) {
      event.preventDefault();
      close();
      return;
    }
    if (!open || !['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
    const options = Array.from(panel.current?.querySelectorAll<HTMLButtonElement>('button') ?? []);
    const index = options.findIndex(option => option === event.target);
    const next = event.key === 'Home' ? 0 : event.key === 'End' ? options.length - 1
      : event.key === 'ArrowDown' ? (index + 1) % options.length
      : index < 0 ? options.length - 1 : (index + options.length - 1) % options.length;
    event.preventDefault();
    options[next]?.focus();
  }}>
    <style>{provinceStyles}</style>
    <button ref={trigger} type="button" className="prc-province-trigger" aria-label="选择省级机构"
      aria-expanded={open} aria-controls={id} onClick={() => setOpen(value => !value)}>
      <span>{current?.province || cid}</span><span className="prc-province-arrow" aria-hidden="true" />
    </button>
    {open && <div id={id} role="group" aria-label="省级机构" className="prc-province-menu" ref={panel}>
      {institutions.map(item => <button type="button" key={item.cid} aria-pressed={item.cid === cid}
        onClick={() => { onChange(item.cid); close(); }}>{item.province || item.cid}</button>)}
    </div>}
  </div>;
}

const provinceStyles = `
.prc-province-picker { position: fixed; z-index: 2; top: 16px; right: 32px; }
.prc-province-trigger {
  display: flex; gap: 8px; align-items: center; max-width: 37vw; height: 40px; padding: 0;
  color: #fff; background: transparent; border: 0; cursor: pointer; font: inherit;
}
.prc-province-trigger > span:first-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.prc-province-arrow { width: 0; height: 0; border: 5px solid transparent; border-bottom: 0; border-top-color: currentColor; }
.prc-province-menu {
  position: fixed; top: 64px; bottom: 24px; right: 32px; width: min(270px, calc(100vw - 64px)); overflow-y: auto;
  padding: 6px; background: #154944; color: #fff; border-radius: 12px; box-shadow: 0 12px 32px rgb(0 0 0 / 30%);
}
.prc-province-menu button {
  display: block; width: 100%; padding: 9px 10px; border: 0; border-radius: 6px; text-align: left;
  color: inherit; background: transparent; font: inherit; cursor: pointer;
}
.prc-province-menu button:hover, .prc-province-menu button:focus-visible,
.prc-province-menu button[aria-pressed="true"] { background: #21675e; }
@media (max-width: 480px) {
  .prc-province-picker, .prc-province-menu { right: 16px; }
  .prc-province-trigger { max-width: 29vw; }
  .ant-layout:has(.prc-public) > .ant-layout-header { padding-inline: 16px !important; }
  .ant-layout:has(.prc-public) > .ant-layout-header > div:first-child { max-width: calc(100% - 30vw); }
  .ant-layout:has(.prc-public) > .ant-layout-header > div:first-child > div:last-child { min-width: 0; }
  .ant-layout:has(.prc-public) > .ant-layout-header .ant-typography {
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
  }
}
`;
