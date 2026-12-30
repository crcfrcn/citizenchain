// 验证README工具迁移、菜单顺序和原正文保护；不读取用户状态或网络。
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {menu,menuEnd,replaceMenu,mapMarkdown,relativeLinks,translateSvg,parseSvg,svgTexts,languages,readmeRoots} from './build.mjs';

test('菜单沿用真实相对文档和原有显示方式',()=>{
 const values=[{code:'zh-CN',label:'简体中文',title:'语言'},{code:'en',label:'English',title:'Language'}],root=menu(values,'zh-CN'),translated=menu(values,'en',true);
 assert.ok(root.includes('align="right"'));assert.ok(root.includes('assets/i18n/en/README.md'));assert.ok(translated.includes('../../../README.md'));
 for(const name of ['script','select','details','summary','br'])assert.ok(!root.includes('<'+name));
});
test('只替换菜单片段，正文和已有前缀逐字节保留',()=>{
 const values=[{code:'zh-CN',label:'简体中文',title:'语言'},{code:'en',label:'English',title:'Language'}],prefix='<!-- public fixture -->\n',body='\r\n\r\n# 原有正文\n\n字节、命令与图像均保持。\n';
 const source=prefix+menu(values,'zh-CN').trimEnd()+body,changed=replaceMenu(source,[...values].reverse(),'zh-CN');
 assert.equal(changed.slice(changed.indexOf(menuEnd)+menuEnd.length),body);assert.ok(changed.startsWith(prefix));assert.ok(changed.indexOf('lang="en"')<changed.indexOf('lang="zh-CN"'));
 assert.throws(()=>replaceMenu('no menu',values,'zh-CN'));assert.throws(()=>replaceMenu(source+source,values,'zh-CN'));
});
test('Markdown翻译不解析命令与代码围栏',()=>{
 const tick=String.fromCharCode(96),fence=tick.repeat(3),source='# 标题\n\n说明 '+tick+'accountId'+tick+' [链接](node/src/lib.rs)。\n\n'+fence+'sh\nexport CC_BASE="$HOME/.local/share"\nnode scripts/build.mjs linux-arm\n'+fence+'\n',seen=[];
 const result=mapMarkdown(source,value=>{seen.push(value);return 'translated';});
 assert.ok(result.includes('node scripts/build.mjs linux-arm'));assert.ok(result.includes('export CC_BASE="$HOME/.local/share"'));assert.ok(!seen.some(value=>value.includes('export CC_BASE')));
});
test('译文目录的图像、源码与锚点链接保持原目标',()=>{
 const result=relativeLinks('![Picture](assets/readme/overview.svg)\n[Code](node/)\n[Anchor](#start)\n<img src="icons/logo.png">',new Set(['overview.svg']));
 for(const expected of ['(overview.svg)','(../../../node/)','(#start)','src="../../../icons/logo.png"'])assert.ok(result.includes(expected));
});
test('长译文扩大SVG布局，保留可读字号与RTL方向',()=>{
 const source='<svg xmlns="http://www.w3.org/2000/svg" height="140" viewBox="0 0 300 140"><rect x="0" y="0" width="300" height="140"/><text x="20" y="40" font-size="20">标题</text><text x="20" y="90" font-size="20">正文</text></svg>';
 const result=translateSvg(source,value=>value==='标题'?'A much longer translated heading that needs several readable lines':'Body'),nodes=parseSvg(result);
 assert.ok(Number(nodes[0].attrs.height)>140);assert.ok(nodes.filter(node=>node.tag==='text').length>2);assert.ok(svgTexts(result).every(Boolean));
 const rtl=parseSvg(translateSvg(source,()=> 'العربية',true));assert.ok(rtl.filter(node=>node.tag==='text').every(node=>node.attrs.direction==='rtl'));
});
test('RTL在共享背景框中保留独立的列',()=>{
 const source='<svg xmlns="http://www.w3.org/2000/svg" height="120" viewBox="0 0 600 120"><rect x="0" y="0" width="600" height="120"/><text x="20" y="60" font-size="20">第一列</text><text x="320" y="60" font-size="20">第二列</text></svg>',nodes=parseSvg(translateSvg(source,()=> 'العربية',true)),positions=nodes.filter(node=>node.tag==='text').map(node=>Number(node.attrs.x));
 assert.equal(new Set(positions).size,2);assert.ok(positions[0]<300);assert.ok(positions[1]>300);
});
test('静态README语言清单直接使用共享顺序，不含设备语言项',()=>{
 assert.deepEqual(languages().map(item=>item.code),['zh-CN','zh-TW','en','de','fr','ja','ko','hi','th','id','ar','es','it','pt','ru','tr','vi']);
});
test('受控SVG拒绝标签不匹配和外部实体',()=>{
 assert.throws(()=>parseSvg('<svg><text></svg>'));assert.throws(()=>parseSvg('<!DOCTYPE svg><svg/>'));
});

// 仓库和官网包的菜单及图像引用均相对各自的 README 根目录。
test('现有仓库和公民链官网包共用 README 相对链接规则',()=>{
 const items=[{code:'zh-CN',label:'简体中文',title:'语言'},{code:'en',label:'English',title:'Language'}];
 const roots=readmeRoots('/workspace',['citizenwallet','website','citizensdk','citizenserve','citizenchain','citizenapp']);
 assert.equal(roots.website,'/workspace/citizenchain/website');
 assert.equal(roots.citizenchain,'/workspace/citizenchain');
 for(const root of Object.values(roots)){
 assert.ok(menu(items,'zh-CN',false,root).includes('assets/i18n/en/README.md'));
 const translated=menu(items,'en',true,root);
 assert.ok(translated.includes('../../../README.md'));
 assert.ok(translated.includes('../../readme/language.svg'));
 const links=relativeLinks('[Code](lib/)\n<img src="assets/icons/citizen-logo.png">',new Set(),root);
 assert.ok(links.includes('../../../lib/'));
 assert.ok(links.includes('../../../assets/icons/citizen-logo.png'));
 }
});
