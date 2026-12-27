import {WindowNotice} from '../desktop/help';
import {sanitizeError} from '../client/tauri';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 点击模块入口后由节点启动对应模块并打开系统浏览器。

import { MetricHelp } from "../desktop/help";
import { settingsApi as api } from "./api";
import type { OnStateModuleId } from "./types";
import { useState, type CSSProperties } from 'react';
import { useApplicationUpdates } from './update';

const modules: { id: OnStateModuleId; title: string; description: string; icon?: string; iconClass?: string }[] = [
  { id: 'nrc', title: '国家储委会', description: '', iconClass: 'onstate-reserve-committee-icon' },
  { id: 'prc', title: '省储委会', description: '', iconClass: 'onstate-reserve-committee-icon' },
  { id: 'prb', title: '省储行', description: '', iconClass: 'onstate-reserve-bank-icon' },
  { id: 'courtyard', title: '总统府', description: '总统府任免与机构管理', iconClass: 'onstate-courtyard-icon' },
  { id: 'registry', title: '注册局', description: '公民和机构登记、资料管理', icon: 'M3 5h18v14H3z M7 14c0-3 6-3 6 0 M10 8a1.5 1.5 0 1 0 0 3a1.5 1.5 0 0 0 0-3 M16 10h2 M16 14h2' },
  { id: 'legislation', title: '立法院', description: '查看立法提案，按权限发起或表决', iconClass: 'onstate-legislation-icon' },
  { id: 'judicial', title: '司法院', description: '司法院工作台、机构资料和管理员', icon: 'M3 8l9-5 9 5z M5 11v7 M10 11v7 M14 11v7 M19 11v7 M3 21h18' },
];

const REGISTRY_HELP = [
  '身份注册局由1个联邦注册局节点+每个市一个市注册局节点组成，且平行去中心化。',
  '注册局负责公民身份注册和机构身份注册，机构身份为公权、私权、盈利、非盈利等。',
  '首次登记链上投票身份的公民，将获得认证奖励，奖励由公民发行模块发行公民币奖励。',
  '可获得奖励的总量为1,443,497,378个，前14,436,417个登记的公民，每人奖励9999.00元。',
  '第14,436,417个之后登记的公民，每人奖励999.00元，超过奖励总量后永久停止发行。',
  '登记链上投票公民身份指在任意注册局注册公民身份，且投票身份必须公开选区、身份状态和有效期。',
];

export function OnStatePlatformSection() {
  useTranslation();
  const { items: updates, updateModule } = useApplicationUpdates();
  const [openError, setOpenError] = useState('');
  const [opening, setOpening] = useState<OnStateModuleId[]>([]);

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
        <div className="onstate-module-grid">
          {[
            ...modules,
            ...([{ id: 'onstate', title: '链上中国基础宿主' }, { id: 'citizenpay', title: '公民付' }] as const)
              .filter(({ id }) => updates[id]).map(item => ({ ...item, description: '', icon: undefined, iconClass: undefined })),
          ].map(({ id, title, description, icon, iconClass }) => {
            const update = updates[id];
            const run = () => {
              if (update) void updateModule(id);
              else if (id !== 'onstate' && id !== 'citizenpay') void openModule(id);
            };
            const titleLabel = t(title);
            return <div key={id} className="application-update-entry">
              <div className="onstate-module">
                <button type="button" className="onstate-module-open"
                  aria-label={description ? `${title} ${description}` : titleLabel}
                  disabled={opening.some(idOpening => idOpening === id) || update?.progress !== undefined}
                  onClick={run} />
                <span className="onstate-module-icon" aria-hidden="true"
                  data-updating={update?.progress !== undefined || undefined}
                  style={{ '--module-progress': `${update?.progress ?? 0}%` } as CSSProperties}>
                  {iconClass ? <span className={iconClass} />
                    : icon ? <svg viewBox="0 0 24 24"><path d={icon} /></svg> : '◈'}
                </span>
                <span className="onstate-module-copy">
                  <span className="onstate-module-title">
                    <strong>{titleLabel}</strong>
                    {id === 'registry' && <MetricHelp title={t("身份注册局说明")} items={REGISTRY_HELP} />}
                  </span>
                  {description && <span>{t(description)}</span>}
                </span>
                <span aria-hidden="true" className="onstate-module-arrow">↗</span>
              </div>
              {update && <button className="application-update-action" type="button"
                aria-label={`${t('update')} ${titleLabel}`} disabled={update.progress !== undefined} onClick={run}>
                {update.progress === undefined ? t('update') : update.installing ? t('安装中') : `${update.progress}%`}
              </button>}
            </div>;
          })}
        </div>
      </section>
    </section>
  );
}
