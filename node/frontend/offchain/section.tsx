import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 组织清算行列表、已知CID存储及详情和管理页面。 / Organize the list of clearing rows, known CID storage and details and management pages.

import { IdentityCidText } from '../client/identityCid';
import { sanitizeError } from "../client/tauri";
import { institutionReadApi } from "../institution/api";
import { ClearingBankAddPage } from "../institution/add-candidate";
import { ClearingBankInstitutionDetailPage } from "../institution/institution-detail";
import { OtherAccountsListPage } from "../institution/other-accounts";
import type { AccountWithBalance, EligibleClearingBankCandidate, InstitutionDetail } from "../institution/types";
import { offchainApi } from "./api";
import type { ClearingBankView } from "./types";
import { ClearingBankDeclareNodePage } from "./node-register";
import { ClearingBankAssignmentsPage } from "./assignments";
// 清算行 tab 主入口。视图状态机驱动机构查看/节点声明流程。 / The main entrance of the clearing line tab. View the state machine driver mechanism view/node declaration process.
//
// 状态机: / State machine:
//   empty                        列表 + ＋添加清算行 / Empty list + + add clearing row
//   add-input-cid               输入 cid_number 自动 debounce 搜索 CID 候选(不带"查询"按钮) / Add-input-cid enter cid_number automatically debounce to search for CID candidates (without "query" button)
//   check-multisig               链上查 Institutions[cid_number] / Check-multisig Check Institutions on the chain[cid_number]
//                                  ├─ 已存在 → institution-detail / ├─ Already exists → institution-detail
//                                  └─ 不存在 → 提示去 onchina 控制台创建机构(节点不承接创建) / └─ Does not exist → Prompt to go to the onchina console to create the institution (node does not undertake the creation)
//   institution-detail           机构详情 = 卡片栅格 + 折叠卡片(其他账户 / 岗位任职) + 节点信息 / Institution-detail Institution details = card grid + folding card (other accounts / position) + node information
//                                顶部按钮:未声明节点 → declare-node;已声明 → 内联展示节点信息 / Top button: undeclared node → declare-node; declared → inline display node information
//   other-accounts-list          子页:其他账户列表 / Other-accounts-list subpage: list of other accounts
//   assignments                  子页:岗位任职 / Assignments subpage: position
//   declare-node                 多签 Active 但本机未声明节点 → 填 RPC + 自测 + 签名声明 / Declare-node multi-sign Active but the local machine does not declare the node → fill in RPC + self-test + signature declaration

import { useEffect, useState, useCallback } from 'react';
import './styles.css';

const STORAGE_KEY = 'gmb-clearing-bank-known-cids';

type KnownCidEntry = { cidNumber: string; fullName: string };

function loadKnownCids(): KnownCidEntry[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (e): e is KnownCidEntry =>
        typeof e === 'object' && e !== null
        && typeof (e as { cidNumber?: unknown }).cidNumber === 'string'
        && typeof (e as { fullName?: unknown }).fullName === 'string',
    );
  } catch {
    return [];
  }
}

/// 把已确认链上存在(Institutions[cid_number] 已存在)的机构入条目加入本机已添加列表。 / Add the institutional entries that have been confirmed to exist on the chain (Institutions [cid_number] already exist) to the added list of this machine.
/// **不要**在用户只是选了候选时调本函数,否则若链上没有,EmptyView 会显示孤儿卡。 / **Don't** Adjust the function when the user only selects the candidate, otherwise if there is no function on the chain, EmptyView will display an orphan card.
export function saveKnownCid(entry: KnownCidEntry) {
  const list = loadKnownCids().filter((e) => e.cidNumber !== entry.cidNumber);
  list.unshift(entry);
  localStorage.setItem(STORAGE_KEY, JSON.stringify(list.slice(0, 50)));
}

/// 从本机已添加列表中删除指定 cid_number 条目(链上判定为 None 或用户主动移除时调)。 / Delete the specified cid_number entry from the local added list (the chain is judged as None or when the user actively removes it).
function removeKnownCid(cidNumber: string) {
  const list = loadKnownCids().filter((e) => e.cidNumber !== cidNumber);
  localStorage.setItem(STORAGE_KEY, JSON.stringify(list.slice(0, 50)));
}

export function ClearingBankSection() {

  const [view, setView] = useState<ClearingBankView>({ kind: 'empty' });
  const [knownCids, setKnownCids] = useState<KnownCidEntry[]>(() => loadKnownCids());

  const goEmpty = useCallback(() => {
    setKnownCids(loadKnownCids());
    setView({ kind: 'empty' });
  }, []);

  const goAdd = useCallback(() => setView({ kind: 'add-input-cid' }), []);

  const goCheckMultisig = useCallback((cidNumber: string, fullName: string) => {
    // **不在此处** saveKnownCid。用户只是选了候选,链上未必存在。 / **Not here** saveKnownCid. The user only selects the candidate, and it may not exist on the chain.
    // 只有 goInstitutionDetail(链上确认存在)才调 saveKnownCid。 / Only goInstitutionDetail (confirmed to exist on the chain) will adjust saveKnownCid.
    setView({ kind: 'check-multisig', cidNumber, fullName });
  }, []);

  const goInstitutionDetail = useCallback((cidNumber: string, fullName?: string) => {
    if (fullName) {
      saveKnownCid({ cidNumber, fullName });
      setKnownCids(loadKnownCids());
    }
    setView({ kind: 'institution-detail', cidNumber });
  }, []);

  return (
    <div className="governance-section clearing-bank-section">
      {view.kind === 'empty' && (
        <EmptyView
          knownCids={knownCids}
          onAdd={goAdd}
          onOpen={(s) => goInstitutionDetail(s.cidNumber, s.fullName)}
        />
      )}

      {view.kind === 'add-input-cid' && (
        <ClearingBankAddPage
          onBack={goEmpty}
          onSelectCandidate={(c) => goCheckMultisig(c.cidNumber, c.fullName)}
          onSelectKnownCid={(s) => goCheckMultisig(s, '')}
        />
      )}

      {view.kind === 'check-multisig' && (
        <CheckMultisigView
          cidNumber={view.cidNumber}
          fullName={view.fullName}
          onBack={goEmpty}
          onExists={() => goInstitutionDetail(view.cidNumber, view.fullName)}
        />
      )}

      {view.kind === 'institution-detail' && (
        <ClearingBankInstitutionDetailPage
          cidNumber={view.cidNumber}
          onBack={goEmpty}
          onOpenOtherAccounts={(detail) =>
            setView({
              kind: 'other-accounts-list',
              cidNumber: view.cidNumber,
              otherAccounts: detail.otherAccounts,
            })
          }
          onOpenAssignments={(detail) =>
            setView({
              kind: 'assignments',
              cidNumber: view.cidNumber,
              roles: detail.roles,
              threshold: detail.threshold,
            })
          }
          onDeclareNode={(cidNumber, fullName) =>
            setView({ kind: 'declare-node', cidNumber, fullName })
          }
        />
      )}

      {view.kind === 'other-accounts-list' && (
        <OtherAccountsListPage
          cidNumber={view.cidNumber}
          otherAccounts={view.otherAccounts}
          onBack={() => setView({ kind: 'institution-detail', cidNumber: view.cidNumber })}
        />
      )}

      {view.kind === 'assignments' && (
        <ClearingBankAssignmentsPage
          cidNumber={view.cidNumber}
          roles={view.roles}
          threshold={view.threshold}
          onBack={() => setView({ kind: 'institution-detail', cidNumber: view.cidNumber })}
        />
      )}

      {view.kind === 'declare-node' && (
        <ClearingBankDeclareNodePage
          cidNumber={view.cidNumber}
          fullName={view.fullName}
          onBack={goEmpty}
          onSuccess={() => goInstitutionDetail(view.cidNumber, view.fullName)}
        />
      )}
    </div>
  );
}

// ─── 子组件:空视图 + 已添加列表 ─── / ─── Subcomponent: empty view + added list ───
//
// 挂载时自愈本地脏数据 ——— 对每个 knownCid 条目调 / Self-healing local dirty data when mounting -- adjust for each knownCid entry
// fetchInstitutionDetail(cidNumber);链上 None 即从 localStorage 移除。 / fetchInstitutionDetail(cidNumber); None on the chain is removed from localStorage.
//
// 链查失败(网络/节点未运行)时**保留**条目(避免误删合法记录)。 / When the chain check fails (the network/node is not running), **retain ** the entry (to avoid deleting the legal record by mistake).
function EmptyView({
  knownCids: initialKnown,
  onAdd,
  onOpen,
}: {
  knownCids: KnownCidEntry[];
  onAdd: () => void;
  onOpen: (entry: KnownCidEntry) => void;
}) {
  useTranslation();
  const [knownCids, setKnownCids] = useState<KnownCidEntry[]>(initialKnown);

  useEffect(() => {
    let cancelled = false;
    const cleanup = async () => {
      const next: KnownCidEntry[] = [];
      for (const entry of initialKnown) {
        try {
          const detail = await institutionReadApi.fetchInstitutionDetail(entry.cidNumber);
          if (detail !== null) {
            next.push(entry); // 链上有(Pending / Active 都保留) / On the chain (Pending / Active are both reserved)
          } else {
            removeKnownCid(entry.cidNumber); // 链上明确不存在 → 移除孤儿 / It clearly does not exist on the chain → Remove the orphan
          }
        } catch {
          next.push(entry); // 链查失败保守保留 / Chain check failure conservative reservation
        }
      }
      if (!cancelled) setKnownCids(next);
    };
    cleanup();
    return () => {
      cancelled = true;
    };
  }, [initialKnown]);

  return (
    <>
      <div className="institution-list-header">
        <h2>{t("清算行")}</h2>
        <button className="primary-button" onClick={onAdd}>{t("+ 添加清算行")}</button>
      </div>
      {knownCids.length > 0 && (
        <div className="institution-row-grid">
          {knownCids.map((s) => (
            <div
              key={s.cidNumber}
              className="metric-card institution-row-card"
              role="button"
              tabIndex={0}
              onClick={() => onOpen(s)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') onOpen(s);
              }}
            >
              <span className="institution-card-index">→</span>
              <div>
                <strong>{s.fullName}</strong>
                <code className="institution-card-address" style={{ marginLeft: 8 }}><IdentityCidText value={s.cidNumber} /></code>
              </div>
            </div>
          ))}
        </div>
      )}
    </>
  );
}

// ─── 子组件:链上查机构是否已存在,已存在跳详情,不存在提示去 onchina 创建 ─── / ─── Subcomponent: Check whether the mechanism already exists on the chain, jump details already exist, there is no prompt to create onchina ───
function CheckMultisigView({
  cidNumber,
  fullName,
  onBack,
  onExists,
}: {
  cidNumber: string;
  fullName: string;
  onBack: () => void;
  onExists: () => void;
}) {
  useTranslation();
  const [error, setError] = useState<string | null>(null);
  const [missing, setMissing] = useState(false);

  useEffect(() => {
    let cancelled = false;
    setError(null);
    setMissing(false);
    institutionReadApi
      .fetchInstitutionDetail(cidNumber)
      .then((detail) => {
        if (cancelled) return;
        if (detail) onExists();
        else setMissing(true);
      })
      .catch((e) => {
        if (!cancelled) setError(sanitizeError(e));
      });
    return () => {
      cancelled = true;
    };
  }, [cidNumber, onExists]);

  return (
    <>
      <button className="back-button" onClick={onBack}>{t("← 返回")}</button>
      {error ? (
        <div className="error">{t(error ?? '')}</div>
      ) : missing ? (
        <div className="no-data">
          <IdentityCidText value={fullName || cidNumber} /> {t("链上尚未创建机构多签。机构创建已迁至 onchina 控制台,请由对应机构岗位人员在 onchina 完成创建并经投票生效后,再回本页声明清算行节点。")}</div>
      ) : (
        <p>{t("正在判定 ")}<IdentityCidText value={fullName || cidNumber} /> {t("链上多签状态…")}</p>
      )}
    </>
  );
}

// AccountWithBalance 来自 types(被 view kind 中的字段引用,确保 import 有效)。 / AccountWithBalance comes from types (referenced by the field in view kind to ensure that import is valid).
export type _Reexport = AccountWithBalance | EligibleClearingBankCandidate | InstitutionDetail;
