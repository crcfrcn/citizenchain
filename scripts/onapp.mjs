// 链上应用编译和离线验收入口。
import {mkdirSync} from 'node:fs';
import {join} from 'node:path';
import {
  applicationBundleFeature, checkFoodDependencies, deliversModule, frontendLocks, onappCommand, requireDesktopApplications,
  requireModuleDelivery, stageApplications, validateResources, writeApplications,
} from '../onapp/src/frontend/build.mjs';

export {applicationBundleFeature, checkFoodDependencies, deliversModule, frontendLocks, requireDesktopApplications, requireModuleDelivery, validateResources};
export const executable = 'onapp';

export async function buildApplications(context) {
  const {resources, node, env, local, selected, platform, run} = context;
  const host = selected === executable;
  const source = join(resources, host ? 'module' : 'onapp-bin');
  const catalog = host ? [] : await stageApplications(context, source);
  if (selected && !host) env.CITIZENCHAIN_ONAPP_MODULE = selected;
  else delete env.CITIZENCHAIN_ONAPP_MODULE;
  if (host) mkdirSync(source, {recursive:true});
  else if (selected !== 'offbank') run(node, ['onapp/src/frontend/build.mjs']);

  const feature = host ? 'platform' : selected ?? applicationBundleFeature({platform,local});
  const offline = selected && local ? ['--offline'] : [];
  const features = ['--no-default-features', '--features', feature];
  run(env.CARGO || 'cargo', ['--config', 'config.toml', 'build', '--release', '--locked',
    ...offline, ...features, '-p', executable, '--bin', executable]);
  if (!host) writeApplications(context, source, catalog);
  return {source, executable};
}

if (import.meta.main) onappCommand(process.argv.slice(2));
