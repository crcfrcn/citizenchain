// 验证二维码载荷容量、严格字段及账户和协议标记拒绝。 / Verify the QR code load capacity, strict field and account and agreement mark rejection.

import {expect,it} from 'vitest';
import {parseQrEnvelope} from '../client/citizenQr';
import qrFixtures from '../../../crates/protocol/test/qr.json';

const { account_id_code: fixture } = qrFixtures;

it('拒绝超大载荷、未知字段、同形账户与错误协议标记',()=>{for(const value of ['x'.repeat(32769),JSON.stringify({...fixture,p:'OTHER'}),JSON.stringify({...fixture,b:{...fixture.b,extra:true}}),JSON.stringify({...fixture,b:{n:'0x'+'Ａ'.repeat(64)}})])expect(()=>parseQrEnvelope(value)).toThrow();});
