// 测量桌面前端关键计算和渲染的固定工作量性能。 / Measure the fixed workload performance of desktop front-end key computing and rendering.

import {expect,it} from 'vitest';
import {accountIdToCc58,normalizeCc58Address} from '../client/cc58';
// 第5步固定机器预算验收；未提供预算明确跳过，普通单测不冒充性能达标。 / Step 5 Fixed machine budget acceptance; if the budget is not provided, it will be clearly skipped, and the ordinary single test will not pretend to meet the performance standard.
const budget=process.env.CITIZENCHAIN_FRONTEND_PERF_MS;
it.skipIf(budget===undefined)('一千次地址编解码成本符合显式预算',()=>{const maximum=Number(budget);expect(Number.isFinite(maximum)&&maximum>0).toBe(true);const start=performance.now();for(let n=0;n<1000;n++){const address=accountIdToCc58('0x'+(n%256).toString(16).padStart(2,'0').repeat(32));expect(normalizeCc58Address(address)).toBe(address);}expect(performance.now()-start).toBeLessThanOrEqual(maximum);});
