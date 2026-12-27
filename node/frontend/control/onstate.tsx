import {WindowNotice} from '../desktop/help';
import {sanitizeError} from '../client/tauri';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 点击模块入口后由节点启动对应模块并打开系统浏览器。

import { settingsApi as api } from "./api";
import type { OnStateModuleId } from "./types";
import { useState, type CSSProperties } from 'react';
import { useApplicationUpdates } from './update';

const modules: { id: OnStateModuleId | 'citizenpay'; title: string; icon?: string; iconClass?: string }[] = [
  { id: 'nrc', title: '国家储委会', iconClass: 'onstate-reserve-committee-icon' },
  { id: 'prc', title: '省储委会', iconClass: 'onstate-reserve-committee-icon' },
  { id: 'prb', title: '省储行', iconClass: 'onstate-reserve-bank-icon' },
  { id: 'courtyard', title: '总统府', iconClass: 'onstate-courtyard-icon' },
  { id: 'registry', title: '注册局', icon: 'M3 5h18v14H3z M7 14c0-3 6-3 6 0 M10 8a1.5 1.5 0 1 0 0 3a1.5 1.5 0 0 0 0-3 M16 10h2 M16 14h2' },
  { id: 'legislation', title: '立法院', iconClass: 'onstate-legislation-icon' },
  { id: 'judicial', title: '司法院', icon: 'M3 8l9-5 9 5z M5 11v7 M10 11v7 M14 11v7 M19 11v7 M3 21h18' },
  { id: 'citizenpay', title: '公民付' },
];

export function OnStatePlatformSection() {
  useTranslation();
  const { items: updates, updateModule } = useApplicationUpdates();
  const [openError, setOpenError] = useState('');
  const [opening, setOpening] = useState<OnStateModuleId[]>([]);
  const hostUpdate = updates.onstate;

  async function openModule(id: OnStateModuleId) {
    setOpenError('');
    setOpening(items => [...items, id]);
    try {
      await api.openOnStateModule(id);
    } catch (error) {
      setOpenError(sanitizeError(error));
    } finally {
      setOpening(items => items.filter(item => item !== id));
    }
  }

  return (
    <section className="onstate-platform-section" aria-label={t("链上中国")}>
      <section className="onstate-modules" aria-label={t("链上中国模块")}>
        {openError && <WindowNotice>{openError}</WindowNotice>}
        <div className="onapp-modules">
          {modules.filter(({ id }) => id !== 'citizenpay' || updates.citizenpay).map(({ id, title, icon, iconClass }) => {
            const update = updates[id];
            const run = () => {
              if (update) void updateModule(id);
              else if (id !== 'citizenpay') void openModule(id);
            };
            const titleLabel = t(title);
            return <div key={id} className="application-update-entry">
              <button type="button" className="onapp-open" data-module={id}
                disabled={opening.some(openingId => openingId === id) || update?.progress !== undefined} onClick={run}>
                <span className="onapp-icon" aria-hidden="true"
                  data-updating={update?.progress !== undefined || undefined}
                  style={{ '--module-progress': `${update?.progress ?? 0}%` } as CSSProperties}>
                  {iconClass ? <span className={`onstate-module-mark ${iconClass}`} />
                    : icon ? <svg className="onstate-module-mark" viewBox="0 0 24 24"><path d={icon} /></svg> : '◈'}
                </span>
                <span>{titleLabel}</span>
              </button>
              {update && <button className="application-update-action" type="button"
                aria-label={`${t('update')} ${titleLabel}`} disabled={update.progress !== undefined} onClick={run}>
                {update.progress === undefined ? t('update') : update.installing ? t('安装中') : `${update.progress}%`}
              </button>}
            </div>;
          })}
        </div>
        {hostUpdate && <button className="application-update-action" type="button"
          aria-label={`${t('update')} ${t('链上中国基础宿主')}`}
          disabled={hostUpdate.progress !== undefined} onClick={() => void updateModule('onstate')}>
          {t('链上中国基础宿主')} {hostUpdate.progress === undefined ? t('update')
            : hostUpdate.installing ? t('安装中') : `${hostUpdate.progress}%`}
        </button>}
      </section>
    </section>
  );
}
