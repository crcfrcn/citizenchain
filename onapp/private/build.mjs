// 私权工作台由通用宿主打包，业务服务和索引由现有共用后端提供。
import { accessSync } from 'node:fs';
export const enabled = () => true;
export const runtimeScripts = false;
export const iconSource = '../../assets/icons/private.png';
if (import.meta.main) accessSync(new URL('./frontend/workspace.tsx', import.meta.url));
