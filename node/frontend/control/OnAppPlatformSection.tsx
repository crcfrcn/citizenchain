// 显示已安装模块的图标和入口，默认启动在节点设置中管理。
import { Fragment, useEffect, useId, useRef, useState, type CSSProperties, type MouseEvent, type ReactNode } from 'react';
import { useApplicationUpdates } from './updateIndicator';
import { onAppApi, type OnAppModule } from './api';
import { t } from 'i18next';
import { useTranslation } from 'react-i18next';
import citizenLogo from '../../../assets/icons/citizenapp-mark.png';
import staffLogo from '../../../onapp/tuyustaff/tuyu_logo.png';

const mobilePlatforms = ['iOS', 'Android'] as const;
const staffPlatforms = [...mobilePlatforms, 'macOS', 'Windows'] as const;

const mobileApps = [
  { id: 'citizenapp', title: 'citizenTab' },
  { id: 'citizenwallet', title: 'citizenWallet' },
];

type DownloadEntryProps = {
  id: string;
  title: string;
  icon: ReactNode;
  platforms: readonly string[];
};

function DownloadEntry({ id, title, icon, platforms }: DownloadEntryProps) {
  useTranslation();
  const dialog = useRef<HTMLDialogElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const dialogId = useId();
  const [state, setState] = useState<'closed' | 'platforms' | 'unpublished'>('closed');

  function showPlatforms(event: MouseEvent<HTMLButtonElement>) {
    const panel = dialog.current;
    if (!panel || panel.open) return;
    const anchor = event.currentTarget.getBoundingClientRect();
    setState('platforms');
    panel.style.removeProperty('--onapp-popover-space');
    panel.showModal();
    const { width, height } = panel.getBoundingClientRect();
    const anchorX = anchor.left + anchor.width / 2;
    const inset = 12;
    const gap = 8;
    const left = Math.max(inset, Math.min(anchorX - width / 2, window.innerWidth - width - inset));
    const spaceBelow = window.innerHeight - anchor.bottom - gap - inset;
    const spaceAbove = anchor.top - gap - inset;
    const below = spaceBelow >= height || spaceBelow >= spaceAbove;
    panel.dataset.placement = below ? 'below' : 'above';
    panel.style.left = `${left}px`;
    panel.style.top = below ? `${anchor.bottom + gap}px` : '';
    panel.style.bottom = below ? '' : `${window.innerHeight - anchor.top + gap}px`;
    panel.style.setProperty('--onapp-popover-arrow-x', `${Math.max(16, Math.min(anchorX - left, width - 16))}px`);
    panel.style.setProperty('--onapp-popover-space', `${Math.max(0, below ? spaceBelow : spaceAbove)}px`);
    // 打开时焦点在弹窗内容，按 Tab 后才显示平台按钮的键盘焦点。
    content.current?.focus({ preventScroll: true });
  }

  return <>
    <button ref={trigger} className="onapp-open" data-module={id} type="button"
      aria-haspopup="dialog" aria-controls={dialogId} aria-expanded={state !== 'closed'} onClick={showPlatforms}>
      <span className="onapp-icon">{icon}</span>
      <span>{t(title)}</span>
    </button>
    <dialog ref={dialog} id={dialogId} className="onapp-download-popover" aria-label={t(title)}
      onClick={event => { if (event.target === event.currentTarget) event.currentTarget.close(); }}
      onClose={() => { setState('closed'); trigger.current?.focus(); }}>
      <div ref={content} tabIndex={-1} className="onapp-download-options">
        <div className="onapp-download-platforms">
          {platforms.map(platform => <button key={platform} type="button" onClick={() => setState('unpublished')}>
            <span>{t(title)}</span>
            <span>{platform}</span>
          </button>)}
        </div>
        {state === 'unpublished' && <p role="status">{t('{{v0}}尚未正式发布，敬请期待。', { v0: t(title) })}</p>}
      </div>
    </dialog>
  </>;
}

export function OnAppPlatformSection() {
  const { items: updates, updateModule } = useApplicationUpdates();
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

  // 下载入口独立于已安装模块。存在私权机构时紧随其后。
  const privateIndex = modules.findIndex(module => module.id === 'private');
  const mobileEntries = mobileApps.map(app => <DownloadEntry key={app.id} {...app}
    icon={<img alt="" src={citizenLogo} width="48" height="48" />} platforms={mobilePlatforms} />);

  return <section className="onapp-section" aria-label={t('链上应用')}>
    <div className="onapp-modules">
      {modules.map((module, index) => {
        const update = updates[module.id];
        const run = () => { void (update ? updateModule(module.id) : open(module.id)); };
        return <Fragment key={module.id}>
          <div className="application-update-entry">
            <button className="onapp-open" type="button" data-module={module.id}
              disabled={opening.includes(module.id) || update?.progress !== undefined} onClick={run}>
              <span className="onapp-icon" data-updating={update?.progress !== undefined || undefined}
                style={{ '--module-progress': `${update?.progress ?? 0}%` } as CSSProperties}>
                <img alt="" src={module.iconData} width="52" height="52" />
              </span>
              <span>{t(module.name)}</span>
            </button>
            {update && <button className="application-update-action" type="button"
              disabled={update.progress !== undefined} onClick={run}
              aria-label={`${t('更新')} ${t(module.name)}`}>
              {update.progress === undefined ? t('更新') : update.installing ? t('更新中') : `${update.progress}%`}
            </button>}
          </div>
          {index === privateIndex && mobileEntries}
        </Fragment>;
      })}
      {updates.onapp && <div className="application-update-entry">
        <button className="onapp-open" type="button" data-module="onapp"
          disabled={updates.onapp.progress !== undefined} onClick={() => void updateModule('onapp')}>
          <span className="onapp-icon" data-updating={updates.onapp.progress !== undefined || undefined}
            style={{ '--module-progress': `${updates.onapp.progress ?? 0}%` } as CSSProperties}>◈</span>
          <span>{t('链上应用基础宿主')}</span>
        </button>
        <button className="application-update-action" type="button" disabled={updates.onapp.progress !== undefined}
          onClick={() => void updateModule('onapp')}>
          {updates.onapp.progress === undefined ? t('更新') : updates.onapp.installing ? t('更新中') : `${updates.onapp.progress}%`}
        </button>
      </div>}
      {privateIndex === -1 && mobileEntries}
      <DownloadEntry id="tuyustaff" title="途遇员工端"
        icon={<img alt="" src={staffLogo} width="52" height="52" />} platforms={staffPlatforms} />
    </div>
  </section>;
}
