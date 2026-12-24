import {WindowNotice} from '../desktop/MetricHelp';
import {sanitizeError} from '../client/tauri';
// 显示已安装模块的图标和入口，默认启动在节点设置中管理。
import { Fragment, useEffect, useId, useRef, useState, type CSSProperties, type MouseEvent, type ReactNode } from 'react';
import { useApplicationUpdates } from './updateIndicator';
import { onAppApi, type OnAppModule } from './api';
import { t } from 'i18next';
import { useTranslation } from 'react-i18next';
import citizenLogo from '../../../assets/icons/citizenapp-mark.png';
import tuyuLogo from '../../../assets/icons/tuyu-mark.png';

// 保留原品牌图形，只将工作端图片的绿色底映射为橙色；白色和透明度保持不变。
function WorkIcon() {
  const filterId=useId();
  return <svg width="50" height="50" viewBox="0 0 500 500" aria-hidden="true">
    <defs><filter id={filterId} colorInterpolationFilters="sRGB">
      <feColorMatrix type="matrix" values="0.0980392157 0 0 0 0.9019607843 0 1.448 0 0 -0.448 0 0 1.3529411765 0 -0.3529411765 0 0 0 1 0" />
    </filter></defs>
    <image href={tuyuLogo} width="500" height="500" filter={`url(#${filterId})`} />
  </svg>;
}

const mobilePlatforms = ['iOS', 'Android'] as const;
const workPlatforms = [...mobilePlatforms, 'macOS', 'Windows'] as const;

// 独立移动产品依次排列在私权机构之后。
const mobileApps = [
  { id: 'tuyulove', title: '途遇' },
  { id: 'citizenapp', title: 'citizenTab' },
  { id: 'citizenwallet', title: 'citizenWallet' },
];

type DownloadEntryProps = {
  id: string;
  title: string;
  icon: ReactNode;
  platforms: readonly string[];
};

// 圆角外框与箭头共用一条闭合路径，肩部沿面板边缘连续过渡。
function drawPopoverOutline(panel: HTMLDialogElement, outline: SVGPathElement) {
  if (!panel.open) return;
  const { width, height } = panel.getBoundingClientRect();
  const arrowX = Number.parseFloat(panel.style.getPropertyValue('--onapp-popover-arrow-x'));
  const radius = 12;
  if (width < 2 * radius || height < 2 * radius || !Number.isFinite(arrowX)) return;

  const edge = 0.5;
  const right = width - edge;
  const bottom = height - edge;
  const start = Math.max(edge + radius, arrowX - 14);
  const end = Math.min(right - radius, arrowX + 14);
  const leftScale = (arrowX - start) / 14;
  const rightScale = (end - arrowX) / 14;
  outline.setAttribute('d', [
    `M${edge + radius} ${edge} H${start}`,
    `C${arrowX - 10 * leftScale} ${edge} ${arrowX - 7.6 * leftScale} -1.2 ${arrowX - 4.9 * leftScale} -3.8`,
    `L${arrowX - 2.4 * leftScale} -6.3 Q${arrowX} -8.5 ${arrowX + 2.4 * rightScale} -6.3`,
    `L${arrowX + 4.9 * rightScale} -3.8 C${arrowX + 7.6 * rightScale} -1.2 ${arrowX + 10 * rightScale} ${edge} ${end} ${edge}`,
    `H${right - radius} A${radius} ${radius} 0 0 1 ${right} ${edge + radius}`,
    `V${bottom - radius} A${radius} ${radius} 0 0 1 ${right - radius} ${bottom}`,
    `H${edge + radius} A${radius} ${radius} 0 0 1 ${edge} ${bottom - radius}`,
    `V${edge + radius} A${radius} ${radius} 0 0 1 ${edge + radius} ${edge} Z`,
  ].join(' '));
  if (panel.dataset.placement === 'above') {
    outline.setAttribute('transform', `translate(0 ${height}) scale(1 -1)`);
  } else {
    outline.removeAttribute('transform');
  }
}

function DownloadEntry({ id, title, icon, platforms }: DownloadEntryProps) {
  useTranslation();
  const dialog = useRef<HTMLDialogElement>(null);
  const outline = useRef<SVGPathElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const dialogId = useId();
  const [state, setState] = useState<'closed' | 'platforms' | 'unpublished'>('closed');

  useEffect(() => {
    const panel = dialog.current;
    const path = outline.current;
    if (!panel || !path || typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(() => drawPopoverOutline(panel, path));
    observer.observe(panel);
    return () => observer.disconnect();
  }, []);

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
    if (outline.current) drawPopoverOutline(panel, outline.current);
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
      <svg className="onapp-download-outline" aria-hidden="true" focusable="false">
        <path ref={outline} />
      </svg>
      <div ref={content} tabIndex={-1} className="onapp-download-options">
        <div className="onapp-download-platforms">
          {platforms.map(platform => <button key={platform} type="button" onClick={() => setState('unpublished')}>
            <span>{t(title)}</span>
            <span>{platform}</span>
          </button>)}
        </div>
        {state === 'unpublished' && <WindowNotice tone="info">{t('{{v0}}尚未正式发布，敬请期待。', { v0: t(title) })}</WindowNotice>}
      </div>
    </dialog>
  </>;
}

export function OnAppPlatformSection() {
  const { items: updates, updateModule } = useApplicationUpdates();
  const [modules, setModules] = useState<OnAppModule[]>([]);
  const [openError, setOpenError] = useState('');
  const [opening, setOpening] = useState<string[]>([]);

  useEffect(() => {
    let active = true;
    onAppApi.modules().then(items => {
      if (active) setModules(items);
    }).catch(error => {
      setOpenError(sanitizeError(error));
    });
    return () => { active = false; };
  }, []);

  async function open(id: string) {
    setOpenError('');
    setOpening(items => [...items, id]);
    try {
      await onAppApi.open(id);
    } catch (error) {
      setOpenError(sanitizeError(error));
    } finally {
      setOpening(items => items.filter(item => item !== id));
    }
  }

  // 下载入口独立于已安装模块。存在私权机构时紧随其后。
  const privateIndex = modules.findIndex(module => module.id === 'private');
  const mobileEntries = mobileApps.map(app => <DownloadEntry key={app.id} {...app}
    icon={<img alt="" src={app.id === 'tuyulove' ? tuyuLogo : citizenLogo} width="50" height="50" />} platforms={mobilePlatforms} />);

  return <section className="onapp-section" aria-label={t('链上应用')}>
    {openError && <WindowNotice>{openError}</WindowNotice>}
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
                <img alt="" src={module.iconData} width="50" height="50" />
              </span>
              <span>{t(module.name)}</span>
            </button>
            {update && <button className="application-update-action" type="button"
              disabled={update.progress !== undefined} onClick={run}
              aria-label={`${t('update')} ${t(module.name)}`}>
              {update.progress === undefined ? t('update') : update.installing ? t('安装中') : `${update.progress}%`}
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
          <span>{t('链上应用')}</span>
        </button>
        <button className="application-update-action" type="button" disabled={updates.onapp.progress !== undefined}
          onClick={() => void updateModule('onapp')}>
          {updates.onapp.progress === undefined ? t('update') : updates.onapp.installing ? t('安装中') : `${updates.onapp.progress}%`}
        </button>
      </div>}
      {privateIndex === -1 && mobileEntries}
      <DownloadEntry id="tuyuwork" title="途遇工作端"
        icon={<WorkIcon />} platforms={workPlatforms} />
      <DownloadEntry id="tuyudriver" title="途遇司机端"
        icon={<svg width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" aria-hidden="true"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2"/><path d="M3 10h7m4 0h7m-9 4v7"/></svg>} platforms={mobilePlatforms} />
    </div>
  </section>;
}
