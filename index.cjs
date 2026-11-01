// rebec 的 Node 入口：只负责把 napi 产物加载进来。
//
// 产物是平台相关的 .node（cdylib）。当前发布的是 win32-x64 构建；
// 其它平台需要按 Cargo.toml 自己编一份，或等 prebuild 补上。
'use strict'

module.exports = require('./rebec.node')
