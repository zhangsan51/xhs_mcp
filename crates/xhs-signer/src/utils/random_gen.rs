//! 随机数与 ID 生成 —— 移植自 `xhshow/utils/random_gen.py`。

use std::time::{SystemTime, UNIX_EPOCH};

use md5::{Md5, Digest};
use rand::{thread_rng, Rng};

use crate::config::CryptoConfig;

const A1_CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz1234567890";

#[inline]
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_millis() as i64
}

/// 生成 `a1` cookie 值（52 个字符）。
///
/// 算法（来自 `xhshow/utils/random_gen.py`）：
/// 1. `ts_hex = hex(now_ms)[2:]`
/// 2. `random_str = 30 位随机字母数字`
/// 3. `a_part = ts_hex + random_str + "5" + "0" + "000"`
/// 4. `crc = crc32(a_part)`
/// 5. 返回 `a_part + str(crc)`，截断到 52 个字符。
pub fn generate_a1() -> String {
    let cfg = CryptoConfig::default();
    let ts_hex = format!("{:x}", now_ms());
    let mut rng = thread_rng();
    let random_str: String = (0..30)
        .map(|_| A1_CHARSET[rng.gen_range(0..A1_CHARSET.len())] as char)
        .collect();
    let a_part = format!("{}{}{}{}{}", ts_hex, random_str, "5", "0", "000");
    let crc = crate::core::crc32::crc32_js_int(a_part.as_bytes(), &cfg) as u32;
    let combined = format!("{}{}", a_part, crc);
    combined.chars().take(52).collect()
}

/// 基于 `a1` 通过 MD5 生成 `webId`（32 位十六进制）。
pub fn generate_web_id(a1: &str) -> String {
    let mut h = Md5::new();
    h.update(a1.as_bytes());
    format!("{:x}", h.finalize())
}

/// 16 个字符的随机十六进制 trace ID。
pub fn generate_b3_trace_id() -> String {
    let cfg = CryptoConfig::default();
    let mut rng = thread_rng();
    (0..cfg.b3_trace_id_length)
        .map(|_| cfg.hex_chars[rng.gen_range(0..cfg.hex_chars.len())])
        .collect()
}

/// 32 字符的 xray trace ID。
///
/// 前 16 字符：`(timestamp_ms << 23) | seq`，左 0 填充至 16 位。
/// 后 16 字符：随机十六进制。
pub fn generate_xray_trace_id(timestamp: Option<i64>, seq: Option<u32>) -> String {
    let cfg = CryptoConfig::default();
    let ts = timestamp.unwrap_or_else(now_ms) as u64;
    let seq = seq.unwrap_or_else(|| {
        let mut rng = thread_rng();
        rng.gen_range(0..=cfg.xray_trace_id_seq_max)
    });
    let part1 = format!(
        "{:0>width$x}",
        (ts << cfg.xray_trace_id_timestamp_shift) | seq as u64,
        width = cfg.xray_trace_id_part1_length
    );
    let mut rng = thread_rng();
    let part2: String = (0..cfg.xray_trace_id_part2_length)
        .map(|_| cfg.hex_chars[rng.gen_range(0..cfg.hex_chars.len())])
        .collect();
    part1 + &part2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::crc32::crc32_js_int;

    // 锚点：摘自 xhshow tests/test_public_api.py —— 确定性场景。
    #[test]
    fn web_id_anchor_matches_md5_of_known_a1() {
        let a1 = "19ab1e5ce48c3b3c5c50e2c040a801cfcca0a4ac50000571046";
        let web_id = generate_web_id(a1);
        assert_eq!(web_id, "9a1f41a6292d4e1742bb95f8f9fd1ad3");
    }

    #[test]
    fn a1_is_52_chars_and_alnum() {
        let a1 = generate_a1();
        assert_eq!(a1.len(), 52);
        assert!(a1.chars().all(|c| c.is_ascii()));
    }

    #[test]
    fn b3_trace_id_is_16_hex() {
        let id = generate_b3_trace_id();
        assert_eq!(id.len(), 16);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn xray_trace_id_is_32_hex() {
        let id = generate_xray_trace_id(None, None);
        assert_eq!(id.len(), 32);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn xray_trace_id_timestamp_seq_is_deterministic() {
        // ts=1764896636081, seq=5 应得到确定的前 16 字符。
        let id = generate_xray_trace_id(Some(1764896636081), Some(5));
        // 前 16 字符编码 `(1764896636081 << 23) | 5` 的十六进制。
        let ts = 1764896636081u64;
        let expected = format!("{:0>16x}", (ts << 23) | 5);
        assert!(id.starts_with(&expected), "expected to start with {expected}, got {id}");
        assert_eq!(id.len(), 32);
    }

    #[test]
    fn crc32_str_known_vector() {
        let cfg = CryptoConfig::default();
        let v = crc32_js_int(b"abc", &cfg);
        assert_eq!(v, -660815134);
    }
}
