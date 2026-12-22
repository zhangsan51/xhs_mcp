//! 配置模块 —— 基于环境变量加载。
//!
//! 迁移到纯 Rust 签名后，仅剩一个为了兼容而保留的环境变量：
//! `XHS_API_PORT`（回退 `PORT`，再回退默认 3000）。

/// Axum 服务绑定的端口。优先级 `XHS_API_PORT` > `PORT` > 3000。
pub fn api_port() -> u16 {
    std::env::var("XHS_API_PORT")
        .ok()
        .or_else(|| std::env::var("PORT").ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000)
}
