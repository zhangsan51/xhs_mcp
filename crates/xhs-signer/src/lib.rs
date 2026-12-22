//! `xhs-signer` —— `xhshow` 库的纯 Rust 实现。
//!
//! 无浏览器、无 JavaScript 环境下生成小红书 Web 请求签名：
//! - `XYS_` 通用接口签名
//! - `x-s-common` 由 cookie 字典生成
//! - `x-rap-param` 信封，用于 feed/search/note-publish 等接口
//! - 辅助：`a1`、`webId`、`b3`/`xray` trace id

pub mod client;
pub mod config;
pub mod core;
pub mod data;
pub mod generators;
pub mod utils;

pub use client::{Headers, Xhshow};
pub use config::CryptoConfig;