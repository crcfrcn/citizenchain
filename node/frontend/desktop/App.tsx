// 装配节点桌面导航、首页双面板及各业务页面。 / Assemble node desktop navigation, home page double panel and various business pages.

import {ExchangeSection} from "../exchange/Section";
import { NrcSection } from "../institution/NrcSection";
import { PrcSection } from "../institution/PrcSection";
import { PrbSection } from "../institution/PrbSection";
import { ClearingBankSection } from "../offchain/section";
import { HomeNodeSection, OtherTabsSection, SettingsSection } from "../control/index";
import { TransactionPanel, TransactionHistorySection } from "../onchain/TransactionPanel";
import { MiningDashboardSection } from "../mining/index";
import { OnChinaPlatformSection } from "../control/OnChinaPlatformSection";
import { homeNodeApi, settingsApi } from "../control/api";
import type { DesktopInstaller, DesktopUpdateInfo, DesktopUpdateProgress, NodeStatus, NodeIdentity } from "../control/types";
// 顶级入口顺序：首页、跨链、交易记录、挖矿及机构与文档。 / Top navigation follows home, exchange, history, mining, institutions, and documents.
import { useCallback, useEffect, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';

type TabKey =
  | 'home'
  | 'exchange'
  | 'mining'
  | 'history'
  | 'nrc'
  | 'prc'
  | 'prb'
  | 'clearing-bank'
  | 'whitepaper'
  | 'constitution'
  | 'onchina'
  | 'settings';

function HomePanels({session}: {session: import("../control/HomeNodeSection").NodeSession}) {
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
    <div className={`page${isMac ? ' platform-macos' : ''}`}>
      <header className="app-titlebar" data-tauri-drag-region>
        <span className="app-brand" data-tauri-drag-region>
          {code && code !== 'CN' ? 'citizenchain' : '公民链'}
          {code && <span className="country-code-capsule" aria-label={`国家代码 ${code}`}><span>{code}</span></span>}
        </span>
        {!isMac && <div className="window-controls">
          <button aria-label="最小化" onClick={() => void getCurrentWindow().minimize()}>−</button>
          <button aria-label="最大化或还原" onClick={() => void getCurrentWindow().toggleMaximize()}>□</button>
          <button aria-label="关闭窗口" onClick={() => void getCurrentWindow().close()}>×</button>
        </div>}
      </header>
      <nav className="top-nav">
        <button className={tab === 'home' ? 'active' : ''} onClick={() => setTab('home')}>首页</button>
        <button className={tab === 'exchange' ? 'active' : ''} onClick={() => {setExchangeOpened(true);setTab('exchange');}}>跨链</button>
        <button className={tab === 'history' ? 'active' : ''} onClick={() => setTab('history')}>交易记录</button>
        <button className={tab === 'mining' ? 'active' : ''} onClick={() => setTab('mining')}>挖矿</button>
        <button className={tab === 'nrc' ? 'active' : ''} onClick={() => setTab('nrc')}>国家储委会</button>
        <button className={tab === 'prc' ? 'active' : ''} onClick={() => setTab('prc')}>省储委会</button>
        <button className={tab === 'prb' ? 'active' : ''} onClick={() => setTab('prb')}>省储行</button>
        <button className={tab === 'clearing-bank' ? 'active' : ''} onClick={() => setTab('clearing-bank')}>清算行</button>
        <button className={tab === 'whitepaper' ? 'active' : ''} onClick={() => setTab('whitepaper')}>白皮书</button>
        <button className={tab === 'constitution' ? 'active' : ''} onClick={() => setTab('constitution')}>公民宪法</button>
        <button className={tab === 'onchina' ? 'active' : ''} onClick={() => setTab('onchina')}>链上中国</button>
        <button
          className={tab === 'settings' ? 'active' : ''}
          onClick={() => setTab('settings')}
        >
          设置
        </button>
      </nav>

      {exchangeOpened&&<main className="app" style={{display:tab==='exchange'?undefined:'none'}}><section className="content"><ExchangeSection ready={!!nodeSession.status?.running&&nodeSession.status.state==='running'} countryCode={code}/></section></main>}
      {tab === 'home' ? (
        <HomePanels session={{...nodeSession,applyStatus}} />
      ) : tab === 'exchange' ? null : (
        <main className="app">
          <section className={`content${['nrc', 'prc', 'prb', 'clearing-bank'].includes(tab) ? ' institution-pages' : ''}`}>
            {tab === 'onchina' ? <OnChinaPlatformSection /> : null}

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

            {tab === 'clearing-bank' ? (
              <ClearingBankSection />
            ) : null}

            {tab === 'whitepaper' ? (
              <OtherTabsSection activeKey="whitepaper" />
            ) : null}

            {tab === 'constitution' ? (
              <OtherTabsSection activeKey="constitution" />
            ) : null}
          </section>
        </main>
      )}
    </div>
  );
}
