//! rebec：Markdown 引擎 + agent 会话解析 + 思源 `.sy` 双向转换。
//!
//! 分层（下层不知道上层）：
//!   - [`session`]：读会话日志（多帧 zstd + JSONL），头与事件都保留原始 JSON
//!   - [`md`]：把 markdown 解析成 Lute 风格的 AST（四套判据全过）
//!   - [`model`]：思源块 id 派生
//!   - [`render`]：把会话装配成 `.sy`（clean / spin 两种配置），以及反向还原
//!   - `napi_api`：上面这些能力的 Node 绑定（cdylib 那一侧的入口）
//!
//! 一个 crate 出三种产物：rlib 给 Rust 依赖、bin 给命令行、cdylib 给 Node。
//!
//! 判据只认外部实现：Lute 的 RenderJSON、思源自己的解析器、DSH 的会话格式。
//! Markdown 层对标 Lute，但 rebec 不限于 Lute 实现过的功能——session 解析和
//! `.sy` 渲染都是 Lute 没有的东西。

pub mod lute;
pub mod md;
pub mod model;
mod napi_api;
pub mod render;
pub mod session;
