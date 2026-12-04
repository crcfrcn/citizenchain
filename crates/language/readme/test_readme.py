"""README translation invariants; no product state, secrets or network are used."""
import unittest
import xml.etree.ElementTree as ET
import build

class ReadmeTests(unittest.TestCase):
    def test_menu_uses_real_relative_documents(self):
        values=[{'code':'zh-CN','label':'简体中文','title':'语言'},{'code':'en','label':'English','title':'Language'}]
        root=build.menu(values,'zh-CN')
        translated=build.menu(values,'en',True)
        self.assertIn('align="right"',root)
        self.assertIn('assets/readme/i18n/en/README.md',root)
        self.assertIn('../../../../README.md',translated)
        self.assertNotIn('<script',root)
        self.assertNotIn('<select',root)
        self.assertNotIn('<details open',root)

    def test_source_prose_does_not_translate_executable_examples(self):
        source='# 标题\n\n说明 `accountId` [链接](node/src/lib.rs)。\n\n```sh\nexport CC_BASE="$HOME/.local/share"\nnode scripts/build.mjs linux-arm\n```\n'
        seen=[]
        result=build.map_markdown(source,lambda value:seen.append(value) or 'translated')
        self.assertIn('node scripts/build.mjs linux-arm',result)
        self.assertIn('export CC_BASE="$HOME/.local/share"',result)
        self.assertFalse(any('export CC_BASE' in value for value in seen))

    def test_image_and_code_links_resolve_from_language_subdirectory(self):
        result=build.relative_links('![Picture](assets/readme/overview.svg)\n[Code](node/)\n[Anchor](#start)\n<img src="icons/logo.png">',{'overview.svg'})
        self.assertIn('(overview.svg)',result)
        self.assertIn('(../../../../node/)',result)
        self.assertIn('(#start)',result)
        self.assertIn('src="../../../../icons/logo.png"',result)

    def test_long_translations_expand_figures_instead_of_overlap(self):
        source='<svg xmlns="http://www.w3.org/2000/svg" height="140" viewBox="0 0 300 140"><rect x="0" y="0" width="300" height="140"/><text x="20" y="40" font-size="20">标题</text><text x="20" y="90" font-size="20">正文</text></svg>'
        result=build.translate_svg(source,lambda value:'A much longer translated heading that needs several readable lines' if value=='标题' else 'Body')
        tree=ET.fromstring(result);texts=list(tree.iter('{http://www.w3.org/2000/svg}text'))
        self.assertGreater(float(tree.get('height')),140)
        self.assertGreater(len(texts),2)
        self.assertTrue(all(text.text for text in texts))
        rtl=ET.fromstring(build.translate_svg(source,lambda value:'العربية',True))
        self.assertTrue(all(e.get('direction')=='rtl' for e in rtl.iter('{http://www.w3.org/2000/svg}text')))

    def test_rtl_keeps_columns_separate_inside_a_shared_panel(self):
        source='<svg xmlns="http://www.w3.org/2000/svg" height="120" viewBox="0 0 600 120"><rect x="0" y="0" width="600" height="120"/><text x="20" y="60" font-size="20">第一列</text><text x="320" y="60" font-size="20">第二列</text></svg>'
        tree=ET.fromstring(build.translate_svg(source,lambda value:'العربية',True))
        positions=[float(e.get('x')) for e in tree.iter('{http://www.w3.org/2000/svg}text')]
        self.assertEqual(len(set(positions)),2)
        self.assertLess(positions[0],300)
        self.assertGreater(positions[1],300)

if __name__=='__main__':unittest.main()
