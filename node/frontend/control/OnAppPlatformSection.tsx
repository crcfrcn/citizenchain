// 显示已安装模块的图标和入口，默认启动在节点设置中管理。
import { useEffect, useState } from 'react';
import { onAppApi, type OnAppModule } from './api';
import { t } from 'i18next';

export function OnAppPlatformSection() {
  const [modules, setModules] = useState<OnAppModule[]>([]);
  const [opening, setOpening] = useState<string[]>([]);

  useEffect(() => {
    let active = true;
    onAppApi.modules().then(items => {
      if (active) setModules(items);
    }).catch(error => {
      console.error('读取链上应用模块失败', error);
    });
    return () => { active = false; };
  }, []);

  async function open(id: string) {
    setOpening(items => [...items, id]);
    try {
      await onAppApi.open(id);
    } catch (error) {
      console.error('打开链上应用模块失败', id, error);
    } finally {
      setOpening(items => items.filter(item => item !== id));
    }
  }

  return <section className="onapp-section" aria-label={t('链上应用')}>
    <div className="onapp-modules">
      {modules.map(module => <button className="onapp-open" key={module.id} type="button" data-module={module.id}
        disabled={opening.includes(module.id)} onClick={() => { void open(module.id); }}>
        <span className="onapp-icon"><img alt="" src={module.iconData} width="52" height="52" /></span>
        <span>{t(module.name)}</span>
      </button>)}
    </div>
  </section>;
}
