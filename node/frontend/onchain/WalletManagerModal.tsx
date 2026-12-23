import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 管理桌面钱包目录、名称、当前选择及确认删除交互。 / Manage the desktop wallet directory, name, current selection and confirmation deletion interaction.

import { accountIdToCc58, ADDRESS_INPUT_PLACEHOLDER } from "../client/cc58";
import { sanitizeError } from "../client/tauri";
import { AddressScanModal } from "../desktop/scanner";
import { transactionApi as api } from "./api";
import type { SignMode, Wallet, WalletStore, WalletBalanceState } from "./types";

import scanIcon from "../../../assets/icons/scan.svg?url";
import { useState, useEffect, useRef } from 'react';

type Props = {
  wallets: Wallet[];
  activeAccountId: string | null;
  onClose: () => void;
  onUpdate: (store: WalletStore) => void;
  /** 选中钱包后回调，传回该账户的余额状态。 / After selecting the wallet, call back and return the balance status of the account. */
  onSelect: (wallet: Wallet, balance: WalletBalanceState) => void;
};

function signModeLabel(signMode: SignMode): string {
  switch (signMode) {
    case 'hot':
      return '热钱包';
    case 'cold':
      return '冷钱包';
    default:
      throw new Error(t("不支持的 signMode: {{v0}}", {v0: String(signMode)}));
  }
}

function limitWalletName(value: string): string {
  // 与后端 chars() 一致计数，原生 maxLength 会把非BMP字符计为两个。 / Counting in the same way as the back-end chars(), the native maxLength will count non-BMP characters into two.
  return Array.from(value).slice(0, 10).join('');
}

/** 分 → 千分位元 / Points → thousand bits */
function fenToYuan(fenStr: string): string {
  const fen = BigInt(fenStr);
  const neg = fen < 0n;
  const abs = neg ? -fen : fen;
  const yuan = abs / 100n;
  const rem = abs % 100n;
  const yuanStr = yuan.toString().replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  const dec = rem.toString().padStart(2, '0');
  return `${neg ? '-' : ''}${yuanStr}.${dec}`;
}

export function WalletManagerModal({ wallets, activeAccountId, onClose, onUpdate, onSelect }: Props) {
  useTranslation();
  const [name, setName] = useState('');
  const [address, setAddress] = useState('');
  const [adding, setAdding] = useState(false);
  const [showScan, setShowScan] = useState(false);
  const [confirmDeleteAccountId, setConfirmDeleteAccountId] = useState<string | null>(null);
  const deleting = useRef(false);
  const [deletePending, setDeletePending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // 每个钱包的余额缓存以唯一 account_id 为键。 / The balance cache of each wallet takes the unique account_id as the key.
  const [balances, setBalances] = useState<Record<string, WalletBalanceState>>({});

  // 加载所有钱包余额 / Load all wallet balances
  useEffect(() => {
    let cancelled = false;
    setBalances({});
    for (const w of wallets) {
      api.getWalletBalance(w.accountId)
        .then((b) => {
          if (!cancelled) setBalances((prev) => ({ ...prev, [w.accountId]: { status: 'ready', balance: b ?? '0' } }));
        })
        .catch((e) => {
          if (!cancelled) setBalances((prev) => ({ ...prev, [w.accountId]: { status: 'error', message: sanitizeError(e) } }));
        });
    }
    return () => { cancelled = true; };
  }, [wallets]);

  const handleSelectWallet = async (wallet: Wallet) => {
    try {
      const store = await api.setActiveWallet(wallet.accountId);
      onUpdate(store);
      onSelect(wallet, balances[wallet.accountId] ?? { status: 'loading' });
      onClose();
    } catch (e) {
      setError(sanitizeError(e));
    }
  };

  const handleDeleteClick = async (accountId: string) => {
    if (deleting.current || !wallets.some((w) => w.accountId === accountId && w.signMode === 'cold')) return;
    if (confirmDeleteAccountId === accountId) {
      deleting.current = true;
      setDeletePending(true);
      setError(null);
      try {
        const store = await api.removeWallet(accountId);
        onUpdate(store);
        setConfirmDeleteAccountId(null);
      } catch (e) {
        setError(sanitizeError(e));
      } finally {
        deleting.current = false;
        setDeletePending(false);
      }
    } else {
      setConfirmDeleteAccountId(accountId);
    }
  };

  const handleAdd = async () => {
    if (!name.trim() || !address.trim()) return;
    setAdding(true);
    setError(null);
    try {
      await api.addWallet(name.trim(), address.trim());
      const store = await api.getWallets();
      onUpdate(store);
      setName('');
      setAddress('');
    } catch (e) {
      setError(sanitizeError(e));
    } finally {
      setAdding(false);
    }
  };

  return (
    <div className="wallet-manager-modal-mask" onClick={onClose}>
      <div className="wallet-manager-modal" onClick={(e) => e.stopPropagation()}>
        <header className="wallet-manager-header">
          <button
            className="wallet-manager-add"
            disabled={adding || !name.trim() || !address.trim()}
            onClick={handleAdd}
          >
            {adding ? t("添加中...") : t("添加")}
          </button>
          <h3>{t("钱包管理")}</h3>
          <button type="button" className="wallet-manager-close" onClick={onClose} aria-label={t("关闭钱包管理")}>&times;</button>
        </header>

        {error && <WindowNotice>{t(error ?? '')}</WindowNotice>}

        <div className="wallet-manager-body">
          <div className="wallet-manager-content">
            {/* 添加区（上方，与列表共用滚动宽度） / Add area (above, share the scrolling width with the list) */}
            <div className="wallet-add-section-top">
              <input
                type="text"
                placeholder={t("请输入钱包名称")}
                value={name}
                onChange={(e) => setName((e.nativeEvent as InputEvent).isComposing
                  ? e.target.value : limitWalletName(e.target.value))}
                onCompositionEnd={(e) => setName(limitWalletName(e.currentTarget.value))}
                className="wallet-add-input"
              />
              <input
                type="text"
                placeholder={t(ADDRESS_INPUT_PLACEHOLDER ?? '')}
                value={address}
                onChange={(e) => setAddress(e.target.value)}
                className="wallet-add-input"
              />
              <button type="button" className="scan-icon-btn" onClick={() => setShowScan(true)} title={t("扫码填入")}>
                <span aria-hidden="true" style={{display:"inline-block",width:18,height:18,backgroundColor:"currentColor",maskImage:`url("${scanIcon}")`,WebkitMaskImage:`url("${scanIcon}")`,maskSize:"contain",WebkitMaskSize:"contain",maskRepeat:"no-repeat",WebkitMaskRepeat:"no-repeat"}} />
              </button>
            </div>
            {showScan && (
              <AddressScanModal
                onResult={(result) => { setAddress(result.cc58Address); setShowScan(false); }}
                onClose={() => setShowScan(false)}
              />
            )}

            {/* 分割线 / Dividing line */}
            <hr className="wallet-divider" />

            {/* 钱包列表（下方，可滚动） / List of wallets (below, scrollable) */}
            <div className="wallet-list-scroll">
              {wallets.length === 0 && (
                <p style={{ color: 'var(--text-muted)', textAlign: 'center' }}>{t("暂无钱包")}</p>
              )}
              {wallets.map((w) => {
                const bal = balances[w.accountId];
                return (
                  <div
                    key={w.accountId}
                    className={`wallet-row ${w.accountId === activeAccountId ? 'active' : ''}`}
                  >
                    {w.signMode === 'cold' ? (
                      <button
                        type="button"
                        className={`wallet-radio cold ${confirmDeleteAccountId === w.accountId ? 'confirm' : ''}`}
                        aria-label={t("{{v0}}{{v1}}", {v0: confirmDeleteAccountId === w.accountId ? t('确认删除') : t('删除'), v1: w.name})}
                        disabled={deletePending}
                        onClick={(e) => { e.stopPropagation(); void handleDeleteClick(w.accountId); }}
                      />
                    ) : <input
                      type="radio"
                      checked={w.accountId === activeAccountId}
                      readOnly
                      className={`wallet-radio ${w.signMode}`}
                      title={t(signModeLabel(w.signMode) ?? '')}
                      aria-label={`${w.name}（${t(signModeLabel(w.signMode))}）`}
                      tabIndex={-1}
                      onClick={(e) => e.preventDefault()}
                    />}
                    <button type="button" className="wallet-row-select" onClick={() => handleSelectWallet(w)}>
                      <span className="wallet-row-name">{w.name}</span>
                      <span className="wallet-row-address">{accountIdToCc58(w.accountId)}</span>
                      <span className="wallet-row-balance" title={bal?.status === 'error' ? bal.message : undefined}>
                        {bal?.status === 'ready' ? t("{{v0}} 元", {v0: fenToYuan(bal.balance)})
                          : bal?.status === 'error' ? t("查询失败") : t("查询中...")}
                      </span>
                    </button>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
