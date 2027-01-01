// 链上应用编译和餐饮离线验收入口。
import {ok} from 'node:assert/strict';
import {mkdirSync} from 'node:fs';
import {join} from 'node:path';
import {product} from './config.mjs';
import {
  buildFoodFrontend, checkFoodDependencies, deliversModule, frontendLocks, prepareFoodPython,
  requireDesktopApplications, requireModuleDelivery, stageApplications, validateResources, withFoodSources, writeApplications,
} from '../onapp/src/frontend/build.mjs';

export {checkFoodDependencies, deliversModule, frontendLocks, requireDesktopApplications, requireModuleDelivery, validateResources};
export const executable = 'onapp';

export async function buildApplications(context) {
  const {resources, node, env, local, selected, run} = context;
  const host = selected === executable;
  const source = join(resources, host ? 'module' : 'onapp-bin');
  const catalog = host ? [] : await stageApplications(context, source);
  if (selected && !host) env.CITIZENCHAIN_ONAPP_MODULE = selected;
  else delete env.CITIZENCHAIN_ONAPP_MODULE;
  if (host) mkdirSync(source, {recursive:true});
  else if (selected !== 'offbank') run(node, ['onapp/src/frontend/build.mjs']);

  const feature = host ? 'platform' : selected;
  const offline = selected && local ? ['--offline'] : [];
  const features = feature ? ['--no-default-features', '--features', feature] : [];
  run(env.CARGO || 'cargo', ['--config', 'config.toml', 'build', '--release', '--locked',
    ...offline, ...features, '-p', executable, '--bin', executable]);
  if (!host) writeApplications(context, source, catalog);
  return {source, executable};
}

if (import.meta.main) {
  const [action, platform, id, input, extra] = process.argv.slice(2);
  ok(extra === undefined && ['check', 'prepare'].includes(action) && platform === 'macos' && id === 'tuyufood',
    '用法：node scripts/onapp.mjs <check|prepare> macos tuyufood [离线依赖目录]');
  ok(process.platform === product.platforms.macos.host && process.arch === product.platforms.macos.arch,
    '途遇餐饮依赖验收必须使用目标平台');
  const dependencies = checkFoodDependencies({input});
  const {missing, npmPackages} = dependencies;
  console.log(JSON.stringify({npmPackages, missing}, null, 2));
  if (missing.length) process.exitCode = 1;
  else if (action === 'prepare') {
    withFoodSources(dependencies, workspace => {
      buildFoodFrontend(workspace, dependencies);
      prepareFoodPython(workspace, dependencies);
    });
    console.log('途遇餐饮离线构建及导入核验通过');
  }
}
