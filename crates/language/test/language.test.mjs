// 验证统一资源、标准ICU及动态值保护，不调用产品界面或用户存储。
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readCatalog,readNodeCatalog,sourceRoot,prepareLanguage} from '../src/prepare.mjs';
import {resourcesFor,languagesFor,messageFormatter,formatMessage,messageParameters} from '../src/index.mjs';

test('手机与桌面来自同一资源，保留现有语言集合和排序',()=>{
 const all=readCatalog(),catalog=readNodeCatalog(),languages=languagesFor(catalog);
 assert.equal(Object.keys(all.index.locales).length,116);
 assert.deepEqual(languages.map(x=>x.code),['zh-CN','zh-TW','en','es','fr','de','it','pt','ru','ar','hi','ja','ko','id','vi','th','tr']);
 assert.equal(Object.keys(resourcesFor(catalog).en.translation).length,780);
 assert.equal(resourcesFor(catalog).en.translation.languageName,all.bundles.en.languageName);
 assert.equal(languages[0].label,'简体中文');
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
