//! 自定义 Base64 字母表的编/解码器 —— 移植自 `xhshow/utils/encoder.py`。

use std::sync::Arc;

use crate::config::CryptoConfig;
use base64::{engine::general_purpose::STANDARD, Engine as _};

/// 带三套字母表的自定义 Base64 编/解码器。
pub struct Base64Encoder {
    custom_encode_table: [u8; 128],
    custom_decode_table: [u8; 256],
    x3_encode_table: [u8; 128],
    x3_decode_table: [u8; 256],
}

impl Base64Encoder {
    pub fn new(config: Arc<CryptoConfig>) -> Self {
        let std_bytes = config.standard_base64_alphabet.as_bytes();
        let mut custom_encode_table = [0u8; 128];
        let mut custom_decode_table = [0u8; 256];
        for (i, &c) in std_bytes.iter().enumerate() {
            let dst = config.custom_base64_alphabet.as_bytes()[i];
            custom_encode_table[c as usize] = dst;
            custom_decode_table[dst as usize] = c;
        }
        let mut x3_encode_table = [0u8; 128];
        let mut x3_decode_table = [0u8; 256];
        for (i, &c) in std_bytes.iter().enumerate() {
            let dst = config.x3_base64_alphabet.as_bytes()[i];
            x3_encode_table[c as usize] = dst;
            x3_decode_table[dst as usize] = c;
        }
        Self {
            custom_encode_table,
            custom_decode_table,
            x3_encode_table,
            x3_decode_table,
        }
    }

    /// 将标准 Base64 输出字节按自定义字母表做替换。
    fn translate(&self, standard: &str, table: &[u8; 128]) -> String {
        standard
            .bytes()
            .map(|b| {
                if b == b'=' {
                    b'='
                } else {
                    table.get(b as usize).copied().unwrap_or(b)
                }
            })
            .map(|b| b as char)
            .collect()
    }

    pub fn encode(&self, data: &[u8]) -> String {
        let std = STANDARD.encode(data);
        self.translate(&std, &self.custom_encode_table)
    }

    pub fn decode(&self, encoded: &str) -> Result<String, &'static str> {
        let mut std = String::with_capacity(encoded.len());
        for b in encoded.bytes() {
            if b == b'=' {
                std.push('=');
            } else {
                std.push(self.custom_decode_table[b as usize] as char);
            }
        }
        let bytes = STANDARD
            .decode(&std)
            .map_err(|_| "Invalid Base64 input: unable to decode string")?;
        String::from_utf8(bytes).map_err(|_| "Decoded bytes are not valid UTF-8")
    }

    pub fn encode_x3(&self, data: &[u8]) -> String {
        let std = STANDARD.encode(data);
        self.translate(&std, &self.x3_encode_table)
    }

    pub fn decode_x3(&self, encoded: &str) -> Result<Vec<u8>, &'static str> {
        let mut std = String::with_capacity(encoded.len());
        for b in encoded.bytes() {
            if b == b'=' {
                std.push('=');
            } else {
                std.push(self.x3_decode_table[b as usize] as char);
            }
        }
        STANDARD
            .decode(&std)
            .map_err(|_| "Invalid Base64 input: unable to decode string")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_roundtrip_custom() {
        let cfg = Arc::new(CryptoConfig::default());
        let enc = Base64Encoder::new(cfg);
        let original = b"hello world";
        let encoded = enc.encode(original);
        // 必须使用自定义字母表（不允许出现标准字母表里的 '+' 或 '/'）。
        assert!(!encoded.contains('+'));
        assert!(!encoded.contains('/'));
        let decoded = enc.decode(&encoded).unwrap();
        assert_eq!(decoded.as_bytes(), original);
    }

    #[test]
    fn encode_decode_roundtrip_x3() {
        let cfg = Arc::new(CryptoConfig::default());
        let enc = Base64Encoder::new(cfg);
        let original = b"payload to encode";
        let encoded = enc.encode_x3(original);
        let decoded = enc.decode_x3(&encoded).unwrap();
        assert_eq!(decoded, original);
    }
}
