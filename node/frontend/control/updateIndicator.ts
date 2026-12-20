// 依据真实已发现版本决定安装更新入口。 / Decide install-update availability from the discovered version.

import { Channel, invoke } from '@tauri-apps/api/core';
import { useEffect, useSyncExternalStore } from 'react';
import type { DesktopUpdateInfo } from "./types";


export function hasDesktopUpdate(
  updateInfo: Pick<DesktopUpdateInfo, 'status'> & Partial<Pick<DesktopUpdateInfo, 'latestVersion'>>,
): boolean {
  // 下载和等待安装期间保留更新入口，安装后由新应用版本重新判断。 / Keep the update action while downloading or awaiting installation; recheck with the installed version afterwards.
  return ['available', 'downloading', 'ready', 'installing'].includes(updateInfo.status)
    || (updateInfo.status === 'error' && !!updateInfo.latestVersion);
}


type ModuleProgress = { phase: 'downloading' | 'installing'; downloaded: number; total: number };
type ModuleUpdate = { version: string; progress?: number; installing?: boolean };

let updates: Record<string, ModuleUpdate> = {};
let checked = 0;
let checking = false;
const listeners = new Set<() => void>();

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

function notify(next: Record<string, ModuleUpdate>) {
  updates = next;
  listeners.forEach(listener => listener());
}

async function refreshModules() {
  if (checking || Date.now() - checked < 5 * 60 * 1000) return;
  checking = true;
  try {
    const versions = await invoke<Record<string, string>>('check_application_updates');
    const next: Record<string, ModuleUpdate> = {};
    for (const [id, version] of Object.entries(versions ?? {})) next[id] = { version };
    for (const [id, update] of Object.entries(updates)) {
      if (update.progress !== undefined) next[id] = update;
    }
    notify(next);
  } catch (error) {
    console.error('查询模块更新失败', error);
  } finally {
    checked = Date.now();
    checking = false;
  }
}

async function updateModule(id: string) {
  const current = updates[id];
  if (!current || current.progress !== undefined) return;
  const progress = new Channel<ModuleProgress>();
  progress.onmessage = ({ phase, downloaded, total }) => {
    const percent = total > 0 ? Math.round(100 * downloaded / total) : 0;
    notify({ ...updates, [id]: { version: current.version, progress: percent, installing: phase === 'installing' } });
  };
  notify({ ...updates, [id]: { ...current, progress: 0 } });
  try {
    await invoke('update_application', { moduleId: id, progress });
    const next = { ...updates };
    delete next[id];
    notify(next);
  } catch (error) {
    notify({ ...updates, [id]: { version: current.version } });
    console.error('更新模块失败', id, error);
  } finally {
    progress.onmessage = () => {};
  }
}

export function useApplicationUpdates() {
  const items = useSyncExternalStore(subscribe, () => updates);
  useEffect(() => {
    void refreshModules();
    const refresh = () => { void refreshModules(); };
    window.addEventListener('focus', refresh);
    const timer = window.setInterval(refresh, 5 * 60 * 1000);
    return () => {
      window.removeEventListener('focus', refresh);
      window.clearInterval(timer);
    };
  }, []);
  return { items, updateModule };
}
