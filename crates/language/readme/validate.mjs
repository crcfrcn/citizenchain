#!/usr/bin/env node
// 校验静态README菜单、原命令、相对链接及SVG资源，不改写产品文件。
import {readFileSync,existsSync,readdirSync} from 'node:fs';
import {resolve,dirname,join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {products,chainRoot,languages,original,menuEnd,menu,readmeDirectory,decode,parseSvg} from './build.mjs';

const read=path=>readFileSync(path,'utf8');
function fences(value){return [...value.matchAll(/^\x60{3}([^\n]*)\n([\s\S]*?)^\x60{3}/gmu)].map(match=>[match[1].trim(),match[2]]);}
function code(value){return [...value.replace(/^\x60{3}[\s\S]*?^\x60{3}/gmu,'').matchAll(/\x60([^\x60\n]+)\x60/gu)].map(match=>match[1]).sort();}
function exists(document,url){
 if(/^(?:[a-z][a-z0-9+.-]*:|#|\/)/iu.test(url))return;
 const target=resolve(dirname(document),decode(url).split('#')[0]);
 if(!existsSync(target))throw Error('README链接缺失：'+document+' '+url);
}
export function validate(repositories){
 const items=languages();let documents=0,images=0;
 for(const root of Object.values(repositories)){
  const source=original(read(join(root,'README.md'))),expected=fences(source).filter(([kind])=>kind!=='text').map(([,value])=>value),identifiers=code(source);
  for(const item of items){
   const local=item.code!=='zh-CN',document=local?join(root,readmeDirectory(root),item.code,'README.md'):join(root,'README.md'),raw=read(document),end=raw.indexOf(menuEnd);
   if(end<0)throw Error('README缺少菜单：'+document);
   const header=raw.slice(0,end+menuEnd.length),body=raw.slice(end+menuEnd.length);
   if(header!==menu(items,item.code,local,root).trimEnd())throw Error('README语言顺序或菜单内容不符：'+document);
   if(/<script|<select|<details|<summary/iu.test(header))throw Error('README菜单不能依赖脚本或折叠控件');
   for(const link of header.matchAll(/(?:href|src)="([^"]*)"/gu))exists(document,link[1]);
   if(JSON.stringify(fences(body).filter(([kind])=>kind!=='text').map(([,value])=>value))!==JSON.stringify(expected))throw Error('README命令发生变化：'+document);
   if(JSON.stringify(code(body))!==JSON.stringify(identifiers))throw Error('README代码标识发生变化：'+document);
   for(const link of body.matchAll(/!?\[([^\]\n]*)\]\(([^)]+)\)/gu)){if(!link[1].trim())throw Error('README链接标签为空：'+document);exists(document,link[2]);}
   for(const link of body.matchAll(/(?:src|href)="([^"]*)"/gu))exists(document,link[1]);
   if(item.code==='ar'&&!body.includes('<div dir="rtl">'))throw Error('README缺少RTL正文：'+document);
   if(local)for(const file of readdirSync(dirname(document)).filter(name=>name.endsWith('.svg'))){parseSvg(read(join(dirname(document),file)));images++;}
   documents++;
  }
 }
 return {documents,images};
}
if(process.argv[1]&&resolve(process.argv[1])===fileURLToPath(import.meta.url)){
 const args=process.argv.slice(2);let workspace=dirname(chainRoot),selected=products;
 while(args.length){const flag=args.shift();if(flag==='--workspace')workspace=resolve(args.shift());else if(flag==='--products'){selected=[];while(args.length&&!args[0].startsWith('--'))selected.push(args.shift());if(!selected.length||selected.some(name=>!products.includes(name)))throw Error('README产品范围无效');}else throw Error('未知校验参数：'+flag);}
 console.log(JSON.stringify(validate(Object.fromEntries(selected.map(name=>[name,join(workspace,name)])))));
}
