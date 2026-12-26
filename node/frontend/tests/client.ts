// 验证金额显示、账户地址往返和有界错误展示。 / Verify the display of the amount, the round-trip account address and the display of bounded errors.

import {expect,it} from 'vitest';
import * as chain from '../../../chains/citizenchain-cn.json';
import {formatBalance,formatAmount} from '../client/format';
import {accountIdToCc58,normalizeCc58Address,normalizeAccountAddress} from '../client/cc58';
import {sanitizeError} from '../client/tauri';

const properties = (chain as { properties: { enabled: boolean; countryCode: string } }).properties;

it.each([['0','0.00 元'],['-1','-0.01 元'],['123456789012345678901','1,234,567,890,123,456,789.01 元']])('分转元保持整数精度 %s',(input,output)=>expect(formatBalance(input)).toBe(output));
it('空金额和单位保留原显示合同',()=>{expect(formatAmount(null)).toBeNull();expect(formatAmount('  ')).toBeNull();expect(formatAmount('123456.00 GMB')).toBe('123,456.00 GMB');expect(()=>formatBalance('1.1')).toThrow();});
it('账户编码与严格地址验证往返一致',()=>{for(let n=0;n<32;n++){const id='0x'+n.toString(16).padStart(2,'0').repeat(32),address=accountIdToCc58(id);expect(normalizeCc58Address(' '+address+' ')).toBe(address);expect(()=>normalizeCc58Address(address.slice(0,-1)+(address.endsWith('1')?'2':'1'))).toThrow();}});
it.each(['','0x01','0x'+'AA'.repeat(32)])('账户ID拒绝非规范输入%s',input=>expect(accountIdToCc58(input)).toBe('无效账户 ID'));
it('错误显示保留500字符上限',()=>{expect(sanitizeError(new Error('中'.repeat(501)))).toBe('中'.repeat(500)+'...');expect(sanitizeError('失败')).toBe('失败');});

it('地址使用启用国家文件的前缀',()=>{expect(properties.enabled).toBe(true);expect(properties.countryCode).toBe('CN');const address=accountIdToCc58('0x'+'13'.repeat(32));expect(normalizeCc58Address(address)).toBe(address);expect(()=>normalizeCc58Address('')).toThrow();});

it('账户输入接受原生账户、CC58 和以太坊地址',()=>{const hex='aa'.repeat(32);for(const address of [hex,'0X'+hex,accountIdToCc58('0x'+hex),'0x8fb9007a8537c8dfdb6a3f8c2cfd64db19d2ec90']) expect(normalizeAccountAddress(' '+address+' ')).toBe(address);expect(()=>normalizeAccountAddress('0x1234')).toThrow();});
