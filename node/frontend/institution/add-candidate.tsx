import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 搜索和添加清算行候选机构。 / Search and add the liquidation line candidate institutions.

import { IdentityCidText } from '../client/identityCid';
import { sanitizeError } from "../client/tauri";
import { institutionReadApi } from "./api";
import type { EligibleClearingBankCandidate } from "./types";
// "添加清算行"页:输入 cid_number / 关键字 → debounce 自动搜 CID 候选 → 选中即进入下一步。 / "Add Clearing Line" page: Enter cid_number / keyword → debounce automatically search CID candidates → select to enter the next step.
// 回车直接选第一个候选,cidNumber 字符串透传,链上判定由 check-multisig 视图统一处理。 / The return car directly selects the first candidate, the cidNumber string is transmitted, and the on-chain judgment is processed by the check-multisig view.

import { useEffect, useState } from 'react';

type Props = {
  onBack: () => void;
  onSelectCandidate: (c: EligibleClearingBankCandidate) => void;
  /** 已知 cid_number 直接进入下一步(empty 视图列表 → 直接 check-multisig)。 / Known cid_number goes directly to the next step (empty view list → directly check-multisig). */
  onSelectKnownCid: (cidNumber: string) => void;
};

export function ClearingBankAddPage({ onBack, onSelectCandidate, onSelectKnownCid: _onSelectKnownCid }: Props) {
  useTranslation();
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<EligibleClearingBankCandidate[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // 输入防抖 300ms 后调 CID / Input anti-shake 300ms rear adjustment CID
  useEffect(() => {
    if (query.trim().length === 0) {
      setResults([]);
      setError(null);
      return;
    }
    setLoading(true);
    setError(null);
    const timer = setTimeout(async () => {
      try {
        const r = await institutionReadApi.searchEligibleClearingBanks(query.trim(), 20);
        setResults(r);
      } catch (e) {
        setError(sanitizeError(e));
      } finally {
        setLoading(false);
      }
    }, 300);
    return () => clearTimeout(timer);
  }, [query]);

  return (
    <>
      <button className="back-button" onClick={onBack}>{t("← 返回")}</button>
      <div className="institution-list-header">
        <h2>{t("添加清算行")}</h2>
      </div>
      <div className="form-group">
        <input
          autoFocus
          type="text"
          placeholder={t("身份CID号或机构名称关键字(自动搜索)")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            // 回车选中第一个候选(无候选时静默) / Return to select the first candidate (silence when there is no candidate)
            if (e.key === 'Enter' && results.length > 0) onSelectCandidate(results[0]);
          }}
        />
      </div>

      {loading && <p>{t("搜索中…")}</p>}
      {error && <div className="error">{t(error ?? '')}</div>}

      {!loading && results.length > 0 && (
        <div className="institution-row-grid">
          {results.map((r) => (
            <div
              key={r.cidNumber}
              className="metric-card institution-row-card"
              role="button"
              tabIndex={0}
              onClick={() => onSelectCandidate(r)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') onSelectCandidate(r);
              }}
            >
              <strong>{r.fullName}</strong>
              <code className="institution-card-address"><IdentityCidText value={r.cidNumber} /></code>
            </div>
          ))}
        </div>
      )}

      {!loading && query.trim() && results.length === 0 && !error && (
        <p className="no-data">{t("没有匹配的清算行候选。可能机构未在 CID 注册,或不属于资格白名单。")}</p>
      )}
    </>
  );
}
