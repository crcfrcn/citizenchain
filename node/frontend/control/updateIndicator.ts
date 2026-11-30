// 依据真实已发现版本决定安装更新入口。 / Decide install-update availability from the discovered version.

import type { DesktopUpdateInfo } from "./types";


export function hasDesktopUpdate(
  updateInfo: Pick<DesktopUpdateInfo, 'status'> & Partial<Pick<DesktopUpdateInfo, 'latestVersion'>>,
): boolean {
  // 下载和等待安装期间保留更新入口，安装后由新应用版本重新判断。 / Keep the update action while downloading or awaiting installation; recheck with the installed version afterwards.
  return ['available', 'downloading', 'ready', 'installing'].includes(updateInfo.status)
    || (updateInfo.status === 'error' && !!updateInfo.latestVersion);
}
