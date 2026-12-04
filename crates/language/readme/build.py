#!/usr/bin/env python3
"""Build GitHub-compatible README language menus and static translations offline."""
import argparse
import bisect
import copy
import html
import json
import os
from pathlib import Path
import re
import subprocess
import unicodedata
import xml.etree.ElementTree as ET

HERE = Path(__file__).resolve().parent
LANGUAGE = HERE.parent
CHAIN = LANGUAGE.parent.parent
PRODUCTS = ('citizenchain', 'citizenapp', 'citizenwallet', 'citizensdk', 'citizenserve', 'citizenweb')
START = '<!-- readme-language-menu:start -->'
END = '<!-- readme-language-menu:end -->'
NOTE = '本译文为机器翻译稿；命令、路径和接口名称保持原样，技术含义以简体中文原文为准。'
CJK = re.compile(r'[\u3400-\u9fff]')


def languages():
    program = f'''import {{readNodeCatalog}} from {json.dumps((LANGUAGE/'src/prepare.mjs').as_uri())};
import {{languagesFor}} from {json.dumps((LANGUAGE/'src/index.mjs').as_uri())};
const c=readNodeCatalog();console.log(JSON.stringify(languagesFor(c).map(l=>({{...l,title:c.resources[l.code].translation["语言"]}}))));'''
    result = subprocess.run([os.environ.get('NODE', 'node'), '--input-type=module', '-e', program], check=True, capture_output=True, text=True)
    return json.loads(result.stdout)


def original(text):
    return re.sub(re.escape(START) + r'.*?' + re.escape(END) + r'\s*', '', text, flags=re.S)


def map_markdown(source, translate):
    """Translate visible prose; preserve Markdown structure, code, links and anchors."""
    lines = []; fence = None
    for line in source.splitlines():
        marker = re.match(r'^\s*(```+|~~~+)(.*)$', line)
        if marker:
            fence = marker.group(2).strip() if fence is None else None
            lines.append(line); continue
        if fence is not None:
            if fence == 'text' and '# ' in line:
                before, comment = line.split('# ', 1)
                line = before + '# ' + translate(comment)
            lines.append(line); continue
        if not CJK.search(line):
            lines.append(line); continue
        # Accessible image labels are text too; never translate HTML attributes or paths.
        line = re.sub(r'alt="([^"]*)"', lambda m: 'alt="' + html.escape(translate(html.unescape(m[1])), quote=True) + '"', line)
        if re.match(r'^\s*<', line):
            lines.append(line); continue
        if line.lstrip().startswith('|'):
            pieces = line.split('|')
            for i in range(1, len(pieces)-1):
                value = pieces[i]; stripped = value.strip()
                if CJK.search(stripped): pieces[i] = ' ' + translate(stripped) + ' '
            lines.append('|'.join(pieces)); continue
        match = re.match(r'^(\s*(?:#{1,6}\s+|>\s*|[-*]\s+|\d+\.\s+)?)(.*)$', line)
        lines.append(match[1] + translate(match[2]))
    return '\n'.join(lines) + '\n'


def source_strings(repositories):
    values = {NOTE}
    def remember(value):
        if CJK.search(value): values.add(value)
        return value
    for product, root in repositories.items():
        body=original((root/'README.md').read_text())
        map_markdown(body, remember)
        for label in re.findall(r'!?\[([^\]\n]+)\]\([^)]*\)',body):remember(label)
        for image in (root/'assets/readme').glob('*.svg'):
            if image.name == 'language.svg': continue
            for element in ET.parse(image).iter():
                if element.tag.rsplit('}',1)[-1] in ('text','title','desc') and element.text:
                    remember(element.text)
    return sorted(values)


def menu(items, code, local=False):
    current = next(item for item in items if item['code'] == code)
    icon = '../../language.svg' if local else 'assets/readme/language.svg'
    rows = [START, '<div align="right">', '<details>', f'<summary><img src="{icon}" width="18" height="18" alt="{html.escape(current["title"],quote=True)}"> <strong>{html.escape(current["label"])}</strong></summary>', '', '<p>']
    for item in items:
        target = item['code']
        if local:
            href = '../../../../README.md' if target == 'zh-CN' else '../'+target+'/README.md'
        else:
            href = 'README.md' if target == 'zh-CN' else 'assets/readme/i18n/'+target+'/README.md'
        suffix = ' ✓' if target == code else ''
        rows.append(f'<a href="{href}" lang="{target}" hreflang="{target}">{html.escape(item["label"])}{suffix}</a><br>')
    return '\n'.join(rows + ['</p>', '</details>', '</div>', END, '']) + '\n'


def relative_links(source, svg_names):
    def url(value):
        if re.match(r'^(?:[a-z][a-z0-9+.-]*:|#|/)', value, re.I): return value
        if value.startswith('assets/readme/') and Path(value).name in svg_names: return Path(value).name
        return '../../../../' + value
    source = re.sub(r'(\]\()([^\s)]+)(\))', lambda m:m[1]+url(m[2])+m[3], source)
    return re.sub(r'((?:src|href)=")([^"]+)(")',lambda m:m[1]+url(m[2])+m[3],source)


def text_width(value, size):
    width = 0
    for char in value:
        if unicodedata.combining(char): continue
        width += size * (1 if unicodedata.east_asian_width(char) in ('W','F') else .34 if char.isspace() else .68)
    return width


def wrapped(value, width, size):
    # Word breaks for alphabetic scripts; character fallback for long/CJK words.
    pieces = re.findall(r'\S+\s*|\s+', value)
    result=[];line=''
    for word in pieces:
        if text_width(line+word,size) <= width:
            line += word;continue
        if line.strip():result.append(line.strip());line=''
        for char in word:
            if line and text_width(line+char,size)>width:
                result.append(line.strip());line=''
            line+=char
    if line.strip():result.append(line.strip())
    return result or ['']


def translate_svg(source, translate, rtl=False):
    """Expand SVG rows for translated text instead of shrinking it illegibly."""
    ns='http://www.w3.org/2000/svg';ET.register_namespace('',ns)
    tree=ET.fromstring(source)
    rectangles=[]
    for e in tree.iter('{'+ns+'}rect'):
        try:rectangles.append(tuple(float(e.get(k,'0')) for k in ('x','y','width','height')))
        except ValueError:pass
    rows={}; entries=[]
    source_texts=list(tree.iter('{'+ns+'}text'))
    parents={child:parent for parent in tree.iter() for child in parent}
    for e in tree.iter():
        tag=e.tag.rsplit('}',1)[-1]
        if tag in ('title','desc') and e.text:e.text=translate(e.text)
        if tag!='text' or not e.text:continue
        e.text=translate(e.text)
        x=float(e.get('x','0'));y=float(e.get('y','0'));size=float(e.get('font-size','20'));anchor=e.get('text-anchor','start')
        candidates=[r for r in rectangles if r[0]<=x<=r[0]+r[2] and r[1]<=y<=r[1]+r[3]]
        rect=min(candidates,key=lambda r:r[2]*r[3]) if candidates else (0,0,1200,1000)
        width=rect[0]+rect[2]-x-20 if anchor=='start' else min(x-rect[0],rect[0]+rect[2]-x)*2-30
        # Shared background panels may contain several independently aligned columns.
        following=[float(other.get('x','0')) for other in source_texts if other is not e and abs(float(other.get('y','0'))-y)<.01 and float(other.get('x','0'))>x]
        if anchor=='start' and following: width=min(width,min(following)-x-24)
        width=max(90,width)
        parts=wrapped(e.text,width,size);extra=(len(parts)-1)*size*1.3
        rows[y]=max(rows.get(y,0),extra)
        entries.append((e,x,y,size,anchor,rect,width,parts))
    keys=sorted(rows);prefix=[0]
    for y in keys:prefix.append(prefix[-1]+rows[y])
    def Y(y):return y+prefix[bisect.bisect_left(keys,y)]
    def number(value):return f'{value:.2f}'.rstrip('0').rstrip('.')
    for e in tree.iter():
        tag=e.tag.rsplit('}',1)[-1]
        if tag=='rect':
            y=float(e.get('y','0'));h=float(e.get('height','0'));e.set('y',number(Y(y)));e.set('height',number(Y(y+h)-Y(y)))
        elif tag=='path' and e in list(tree):
            d=e.get('d','');tokens=re.findall(r'[MLHVZmlhvz]|-?\d+(?:\.\d+)?',d)
            if ''.join(tokens)!=re.sub(r'[\s,]+','',d):raise ValueError('Unsupported diagram path')
            command=None;coord=0;out=[]
            for token in tokens:
                if re.fullmatch('[A-Za-z]',token):command=token;coord=0;out.append(token);continue
                value=float(token)
                if command=='V' or command in ('M','L') and coord%2==1:value=Y(value)
                out.append(number(value));coord+=1
            e.set('d',' '.join(out))
    for e,x,y,size,anchor,rect,width,parts in entries:
        if rtl:
            e.set('direction','rtl')
            if anchor=='start':x+=width
        e.set('x',number(x));e.set('y',number(Y(y)))
        e.text=parts[0]
        for i,part in enumerate(parts[1:],1):
            child=copy.deepcopy(e)
            child.set('y',number(Y(y)+i*size*1.3));child.text=part
            parents[e].append(child)
    view=[float(v) for v in tree.get('viewBox','0 0 1200 600').split()]
    height=Y(view[3]);tree.set('height',number(height));view[3]=height;tree.set('viewBox',' '.join(number(v) for v in view))
    return ET.tostring(tree,encoding='unicode')+'\n'


def generate(repositories, check=False):
    items=languages();needed=set(source_strings(repositories));icon=(HERE/'language.svg').read_text();written=[]
    def save(path,text):
        if check:
            if not path.is_file() or path.read_text()!=text:raise ValueError('Generated README resource is stale: '+str(path))
        else:path.parent.mkdir(parents=True,exist_ok=True);path.write_text(text)
        written.append(path)
    catalogs={}
    for item in items:
        code=item['code']
        if code=='zh-CN':continue
        catalog=json.loads((HERE/'locales'/(code+'.json')).read_text())
        if catalog.get('schema')!=1 or catalog.get('sourceLocale')!='zh-CN' or catalog.get('locale')!=code:
            raise ValueError('Invalid README locale metadata: '+code)
        missing=needed-set(catalog['messages'])
        if missing:raise ValueError(code+' missing README translations: '+repr(sorted(missing)[:2]))
        if any(not isinstance(catalog['messages'][key],str) or not catalog['messages'][key].strip() or re.search(r'ZXQ\d+QXZ',catalog['messages'][key]) for key in needed):
            raise ValueError('Empty or unresolved README translation: '+code)
        catalogs[code]=catalog['messages']
    for name,root in repositories.items():
        source=original((root/'README.md').read_text());svgs={p.name:p.read_text() for p in (root/'assets/readme').glob('*.svg') if p.name!='language.svg'}
        save(root/'assets/readme/language.svg',icon)
        save(root/'README.md',menu(items,'zh-CN')+source)
        for code,messages in catalogs.items():
            def translate(value):
                result=messages[value] if CJK.search(value) else value
                result=re.sub(r'\*\*(.*?)\*\*',lambda m:'**'+m[1].strip()+'**',result)
                result=re.sub(r'^(Citizen\w+)\s*·\s*\1$',r'\1',result)
                labels={m[3]:(messages[m[2]] if CJK.search(m[2]) else m[2]) for m in re.finditer(r'(!?)\[([^\]\n]+)\]\(([^)]+)\)',value)}
                # Keep complete, clickable link labels even when a draft translator reorders prose.
                result=re.sub(r'(!?)\[([^\]\n]*)\]\(([^)]+)\)',lambda m:m[1]+'['+labels.get(m[3],m[2]).strip()+']('+m[3]+')',result)
                return result
            body=relative_links(map_markdown(source,translate),svgs)
            note=translate(NOTE)
            if code=='ar':
                body=re.sub(r'(```[^\n]*\n[\s\S]*?\n```)',lambda m:'<div dir="ltr">\n\n'+m[0]+'\n\n</div>',body)
            folder=root/'assets/readme/i18n'/code
            content=body+'\n---\n\n'+note+' ['+items[0]['label']+'](../../../../README.md)\n'
            if code=='ar':content='<div dir="rtl">\n\n'+content+'\n</div>\n'
            save(folder/'README.md',menu(items,code,True)+content)
            for image,data in svgs.items():save(folder/image,translate_svg(data,translate,code=='ar'))
    return written


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--workspace',type=Path,default=CHAIN.parent)
    parser.add_argument('--products',nargs='+',choices=PRODUCTS,default=PRODUCTS)
    parser.add_argument('--check',action='store_true')
    parser.add_argument('--extract',type=Path)
    args=parser.parse_args();roots={name:args.workspace/name for name in args.products}
    if args.extract:
        args.extract.write_text(json.dumps({'languages':languages(),'messages':source_strings(roots)},ensure_ascii=False,indent=2)+'\n');print('Extracted README messages');return
    files=generate(roots,args.check);print(('Checked' if args.check else 'Generated')+f' {len(files)} README resources; Simplified Chinese remains default.')
if __name__=='__main__':main()
