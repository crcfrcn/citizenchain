// 酒店配方装配锁定的 Kamra 运行件和原版工作台。
import {buildFrappeRuntime} from '../src/frontend/build.mjs';

export const iconSource = '../../assets/icons/tuyuhotel.png';
export const enabled = () => true;

if (import.meta.main) buildFrappeRuntime('tuyuhotel',process.env);
