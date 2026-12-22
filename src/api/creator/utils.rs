//! 创作者中心 —— 纯 Rust 签名辅助。

use anyhow::Result;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, ORIGIN, REFERER, USER_AGENT};
use std::collections::HashMap;

pub const CREATOR_ORIGIN: &str = "https://creator.xiaohongshu.com";
pub const CREATOR_REFERER: &str = "https://creator.xiaohongshu.com/";
pub const XHS_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";

/// 通过本地 `SignatureService` 同步签名一个接口请求。
pub fn sign_request(
    cookies: &HashMap<String, String>,
    method: &str,
    uri: &str,
    payload: Option<serde_json::Value>,
) -> Result<(String, String, String)> {
    let svc = crate::signature::SignatureService::new();
    let sig = svc.sign(method, uri, cookies.clone(), payload)?;
    Ok((sig.x_s, sig.x_t, sig.x_s_common))
}

pub fn build_creator_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static("application/json, text/plain, */*"));
    headers.insert(ORIGIN, HeaderValue::from_static(CREATOR_ORIGIN));
    headers.insert(REFERER, HeaderValue::from_static(CREATOR_REFERER));
    headers.insert(USER_AGENT, HeaderValue::from_static(XHS_USER_AGENT));
    // 关键：创作者中心 / UGC 上下文
    headers.insert("xsecappid", HeaderValue::from_static("ugc"));
    headers
}

pub fn cookies_to_string(cookies: &HashMap<String, String>) -> String {
    cookies
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("; ")
}
