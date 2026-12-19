import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
// 点击模块入口后由节点启动对应模块并打开系统浏览器。

import { MetricHelp } from "../desktop/MetricHelp";
import { settingsApi as api } from "./api";
import type { OnStateModuleId } from "./types";
import { useState } from 'react';

const modules: { id: OnStateModuleId; title: string; description: string; icon: string }[] = [
  { id: 'registry', title: '注册局', description: '公民和机构登记、资料管理', icon: 'M3 5h18v14H3z M7 14c0-3 6-3 6 0 M10 8a1.5 1.5 0 1 0 0 3a1.5 1.5 0 0 0 0-3 M16 10h2 M16 14h2' },
  { id: 'legislation', title: '立法院', description: '查看立法提案，按权限发起或表决', icon: 'M6 3h8l4 4v14H6z M14 3v5h4 M9 12h6 M9 16h6' },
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
  const [opening, setOpening] = useState<OnStateModuleId[]>([]);

  async function openModule(id: OnStateModuleId) {
    setOpening(items => [...items, id]);
    try {
      await api.openOnStateModule(id);
    } catch (error) {
      console.error('打开链上中国模块失败', id, error);
    } finally {
      setOpening(items => items.filter(item => item !== id));
    }
  }

  return (
    <section className="onstate-platform-section" aria-label={t("链上中国")}>
      <section className="onstate-modules" aria-label={t("链上中国模块")}>
        <div className="onstate-module-grid">
          {modules.map(({ id, title, description, icon }) => (
            <div key={id} className="onstate-module">
              <button
                type="button"
                className="onstate-module-open"
                aria-label={`${title} ${description}`}
                disabled={opening.includes(id)}
                onClick={() => void openModule(id)}
              />
              <span className="onstate-module-icon" aria-hidden="true">
                <svg viewBox="0 0 24 24"><path d={icon} /></svg>
              </span>
              <span className="onstate-module-copy">
                <span className="onstate-module-title">
                  <strong>{t(title ?? '')}</strong>
                  {id === 'registry' && <MetricHelp title={t("身份注册局说明")} items={REGISTRY_HELP} />}
                </span>
                <span>{t(description ?? '')}</span>
              </span>
              <span aria-hidden="true" className="onstate-module-arrow">↗</span>
            </div>
          ))}
        </div>
      </section>
    </section>
  );
}
