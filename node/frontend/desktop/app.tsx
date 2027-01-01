import {t} from 'i18next';
import {NoticeCenter} from './help';
import {useTranslation} from 'react-i18next';
import {changeLanguage, i18n, languages, selectedLanguage, refreshDeviceLanguage, type Language} from '../client/format';
// 装配节点桌面导航、首页双面板及各业务页面。 / Assemble node desktop navigation, home page double panel and various business pages.

import {ExchangeSection} from "../exchange/page";
import { NrcSection } from "../institution/nrc";
import { InstitutionArrow } from '../institution';
import { PrcSection } from "../institution/prc";
import { PrbSection } from "../institution/prb";
import { OffbankSection } from "../offbank/page";
import { HomeNodeSection, OtherTabsSection, SettingsSection } from "../control/index";
import { TransactionPanel, TransactionHistorySection } from "../onchain/panel";
import { MiningDashboardSection } from "../mining/index";
import { OnStatePlatformSection } from "../control/onstate";
import { OnAppPlatformSection } from "../control/onapp";
import { homeNodeApi, settingsApi } from "../control/api";
import type { DesktopInstaller, DesktopUpdateInfo, DesktopUpdateProgress, NodeStatus, NodeIdentity } from "../control/types";
// 顶级入口顺序：首页、挖矿、链上应用、链上中国、跨链交易、交易记录及其余入口。 / Navigation places the two platforms before cross-chain transactions and history.
import {DesktopReadContext, DesktopReads} from '../institution/council';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';

type TabKey =
  | 'home'
  | 'exchange'
  | 'mining'
  | 'history'
  | 'nrc'
  | 'prc'
  | 'prb'
  | 'offbank'
  | 'whitepaper'
  | 'constitution'
  | 'onapp'
  | 'onstate'
  | 'settings';

function HomePanels({session}: {session: import("../control/node").NodeSession}) {

  const [nodeReady, setNodeReady] = useState(false);

  return (
    <div className="home-dual-panel">
      <main className="app">
        <section className="content">
          <HomeNodeSection onNodeReadyChange={setNodeReady} session={session} />
        </section>
      </main>
      <aside className="app">
        <section className="content">
          <TransactionPanel nodeReady={nodeReady} />
        </section>
      </aside>
    </div>
  );
}

export default function App() {
  useTranslation();
  const [languageOpen, setLanguageOpen] = useState(false);
  const languageRef = useRef<HTMLDivElement>(null);
  const selection = selectedLanguage();
  const language = languages.find(item => item.code === i18n.resolvedLanguage)?.code ?? 'zh-CN';
  const languageLabel = languages.find(item => item.code === language)!.label;
  useEffect(() => {
    const refresh=()=>{void refreshDeviceLanguage();};
    window.addEventListener('languagechange',refresh);
    return ()=>window.removeEventListener('languagechange',refresh);
  },[]);
  useEffect(() => {
    if (languageOpen) languageRef.current?.querySelector<HTMLButtonElement>('[aria-checked="true"]')?.focus();
  }, [languageOpen]);
  useEffect(() => {
    const dismiss = (event: PointerEvent) => {
      if (!languageRef.current?.contains(event.target as Node)) setLanguageOpen(false);
    };
    document.addEventListener('pointerdown', dismiss);
    return () => document.removeEventListener('pointerdown', dismiss);
  }, []);
  useEffect(() => {
    document.documentElement.lang = language;
    document.documentElement.dir = i18n.dir(language);
    document.title = t('公民链');
    // 浏览器预览无原生窗口；桌面沿用Tauri标题接口。 / Browser previews have no native window; desktop uses Tauri's title API.
    if ('__TAURI_INTERNALS__' in window) void getCurrentWindow().setTitle(t('公民链')).catch(() => undefined);
  }, [language]);
  const selectLanguage = (value: Language | null) => {
    setLanguageOpen(false);
    void changeLanguage(value);
    languageRef.current?.querySelector<HTMLButtonElement>('button')?.focus();
  };
  const [tab, setTab] = useState<TabKey>('home');
  const [exchangeOpened,setExchangeOpened]=useState(false);
  const [nodeSession, setNodeSession] = useState<{status: NodeStatus | null; identity: NodeIdentity | null}>({status:null,identity:null});
  const sessionRef = useRef(nodeSession);
  const sessionRevision = useRef(0);
  const applyStatus = useCallback((status: NodeStatus) => {
    if (sessionRef.current.status === status) return;
    sessionRevision.current += 1;
    const next = {status, identity: status.running && status.state === 'running' ? sessionRef.current.identity : null};
    sessionRef.current = next; setNodeSession(next);
  }, []);
  useEffect(() => {
    let alive = true, statusBusy = false, identityBusy = false;
    const deadlines = new Set<ReturnType<typeof setTimeout>>();
    const bounded = <T,>(request: Promise<T>): Promise<T> => new Promise((resolve,reject) => {
      const timer = globalThis.setTimeout(() => {deadlines.delete(timer);reject(new Error('node identity deadline'));},15000);
      deadlines.add(timer);
      request.then(resolve,reject).finally(() => {globalThis.clearTimeout(timer);deadlines.delete(timer);});
    });
    const commit = (next: typeof nodeSession) => {sessionRef.current=next;setNodeSession(next);};
    const refreshStatus = async () => {
      if (statusBusy) return;
      statusBusy=true;
      const revision=sessionRevision.current;
      try {
        const status=await bounded(homeNodeApi.getNodeStatus());
        if (!alive || revision!==sessionRevision.current) return;
        const ready=status.running && status.state==='running';
        if (!ready) sessionRevision.current+=1;
        commit({status,identity:ready?sessionRef.current.identity:null});
      } catch {
        if (alive && revision===sessionRevision.current) {sessionRevision.current+=1;commit({status:null,identity:null});}
      } finally {statusBusy=false;}
    };
    const refreshIdentity = async () => {
      if (identityBusy) return;
      identityBusy=true;
      const revision=sessionRevision.current;
      try {
        const identity=await bounded(homeNodeApi.getNodeIdentity());
        if (!alive || revision!==sessionRevision.current) return;
        const status=sessionRef.current.status;
        commit({status,identity:status?.running && status.state==='running'?identity:null});
      } catch {
        if (alive && revision===sessionRevision.current) commit({...sessionRef.current,identity:null});
      } finally {identityBusy=false;}
    };
    void refreshStatus().then(refreshIdentity);
    const timer=globalThis.setInterval(() => {void refreshStatus();void refreshIdentity();},3000);
    return () => {alive=false;sessionRevision.current+=1;globalThis.clearInterval(timer);for(const deadline of deadlines)globalThis.clearTimeout(deadline);};
  }, []);
  const countryCode = nodeSession.identity?.countryCode ?? null;
  // 只在查看链上数据时追踪最终高度。停止、切链和钱包目录变化立即隔离旧数据。
  const [walletRevision, setWalletRevision] = useState(0);
  useEffect(() => {
    const changed = () => setWalletRevision(value => value + 1);
    window.addEventListener('wallet-directory-changed', changed);
    return () => window.removeEventListener('wallet-directory-changed', changed);
  }, []);
  const scope = JSON.stringify([countryCode, nodeSession.identity?.genesisHash, nodeSession.status?.running, walletRevision]);
  const reads = useMemo(() => new DesktopReads(), [scope]);
  const [head, setHead] = useState<{reads: DesktopReads; height: number} | null>(null);
  const height = head?.reads === reads ? head.height : nodeSession.status?.running ? -2 : -1;
  const watching = ['history','nrc','prc','prb','offbank'].includes(tab) && !!nodeSession.status?.running;
  useEffect(() => {
    if (!watching) return;
    let active = true, busy = false;
    const refresh = async () => {
      if (busy) return;
      busy = true;
      try {
        const {finalizedHeight: value} = await homeNodeApi.getChainStatus();
        if (active && value !== null && Number.isSafeInteger(value) && value >= 0) {
          setHead(old => old?.reads === reads && old.height === value ? old : {reads, height:value});
        }
        else if (active) setHead(old => old?.reads===reads ? old : {reads,height:-1});
      } catch {
        if (active) setHead(old => old?.reads===reads ? old : {reads,height:-1});
      }
      finally { busy = false; }
    };
    void refresh();
    const timer = setInterval(refresh, 5000);
    return () => {active = false; clearInterval(timer);};
  }, [watching, reads]);
  const isMac = /mac/i.test(navigator.platform);
  const code = countryCode && /^[A-Z]{2}$/.test(countryCode) ? countryCode : null;
  const [desktopUpdate, setDesktopUpdate] = useState<DesktopInstaller | null>(null);
  const [desktopUpdateInfo, setDesktopUpdateInfo] = useState<DesktopUpdateInfo>({
    status: 'checking',
    currentVersion: null,
    latestVersion: null,
    error: null,
  });

  const applyUpdateProgress = useCallback((progress: DesktopUpdateProgress) => {
    if (progress.status === 'idle') return;
    setDesktopUpdateInfo(prev => ({ ...prev, status: progress.status === 'idle' ? prev.status : progress.status,
      latestVersion: progress.version ?? prev.latestVersion, downloaded: progress.downloaded,
      total: progress.total, error: progress.error }));
  }, []);

  const checkDesktopUpdate = useCallback(async () => {
    setDesktopUpdateInfo((prev) => ({ ...prev, status: 'checking', error: null }));
    try {
      // App 打开后只检查 GitHub Release 元数据，不下载、不安装，等待用户在设置页主动点击。 / After the app is opened, it only checks the GitHub Release metadata, does not download or install, and waits for the user to actively click on the setting page.
      const cached = await settingsApi.desktopUpdateStatus();
      if (['ready', 'downloading', 'installing'].includes(cached.status)) {
        applyUpdateProgress(cached);
        return;
      }
      const metadata = await settingsApi.checkDesktopUpdate();
      const update = metadata;
      setDesktopUpdate(update);
      setDesktopUpdateInfo({
        status: update ? 'available' : 'unavailable',
        currentVersion: update?.currentVersion ?? null,
        latestVersion: update?.version ?? null,
        error: null,
      });
    } catch (error) {
      setDesktopUpdate(null);
      setDesktopUpdateInfo({
        status: 'error',
        currentVersion: null,
        latestVersion: null,
        error: error instanceof Error ? error.message : String(error),
      });
    }
  }, [applyUpdateProgress]);

  useEffect(() => {
    void checkDesktopUpdate();
  }, [checkDesktopUpdate]);

  const updateDesktop = useCallback(async () => {
    if (desktopUpdateInfo.status === 'downloading' || desktopUpdateInfo.status === 'installing') return;
    if (!desktopUpdate && !desktopUpdateInfo.latestVersion && desktopUpdateInfo.status !== 'ready') return;
    const installing = desktopUpdateInfo.status === 'ready';
    setDesktopUpdateInfo(prev => ({ ...prev, status: installing ? 'installing' : 'downloading', error: null }));
    try {
      if (installing) await settingsApi.installDesktopUpdate();
      else await settingsApi.downloadDesktopUpdate(applyUpdateProgress);
    } catch (error) {
      if (installing) {
        try {
          const status = await settingsApi.desktopUpdateStatus();
          if (status.status === 'error') { applyUpdateProgress(status); return; }
        } catch { /* 读取状态失败仍保留安装错误，允许重试。 / If the reading status fails, the installation error will still be retained. Retry is allowed. */ }
      }
      setDesktopUpdateInfo(prev => ({ ...prev, status: installing ? 'ready' : 'error',
        error: error instanceof Error ? error.message : String(error) }));
    }
  }, [desktopUpdate, desktopUpdateInfo.status, desktopUpdateInfo.latestVersion, applyUpdateProgress]);

  return (
    <NoticeCenter><div className={`page${isMac ? ' platform-macos' : ''}`}>
      <header className="app-titlebar" data-tauri-drag-region>
        <span className="app-brand" dir="ltr" data-tauri-drag-region>
          {t("公民链")}{code && <span className="country-code-capsule" aria-label={t("国家代码 {{v0}}", {v0: code})}><span>{code}</span></span>}
        </span>
        <div ref={languageRef} className="language-picker" onKeyDown={event => {
          if (event.key === 'Escape') {setLanguageOpen(false);languageRef.current?.querySelector<HTMLButtonElement>('button')?.focus();}
        }}>
          <button type="button" className="language-button" aria-label={t('选择语言')}
            aria-haspopup="menu" aria-expanded={languageOpen} aria-controls="language-menu"
            onKeyDown={event => {
              if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {event.preventDefault();setLanguageOpen(true);}
            }}
            onClick={() => setLanguageOpen(open => !open)}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75"
              strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false">
              <path d="M5 8l6 6M4 14l6-6 2-3M2 5h12M7 2h1M22 22l-5-10-5 10M14 18h6" />
            </svg><span>{t(languageLabel ?? '')}</span><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false"><path d="m6 9 6 6 6-6" /></svg>
          </button>
          {languageOpen && <div id="language-menu" className="language-menu" role="menu" aria-label={t('语言')}
            onKeyDown={event => {
              if (event.key === 'Tab') {setLanguageOpen(false);return;}
              if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
              event.preventDefault();
              const items = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('[role="menuitemradio"]'));
              const index = items.indexOf(document.activeElement as HTMLButtonElement);
              const next = event.key === 'Home' ? 0 : event.key === 'End' ? items.length - 1
                : (index + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
              items[next]?.focus();
            }}>
            <button type="button" role="menuitemradio" aria-checked={selection===null} onClick={()=>selectLanguage(null)}>
              <span>{t('followSystem')}</span><span aria-hidden="true">{selection===null?'✓':''}</span>
            </button>
            {languages.map(item => <button key={item.code} type="button" role="menuitemradio"
              aria-checked={selection === item.code} lang={item.code} onClick={() => selectLanguage(item.code)}>
              <span>{item.label}</span><span aria-hidden="true">{selection === item.code ? '✓' : ''}</span>
            </button>)}
          </div>}
        </div>
        {!isMac && <div className="window-controls">
          <button aria-label={t("最小化")} onClick={() => void getCurrentWindow().minimize()}>−</button>
          <button aria-label={t("最大化或还原")} onClick={() => void getCurrentWindow().toggleMaximize()}>□</button>
          <button aria-label={t("关闭窗口")} onClick={() => void getCurrentWindow().close()}>×</button>
        </div>}
      </header>
      <nav className="top-nav">
        <button className={tab === 'home' ? 'active' : ''} onClick={() => setTab('home')}><InstitutionArrow direction="left"/>{t("首页")}</button>
        <button className={tab === 'mining' ? 'active' : ''} onClick={() => setTab('mining')}>{t("挖矿")}</button>
        <button className={tab === 'onapp' ? 'active' : ''} onClick={() => setTab('onapp')}>{t("链上应用")}</button>
        <button className={tab === 'onstate' ? 'active' : ''} onClick={() => setTab('onstate')}>{t("链上中国")}</button>
        <button className={tab === 'exchange' ? 'active' : ''} onClick={() => {setExchangeOpened(true);setTab('exchange');}}>{t("跨链交易")}</button>
        <button className={tab === 'history' ? 'active' : ''} onClick={() => setTab('history')}>{t("交易记录")}</button>
        <button className={tab === 'nrc' ? 'active' : ''} onClick={() => setTab('nrc')}>{t("国家储委会")}</button>
        <button className={tab === 'prc' ? 'active' : ''} onClick={() => setTab('prc')}>{t("省储委会")}</button>
        <button className={tab === 'prb' ? 'active' : ''} onClick={() => setTab('prb')}>{t("省储行")}</button>
        <button className={tab === 'offbank' ? 'active' : ''} onClick={() => setTab('offbank')}>{t("清算行")}</button>
        <button className={tab === 'whitepaper' ? 'active' : ''} onClick={() => setTab('whitepaper')}>{t("白皮书")}</button>
        <button className={tab === 'constitution' ? 'active' : ''} onClick={() => setTab('constitution')}>{t("公民宪法")}</button>
        <button
          className={tab === 'settings' ? 'active' : ''}
          onClick={() => setTab('settings')}
        >
          {t("设置")}</button>
      </nav>

      {exchangeOpened&&<main className="app" style={{display:tab==='exchange'?undefined:'none'}}><section className="content"><ExchangeSection ready={!!nodeSession.status?.running&&nodeSession.status.state==='running'} countryCode={code}/></section></main>}
      {tab === 'home' ? (
        <HomePanels session={{...nodeSession,applyStatus}} />
      ) : tab === 'exchange' ? null : (
        <main className="app">
          <DesktopReadContext.Provider key={['history','nrc','prc','prb','offbank'].includes(tab)?scope:'static'} value={{reads, height}}>
          <section className={`content${['nrc', 'prc', 'prb', 'offbank'].includes(tab) ? ' institution-pages' : ''}`}>
            {tab === 'onapp' ? <OnAppPlatformSection /> : null}
            {tab === 'onstate' ? <OnStatePlatformSection /> : null}

            {tab === 'settings' ? (
              <SettingsSection
                desktopUpdateInfo={desktopUpdateInfo}
                onUpdateDesktop={updateDesktop}
              />
            ) : null}

            {tab === 'history' ? <TransactionHistorySection /> : null}

            {tab === 'mining' ? (
              <MiningDashboardSection />
            ) : null}

            {tab === 'nrc' ? (
              <NrcSection />
            ) : null}

            {tab === 'prc' ? (
              <PrcSection />
            ) : null}

            {tab === 'prb' ? (
              <PrbSection />
            ) : null}

            {tab === 'offbank' ? (
              <OffbankSection />
            ) : null}

            {tab === 'whitepaper' ? (
              <OtherTabsSection activeKey="whitepaper" />
            ) : null}

            {tab === 'constitution' ? (
              <OtherTabsSection activeKey="constitution" />
            ) : null}
          </section>
          </DesktopReadContext.Provider>
        </main>
      )}
    </div></NoticeCenter>
  );
}
