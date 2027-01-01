// 餐饮配方按原锁装配业务运行件，缺输入时结束构建。
import {buildFrappeRuntime} from '../src/frontend/build.mjs';

export const iconSource = '../../assets/icons/tuyufood.png';
export const enabled = () => true;

if (import.meta.main) buildFrappeRuntime('tuyufood',process.env);
