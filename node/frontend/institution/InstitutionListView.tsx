import {WindowNotice} from '../desktop/MetricHelp';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 展示机构目录并打开机构详情。 / Display the institutional directory and open the institutional details.

import { councilApi, useDesktopReads } from './council';
import { sanitizeError } from "../client/tauri";
import type { GovernanceOverview, InstitutionListItem } from "./council";
// 机构列表：按 orgTypeFilter 过滤显示省储委会或省储行，点击进入详情。 / List of institutions: Filter and display the Provincial Reserve Committee or Provincial Reserve Bank by orgTypeFilter, click to enter the details.
import { useEffect, useState } from 'react';

type Props = {
  onSelect: (cidNumber: string) => void;
  /** 按机构类型过滤：1=省储委会, 2=省储行。不传则显示全部。 / Filter by institution type: 1 = Provincial Reserve Bank, 2 = Provincial Reserve Bank. If it is not transmitted, it will show all. */
  orgTypeFilter?: number;
};

export function InstitutionListView({ onSelect, orgTypeFilter }: Props) {
  useTranslation();
  const {reads} = useDesktopReads();
  const [data, setData] = useState<GovernanceOverview | null>(() => reads.peek('overview') ?? null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(!data);

  useEffect(() => {
    reads.read('overview', 0, councilApi.getGovernanceOverview)
      .then((overview) => {
        setData(overview);
        setError(null);
      })
      .catch((e) => setError(sanitizeError(e)))
      .finally(() => setLoading(false));
  }, [reads]);

  if (loading) {
    return <div className="governance-section"><p>{t("加载中…")}</p></div>;
  }

  if (error) {
    return (
      <div className="governance-section">
        <WindowNotice>{t(error ?? '')}</WindowNotice>
      </div>
    );
  }

  if (!data) return null;

  // 根据 orgTypeFilter 选择要显示的机构列表 / Select the list of institutions to be displayed according to orgTypeFilter
  let items: InstitutionListItem[];
  if (orgTypeFilter === 1) {
    items = data.provincialCouncils;
  } else if (orgTypeFilter === 2) {
    items = data.provincialBanks;
  } else {
    items = [
      ...data.nationalCouncils,
      ...data.provincialCouncils,
      ...data.provincialBanks,
    ];
  }

  return (
    <div className="governance-section institution-list-view">
      {data.warning && <WindowNotice tone="warning">{t(data.warning ?? '')}</WindowNotice>}
      <div className="institution-grid">
        {items.map((item) => (
          <div
            key={item.cidNumber}
            className="institution-card"
            onClick={() => onSelect(item.cidNumber)}
          >
            <div className="institution-card-name">{item.shortName}</div>
            <div className="institution-card-meta">
              <span className="institution-card-type">{t(item.orgTypeLabel)}</span>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
