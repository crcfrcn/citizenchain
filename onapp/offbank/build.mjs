// 仅构建清算行浏览器工作台，统一装配程序直接交付资源库中的静态 SVG。
import {browserOutput} from '../../scripts/config.mjs';
import {readBuildNodeCatalog} from '../../crates/language/src/prepare.mjs';
import {execFileSync} from 'node:child_process';
import {createRequire} from 'node:module';
import {readFileSync,writeFileSync,copyFileSync} from 'node:fs';
import {join,resolve,sep} from 'node:path';
import {pathToFileURL} from 'node:url';

export const enabled=()=>true;
export const runtimeScripts=false;
export const iconSource='../../assets/icons/bank.svg';
const root=resolve(import.meta.dirname,'../..');
const front=resolve(import.meta.dirname,'./frontend');
const deps=join(front,'node_modules');
if(import.meta.main) {
  const work=resolve(process.env.CITIZENCHAIN_WORK_DIR??'');
  if(!work.startsWith(join(root,'target')+sep))throw Error('清算行工作台需要独立构建现场');
  const app=join(work,'resources/onapp-bin'),outDir=join(app,'modules/offbank/frontend');
  const require=createRequire(join(front,'package.json'));
  const {build}=await import(pathToFileURL(require.resolve('vite')).href);
  const protocol=join(root,'crates/protocol');
  const target=join(work,'offbank-qr');
  execFileSync(process.env.CARGO||'cargo',['rustc','--locked','--lib','--crate-type','cdylib','--release','--manifest-path',join(protocol,'Cargo.toml'),
    '--no-default-features','--features','wasm','--target','wasm32-unknown-unknown'],{cwd:root,env:{...process.env,CARGO_TARGET_DIR:target},stdio:'inherit'});
  const wasm=readFileSync(join(target,'wasm32-unknown-unknown/release/qr_protocol.wasm'));
  const alias=['react','react-dom','antd','@ant-design/icons','@citizenchain/protocol']
      .map(find=>({find,replacement:join(deps,find)}));
  await build({configFile:false,root:front,base:'/onapp-assets/',publicDir:false,
    resolve:{alias,dedupe:['react','react-dom']},oxc:{jsx:{runtime:'automatic'}},
    define:{
      // 共享登录组件与节点桌面使用同一语言目录。
      __LANGUAGE_CATALOG__:JSON.stringify(readBuildNodeCatalog()),
      __CITIZEN_QR_WASM__:JSON.stringify(wasm.toString('base64')),
    },
    build:{outDir,emptyOutDir:true,rolldownOptions:{input:join(front,'workspace.tsx'),output:{...browserOutput(),entryFileNames:'assets/workspace.js'}}}});
  copyFileSync(join(protocol,'NOTICE'),join(outDir,'NOTICE'));
  writeFileSync(join(outDir,'index.html'),'<!doctype html><html lang="zh"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>清算行经营工作台</title></head><body style="margin:0"><div id="root"></div><script type="module" src="/onapp-assets/assets/workspace.js"></script></body></html>');
}
