// JavaScript仅提供资源和标准ICU格式化；菜单、偏好保存及React绑定归产品。
// @ts-check
import {IntlMessageFormat} from 'intl-messageformat';

/** @typedef {{resources:Record<string,{translation:Record<string,string>}>,parameters:Record<string,string[]>,menu:string[]}} Catalog */

/** @param {Catalog} catalog */
export function resourcesFor(catalog){return catalog.resources;}

/** @param {Catalog} catalog */
export function languagesFor(catalog){
 return catalog.menu.map(code=>({code,label:catalog.resources[code].translation['languageName']}));
}

/** 设备匹配只读支持语言，不使用菜单顺序决定兜底。
 * @param {Catalog} catalog @param {readonly string[]} preferences */
export function resolveDeviceLanguage(catalog,preferences){
 const supported=Object.keys(catalog.resources);
 for(const preference of preferences){
  let locale;try{locale=new Intl.Locale(preference);}catch{continue;}
  if(supported.includes(locale.baseName))return locale.baseName;
  const candidates=supported.filter(code=>new Intl.Locale(code).language===locale.language);
  if(!candidates.length)continue;
  const full=locale.maximize();
  return candidates.find(code=>{const value=new Intl.Locale(code).maximize();return value.region===full.region&&value.script===full.script;})
   ??candidates.find(code=>new Intl.Locale(code).maximize().script===full.script)
   ??candidates[0];
 }
 if(!Object.prototype.hasOwnProperty.call(catalog.resources,'en'))throw Error('语言资源缺少英文兜底');
 return 'en';
}

/** @param {string} source @param {string} locale @param {Record<string,string|number>} values */
export function formatMessage(source,locale,values){
 const value=new IntlMessageFormat(source,locale,undefined,{ignoreTag:true}).format(values);
 if(typeof value!=='string')throw TypeError('语言消息必须输出文本');
 return value;
}

/** @param {string} source */
export function messageParameters(source){
 /** @type {string[]} */
 const names=[];
 /** @param {ReturnType<IntlMessageFormat['getAst']>} elements */
 function visit(elements){
  for(const element of elements){
   if('value' in element&&element.type>=1&&element.type<=6)names.push(element.value);
   if('options' in element)for(const option of Object.values(element.options))visit(option.value);
   if('children' in element)visit(element.children);
  }
 }
 visit(new IntlMessageFormat(source,'en',undefined,{ignoreTag:true}).getAst());
 return names;
}

/**
 * i18next公开后处理接口。只缓存公开模板，不缓存账户、备注或其它动态参数。
 * @param {Catalog} catalog
 * @param {()=>string} locale
 * @param {{fallback?:boolean}} options
 * @returns {{type:'postProcessor',name:string,process:(value:string,key:unknown,options:Record<string,unknown>)=>string}}
 */
export function messageFormatter(catalog,locale,{fallback=false}={}){
 /** @type {Map<string,IntlMessageFormat>} */
 const cache=new Map();
 return {type:'postProcessor',name:'language',process(value,key,options){
  const id=(Array.isArray(key)?key:[key]).find(item=>typeof item==='string'&&Object.prototype.hasOwnProperty.call(catalog.parameters,item));
  // 未注册的动态业务文本继续原样交付，不猜测其含义。
  if(typeof id!=='string')return value;
  /** @type {Record<string,string|number>} */
  const values={};
  for(const name of catalog.parameters[id]){
   if(!Object.prototype.hasOwnProperty.call(options,name)){
    if(fallback)return id;
    throw Error('语言消息缺少参数：'+name);
   }
   values[name]=options[name]==null?'':String(options[name]);
  }
  /** @param {string} source @param {string} language */
  const render=(source,language)=>{
   const entry=language+'\0'+source;
   let formatter=cache.get(entry);
   if(!formatter){
    formatter=new IntlMessageFormat(source,language,undefined,{ignoreTag:true});
    if(cache.size>=512){const first=cache.keys().next().value;if(first!==undefined)cache.delete(first);}
    cache.set(entry,formatter);
   }
   const result=formatter.format(values);
   if(typeof result!=='string')throw TypeError('语言消息必须输出文本');
   return result;
  };
  try{return render(value,locale());}
  catch(error){
   if(!fallback)throw error;
   const english=catalog.resources.en?.translation[id];
   if(english&&english!==value){
    try{return render(english,'en');}catch{}
   }
   return id;
  }
 }};
}
