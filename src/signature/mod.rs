//! 签名服务 —— `xhs-signer` crate 的同步进程内封装。
//!
//! 替代原先的方案：派生子进程跑 Python Agent，再 POST JSON 到
//! `http://127.0.0.1:8765/sign`。现在改为对 Rust 函数的直接同步调用。

use anyhow::Result;
use serde_json::{Map, Value};
use std::collections::HashMap;
use xhs_signer::Xhshow;

#[derive(Debug, Clone)]
pub struct Signature {
    pub x_s: String,
    pub x_t: String,
    pub x_s_common: String,
    pub x_b3_traceid: String,
    pub x_xray_traceid: String,
    /// 可选的 `x-rap-param` 头值（不需要时为空）。
    pub x_rap_param: String,
}

impl From<xhs_signer::Headers> for Signature {
    fn from(h: xhs_signer::Headers) -> Self {
        Self {
            x_s: h.x_s,
            x_t: h.x_t,
            x_s_common: h.x_s_common,
            x_b3_traceid: h.x_b3_traceid,
            x_xray_traceid: h.x_xray_traceid,
            x_rap_param: h.x_rap_param,
        }
    }
}

/// `xhs_signer::Xhshow` 的本地外观。整个进程持有一个 signer 实例
/// （signer 本身很轻，只装一个 `CryptoConfig`）。
pub struct SignatureService {
    signer: Xhshow,
}

impl Default for SignatureService {
    fn default() -> Self {
        Self::new()
    }
}

impl SignatureService {
    pub fn new() -> Self {
        Self { signer: Xhshow::new() }
    }

    /// 同步为一个接口请求生成 `Signature`。
    ///
    /// 参数：
    /// - `method` —— "GET" 或 "POST"
    /// - `uri` —— 形如 `/api/sns/web/v1/search/notes?num=20` 的完整 URI。
    ///   GET 的 query 直接用；POST 的 JSON body 通过 `payload` 传入。
    /// - `cookies` —— 扁平 cookie map（**必须**包含 `a1`）
    /// - `payload` —— POST 时为 JSON body；GET 时调用方应把 query 参数
    ///   折叠进 `uri`。
    /// - `x_rap` —— 仅 feed/search/note-publish 这类接口设为 `true`，
    ///   才能生成 `x-rap-param` 头。
    pub fn sign(
        &self,
        method: &str,
        uri: &str,
        cookies: HashMap<String, String>,
        payload: Option<Value>,
    ) -> Result<Signature> {
        self.sign_with_xrap(method, uri, cookies, payload, false)
    }

    /// 同 `sign`，可选择生成 `x-rap-param` 信封。
    pub fn sign_with_xrap(
        &self,
        method: &str,
        uri: &str,
        cookies: HashMap<String, String>,
        payload: Option<Value>,
        x_rap: bool,
    ) -> Result<Signature> {
        let cookie_map: Map<String, Value> = cookies
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect();

        let params_or_payload: Option<Map<String, Value>> = match payload {
            Some(Value::Object(m)) => Some(m),
            Some(Value::Null) => None,
            Some(other) => Some(Map::from_iter([("body".into(), other)])),
            None => None,
        };

        let params_ref = params_or_payload.as_ref();
        let headers = self.signer.sign_headers(
            method,
            uri,
            &cookie_map,
            params_ref,
            "xhs-pc-web",
            None,
            x_rap,
            None,
        );

        Ok(headers.into())
    }

    /// 生成 52 位的 `a1` cookie 值（`/api/auth/guest-init` 用）。
    pub fn generate_a1(&self) -> String {
        Xhshow::generate_a1()
    }

    /// 基于 `a1` 通过 MD5 派生出 `webId`（32 位十六进制）。
    pub fn generate_web_id(&self, a1: &str) -> String {
        Xhshow::generate_web_id(a1)
    }
}

/// 把原始 `Cookie:` 头解析为扁平 `HashMap`。
pub fn parse_cookie_string(cookie_str: &str) -> HashMap<String, String> {
    let mut cookies = HashMap::new();
    for item in cookie_str.split(';') {
        if let Some((k, v)) = item.trim().split_once('=') {
            cookies.insert(k.to_string(), v.to_string());
        }
    }
    cookies
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_returns_well_formed_signature() {
        let svc = SignatureService::new();
        let mut cookies = HashMap::new();
        cookies.insert("a1".into(), "19ab1e5ce48c3b3c5c50e2c040a801cfcca0a4ac50000571046".into());
        cookies.insert("webId".into(), "9a1f41a6292d4e1742bb95f8f9fd1ad3".into());
        let sig = svc
            .sign(
                "GET",
                "/api/sns/web/v1/user/me",
                cookies,
                None,
            )
            .expect("sign ok");
        assert!(sig.x_s.starts_with("XYS_"));
        assert!(!sig.x_s_common.is_empty());
        assert_eq!(sig.x_b3_traceid.len(), 16);
        assert_eq!(sig.x_xray_traceid.len(), 32);
    }

    #[test]
    fn parse_cookie_string_works() {
        let raw = "a1=abc; webId=def; web_session=ghi";
        let m = parse_cookie_string(raw);
        assert_eq!(m.get("a1").unwrap(), "abc");
        assert_eq!(m.get("webId").unwrap(), "def");
        assert_eq!(m.get("web_session").unwrap(), "ghi");
    }
}
