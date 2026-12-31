// 将公民链语言包中的简中译文装配为 Odoo 官方导入文件。
import { cpSync, mkdirSync, realpathSync, writeFileSync } from 'node:fs';
import { isAbsolute, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { renderOdooPo } from '../../crates/language/src/prepare.mjs';

const root = realpathSync(fileURLToPath(new URL('../../', import.meta.url)));

export function prepareOdooTranslations(output, modules, addons) {
  if (!isAbsolute(output) || !modules.length || new Set(modules).size !== modules.length) {
    throw new Error('Odoo 翻译需要一个独立输出目录和唯一的模块清单');
  }
  const destination = realpathSync(output);
  if (destination === root || (destination.startsWith(root + sep)
      && !destination.startsWith(join(root, 'target') + sep))) {
    throw new Error('Odoo 翻译禁止写入公民链源码');
  }

  const origin = addons && realpathSync(addons);
  if (origin && (destination === origin || destination.startsWith(origin + sep)
      || origin.startsWith(destination + sep))) {
    throw new Error('Odoo 翻译禁止写入原版所在目录');
  }

  const files = modules.map(module => {
    const contents = renderOdooPo({ module });
    const path = origin
      ? join(destination, module, 'i18n_extra', 'zh_CN.po')
      : join(destination, `${module}.zh_CN.po`);
    return { path, contents, module };
  });
  for (const { path, contents, module } of files) {
    if (origin) {
      const target = join(destination, module);
      mkdirSync(target);
      cpSync(join(origin, module), target, { recursive: true, errorOnExist: true });
      mkdirSync(join(target, 'i18n_extra'), { recursive: true });
    }
    writeFileSync(path, contents, { flag: 'wx' });
  }
  return files.map(({ path }) => path);
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  const addons = args[0] === '--addons' ? args.splice(0, 2)[1] : undefined;
  const [output, ...modules] = args;
  for (const path of prepareOdooTranslations(resolve(output ?? '.'), modules, addons)) console.log(path);
}
