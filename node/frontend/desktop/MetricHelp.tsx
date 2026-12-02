import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示指标含义和计算口径的帮助提示。 / Help tips for showing the meaning of indicators and calculation caliber.

import { useEffect, useId, useRef, useState, type ReactNode } from 'react';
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
