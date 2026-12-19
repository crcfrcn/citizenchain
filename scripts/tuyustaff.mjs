// 从产品源码物化独立 Flutter 工程，沿用 tataku 工具及冻结的公民 SDK 依赖。
import { spawnSync } from 'node:child_process';
import { constants, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { delimiter, dirname, isAbsolute, join, resolve } from 'node:path';
import { homedir } from 'node:os';
import { pathToFileURL } from 'node:url';
import assert from 'node:assert/strict';

const root = resolve(import.meta.dirname, '..');
const source = join(root, 'onapp/tuyustaff');
const tataku = resolve(process.env.CITIZENCHAIN_TATAKU ?? join(homedir(), 'tataku'));
const win = process.platform === 'win32';
const tools = join(tataku, 'bin');
const binary = name => join(tools, win ? name + '.bat' : name);
const env = {...process.env, PATH: tools + delimiter + process.env.PATH, FLUTTER_SUPPRESS_ANALYTICS: 'true',
  FLUTTER_ROOT: join(tataku, 'flutter'), ANDROID_HOME: join(tataku, 'android'), JAVA_HOME: join(tataku, 'java')};
if (process.platform === 'darwin') env.DEVELOPER_DIR ||= join(tataku,'Xcode.app/Contents/Developer');
const [mode, platform] = process.argv.slice(2);
const formats = {
  ios: {host:'darwin',sdk:'darwin/CitizenSDK.xcframework', args:['ios','--no-codesign']},
  macos: {host:'darwin',sdk:'darwin/CitizenSDK.xcframework',args:['macos']},
  android: {host:'darwin',sdk:'android/src/main/jniLibs/arm64-v8a/libcitizensdk.so'},
  windows: {host:'win32',sdk:'lib/Windows/cmake/CitizenSDK/CitizenSDKConfig.cmake',args:['windows']},
};
assert(mode === 'test' || (mode === 'build' && Object.hasOwn(formats, platform)), '用法：tuyustaff.mjs test 或 build <ios|android|macos|windows>');
const configuration = formats[platform];
if (mode === 'build') assert(process.platform === configuration.host || (platform === 'android' && !win),
  '需要使用对应平台的本机工具');
const base = join(root, mode === 'test' ? 'target/test' : 'target/build','tuyustaff');
mkdirSync(base,{recursive:true});
const work = mkdtempSync(join(base, (platform ?? 'check') + '-'));
const project = join(work,'app');
const ignored = new Set(['.dart_tool','build','.flutter-plugins-dependencies','Pods','ephemeral','local.properties']);
cpSync(source,project,{recursive:true,filter:path=>!ignored.has(path.split(/[\\/]/u).at(-1))});

function run(command,args,cwd=project) {
  const result=spawnSync(command,args,{cwd,env,stdio:'inherit',shell:win && command.endsWith('.bat')});
  if(result.error) throw result.error;
  if(result.status!==0) throw Error(command+' 执行失败');
}

function sdkRoot() {
  const configuration=JSON.parse(readFileSync(join(project,'.dart_tool/package_config.json'),'utf8'));
  const entry=configuration.packages.find(pkg=>pkg.name==='citizen_sdk');
  assert(entry,'Flutter 依赖缺少 CitizenSDK');
  return new URL(entry.rootUri,pathToFileURL(join(project,'.dart_tool/package_config.json')));
}

function applePackage(input) {
  const framework = 'darwin/CitizenSDK.xcframework/macos-arm64/CitizenSDK.framework';
  if(!existsSync(join(input,framework,'Info.plist'))) return input;
  // 将 Apple 交付中的 macOS 层投影为 Xcode 使用的标准版本化 framework。
  // iOS slice 和原 SDK 目录保持在交付形态。
  const output = join(work,'sdk');
  cpSync(input,output,{recursive:true,verbatimSymlinks:true,mode:constants.COPYFILE_FICLONE});
  const destination = join(output,framework);
  const version = join(destination,'Versions','A');
  mkdirSync(join(version,'Resources'),{recursive:true});
  for(const leaf of ['CitizenSDK','Headers','Modules']) {
    renameSync(join(destination,leaf),join(version,leaf));
    symlinkSync('Versions/Current/'+leaf,join(destination,leaf));
  }
  renameSync(join(destination,'Info.plist'),join(version,'Resources','Info.plist'));
  if(existsSync(join(destination,'chain'))) renameSync(join(destination,'chain'),join(version,'Resources','chain'));
  symlinkSync('A',join(destination,'Versions','Current'));
  symlinkSync('Versions/Current/Resources',join(destination,'Resources'));
  return output;
}

try {
  const flutter=binary('flutter');
  const flags=['--no-version-check'];
  run(flutter,[...flags,'pub','get','--offline','--enforce-lockfile']);
  if(mode==='test') {
    run(flutter,[...flags,'analyze','--no-pub']);
    run(flutter,[...flags,'test','--no-pub']);
  } else {
    // 原生构件由同一锁定版本的 CitizenSDK 交付。只在本次构建目录投影依赖。
    const supplied=env.CITIZENSDK_PACKAGE;
    assert(isAbsolute(supplied ?? '') && existsSync(join(supplied,configuration.sdk)), '缺少该平台锁定版 CitizenSDK 原生构件');
    if(platform==='android') assert(existsSync(join(supplied,'android/src/main/jniLibs/arm64-v8a/libcitizensdk_jni.so')),
      '缺少同版 CitizenSDK Android JNI 构件');
    const pinned=sdkRoot();
    for(const name of ['pubspec.yaml','lib/citizen_sdk.dart','lib/api/sdk.dart','chain/manifest.json']) {
      assert(readFileSync(join(supplied,name)).equals(readFileSync(new URL(name,pinned))), 'CitizenSDK 构件的公开源码与项目锁不符');
    }
    const projection = platform==='macos'?applePackage(supplied):supplied;
    writeFileSync(join(project,'pubspec_overrides.yaml'),JSON.stringify({dependency_overrides:{citizen_sdk:{path:projection}}}));
    run(flutter,[...flags,'pub','get','--offline']);
    if(platform==='android') {
      env.TUYUSTAFF_PROJECT_ROOT=project;
      env.TUYUSTAFF_BUILD_DIR=join(work,'android');
      writeFileSync(join(project,'android/local.properties'),[
        'sdk.dir='+env.ANDROID_HOME,'flutter.sdk='+env.FLUTTER_ROOT,
        'flutter.versionCode=1','flutter.versionName=1.0.0',
      ].join('\n')+'\n');
      // Flutter 引擎与公民 SDK 一起限制到实际交付的 ARM64 平台。
      run(join(tataku,'gradle/bin/gradle'),['--offline','--no-daemon','-Ptarget-platform=android-arm64',':app:assembleRelease'],join(project,'android'));
    } else {
      if(platform==='ios'||platform==='macos') {
        env.XCODE_XCCONFIG_FILE=join(work,'unsigned.xcconfig');
        writeFileSync(env.XCODE_XCCONFIG_FILE,'CODE_SIGNING_ALLOWED = NO\nCODE_SIGNING_REQUIRED = NO\nCODE_SIGN_IDENTITY =\n');
      }
      run(flutter,[...flags,'build',...configuration.args,'--no-pub']);
    }
    console.log('途遇员工构建现场 ' + work);
  }
} finally {
  if(mode==='test') rmSync(work,{recursive:true,force:true});
}
