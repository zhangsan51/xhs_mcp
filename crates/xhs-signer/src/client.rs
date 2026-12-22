//! `Xhshow` —— 主外观类，移植自 `xhshow/client.py`。
//!
//! - `sign_xs` —— XYS 流水线
//! - `sign_xs_common` —— 指纹 + CRC32 → base64 头
//! - `sign_headers` —— 编排器，返回完整的 header 字典
//! - `generate_a1` / `generate_web_id` —— 游客 cookie 工厂
//! - `get_b3_trace_id` / `get_xray_trace_id` —— trace ID 与时间戳

use std::collections::BTreeMap;
use std::sync::Arc;

use md5::{Md5, Digest};
use serde_json::{json, Map, Value};

use crate::config::CryptoConfig;
use crate::core::common_sign::XsCommonSigner;
use crate::core::crypto::CryptoProcessor;
use crate::core::xrap::x_rap_param;
use crate::utils::random_gen::{
    generate_a1 as rand_a1, generate_b3_trace_id, generate_web_id, generate_xray_trace_id,
};
use crate::utils::url::{build_url, extract_uri};

#[derive(Debug, Clone)]
pub struct Headers {
    pub x_s: String,
    pub x_s_common: String,
    pub x_t: String,
    pub x_b3_traceid: String,
    pub x_xray_traceid: String,
    /// 可选的 `x-rap-param` 信封。`sign_headers` 传入 `x_rap=false` 时为空。
    pub x_rap_param: String,
}

pub struct Xhshow {
    pub config: Arc<CryptoConfig>,
    crypto: CryptoProcessor,
}

impl Default for Xhshow {
    fn default() -> Self {
        Self::new()
    }
}

impl Xhshow {
    pub fn new() -> Self {
        let config = Arc::new(CryptoConfig::default());
        Self {
            crypto: CryptoProcessor::new(config.clone()),
            config,
        }
    }

    pub fn generate_a1() -> String {
        rand_a1()
    }
    pub fn generate_web_id(a1: &str) -> String {
        generate_web_id(a1)
    }

    pub fn get_b3_trace_id(&self) -> String {
        generate_b3_trace_id()
    }

    pub fn get_xray_trace_id(&self, timestamp: Option<i64>, seq: Option<u32>) -> String {
        generate_xray_trace_id(timestamp, seq)
    }

    pub fn get_x_t(&self, timestamp: Option<f64>) -> i64 {
        let ts = timestamp.unwrap_or_else(now_seconds_f64);
        (ts * 1000.0) as i64
    }

    /// 生成某次接口调用所需的 `x-rap-param` 值。
    ///
    /// 仅用于需要该头部的接口（feed / search / 笔记发布）。
    /// 返回值为 base64 编码，自包含（随机 session key、加密 key、salt、nonce）。
    pub fn x_rap_param(&self, api_path: &str, payload: &serde_json::Value) -> String {
        x_rap_param(api_path, payload, &self.config)
    }

    /// 为 `sign_xs` 构造规范化的 content 字符串（用于 MD5）。
    ///
    /// POST：`uri + json(payload, compact, ensure_ascii=False)`
    /// GET： 无参数时为 `uri`，否则为 `uri?k=v&...`（列表以逗号连接，再 percent-编码）
    fn build_content_string(&self, method: &str, uri: &str, payload: Option<&Map<String, Value>>) -> String {
        if method.eq_ignore_ascii_case("POST") {
            let empty = Map::new();
            let payload = payload.unwrap_or(&empty);
            let body = serde_json::to_string(&Value::Object(payload.clone())).unwrap_or_default();
            format!("{uri}{body}")
        } else {
            let payload = payload.cloned().unwrap_or_default();
            if payload.is_empty() {
                uri.to_string()
            } else {
                let mut params = BTreeMap::new();
                for (k, v) in payload.iter() {
                    let s = match v {
                        Value::String(s) => s.clone(),
                        Value::Number(n) => n.to_string(),
                        Value::Bool(b) => b.to_string(),
                        Value::Null => String::new(),
                        Value::Array(arr) => arr
                            .iter()
                            .map(|x| match x {
                                Value::String(s) => s.clone(),
                                Value::Number(n) => n.to_string(),
                                other => other.to_string(),
                            })
                            .collect::<Vec<_>>()
                            .join(","),
                        Value::Object(_) => v.to_string(),
                    };
                    params.insert(k.clone(), s);
                }
                build_url(uri, &params)
            }
        }
    }

    pub fn sign_xs(
        &self,
        method: &str,
        uri: &str,
        a1_value: &str,
        xsec_appid: &str,
        payload: Option<&Map<String, Value>>,
        timestamp: Option<f64>,
    ) -> String {
        let uri = extract_uri(uri);
        let content_string = self.build_content_string(method, uri, payload);
        let d_value = md5_hex(content_string.as_bytes());

        // m_value 在 GET/POST 下取值不同：
        // - GET：  m = d
        // - POST： m = MD5(uri)
        let m_value = if method.eq_ignore_ascii_case("GET") {
            d_value.clone()
        } else {
            md5_hex(uri.as_bytes())
        };

        let payload_array = self.crypto.build_payload_array(
            &d_value,
            &m_value,
            a1_value,
            xsec_appid,
            &content_string,
            timestamp,
        );

        let xored = self.crypto.bit_ops.xor_transform_array(&payload_array);
        let x3_signature = self
            .crypto
            .b64encoder
            .encode_x3(&xored[..self.config.payload_length]);

        // 按模板的插入顺序构造签名 JSON
        let mut obj = Map::new();
        for (k, v) in &self.config.signature_data_template {
            let value = match k.as_str() {
                "x3" => json!(format!("{}{}", self.config.x3_prefix, x3_signature)),
                _ => json!(v),
            };
            obj.insert(k.clone(), value);
        }
        let json_body = serde_json::to_string(&Value::Object(obj)).unwrap();
        let encoded = self.crypto.b64encoder.encode(json_body.as_bytes());
        format!("{}{}", self.config.xys_prefix, encoded)
    }

    pub fn sign_xs_common(&self, cookie_dict: &Map<String, Value>) -> String {
        let signer = XsCommonSigner::new(self.config.clone());
        signer.sign(cookie_dict)
    }

    /// 为一次接口调用构建完整 headers 集合。
    pub fn sign_headers(
        &self,
        method: &str,
        uri: &str,
        cookies: &Map<String, Value>,
        params_or_payload: Option<&Map<String, Value>>,
        xsec_appid: &str,
        _user_id: Option<&str>,
        x_rap: bool,
        timestamp: Option<f64>,
    ) -> Headers {
        let a1_value = cookies
            .get("a1")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let method_upper = method.to_uppercase();
        let x_s = self.sign_xs(&method_upper, uri, &a1_value, xsec_appid, params_or_payload, timestamp);
        let x_s_common = self.sign_xs_common(cookies);
        let x_t = self.get_x_t(timestamp).to_string();
        let x_b3_traceid = self.get_b3_trace_id();
        let x_xray_traceid = self.get_xray_trace_id(Some(self.get_x_t(timestamp)), None);

        // 给 feed / search / 发布接口用的 x-rap-param 信封。
        // 使用纯路径（不带 scheme/host），与 API 调用侧保持一致。
        let xrap_path = extract_uri(uri).to_string();
        let xrap_body = params_or_payload
            .cloned()
            .map(Value::Object)
            .unwrap_or(Value::Object(Map::new()));
        let x_rap_value = if x_rap {
            x_rap_param(&xrap_path, &xrap_body, &self.config)
        } else {
            String::new()
        };

        Headers {
            x_s,
            x_s_common,
            x_t,
            x_b3_traceid,
            x_xray_traceid,
            x_rap_param: x_rap_value,
        }
    }
}

fn md5_hex(input: &[u8]) -> String {
    let mut h = Md5::new();
    h.update(input);
    format!("{:x}", h.finalize())
}

fn now_seconds_f64() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_xs_common_has_signature() {
        let xhs = Xhshow::new();
        let mut cookies = Map::new();
        cookies.insert("a1".into(), json!("19ab1e5ce48c3b3c5c50e2c040a801cfcca0a4ac50000571046"));
        let headers = xhs.sign_headers(
            "GET",
            "/api/sns/web/v1/user_posted",
            &cookies,
            None,
            "xhs-pc-web",
            None,
            false,
            Some(1764896636.081),
        );
        assert!(headers.x_s.starts_with("XYS_"));
        assert!(!headers.x_s_common.is_empty());
        assert_eq!(headers.x_t, "1764896636081");
        assert_eq!(headers.x_b3_traceid.len(), 16);
        assert_eq!(headers.x_xray_traceid.len(), 32);
    }

    #[test]
    fn sign_headers_are_unique_per_call() {
        let xhs = Xhshow::new();
        let mut cookies = Map::new();
        cookies.insert("a1".into(), json!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
        let h1 = xhs.sign_headers(
            "GET",
            "/api/sns/web/v1/user/me",
            &cookies,
            None,
            "xhs-pc-web",
            Some("user_abc"),
            false,
            Some(1764896636.081),
        );
        let h2 = xhs.sign_headers(
            "GET",
            "/api/sns/web/v1/user/me",
            &cookies,
            None,
            "xhs-pc-web",
            Some("user_abc"),
            false,
            Some(1764896636.081),
        );
        // 确定性字段（时间戳）必须一致。
        assert_eq!(h1.x_t, h2.x_t);
        // x_s 含随机种子，两次调用会得到**不同**的签名。
        assert_ne!(h1.x_s, h2.x_s);
        // 但两份都形状合法。
        assert!(h1.x_s.starts_with("XYS_"));
        assert!(h2.x_s.starts_with("XYS_"));
        // x_rap=false 时 x_rap_param 为空。
        assert!(h1.x_rap_param.is_empty());
        assert!(h2.x_rap_param.is_empty());
    }

    #[test]
    fn sign_headers_with_xrap_emits_rap_param() {
        let xhs = Xhshow::new();
        let mut cookies = Map::new();
        cookies.insert("a1".into(), json!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
        let h = xhs.sign_headers(
            "POST",
            "/api/sns/web/v1/homefeed",
            &cookies,
            None,
            "xhs-pc-web",
            None,
            true, // x_rap = true
            None,
        );
        assert!(!h.x_rap_param.is_empty(), "x_rap=true 时 x_rap_param 应被填充");
        assert!(h.x_rap_param.len() > 100);
    }

    #[test]
    fn generate_a1_via_facade() {
        let a1 = Xhshow::generate_a1();
        assert_eq!(a1.len(), 52);
        let web_id = Xhshow::generate_web_id(&a1);
        assert_eq!(web_id.len(), 32);
    }

    #[test]
    fn x_rap_param_via_facade() {
        let xhs = Xhshow::new();
        let param = xhs.x_rap_param(
            "//edith.xiaohongshu.com/api/sns/web/v1/homefeed",
            &serde_json::json!({"source_note_id": "abc"}),
        );
        // 标准 base64（不带自定义字母表）。长度随 payload 与随机量变化，
        // 仅做格式健全性检查。
        assert!(param.len() > 100);
        assert!(param.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '='));
    }
}
