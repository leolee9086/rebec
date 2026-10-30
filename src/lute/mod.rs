//! Lute 的公开接口层。
//!
//! 目标是「对着 Lute 的方法名照抄」：Vditor 和思源怎么调 Lute，这里就怎么暴露，
//! 行为与 Lute 一致。实现上复用 rebec 自己的 `md` 解析器，不另起一套。
//!
//! 这一层和 `md` 的区别：`md` 只产出 JSON AST（对标 RenderJSON），
//! 这里要把 AST 渲染成 Vditor DOM、HTML、Markdown 等各种形状。

pub mod space;
