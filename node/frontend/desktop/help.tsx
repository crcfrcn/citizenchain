import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示指标含义和计算口径的帮助提示。 / Help tips for showing the meaning of indicators and calculation caliber.

import { Children, createContext, isValidElement, useContext, useLayoutEffect, useCallback, useEffect, useId, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';

type Props = {
  title: string;
  items: readonly ReactNode[];
  dialogClassName?: string;
};

export function MetricHelp({ title, items, dialogClassName }: Props) {
  useTranslation();
  const [open, setOpen] = useState(false);
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useEffect(() => {
    if (!open) return;
    const dialog = dialogRef.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, [open]);

  return (
    <>
      <button
        type="button"
        className="metric-help-button"
        aria-label={t(title)}
        aria-haspopup="dialog"
        onClick={() => setOpen(true)}
      >
        {t("说明")}</button>
      {open && createPortal(
        <dialog
          ref={dialogRef}
          className={`metric-help-dialog${dialogClassName ? ` ${dialogClassName}` : ''}`}
          aria-labelledby={titleId}
          onClick={(event) => {
            if (event.target === event.currentTarget) setOpen(false);
          }}
          onCancel={(event) => {
            event.preventDefault();
            setOpen(false);
          }}
        >
          <div className="metric-help-content">
            <h2 id={titleId}>{t(title)}</h2>
            <ol>
              {items.map((item, index) => <li key={index}>{typeof item === 'string' ? t(item) : item}</li>)}
            </ol>
          </div>
        </dialog>,
        document.body,
      )}
    </>
  );
}

type Tone = 'error' | 'warning' | 'info' | 'success';
type Message = {text: string; tone: Tone; className?: string};
const WindowMessages = createContext<((message: Message) => void) | null>(null);

// 使用原生顶层浮层，不参与标题栏、主标签和业务页的排版。
function NoticeBar({message}: {message: Message}) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const bar = ref.current;
    if (!bar?.showPopover) return;
    bar.showPopover();
    return () => { if (bar.isConnected) bar.hidePopover(); };
  }, [message]);
  return <div ref={ref} popover="manual" className={`window-notice ${message.className ?? ''}`}
    data-tone={message.tone} title={message.text}
    role={message.tone === 'error' ? 'alert' : 'status'}>{message.text}</div>;
}

export function NoticeCenter({children}: {children: ReactNode}) {
  const [message, setMessage] = useState<Message | null>(null);
  const show = useCallback((next: Message) => {
    setMessage(old => old?.text === next.text && old.tone === next.tone ? old : next);
  }, []);
  useEffect(() => {
    if (!message) return;
    const timer = window.setTimeout(() => setMessage(null), 3000);
    return () => window.clearTimeout(timer);
  }, [message]);
  return <WindowMessages.Provider value={show}>
    {children}
    {message && <NoticeBar message={message} />}
  </WindowMessages.Provider>;
}

// 仅传递反馈文字。重试按钮仍在原操作区，提示消失不影响继续操作。
export function WindowNotice({children, tone = 'error', className}: {
  children: ReactNode; tone?: Tone; className?: string;
}) {
  const show = useContext(WindowMessages);
  const parts = Children.toArray(children);
  const text = parts.filter(v => typeof v === 'string' || typeof v === 'number').join('').trim();
  useLayoutEffect(() => {
    if (text) show?.({text, tone, className});
  }, [show, text, tone, className]);
  if (!show) return <NoticeCenter><WindowNotice tone={tone} className={className}>{children}</WindowNotice></NoticeCenter>;
  return <>{parts.filter(isValidElement)}</>;
}
