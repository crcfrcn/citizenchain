import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 读取并展示实际Runtime宪法，隔离失败与正文并提供重试。 / Read and display the actual Runtime Constitution, isolate the failure from the text and provide a retry.

import { guardApi } from './api';
import { sanitizeError } from "../client/tauri";
import type { RuntimeConstitutionDocument } from "./types";
import { useCallback, useEffect, useState } from 'react';

export function RuntimeConstitutionViewer() {
  useTranslation();
  const [doc, setDoc] = useState<RuntimeConstitutionDocument | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    setError(null);
    void guardApi.getRuntimeConstitutionDocument()
      .then(setDoc)
      .catch((e) => {
        setDoc(null);
        setError(sanitizeError(e));
      });
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  if (error) {
    return (
      <section className="runtime-constitution-shell runtime-constitution-message">
        <WindowNotice>{t(error ?? '')}</WindowNotice>
        <button type="button" onClick={load}>{t("重试")}</button>
      </section>
    );
  }

  if (!doc) {
    return (
      <section className="runtime-constitution-shell runtime-constitution-message">
        <p>{t("加载中...")}</p>
      </section>
    );
  }

  return (
    <section className="runtime-constitution-shell">
      {/* runtime 宪法 HTML 只在隔离 iframe 内运行目录脚本，不开放 allow-same-origin。 / Runtime constitution HTML only runs directory scripts in isolated iframe and does not open allow-same-origin. */}
      <iframe
        className="runtime-constitution-frame"
        title={t("公民宪法")}
        sandbox="allow-scripts"
        srcDoc={doc.html}
      />
      <span className="runtime-constitution-hash" data-hash={doc.blake2256} />
    </section>
  );
}
