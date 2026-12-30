#!/usr/bin/env node
// 共用README资源工具；本轮仅更新菜单，正文与配图生成仍使用同一Node入口。
import {readFileSync,writeFileSync,mkdirSync,readdirSync,existsSync} from 'node:fs';
import {resolve,dirname,join,basename} from 'node:path';
import {fileURLToPath} from 'node:url';
import {readNodeCatalog} from '../src/prepare.mjs';
import {languagesFor} from '../src/index.mjs';

export const here=dirname(fileURLToPath(import.meta.url));
export const chainRoot=resolve(here,'../../..');
export const products=['citizenchain','citizenapp','citizenwallet','citizensdk','citizenserve','website'];
// 官网文档归公民链的 website 包，其余 README 仍归各自仓库。
export function readmeRoots(workspace, selected){
 return Object.fromEntries(selected.map(name=>[name,name==='website'?join(workspace,'citizenchain',name):join(workspace,name)]));
}
export const menuStart='<!-- readme-language-menu:start -->';
export const menuEnd='<!-- readme-language-menu:end -->';
export const translationNote='本译文为机器翻译稿；命令、路径和接口名称保持原样，技术含义以简体中文原文为准。';
const cjk=/[\u3400-\u9fff]/u;
const read=path=>readFileSync(path,'utf8');
const escape=(value,attribute=false)=>String(value).replace(attribute?/[&<>"']/gu:/[&<>]/gu,char=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#x27;'}[char]));
export const decode=value=>value.replace(/&(?:amp|lt|gt|quot|apos|#x[0-9a-f]+|#[0-9]+);/giu,entity=>{
 if(entity.startsWith('&#'))return String.fromCodePoint(parseInt(entity.slice(entity[2].toLowerCase()==='x'?3:2,-1),entity[2].toLowerCase()==='x'?16:10));
 return {'&amp;':'&','&lt;':'<','&gt;':'>','&quot;':'"','&apos;':"'"}[entity.toLowerCase()];
});

export function languages(){
 const catalog=readNodeCatalog();
 return languagesFor(catalog).map(item=>({...item,title:catalog.resources[item.code].translation['语言']}));
}
export function original(text){
 const start=text.indexOf(menuStart),end=text.indexOf(menuEnd,start);
 if(start<0)return text;
 if(end<0)throw Error('README菜单结束标记缺失');
 return text.slice(0,start)+text.slice(end+menuEnd.length).replace(/^\s*/u,'');
}
export const readmeDirectory=()=> 'assets/i18n';
const rootLink=()=> '../../../';
export function menu(items,code,local=false,root=''){
 const current=items.find(item=>item.code===code);
 if(!current)throw Error('README语言未声明：'+code);
 const icon=local?'../../readme/language.svg':'assets/readme/language.svg';
 const links=items.map(item=>{
  const target=item.code,href=local?(target==='zh-CN'?rootLink(root)+'README.md':'../'+target+'/README.md'):(target==='zh-CN'?'README.md':readmeDirectory(root)+'/'+target+'/README.md');
  const label=escape(item.label,true),selected=target===code?'<strong>'+label+' ✓</strong>':label;
  return '<a href="'+href+'" lang="'+target+'" hreflang="'+target+'">'+selected+'</a>';
 });
 return [menuStart,'<div align="right">','<p>','<img src="'+icon+'" width="18" height="18" alt="'+escape(current.title,true)+'"> '+links.join(' · '),'</p>','</div>',menuEnd,'',''].join('\n');
}
export function replaceMenu(text,items,code,local=false,root=''){
 const start=text.indexOf(menuStart),end=text.indexOf(menuEnd,start);
 if(start<0||end<0||text.indexOf(menuStart,start+menuStart.length)>=0||text.indexOf(menuEnd,end+menuEnd.length)>=0)throw Error('README菜单标记缺失或重复');
 return text.slice(0,start)+menu(items,code,local,root).trimEnd()+text.slice(end+menuEnd.length);
}
export function mapMarkdown(source,translate){
 const lines=source.replace(/\r\n/gu,'\n').split('\n');if(lines.at(-1)==='')lines.pop();
 let fence=null;
 return lines.map(line=>{
  const marker=/^\s*(\x60{3,}|~{3,})(.*)$/u.exec(line);
  if(marker){fence=fence===null?marker[2].trim():null;return line;}
  if(fence!==null){if(fence==='text'&&line.includes('# ')){const at=line.indexOf('# ');return line.slice(0,at+2)+translate(line.slice(at+2));}return line;}
  if(!cjk.test(line))return line;
  line=line.replace(/alt="([^"]*)"/gu,(_all,value)=>'alt="'+escape(translate(decode(value)),true)+'"');
  if(/^\s*</u.test(line))return line;
  if(line.trimStart().startsWith('|')){const pieces=line.split('|');for(let i=1;i<pieces.length-1;i++){const text=pieces[i].trim();if(cjk.test(text))pieces[i]=' '+translate(text)+' ';}return pieces.join('|');}
  const match=/^(\s*(?:#{1,6}\s+|>\s*|[-*]\s+|\d+\.\s+)?)(.*)$/u.exec(line);
  return match[1]+translate(match[2]);
 }).join('\n')+'\n';
}
export function relativeLinks(source,svgNames,root=''){
 const url=value=>/^(?:[a-z][a-z0-9+.-]*:|#|\/)/iu.test(value)?value:value.startsWith('assets/readme/')&&svgNames.has(basename(value))?basename(value):rootLink(root)+value;
 return source.replace(/(\]\()([^\s)]+)(\))/gu,(_m,a,b,c)=>a+url(b)+c).replace(/((?:src|href)=")([^"]+)(")/gu,(_m,a,b,c)=>a+url(b)+c);
}

// 受控SVG模板的结构读取与定点编辑；保留未修改的XML、样式和图形内容。
export function parseSvg(source){
 if(/<!DOCTYPE|<!ENTITY/iu.test(source))throw Error('SVG不接受外部实体');
 const nodes=[],stack=[];
 const token=/<!--[\s\S]*?-->|<\?[\s\S]*?\?>|<!\[CDATA\[[\s\S]*?\]\]>|<\/?[A-Za-z][\w:.-]*(?:[^>"']|"[^"]*"|'[^']*')*>/gu;
 for(const match of source.matchAll(token)){
  const raw=match[0];if(/^<(!|\?)/u.test(raw))continue;
  const name=/^<\/?([\w:.-]+)/u.exec(raw)[1];
  if(raw.startsWith('</')){const node=stack.pop();if(!node||node.name!==name)throw Error('SVG结束标签不匹配');node.closeStart=match.index;node.end=match.index+raw.length;continue;}
  const attrs={};for(const value of raw.matchAll(/([\w:.-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/gu))attrs[value[1]]=decode(value[2]??value[3]);
  const node={name,tag:name.split(':').at(-1),attrs,parent:stack.at(-1),start:match.index,openEnd:match.index+raw.length,closeStart:match.index+raw.length,end:match.index+raw.length};
  nodes.push(node);if(!raw.endsWith('/>'))stack.push(node);
 }
 if(stack.length||nodes[0]?.tag!=='svg'||nodes.filter(node=>!node.parent).length!==1)throw Error('SVG结构无效');
 return nodes;
}
function textOf(source,node){
 const raw=source.slice(node.openEnd,node.closeStart);
 if(raw.startsWith('<![CDATA[')&&raw.endsWith(']]>'))return raw.slice(9,-3);
 if(raw.includes('<'))throw Error('SVG文本须为受控直接文本');
 return decode(raw);
}
export function svgTexts(source){return parseSvg(source).filter(node=>['text','title','desc'].includes(node.tag)).map(node=>textOf(source,node)).filter(Boolean);}
function textWidth(value,size){
 let width=0;for(const char of value){if(/\p{Mark}/u.test(char))continue;width+=size*(/[\u1100-\u115f\u2329\u232a\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\ufe10-\ufe6f\uff01-\uff60\uffe0-\uffe6]|\p{Extended_Pictographic}/u.test(char)?1:/\s/u.test(char)?.34:.68);}return width;
}
function wrapped(value,width,size){
 const result=[];let line='';
 for(const word of value.match(/\S+\s*|\s+/gu)??[]){
  if(textWidth(line+word,size)<=width){line+=word;continue;}
  if(line.trim()){result.push(line.trim());line='';}
  for(const char of word){if(line&&textWidth(line+char,size)>width){result.push(line.trim());line='';}line+=char;}
 }
 if(line.trim())result.push(line.trim());return result.length?result:[''];
}
const number=value=>Number(value.toFixed(2)).toString();
function opening(source,node,values){
 let raw=source.slice(node.start,node.openEnd);
 for(const [key,value]of Object.entries(values)){
  const pattern=new RegExp('(\\s'+key+'\\s*=\\s*)(?:"[^"]*"|\\x27[^\\x27]*\\x27)','u');
  if(pattern.test(raw))raw=raw.replace(pattern,(_m,head)=>head+'"'+escape(value,true)+'"');
  else raw=raw.replace(/\/?>$/u,match=>' '+key+'="'+escape(value,true)+'"'+match);
 }
 return raw;
}
export function translateSvg(source,translate,rtl=false){
 const nodes=parseSvg(source),root=nodes[0],texts=nodes.filter(node=>node.tag==='text'),rects=nodes.filter(node=>node.tag==='rect').map(node=>['x','y','width','height'].map(key=>Number(node.attrs[key]??0)));
 const rows=new Map(),entries=[],edits=[],clones=new Map();
 for(const node of nodes){
  if(['title','desc'].includes(node.tag)){const value=textOf(source,node);if(value)edits.push([node.openEnd,node.closeStart,escape(translate(value))]);}
  if(node.tag!=='text')continue;const text=textOf(source,node);if(!text)continue;
  const x=Number(node.attrs.x??0),y=Number(node.attrs.y??0),size=Number(node.attrs['font-size']??20),anchor=node.attrs['text-anchor']??'start';
  const candidates=rects.filter(rect=>rect[0]<=x&&x<=rect[0]+rect[2]&&rect[1]<=y&&y<=rect[1]+rect[3]).sort((a,b)=>a[2]*a[3]-b[2]*b[3]),rect=candidates[0]??[0,0,1200,1000];
  let width=anchor==='start'?rect[0]+rect[2]-x-20:Math.min(x-rect[0],rect[0]+rect[2]-x)*2-30;
  const following=texts.filter(other=>other!==node&&Math.abs(Number(other.attrs.y??0)-y)<.01&&Number(other.attrs.x??0)>x).map(other=>Number(other.attrs.x??0));
  if(anchor==='start'&&following.length)width=Math.min(width,Math.min(...following)-x-24);
  width=Math.max(90,width);const parts=wrapped(translate(text),width,size);
  rows.set(y,Math.max(rows.get(y)??0,(parts.length-1)*size*1.3));entries.push({node,x,y,size,anchor,width,parts});
 }
 const shift=y=>y+[...rows].filter(([key])=>key<y).reduce((sum,[,extra])=>sum+extra,0);
 for(const node of nodes){
  if(node.tag==='rect'){const y=Number(node.attrs.y??0),height=Number(node.attrs.height??0);edits.push([node.start,node.openEnd,opening(source,node,{y:number(shift(y)),height:number(shift(y+height)-shift(y))})]);}
  else if(node.tag==='path'&&node.parent===root){
   const path=node.attrs.d??'',tokens=path.match(/[MLHVZmlhvz]|-?\d+(?:\.\d+)?/gu)??[];if(tokens.join('')!==path.replace(/[\s,]+/gu,''))throw Error('SVG路径格式未声明');
   let command='',coordinate=0;const result=tokens.map(token=>{if(/^[A-Za-z]$/u.test(token)){command=token;coordinate=0;return token;}let value=Number(token);if(command==='V'||['M','L'].includes(command)&&coordinate%2===1)value=shift(value);coordinate++;return number(value);});
   edits.push([node.start,node.openEnd,opening(source,node,{d:result.join(' ')})]);
  }
 }
 for(const {node,x,y,size,anchor,width,parts}of entries){
  const values={x:number(rtl&&anchor==='start'?x+width:x),y:number(shift(y)),...(rtl?{direction:'rtl'}:{})};
  edits.push([node.start,node.end,opening(source,node,values)+escape(parts[0])+'</'+node.name+'>']);
  for(let i=1;i<parts.length;i++){const at=node.parent.closeStart;clones.set(at,(clones.get(at)??'')+opening(source,node,{...values,y:number(shift(y)+i*size*1.3)})+escape(parts[i])+'</'+node.name+'>');}
 }
 const view=(root.attrs.viewBox??'0 0 1200 600').split(/\s+/u).map(Number);view[3]=shift(view[3]);
 edits.push([root.start,root.openEnd,opening(source,root,{height:number(view[3]),viewBox:view.map(number).join(' ')})]);
 for(const [at,value]of clones)edits.push([at,at,value]);
 edits.sort((a,b)=>b[0]-a[0]);let output=source;
 for(const [start,end,value]of edits)output=output.slice(0,start)+value+output.slice(end);
 return output.trimEnd()+'\n';
}
export function sourceStrings(repositories){
 const values=new Set([translationNote]),remember=value=>{if(cjk.test(value))values.add(value);return value;};
 for(const root of Object.values(repositories)){
  const body=original(read(join(root,'README.md')));mapMarkdown(body,remember);
  for(const match of body.matchAll(/!?\[([^\]\n]+)\]\([^)]*\)/gu))remember(match[1]);
  for(const file of readdirSync(join(root,'assets/readme')).filter(name=>name.endsWith('.svg')&&name!=='language.svg'))for(const value of svgTexts(read(join(root,'assets/readme',file))))remember(value);
 }
 return [...values].sort();
}
export function generate(repositories,{check=false,menusOnly=false}={}){
 const items=languages(),written=[];
 const save=(path,text)=>{if(check){if(!existsSync(path)||read(path)!==text)throw Error('README资源需要更新：'+path);}else{mkdirSync(dirname(path),{recursive:true});writeFileSync(path,text);}written.push(path);};
 if(menusOnly){for(const root of Object.values(repositories))for(const item of items){const local=item.code!=='zh-CN',path=local?join(root,readmeDirectory(root),item.code,'README.md'):join(root,'README.md');save(path,replaceMenu(read(path),items,item.code,local,root));}return written;}
 const needed=sourceStrings(repositories),catalogs={},icon=read(join(here,'language.svg'));
 for(const item of items){
  if(item.code==='zh-CN')continue;const catalog=JSON.parse(read(join(here,'locales',item.code+'.json')));
  if(catalog.schema!==1||catalog.sourceLocale!=='zh-CN'||catalog.locale!==item.code)throw Error('README译文声明无效：'+item.code);
  for(const key of needed)if(typeof catalog.messages[key]!=='string'||!catalog.messages[key].trim()||/ZXQ\d+QXZ/u.test(catalog.messages[key]))throw Error('README译文缺失：'+item.code+' '+key);
  catalogs[item.code]=catalog.messages;
 }
 for(const root of Object.values(repositories)){
  const source=original(read(join(root,'README.md'))),svgs=new Map(readdirSync(join(root,'assets/readme')).filter(name=>name.endsWith('.svg')&&name!=='language.svg').map(name=>[name,read(join(root,'assets/readme',name))]));
  save(join(root,'assets/readme/language.svg'),icon);save(join(root,'README.md'),menu(items,'zh-CN',false,root)+source);
  for(const [code,messages]of Object.entries(catalogs)){
   const translate=value=>{
    let result=cjk.test(value)?messages[value]:value;if(typeof result!=='string')throw Error('README译文缺失：'+code);
    result=result.replace(/\*\*(.*?)\*\*/gu,(_m,label)=>'**'+label.trim()+'**').replace(/^(Citizen\w+)\s*·\s*\1$/u,'$1');
    const labels=new Map([...value.matchAll(/(!?)\[([^\]\n]+)\]\(([^)]+)\)/gu)].map(match=>[match[3],cjk.test(match[2])?messages[match[2]]:match[2]]));
    return result.replace(/(!?)\[([^\]\n]*)\]\(([^)]+)\)/gu,(_m,image,label,url)=>image+'['+(labels.get(url)??label).trim()+']('+url+')');
   };
   let body=relativeLinks(mapMarkdown(source,translate),new Set(svgs.keys()),root);
   if(code==='ar')body=body.replace(/(\x60{3}[^\n]*\n[\s\S]*?\n\x60{3})/gu,'<div dir="ltr">\n\n$1\n\n</div>');
   let content=body+'\n---\n\n'+translate(translationNote)+' ['+items[0].label+']('+rootLink(root)+'README.md)\n';
   if(code==='ar')content='<div dir="rtl">\n\n'+content+'\n</div>\n';
   const folder=join(root,readmeDirectory(root),code);save(join(folder,'README.md'),menu(items,code,true,root)+content);
   for(const [name,data]of svgs)save(join(folder,name),translateSvg(data,translate,code==='ar'));
  }
 }
 return written;
}
if(process.argv[1]&&resolve(process.argv[1])===fileURLToPath(import.meta.url)){
 const args=process.argv.slice(2);let workspace=dirname(chainRoot),selected=products,check=false,menusOnly=false,extract;
 while(args.length){const flag=args.shift();if(flag==='--workspace')workspace=resolve(args.shift());else if(flag==='--products'){selected=[];while(args.length&&!args[0].startsWith('--'))selected.push(args.shift());if(!selected.length||selected.some(name=>!products.includes(name)))throw Error('README产品范围无效');}else if(flag==='--check')check=true;else if(flag==='--menus-only')menusOnly=true;else if(flag==='--extract')extract=resolve(args.shift());else throw Error('未知README参数：'+flag);}
 const roots=readmeRoots(workspace,selected);
 if(extract)writeFileSync(extract,JSON.stringify({languages:languages(),messages:sourceStrings(roots)},null,2)+'\n');
 else console.log((check?'Checked ':'Updated ')+generate(roots,{check,menusOnly}).length+' README resources');
}
