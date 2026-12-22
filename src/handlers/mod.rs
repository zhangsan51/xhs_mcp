//! HTTP 处理器模块
//!
//! 按业务域组织所有 HTTP 请求处理器。

pub mod search;
pub mod auth;
pub mod notification;
pub mod user;
pub mod feed;
pub mod media;
pub mod creator;

// 重新导出所有 handler，方便上层引用
pub use search::*;
pub use auth::*;
pub use notification::*;
pub use user::*;
pub use feed::*;
pub use media::*;
pub use creator::*;
