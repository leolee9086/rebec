#!/usr/bin/env node
'use strict';

const { spawnSync } = require('node:child_process');
const { platformBuild, platformPath } = require('../platform.cjs');

const result = spawnSync(platformPath(platformBuild().executable), process.argv.slice(2), { stdio: 'inherit' });
if (result.error) throw result.error;
if (result.signal) process.kill(process.pid, result.signal);
else process.exitCode = result.status ?? 1;
