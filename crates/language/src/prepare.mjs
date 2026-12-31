// 共用语言资源的读取、校验与普通工程装配；不改写正式源码或产品界面。
import {readFileSync,writeFileSync,mkdirSync,cpSync,realpathSync} from 'node:fs';
import {resolve,join,dirname,sep} from 'node:path';
import {fileURLToPath} from 'node:url';
import {execFileSync} from 'node:child_process';

export const sourceRoot=dirname(dirname(fileURLToPath(import.meta.url)));
const read=path=>JSON.parse(readFileSync(path,'utf8'));

export function readCatalog({source=sourceRoot}={}){
 const index=read(join(source,'locale/index.json')),bundles={};
 if(index.version!==1||!Array.isArray(index.node?.keys))throw Error('语言资源声明无效');
 for(const [tag,file]of Object.entries(index.locales)){
  if(!/^[A-Za-z0-9_-]+\.arb$/u.test(file))throw Error('语言资源文件名无效');
  bundles[tag]=read(join(source,'locale',file));
 }
 if(!Array.isArray(index.menu)||index.menu.length!==Object.keys(bundles).length||new Set(index.menu).size!==index.menu.length||index.menu.some(tag=>!Object.hasOwn(bundles,tag)))throw Error('语言菜单顺序声明无效');
 const base=bundles.en;
 for(const key of Object.keys(base).filter(key=>!key.startsWith('@'))){if(typeof base[key]!=='string')throw Error('英文源词条无效：'+key);}
 return {index,bundles};
}

// 地区标签按标准语言层级查找，不保存另一份地区译文或产品偏好。
function bundleTag(catalog,tag){
 const candidates=[tag,...tag.split('-').slice(0,-1).map((_v,i,a)=>a.slice(0,a.length-i).join('-'))];
 const found=candidates.find(code=>catalog.bundles[code]);
 if(!found)throw Error('语言资源未声明：'+tag);
 return found;
}
function bundleFor(catalog,tag){
 const found=bundleTag(catalog,tag),own=catalog.bundles[found],parent=catalog.index.inherits[found];
 return parent?{...bundleFor(catalog,parent),...own}:own;
}

// 从统一译文生成 Odoo 简体中文导入内容，模块索引只保留原版词条引用。
export function renderOdooPo({ module, source = sourceRoot } = {}) {
 const { index, bundles } = readCatalog({ source });
 if (typeof module !== 'string' || !/^[a-z][a-z0-9_]*$/u.test(module)
     || !Object.hasOwn(index.odoo ?? {}, module)) {
  throw Error('未登记的 Odoo 翻译模块');
 }

 const entries = new Map();
 const used = new Set();
 const modelReference = new RegExp(`^(?:model|model_terms):[a-z][a-z0-9_.]*,[a-z][a-z0-9_]*:${module}\\.[A-Za-z0-9_]+$`, 'u');
 const pythonReference = new RegExp(`^code:addons/${module}/(?:[a-z0-9_]+/)*[a-z0-9_]+\\.py:[0-9]+$`, 'u');
 for (const [key, references] of Object.entries(index.odoo[module])) {
  const original = bundles.en[key];
  const translation = bundles.zh?.[key];
  if (typeof original !== 'string' || !original.trim() || typeof translation !== 'string' || !translation.trim()) {
   throw Error(`Odoo 译文缺失：${module} ${key}`);
  }
  if (!Array.isArray(references) || !references.length
      || references.some(value => typeof value !== 'string' || (!modelReference.test(value) && !pythonReference.test(value)))) {
   throw Error(`Odoo 词条引用无效：${module} ${key}`);
  }

  const entry = entries.get(original) ?? { translation, references: [] };
  if (entry.translation !== translation) throw Error(`Odoo 同一原文译文冲突：${module} ${key}`);
  for (const value of references) {
   // 同一个视图可以翻译多个原文，字段标签则只有一份译文。
   const identity = value.startsWith('model:') ? value : JSON.stringify([value, original]);
   if (used.has(identity)) throw Error(`Odoo 词条引用重复：${module} ${key}`);
   used.add(identity);
   entry.references.push(value);
  }
  entries.set(original, entry);
 }
 if (!entries.size) throw Error(`Odoo 翻译模块无词条：${module}`);

 const output = [
  'msgid ""', 'msgstr ""',
  '"Language: zh_CN\\n"', '"Content-Type: text/plain; charset=UTF-8\\n"',
  '"Content-Transfer-Encoding: 8bit\\n"', '"Plural-Forms: nplurals=1; plural=0;\\n"',
  '',
 ];
 for (const [original, entry] of entries) {
  output.push(`#. module: ${module}`);
  if (entry.references.some(value => pythonReference.test(value))) output.push('#. odoo-python');
  output.push(...entry.references.map(value => `#: ${value}`),
   `msgid ${JSON.stringify(original)}`, `msgstr ${JSON.stringify(entry.translation)}`, '');
 }
 return output.join('\n');
}

/** @returns {{resources:Record<string,{translation:Record<string,string>}>,parameters:Record<string,string[]>,menu:string[]}} */
export function readNodeCatalog(options={}){
 const catalog=readCatalog(options),{index,bundles}=catalog,resources={},parameters={};
 for(const key of index.node.keys){
  if(typeof bundles.en[key]!=='string')throw Error('桌面英文源词条缺失：'+key);
  parameters[key]=Object.keys(bundles.en['@'+key]?.placeholders??{});
 }
 for(const code of index.node.languages){
  const data=bundleFor(catalog,code),translation={};
  for(const key of index.node.keys){
   if(typeof data[key]!=='string'||!data[key].trim())throw Error('桌面译文缺失：'+code+' '+key);
   translation[key]=data[key];
  }
  resources[code]={translation};
 }
 const menu=[...index.node.languages].sort((a,b)=>index.menu.indexOf(bundleTag(catalog,a))-index.menu.indexOf(bundleTag(catalog,b)));
 return {resources,parameters,menu};
}

// 桌面产品允许沿用旧词库。读取失败只影响对应的语言资源。
const desktopLanguages={
 'zh-CN':['zh','简体中文'],'zh-TW':['zh-TW','繁體中文'],en:['en','English'],
 de:['de','Deutsch'],fr:['fr','Français'],ja:['ja','日本語'],ko:['ko','한국어'],
 hi:['hi','हिन्दी'],th:['th','ไทย'],id:['id','Bahasa Indonesia'],ar:['ar','العربية'],
 es:['es','Español'],it:['it','Italiano'],pt:['pt','Português'],ru:['ru','Русский'],
 tr:['tr','Türkçe'],vi:['vi','Tiếng Việt'],
};

/** @returns {{resources:Record<string,{translation:Record<string,string>}>,parameters:Record<string,string[]>,menu:string[]}} */
export function readBuildNodeCatalog({source=sourceRoot,report=console.warn}={}){
 const issues=new Set(),bundles=new Map();
 const usable=value=>typeof value==='string'&&value.trim().length>0;
 function load(file){
  try{
   const value=read(join(source,'locale',file));
   if(value&&typeof value==='object'&&!Array.isArray(value))return value;
  }catch{}
  issues.add(file);return {};
 }
 const index=load('index.json');
 function locale(tag,parents=new Set()){
  if(bundles.has(tag))return bundles.get(tag);
  if(parents.has(tag)){issues.add(tag);return {};}
  const name=index.locales?.[tag]??'app_'+tag.replaceAll('-','_')+'.arb';
  if(typeof name!=='string'||!/^[A-Za-z0-9_-]+\.arb$/.test(name)){issues.add(tag);return {};}
  const data=load(name),parent=index.inherits?.[tag];
  const merged=typeof parent==='string'?{...locale(parent,new Set([...parents,tag])),...data}:data;
  bundles.set(tag,merged);
  return merged;
 }
 const en=locale('en'),zh=locale('zh');
 const keys=new Set([
  ...(Array.isArray(index.node?.keys)?index.node.keys.filter(key=>typeof key==='string'):[]),
  'languageName','followSystem',
 ]);
 if(!Array.isArray(index.node?.keys)){
  for(const key of Object.keys(en))if(!key.startsWith('@'))keys.add(key);
 }
 const languages=Array.isArray(index.node?.languages)
  ? [...new Set(['zh-CN','en',...index.node.languages.filter(code=>typeof code==='string'&&/^[A-Za-z]{2,3}(?:-[A-Za-z0-9]{2,8})*$/.test(code))])]
  : Object.keys(desktopLanguages);
 const localeTag=code=>desktopLanguages[code]?.[0]??code;
 const order=code=>{const position=Array.isArray(index.menu)?index.menu.indexOf(localeTag(code)):-1;return position<0?Number.MAX_SAFE_INTEGER:position;};
 const menu=languages.sort((a,b)=>order(a)-order(b));
 const resources={},parameters={};
 for(const key of keys){
  const placeholders=en['@'+key]?.placeholders??zh['@'+key]?.placeholders;
  parameters[key]=placeholders&&typeof placeholders==='object'?Object.keys(placeholders):[];
 }
 for(const code of menu){
  const label=desktopLanguages[code]?.[1]??code;
  const data=locale(localeTag(code));
  const translation=Object.fromEntries(Array.from(keys,key=>{
   if(key==='languageName')return [key,usable(data[key])?data[key]:label];
   if(!usable(data[key]))issues.add(code+' 缺词');
   const raw=key==='followSystem'?'跟随系统':key;
   const fallback=code==='zh-CN'?[zh[key],raw]:[en[key],zh[key],raw];
   return [key,[data[key],...fallback].find(usable)];
  }));
  resources[code]={translation};
 }
 if(issues.size)report('桌面语言资源使用回退：'+[...issues].join('、'));
 return {resources,parameters,menu};
}

// 只在调用方拥有的本轮普通工程生成Flutter访问类，两个手机产品使用同一配方。
export async function prepareLanguage({output,source=sourceRoot,flutterRoot,environment=process.env,execute}={}){
 if(!output||!flutterRoot)throw Error('缺少语言输出目录或Flutter公开工具路径');
 const origin=realpathSync(source),target=resolve(output);
 if(target===origin||target.startsWith(origin+sep))throw Error('语言生成禁止写正式源码');
 const catalog=readCatalog({source:origin});
 const base=catalog.bundles.en;
 // 上游 gettext 原文包含原版模板语法，只由其所属生成器处理。
 const odooKeys = new Set(Object.values(catalog.index.odoo ?? {}).flatMap(Object.keys));
 const allKeys=Object.keys(base).filter(key=>!key.startsWith('@') && !(key.startsWith('upstream') && odooKeys.has(key)));
 const names=new Map(allKeys.filter(key=>/^[a-z][A-Za-z0-9_]*$/u.test(key)).map(key=>[key,key]));
 const dynamicKeys=allKeys.filter(key=>!names.has(key));
 for(const [i,key]of dynamicKeys.entries()){
  const name='resourceMessage'+i;
  if(names.has(name))throw Error('语言访问名称冲突');
  names.set(key,name);
 }
 mkdirSync(target,{recursive:true});
 for(const name of ['pubspec.yaml','l10n.yaml','lib','flags'])cpSync(join(origin,name),join(target,name),{recursive:true});
 const locale=join(target,'locale');mkdirSync(locale,{recursive:true});
 for(const [tag,file]of Object.entries(catalog.index.locales)){
  const data=bundleFor(catalog,tag),filtered={};
  if(data['@@locale'])filtered['@@locale']=data['@@locale'];
  for(const key of allKeys.filter(key=>names.get(key)===key)){
   if(Object.hasOwn(data,key))filtered[key]=data[key];
   if(data['@'+key])filtered['@'+key]=data['@'+key];
  }
  for(const key of dynamicKeys){
   const name=names.get(key);
   if(Object.hasOwn(data,key))filtered[name]=data[key];
   if(data['@'+key])filtered['@'+name]=data['@'+key];
  }
  writeFileSync(join(locale,file),JSON.stringify(filtered,null,2)+'\n');
 }
 const env={...environment};delete env.GH_TOKEN;delete env.GITHUB_TOKEN;
 if(execute)await execute(join(flutterRoot,'bin/flutter'),['gen-l10n'],target,env);
 else execFileSync(join(flutterRoot,'bin/flutter'),['gen-l10n'],{cwd:target,env,stdio:'inherit'});
 // 访问层调用官方生成的getter，源消息ID不改名，也不维护旧键别名表。
 const declarations=readFileSync(join(target,'lib/strings.dart'),'utf8');
 const signatures=new Map();
 for(const match of declarations.matchAll(/^  String get (\w+);/gmu))signatures.set(match[1],[]);
 for(const match of declarations.matchAll(/^  String (\w+)\(([^)]*)\);/gmsu)){
  signatures.set(match[1],[...match[2].matchAll(/\b(String|int|Object|num|double)\s+(\w+)/gu)].map(x=>({type:x[1],name:x[2]})));
 }
 const quote=value=>JSON.stringify(value).replace(/\$/gu,'\\$');
 const cases=[];
 for(const [key,name]of names){
  const parameters=signatures.get(name);
  if(!parameters)throw Error('官方语言访问接口缺失：'+name);
  const args=parameters.map(p=>p.type==='int'?'integer('+quote(p.name)+')':p.type==='String'?'text('+quote(p.name)+')':'value('+quote(p.name)+')');
  cases.push('    case '+quote(key)+': return strings.'+name+(parameters.length?'('+args.join(',')+')':'')+';');
 }
 writeFileSync(join(target,'lib/catalog.dart'),`// 来自共用声明和官方访问接口，只在本轮普通工程生成。
import 'strings.dart';
const List<String> menuTags = ${JSON.stringify(catalog.index.menu)};
const Map<String,String> flagCountries = ${JSON.stringify(catalog.index.flagCountries,null,2)};
String localizedMessage(AppStrings strings,String key,Map<String,Object?> values) {
  Object value(String name) { if(!values.containsKey(name)) throw ArgumentError('语言消息缺少参数：\$name'); return values[name] ?? ''; }
  String text(String name) => value(name).toString();
  int integer(String name) { final result=value(name); if(result is! int) throw ArgumentError('语言参数必须为整数：\$name'); return result; }
  switch(key) {
${cases.join('\n')}
    default: throw ArgumentError('语言资源键未声明：\$key');
  }
}
`);
 return target;
}
