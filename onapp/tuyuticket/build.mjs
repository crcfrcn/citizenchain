// 从原锁装配 Hi.Events 业务运行件。
import {buildTicketRuntime} from '../src/frontend/build.mjs';

export const iconSource = '../../assets/icons/tuyuticket.png';
export const enabled = () => true;

if (import.meta.main) buildTicketRuntime(process.env);
