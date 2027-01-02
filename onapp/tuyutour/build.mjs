// 从原锁的运营模板装配 Voyant Node 运行件。
import {buildTourRuntime} from '../src/frontend/build.mjs';

export const iconSource = '../../assets/icons/tuyutour.png';
export const enabled = () => true;

if (import.meta.main) buildTourRuntime(process.env);
