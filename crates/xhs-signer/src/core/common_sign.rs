//! `XsCommonSigner` —— 移植自 `xhshow/core/common_sign.py`。
//!
//! 用于生成 `x-s-common` 请求头。
//!
//! 注意：完整实现依赖 canvas 指纹生成器。本模块提供编排骨架，
//! 依赖指纹的部分（`b1`）位于 `crate::generators::fingerprint`。

use std::sync::Arc;

use crate::config::{CryptoConfig, XSCommonField};
use crate::core::crc32::crc32_js_int;
use crate::generators::fingerprint::FingerprintGenerator;
use crate::utils::encoder::Base64Encoder;
use serde_json::{json, Map, Value};

/// 从 cookie 字典生成 `x-s-common` 签名。
pub struct XsCommonSigner {
    pub config: Arc<CryptoConfig>,
    fp_gen: FingerprintGenerator,
    encoder: Base64Encoder,
}

impl XsCommonSigner {
    pub fn new(config: Arc<CryptoConfig>) -> Self {
        Self {
            fp_gen: FingerprintGenerator::new(config.clone()),
            encoder: Base64Encoder::new(config.clone()),
            config,
        }
    }

    pub fn sign(&self, cookie_dict: &Map<String, Value>) -> String {
        let a1 = cookie_dict
            .get("a1")
            .and_then(|v| v.as_str())
            .expect("a1 cookie required");
        // 把 JSON Map 转回普通 HashMap<String, String>，供指纹生成器使用。
        let cookies: std::collections::HashMap<String, String> = cookie_dict
            .iter()
            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
            .collect();

        let fp = self.fp_gen.generate(&cookies, &self.config.public_user_agent);
        let b1 = self.fp_gen.generate_b1(&fp);

        let x9 = crc32_js_int(b1.as_bytes(), &self.config);

        // 按 config 中模板给定的插入顺序构造对象。
        let mut obj = Map::new();
        for (k, v) in &self.config.signature_xscommon_template {
            let value = match v {
                XSCommonField::Str(s) => {
                    if k == "x5" {
                        Value::String(a1.to_string())
                    } else if k == "x8" {
                        Value::String(b1.clone())
                    } else {
                        Value::String(s.clone())
                    }
                }
                XSCommonField::Int(i) => {
                    if k == "x9" {
                        json!(x9)
                    } else {
                        json!(i)
                    }
                }
            };
            obj.insert(k.clone(), value);
        }
        let s = serde_json::to_string(&Value::Object(obj)).expect("serialize");
        self.encoder.encode(s.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sign_produces_nonempty_string() {
        let cfg = CryptoConfig::default();
        let signer = XsCommonSigner::new(Arc::new(cfg));
        let mut cookies = Map::new();
        cookies.insert("a1".into(), json!("19ab1e5ce48c3b3c5c50e2c040a801cfcca0a4ac50000571046"));
        cookies.insert("web_session".into(), json!("test-session"));
        cookies.insert("webId".into(), json!("9a1f41a6292d4e1742bb95f8f9fd1ad3"));
        let result = signer.sign(&cookies);
        assert!(!result.is_empty());
        // x-s-common 近似 base64，包含字母数字 + / +
        assert!(result.len() > 50);
    }
}
