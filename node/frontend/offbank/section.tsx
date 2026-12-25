import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 组织清算行列表、已知CID存储及详情和管理页面。

import { IdentityCidText } from '../client/identityCid';
import { institutionReadApi } from "../institution/api";
import { OffbankSettings } from "./settings";
import { offbankApi } from "./api";
import { OffbankAddPage } from "./register";
import { OffbankInstitutionDetailPage } from "../institution/institution-detail";
import { OtherAccountsListPage } from "../institution/other-accounts";
import type { OffbankView } from "./types";
import { OffbankAssignmentsPage } from "./assignments";
// 清算行 tab 主入口。视图状态机驱动机构查看/节点声明流程。
//
// 添加与声明共用一个弹窗，列表及机构详情保留在背景。
import { useEffect, useState, useCallback } from 'react';
import './styles.css';

const STORAGE_KEY = 'gmb-offbank-known-cids';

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

export function OffbankSection() {

  const [view, setView] = useState<OffbankView>({ kind: 'empty' });
  const [knownCids, setKnownCids] = useState<KnownCidEntry[]>(() => loadKnownCids());

  const goEmpty = useCallback(() => {
    setKnownCids(loadKnownCids());
    setView({ kind: 'empty' });
  }, []);

  const [adding,setAdding] = useState<{cid?:string}|null>(null);
  const [settingsCid,setSettingsCid]=useState<string|null>(null);
  const [setting,setSetting]=useState(false);
  useEffect(()=>{
    let live=true;
    offbankApi.settingsCid().then(cid=>{if(live)setSettingsCid(cid);}).catch(()=>{});
    return ()=>{live=false;};
  },[view]);
  const goAdd = useCallback(() => setAdding({}), []);

  const goInstitutionDetail = useCallback((cidNumber: string, fullName?: string) => {
    if (fullName) {
      saveKnownCid({ cidNumber, fullName });
      setKnownCids(loadKnownCids());
    }
    setView({ kind: 'institution-detail', cidNumber });
  }, []);

  return (
    <div className="governance-section offbank-section">
      {setting&&settingsCid ? <OffbankSettings cid={settingsCid} onBack={()=>setSetting(false)}/> : <>
      {settingsCid&&view.kind!=='empty'&&<div className="offbank-settings-shortcut">
        <button type="button" onClick={()=>setSetting(true)}>设置</button>
      </div>}
      {view.kind === 'empty' && (
        <EmptyView
          knownCids={knownCids}
          onAdd={goAdd}
          onSettings={settingsCid?()=>setSetting(true):undefined}
          onOpen={(s) => goInstitutionDetail(s.cidNumber, s.fullName)}
        />
      )}

      {view.kind === 'institution-detail' && (
        <OffbankInstitutionDetailPage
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
          onDeclareNode={(cid) => setAdding({cid})}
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
        <OffbankAssignmentsPage
          cidNumber={view.cidNumber}
          roles={view.roles}
          threshold={view.threshold}
          onBack={() => setView({ kind: 'institution-detail', cidNumber: view.cidNumber })}
        />
      )}

      {adding && <OffbankAddPage institutionCid={adding.cid} onClose={()=>setAdding(null)}
        onRegistered={candidate=>{
          goInstitutionDetail(candidate.cidNumber,candidate.fullName || candidate.cidNumber);
          setAdding(null);
        }}/>}
      </>}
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
  onSettings,
  onOpen,
}: {
  knownCids: KnownCidEntry[];
  onAdd: () => void;
  onSettings?: () => void;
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
        <div>
          <button className="primary-button" onClick={onAdd}>{t("+ 添加清算行")}</button>
          {onSettings&&<button type="button" onClick={onSettings}>设置</button>}
        </div>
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
