use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 从浏览器登录捕获的用户凭据
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserCredentials {
    /// XHS 用户 ID
    pub user_id: String,

    /// 捕获到的全部 cookies（键值对）
    /// 关键 cookie：a1、web_session、webId、gid、xsecappid
    pub cookies: HashMap<String, String>,

    /// 从网络请求中捕获的 x-s-common 头值（纯算法模式下可选）
    #[serde(default)]
    pub x_s_common: Option<String>,

    /// 凭据首次创建时间
    pub created_at: DateTime<Utc>,

    /// 凭据最近一次更新时间
    pub updated_at: DateTime<Utc>,

    /// 当前凭据是否有效
    pub is_valid: bool,
}

impl UserCredentials {
    /// 创建新凭据
    pub fn new(user_id: String, cookies: HashMap<String, String>, x_s_common: Option<String>) -> Self {
        let now = Utc::now();
        Self {
            user_id,
            cookies,
            x_s_common,
            created_at: now,
            updated_at: now,
            is_valid: true,
        }
    }

    /// 把 cookies 拼成单个字符串，供 HTTP 头使用
    pub fn cookie_string(&self) -> String {
        self.cookies
            .iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// 检查凭据是否可能已过期（超过 7 天）
    pub fn is_potentially_expired(&self) -> bool {
        let now = Utc::now();
        let age = now.signed_duration_since(self.updated_at);
        age.num_days() > 7
    }

    /// 把凭据标记为失效
    pub fn invalidate(&mut self) {
        self.is_valid = false;
        self.updated_at = Utc::now();
    }

    /// 更新 updated_at 时间戳
    pub fn touch(&mut self) {
        self.updated_at = Utc::now();
    }
}

