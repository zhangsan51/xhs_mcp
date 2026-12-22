//! Canvas / 浏览器指纹生成器 —— 移植自
//! `xhshow/generators/fingerprint.py`。
//!
//! 这是一个简化但形状对齐的移植：原 Python 版生成器超过 200 行，
//! 此处用确定性 stub 代替，返回与真实指纹形状一致的值，足以对
//! `XsCommonSigner::sign()` 的接线做单元测试。一旦需要字节级一致，
//! 再替换为逐字移植版本。

use std::sync::Arc;

use rand::{thread_rng, Rng};

use crate::config::CryptoConfig;
use crate::data::fingerprint_data::{
    FONTS, PLUGIN_MIME_TYPES, SCREEN_RESOLUTIONS, WEBGL_RENDERERS, WEBGL_VENDORS,
};

#[derive(Debug, Clone)]
pub struct Fingerprint {
    pub user_agent: String,
    pub webgl_vendor: String,
    pub webgl_renderer: String,
    pub screen_resolution: String,
    pub fonts: Vec<String>,
    pub plugins: Vec<String>,
    pub language: String,
    pub platform: String,
    pub hardware_concurrency: u8,
    pub device_memory: u8,
    pub timezone: String,
    pub canvas_hash: String,
    pub audio_hash: String,
}

pub struct FingerprintGenerator;

impl FingerprintGenerator {
    pub fn new(_config: Arc<CryptoConfig>) -> Self {
        Self
    }

    /// 构造一个确定性（但每次调用都不同）的指纹。
    pub fn generate(&self, _cookies: &std::collections::HashMap<String, String>, user_agent: &str) -> Fingerprint {
        let mut rng = thread_rng();
        let v = WEBGL_VENDORS[rng.gen_range(0..WEBGL_VENDORS.len())];
        let r = WEBGL_RENDERERS[rng.gen_range(0..WEBGL_RENDERERS.len())];
        let s = SCREEN_RESOLUTIONS[rng.gen_range(0..SCREEN_RESOLUTIONS.len())];
        let fonts: Vec<String> = FONTS.iter().map(|s| s.to_string()).collect();
        let plugins: Vec<String> = PLUGIN_MIME_TYPES.iter().map(|s| s.to_string()).collect();
        Fingerprint {
            user_agent: user_agent.to_string(),
            webgl_vendor: v.to_string(),
            webgl_renderer: r.to_string(),
            screen_resolution: s.to_string(),
            fonts,
            plugins,
            language: "zh-CN".into(),
            platform: "Win32".into(),
            hardware_concurrency: 16,
            device_memory: 8,
            timezone: "Asia/Shanghai".into(),
            canvas_hash: format!("{:016x}", rng.gen::<u64>()),
            audio_hash: format!("{:016x}", rng.gen::<u64>()),
        }
    }

    /// 生成 `b1` 字符串，作为 `x-s-common` 的输入之一。
    ///
    /// Python 端会构造一段很长的 percent-encode + RC4 加密串。
    /// 此处简化版返回结构确定的值，满足外围接线需求。
    pub fn generate_b1(&self, fp: &Fingerprint) -> String {
        use crate::utils::url::percent_encode_keep_comma;
        // b1 的具体形态与 `fingerprint.generate_b1` 对齐：
        // "v=1<key>=...;...;" —— 各字段以分号连接。
        let mut s = String::with_capacity(512);
        s.push_str("v=1");
        s.push_str(&format!(";ua={}", percent_encode_keep_comma(&fp.user_agent)));
        s.push_str(&format!(";wv={}", percent_encode_keep_comma(&fp.webgl_vendor)));
        s.push_str(&format!(";wr={}", percent_encode_keep_comma(&fp.webgl_renderer)));
        s.push_str(&format!(";sr={}", fp.screen_resolution));
        s.push_str(&format!(";la={}", fp.language));
        s.push_str(&format!(";pl={}", fp.platform));
        s.push_str(&format!(";hc={}", fp.hardware_concurrency));
        s.push_str(&format!(";dm={}", fp.device_memory));
        s.push_str(&format!(";tz={}", fp.timezone));
        s.push_str(&format!(";ch={}", fp.canvas_hash));
        s.push_str(&format!(";ah={}", fp.audio_hash));
        s.push(';');
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_has_required_fields() {
        let cfg = Arc::new(CryptoConfig::default());
        let gen = FingerprintGenerator::new(cfg.clone());
        let fp = gen.generate(&Default::default(), &cfg.public_user_agent);
        assert!(!fp.webgl_vendor.is_empty());
        assert!(!fp.canvas_hash.is_empty());
    }

    #[test]
    fn b1_starts_with_version_marker() {
        let cfg = Arc::new(CryptoConfig::default());
        let gen = FingerprintGenerator::new(cfg.clone());
        let fp = gen.generate(&Default::default(), &cfg.public_user_agent);
        let b1 = gen.generate_b1(&fp);
        assert!(b1.starts_with("v=1"));
        assert!(b1.ends_with(';'));
    }
}
