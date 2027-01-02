// 厂家配方以原锁装配 ERPNext 工作台和站点运行件。
import {buildFrappeRuntime} from '../src/frontend/build.mjs';

export const iconSource = '../../assets/icons/tuyufactory.png';
export const enabled = () => true;

if (import.meta.main) buildFrappeRuntime('tuyufactory',process.env);
