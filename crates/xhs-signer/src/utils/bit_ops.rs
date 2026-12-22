//! 位运算与 seed 变换 —— 移植自 `xhshow/utils/bit_ops.py`。

use std::sync::Arc;

use crate::config::CryptoConfig;

/// 用 `HEX_KEY` 对字节数组做 XOR 变换。
/// 超出 `key_length` 部分的字节原样输出。
pub fn xor_transform_array(config: &CryptoConfig, source: &[u8]) -> Vec<u8> {
    let key = &config.hex_key;
    let key_len = key.len();
    let mut out = Vec::with_capacity(source.len());
    for (i, &b) in source.iter().enumerate() {
        if i < key_len {
            out.push(b ^ key[i]);
        } else {
            out.push(b);
        }
    }
    out
}

/// 为 `xor_transform_array` 提供结构化访问（保持原 API 形状）。
pub struct BitOperations {
    config: Arc<CryptoConfig>,
}

impl BitOperations {
    pub fn new(config: Arc<CryptoConfig>) -> Self {
        Self { config }
    }

    pub fn xor_transform_array(&self, source: &[u8]) -> Vec<u8> {
        xor_transform_array(&self.config, source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xor_transform_matches_python_for_144_byte_payload() {
        let cfg = CryptoConfig::default();
        let mut payload = vec![0u8; cfg.payload_length];
        for (i, b) in payload.iter_mut().enumerate() {
            *b = i as u8;
        }
        let out = xor_transform_array(&cfg, &payload);

        let key_len = cfg.hex_key.len();
        for i in 0..cfg.payload_length {
            if i < key_len {
                assert_eq!(out[i], payload[i] ^ cfg.hex_key[i], "mismatch at i={i}");
            } else {
                assert_eq!(out[i], payload[i], "mismatch at i={i}");
            }
        }
    }
}