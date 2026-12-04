#!/usr/bin/env python3
"""Validate static README navigation, content protection and localized figures."""
from collections import Counter
from html.parser import HTMLParser
from pathlib import Path
import re
import xml.etree.ElementTree as ET
import build

class Links(HTMLParser):
    def __init__(self):super().__init__();self.links=[];self.images=[]
    def handle_starttag(self,tag,attrs):
        data=dict(attrs)
        if tag=='a' and 'href' in data:self.links.append(data['href'])
        if tag=='img' and 'src' in data:self.images.append(data['src'])

def fences(value):return [(m[1].strip(),m[2]) for m in re.finditer(r'^```([^\n]*)\n(.*?)^```',value,re.M|re.S)]
def exists(document,url):
    if re.match(r'^(?:[a-z][a-z0-9+.-]*:|#|/)',url,re.I):return
    target=(document.parent/url.split('#')[0]).resolve()
    if not target.exists():raise ValueError(f'Missing link: {document}: {url}')

def main():
    items=build.languages();docs=0;images=0
    for name in build.PRODUCTS:
        root=build.CHAIN.parent/name;source=build.original((root/'README.md').read_text())
        expected=[value for kind,value in fences(source) if kind!='text']
        for item in items:
            code=item['code'];document=root/'README.md' if code=='zh-CN' else root/'assets/readme/i18n'/code/'README.md'
            raw=document.read_text();menu=raw.split(build.END,1)[0]
            parser=Links();parser.feed(menu)
            if len(parser.links)!=len(items):raise ValueError(f'Language count: {document}')
            for url in parser.links+parser.images:exists(document,url)
            if '<script' in raw.lower() or '<select' in raw.lower():raise ValueError('README cannot depend on an executable widget')
            body=raw.split(build.END,1)[1]
            if [value for kind,value in fences(body) if kind!='text']!=expected:raise ValueError('Commands/code changed: '+str(document))
            expected_code=Counter(re.findall(r'`([^`\n]+)`',re.sub(r'^```.*?^```','',source,flags=re.M|re.S)))
            actual_code=Counter(re.findall(r'`([^`\n]+)`',re.sub(r'^```.*?^```','',body,flags=re.M|re.S)))
            if expected_code!=actual_code:raise ValueError('Inline identifiers changed: '+str(document))
            for label,url in re.findall(r'!?\[([^\]\n]*)\]\(([^)]+)\)',body):
                if not label.strip():raise ValueError('Empty link label: '+str(document))
                exists(document,url)
            parser=Links();parser.feed(body)
            for url in parser.links+parser.images:exists(document,url)
            if code=='ar' and '<div dir="rtl">' not in body:raise ValueError('RTL body missing')
            if code!='zh-CN':
                for svg in document.parent.glob('*.svg'):ET.parse(svg);images+=1
            docs+=1
    print(f'Validated {docs} README pages, 17-language menus, protected code, relative links and {images} localized SVGs.')

if __name__=='__main__':main()
