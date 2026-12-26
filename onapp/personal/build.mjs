// 个人工作台由通用宿主打包，公民付继续使用共用后端。
import { accessSync } from 'node:fs';
export const enabled = () => true;
export const runtimeScripts = false;
export const iconSource = '../../assets/icons/personal.png';
if (import.meta.main) accessSync(new URL('./frontend/workspace.tsx', import.meta.url));
