import * as SharedSDK from './index';
import React from 'react';
import ReactDOM from 'react-dom/client';
import zhCN from 'antd/locale/zh_CN';
import App from './workspace';
import ErrorBoundary from '../../../node/frontend/on/controls';
import 'antd/dist/reset.css';
import { ConfigProvider } from 'antd';
import { initializeModules, moduleView } from './modules';
import { emptyCollectionStyles, renderEmptyCollection } from './cards';
import { cidTheme } from '../../../node/frontend/on/controls';

// 挂载管理端应用并装配共享样式和模块入口。 / Moit the management application and assemble the shared style and module entrance.


// 模块构建外置这些公开导出，登录、扫码和401状态仍只有同一份实现。 / Module build external public export, login, code scanning and 401 status are still only the same implementation.
globalThis.OnStateModules = Object.create(null) as Record<string, import("./modules").LoadedModule>;
globalThis.OnStatePlatform = Object.freeze({ ...SharedSDK });
const DisplayScreen = () => { const View = moduleView<Record<string, never>>('legislation', 'DisplayScreen'); return <View />; };


// 大屏只读入口经 hash `#/display` 顶层分流——绕过 AuthProvider/App(免登录只读), / The large-screen read-only entrance is diverted at the top level of hash `#/display` - bypassing AuthProvider/App (login-free read-only),
// 契合 管理端路由 operator/display 路由分离。其余一切走原管理端 App。 / Fit management end routing operator/display routing separation. Everything else goes to the original management terminal App.
const isDisplay = window.location.hash.startsWith('#/display');

const root = ReactDOM.createRoot(document.getElementById('root')!);
const render = () => root.render(
  <React.StrictMode>
    <ConfigProvider locale={zhCN} theme={cidTheme} renderEmpty={renderEmptyCollection}>
      <style>{emptyCollectionStyles}</style>
      <ErrorBoundary>{isDisplay ? <DisplayScreen /> : <App />}</ErrorBoundary>
    </ConfigProvider>
  </React.StrictMode>
);

if (isDisplay) { void initializeModules(['legislation']).catch(() => undefined).then(render); }
else { render(); }
