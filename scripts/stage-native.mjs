import { chmodSync, copyFileSync, mkdirSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { platformBuild, platformPath } from '../platform.cjs';

// CI 每台机器只准备本机的文件；最终打包合并各平台的目录。
const { library, executable } = platformBuild();
const build = resolve(process.env.CARGO_TARGET_DIR ?? join(import.meta.dirname, '..', 'target'), 'release');
const addon = platformPath('rebec.node');
const cli = platformPath(executable);
mkdirSync(dirname(addon), { recursive: true });
copyFileSync(join(build, library), addon);
copyFileSync(join(build, executable), cli);
if (process.platform !== 'win32') chmodSync(cli, 0o755);
