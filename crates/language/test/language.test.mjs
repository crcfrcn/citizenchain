// 验证统一资源、标准ICU及动态值保护，不调用产品界面或用户存储。
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,mkdirSync,cpSync,readFileSync,writeFileSync,rmSync} from 'node:fs';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {readCatalog,readNodeCatalog,readBuildNodeCatalog,sourceRoot,prepareLanguage,renderOdooPo} from '../src/prepare.mjs';
import {resourcesFor,languagesFor,messageFormatter,formatMessage,messageParameters,resolveDeviceLanguage} from '../src/index.mjs';

test('桌面构建允许词条、单语言文件和语言索引缺失',t=>{
 const source=mkdtempSync(join(tmpdir(),'language-desktop-fallback-'));
 t.after(()=>rmSync(source,{force:true,recursive:true}));
 const locale=join(source,'locale');
 mkdirSync(locale);
 const warnings=[];
 const options={source,report:message=>warnings.push(message)};
 const empty=readBuildNodeCatalog(options);
 assert.equal(empty.resources['zh-CN'].translation.languageName,'简体中文');
 assert.equal(Object.keys(empty.resources).length,17);
 writeFileSync(join(locale,'index.json'),JSON.stringify({node:{keys:['中文原文','带参','坏译文']}}));
 writeFileSync(join(locale,'app_zh.arb'),JSON.stringify({中文原文:'中文原文'}));
 writeFileSync(join(locale,'app_en.arb'),JSON.stringify({带参:'Hello {name}','@带参':{placeholders:{name:{}}},坏译文:'Valid'}));
 writeFileSync(join(locale,'app_fr.arb'),'{invalid JSON');
 writeFileSync(join(locale,'app_de.arb'),JSON.stringify({坏译文:'Broken {'}));
 const catalog=readBuildNodeCatalog(options);
 assert.equal(catalog.resources.fr.translation.中文原文,'中文原文');
 assert.equal(catalog.resources.fr.translation.带参,'Hello {name}');
 const formatter=messageFormatter(catalog,()=> 'de',{fallback:true});
 assert.equal(formatter.process(catalog.resources.de.translation.坏译文,['坏译文'],{}),'Valid');
 assert.equal(formatter.process('New phrase',['未登记的新词'],{}),'New phrase');
 assert.ok(warnings.some(message=>message.includes('app_fr.arb')));
});

test('手机与桌面保留同一语言资源，菜单共用国家排序',()=>{
 const all=readCatalog(),catalog=readNodeCatalog(),languages=languagesFor(catalog);
 assert.equal(Object.keys(all.index.locales).length,116);
 assert.deepEqual(languages.map(x=>x.code),['zh-CN','zh-TW','en','de','fr','ja','ko','hi','th','id','ar','es','it','pt','ru','tr','vi']);
 assert.equal(Object.keys(resourcesFor(catalog).en.translation).length,811);
 const removed=['← 返回','← 返回机构列表'];
 for(const key of removed){
  assert.ok(!all.index.node.keys.includes(key),key);
  for(const [code,bundle] of Object.entries(all.bundles))assert.ok(!Object.hasOwn(bundle,key),code+' '+key);
 }
 for(const [code,pack] of Object.entries(catalog.resources)){
  for(const key of ['岗位任职','人员管理','返回','链上中国基础宿主','识别账户码','扫描身份CID号绑定的钱包账户码',
   '提案公告期已结束','公告截止区块','费率','历史钱包','历史账户'])assert.ok(pack.translation[key],code+' '+key);
  assert.ok(!Object.hasOwn(pack.translation,'← 返回机构详情'),code);
  assert.ok(!Object.hasOwn(pack.translation,'席）'),code);
 }
 for(const key of ['剪裁全节点','保留全部主链历史，清理淘汰分叉。','保留最近64个最终块的数据，减少存储占用。','已保存，重启节点后生效。','未运行','reviewDeregisterOffbank','本机构尚无可发起注销的有效岗位，请先完成岗位激活。','注销完成，余额已转入机构主账户']){
  assert.ok(all.index.node.keys.includes(key));
  assert.equal(typeof resourcesFor(catalog).en.translation[key],'string');
 }
 assert.equal(resourcesFor(catalog).en.translation.languageName,all.bundles.en.languageName);
 assert.equal(languages[0].label,'简体中文');
});

test('退役的桌面治理文案从索引及语言资源同步移除',()=>{
 const {index,bundles}=readCatalog();
 const retired=['保留原记录核查，不能重新准备签名。','恢复原会话','两和基金转账提案说明',
  '协议升级提案说明','安全基金转账提案说明','验证密钥说明','转账提案说明','存在原签名记录，请恢复原会话核实链上状态'];
 for(const key of retired){
  assert.ok(!index.node.keys.includes(key),key);
  for(const [locale,bundle] of Object.entries(bundles))assert.ok(!Object.hasOwn(bundle,key),locale+' '+key);
 }
});

test('全部桌面译文参数与英文声明相同，动态值不再次解析',()=>{
 const catalog=readNodeCatalog(),base=catalog.resources.en.translation;
 for(const [code,pack]of Object.entries(catalog.resources)){
  const formatter=messageFormatter(catalog,()=>code);
  assert.deepEqual(Object.keys(pack.translation),Object.keys(base));
  for(const [key,source]of Object.entries(pack.translation)){
   assert.deepEqual(messageParameters(source).sort(),messageParameters(base[key]).sort(),code+' '+key);
   const values=Object.fromEntries(catalog.parameters[key].map(name=>[name,'SYNTHETIC_'+name+" {arg3} ' <tag>\n"]));
   const result=formatter.process(source,[key],values);
   for(const value of Object.values(values))assert.ok(result.includes(value),code+' '+key);
  }
 }
});

test('标准复数、引号和变量保护不依赖某个产品',()=>{
 const source='{seconds, plural, one{1 second} other{{seconds} seconds}}';
 const {bundles}=readCatalog();
 assert.equal(formatMessage(bundles.en.signingSecondsLeft,'en',{seconds:1}),'Signing request expires in 1 second');
 assert.equal(formatMessage(bundles.en.signingSecondsLeft,'en',{seconds:3}),'Signing request expires in 3 seconds');
 assert.equal(formatMessage(bundles.en.memoBytes,'en',{bytes:1}),'1 byte');
 assert.equal(formatMessage(bundles.en.memoBytes,'en',{bytes:3}),'3 bytes');
 assert.equal(formatMessage(source,'en',{seconds:1}),'1 second');
 assert.equal(formatMessage(source,'en',{seconds:3}),'3 seconds');
 assert.equal(formatMessage("It''s {value}",'en',{value:"{other} '<tag>'"}),"It's {other} '<tag>'");
});

test('缺参明确失败，未注册业务文本保持原文',()=>{
 const catalog=readNodeCatalog(),formatter=messageFormatter(catalog,()=> 'en');
 const key=Object.keys(catalog.parameters).find(key=>catalog.parameters[key].length);
 assert.ok(key);
 assert.throws(()=>formatter.process(catalog.resources.en.translation[key],key,{}),/缺少参数/u);
 assert.equal(formatter.process('SYNTHETIC_BUSINESS_TEXT','unknown',{}),'SYNTHETIC_BUSINESS_TEXT');
});

test('生成器拒绝写正式共享源码',async()=>{
 await assert.rejects(prepareLanguage({output:sourceRoot,flutterRoot:'/synthetic/flutter'}),/禁止写正式源码/u);
});

test('Odoo 酒店导入词条使用共享译文和原版模型引用',()=>{
 const {index,bundles}=readCatalog();
 for(const module of ['hotel','hotel_reservation','hotel_housekeeping','hotel_restaurant']){
  const po=renderOdooPo({module});
  assert.ok(po.includes('"Language: zh_CN\\n"'));
  for(const [key,references] of Object.entries(index.odoo[module])){
   assert.ok(po.includes(`msgid ${JSON.stringify(bundles.en[key])}\nmsgstr ${JSON.stringify(bundles.zh[key])}`));
   for(const reference of references)assert.ok(po.includes(`#: ${reference}\n`));
  }
 }
 assert.throws(()=>renderOdooPo({module:'unknown'}),/未登记/u);
});

test('Odoo 词条缺译及跨模块模型引用明确拒绝',t=>{
 const source=mkdtempSync(join(tmpdir(),'language-odoo-'));
 t.after(()=>rmSync(source,{recursive:true,force:true}));
 const locale=join(source,'locale');
 mkdirSync(locale);
 const index={version:1,locales:{en:'app_en.arb',zh:'app_zh.arb'},menu:['en','zh'],node:{keys:[]},odoo:{hotel:{room:[
  'model:ir.model.fields,field_description:hotel.field_hotel_room__name',
  'code:addons/hotel/models/hotel_room.py:0',
 ]}}};
 const filename=join(locale,'index.json');
 writeFileSync(filename,JSON.stringify(index));
 writeFileSync(join(locale,'app_en.arb'),JSON.stringify({room:'Room'}));
 writeFileSync(join(locale,'app_zh.arb'),'{}');
 assert.throws(()=>renderOdooPo({module:'hotel',source}),/译文缺失/u);
 writeFileSync(join(locale,'app_zh.arb'),JSON.stringify({room:'客房'}));
 assert.match(renderOdooPo({module:'hotel',source}),/#\. odoo-python\n[^]*#: code:addons\/hotel\/models\/hotel_room\.py:0/u);
 index.odoo.hotel.room[1]='code:addons/other/models/hotel_room.py:0';
 writeFileSync(filename,JSON.stringify(index));
 assert.throws(()=>renderOdooPo({module:'hotel',source}),/引用无效/u);
 index.odoo.hotel.room.pop();
 index.odoo.hotel.room[0]='model:ir.model.fields,field_description:other.field_hotel_room__name';
 writeFileSync(filename,JSON.stringify(index));
 assert.throws(()=>renderOdooPo({module:'hotel',source}),/引用无效/u);
});


test('共享菜单完整且同国相邻，支持语言原序不参与菜单排序',()=>{
 const {index}=readCatalog();assert.equal(index.menu.length,116);assert.equal(new Set(index.menu).size,116);assert.deepEqual([...index.menu].sort(),Object.keys(index.locales).sort());
 assert.deepEqual(index.menu.slice(0,5),['zh','bo','ug','zh-HK','zh-TW']);assert.deepEqual(index.menu.slice(5,8),['en','es-PR','es-US']);
 for(const group of [['en-CA','fr-CA'],['cy','en-GB'],['de-CH','gsw'],['sr','sr-Latn']]){const positions=group.map(code=>index.menu.indexOf(code));assert.equal(positions[1],positions[0]+1);}
 assert.ok(index.menu.indexOf('en-CA')<index.menu.indexOf('en-GB'));assert.ok(index.menu.indexOf('en-NZ')<index.menu.indexOf('en-AU'));
});
test('桌面设备匹配不受菜单顺序影响，地区和文字脚本按标准解析',()=>{
 const catalog=readNodeCatalog();for(const [preferences,expected]of [[['en-AU'],'en'],[['zh-HK'],'zh-TW'],[['zh-Hant'],'zh-TW'],[['zh-Hans-HK'],'zh-CN'],[['fr-CA'],'fr'],[['zz','de-DE'],'de'],[['invalid_'],'en'],[[],'en']]){assert.equal(resolveDeviceLanguage(catalog,preferences),expected);assert.equal(resolveDeviceLanguage({...catalog,menu:[...catalog.menu].reverse()},preferences),expected);}
});

test('共享菜单缺项、重复或未知语言均明确拒绝',()=>{
 const work=mkdtempSync(join(tmpdir(),'language-menu-'));
 try{
  mkdirSync(join(work,'locale'));cpSync(join(sourceRoot,'locale'),join(work,'locale'),{recursive:true});
  const file=join(work,'locale/index.json'),index=JSON.parse(readFileSync(file,'utf8'));
  for(const menu of [undefined,index.menu.slice(1),[...index.menu.slice(1),index.menu[1]],[...index.menu.slice(1),'invalid']]){writeFileSync(file,JSON.stringify({...index,menu}));assert.throws(()=>readCatalog({source:work}),/语言菜单顺序声明无效/u);}
 }finally{rmSync(work,{recursive:true,force:true});}
});

// 产品名使用固定英文品牌；源消息ID和仓库标识保持原有小写。
test('三款独立途遇产品的英文名称符合金标',()=>{
 const golden=JSON.parse(readFileSync(new URL('./products.json',import.meta.url),'utf8'));
 const catalog=readNodeCatalog();
 for(const [label,expected]of Object.entries(golden)){
  assert.match(expected.id,/^[a-z]+$/u);
  assert.equal(catalog.resources.en.translation[label],expected.en);
  assert.equal(catalog.resources['zh-CN'].translation[label],label);
  for(const [locale,pack]of Object.entries(catalog.resources)){
   if(!locale.startsWith('zh'))assert.equal(pack.translation[label],expected.en,locale+' '+label);
  }
 }
});
