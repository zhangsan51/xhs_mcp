//! `CryptoProcessor` —— 载荷构造 + custom hash，移植自
//! `xhshow/core/crypto.py`。

use std::sync::Arc;

use crate::config::CryptoConfig;
use crate::utils::bit_ops::BitOperations;
use crate::utils::encoder::Base64Encoder;

/// `CryptoProcessor` 对应 Python 端同名类。持有共享 config 与若干辅助。
pub struct CryptoProcessor {
    pub config: Arc<CryptoConfig>,
    pub bit_ops: BitOperations,
    pub b64encoder: Base64Encoder,
}

impl CryptoProcessor {
    pub fn new(config: Arc<CryptoConfig>) -> Self {
        Self {
            bit_ops: BitOperations::new(config.clone()),
            b64encoder: Base64Encoder::new(config.clone()),
            config,
        }
    }

    /// 把整数转成 little-endian 字节（默认长度 4）。
    pub fn int_to_le_bytes(&self, val: u32, length: usize) -> Vec<u8> {
        let mut arr = Vec::with_capacity(length);
        let mut v = val;
        for _ in 0..length {
            arr.push((v & 0xFF) as u8);
            v >>= 8;
        }
        arr
    }

    /// 32 位左循环移位。
    #[inline]
    pub fn rotate_left(&self, val: u32, n: u32) -> u32 {
        ((val << n) | (val >> (32 - n))) & self.config.max_32bit
    }

    /// `custom_hash_v2` —— 输入必须是 8 字节倍数，输出 16 字节。
    pub fn custom_hash_v2(&self, input: &[u8]) -> Vec<u8> {
        assert_eq!(input.len() % 8, 0, "input must be a multiple of 8 bytes");
        let mut s = self.config.hash_iv;
        let length = input.len() as u32;
        s[0] ^= length;
        s[1] ^= length << 8;
        s[2] ^= length << 16;
        s[3] ^= length << 24;

        for chunk in input.chunks(8) {
            let v0 = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            let v1 = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            s[0] = self.rotate_left(((s[0].wrapping_add(v0)) & self.config.max_32bit) ^ s[2], 7);
            s[1] = self.rotate_left(((v0 ^ s[1]).wrapping_add(s[3])) & self.config.max_32bit, 11);
            s[2] = self.rotate_left(((s[2].wrapping_add(v1)) & self.config.max_32bit) ^ s[0], 13);
            s[3] = self.rotate_left(((s[3] ^ v1).wrapping_add(s[1])) & self.config.max_32bit, 17);
        }

        let t0 = s[0] ^ length;
        let t1 = s[1] ^ t0;
        let t2 = (s[2].wrapping_add(t1)) & self.config.max_32bit;
        let t3 = s[3] ^ t2;

        let r0 = self.rotate_left(t0, 9);
        let r1 = self.rotate_left(t1, 13);
        let r2 = self.rotate_left(t2, 17);
        let r3 = self.rotate_left(t3, 19);

        let n0 = (r0.wrapping_add(r2)) & self.config.max_32bit;
        let n1 = r1 ^ r3;
        let n2 = (r2.wrapping_add(n0)) & self.config.max_32bit;
        let n3 = r3 ^ n1;

        let mut result = Vec::with_capacity(16);
        for s in [n0, n1, n2, n3] {
            result.extend_from_slice(&s.to_le_bytes());
        }
        result
    }

    /// 为 `sign_xs` 构造 144 字节签名载荷。
    ///
    /// 参数与 Python 端对齐：
    /// - `hex_parameter` —— d_value（content 字符串的 MD5）
    /// - `hex_md5_path` —— m_value（POST 时为 URI 的 MD5；GET 时与 d_value 相同）
    /// - `a1_value` —— `a1` cookie
    /// - `app_identifier` —— `xsec_appid`
    /// - `string_param` —— content 字符串（用于 uri_length）
    /// - `timestamp` —— 秒；`None` 时取 now()
    pub fn build_payload_array(
        &self,
        hex_parameter: &str,
        hex_md5_path: &str,
        a1_value: &str,
        app_identifier: &str,
        string_param: &str,
        timestamp: Option<f64>,
    ) -> Vec<u8> {
        let ts = timestamp.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs_f64()
        });
        let seed = random_int();
        let seed_byte = (seed & 0xFF) as u8;

        let mut payload: Vec<u8> = self.config.version_bytes.to_vec();
        payload.extend_from_slice(&self.int_to_le_bytes(seed, 4));

        let ts_ms = (ts * 1000.0) as u64;
        payload.extend_from_slice(&self.int_to_le_bytes(ts_ms as u32, self.config.timestamp_le_length));

        // 无 session 时的随机分支：在 10-50 ms 之间取偏移。
        let time_offset = random_byte_in_range(
            self.config.env_fingerprint_time_offset_min,
            self.config.env_fingerprint_time_offset_max,
        );
        let effective_ts_ms = ((ts - time_offset as f64) * 1000.0) as u64;
        payload.extend_from_slice(&self.int_to_le_bytes(effective_ts_ms as u32, self.config.timestamp_le_length));

        let seq = random_byte_in_range(self.config.sequence_value_min, self.config.sequence_value_max);
        payload.extend_from_slice(&self.int_to_le_bytes(seq, 4));

        let wpl = random_byte_in_range(
            self.config.window_props_length_min,
            self.config.window_props_length_max,
        );
        payload.extend_from_slice(&self.int_to_le_bytes(wpl, 4));

        // Python: `len(string_param.encode("utf-8"))` —— 按字节数。
        let uri_length = string_param.as_bytes().len() as u32;
        payload.extend_from_slice(&self.int_to_le_bytes(uri_length, 4));

        // MD5 前 8 字节与 seed_byte 做 XOR。
        let md5_bytes = hex::decode(hex_parameter).expect("valid md5 hex");
        let mut xored = [0u8; 8];
        for i in 0..self.config.md5_xor_length {
            xored[i] = md5_bytes[i] ^ seed_byte;
        }
        payload.extend_from_slice(&xored);

        // a1（52 字节），带长度前缀。
        let a1_bytes = a1_value.as_bytes();
        let a1_len = a1_bytes.len().min(self.config.a1_length);
        payload.push(a1_len as u8);
        payload.extend_from_slice(&a1_bytes[..a1_len]);
        if a1_len < self.config.a1_length {
            payload.extend(std::iter::repeat(0u8).take(self.config.a1_length - a1_len));
        }

        // app_id（10 字节），带长度前缀。
        let app_bytes = app_identifier.as_bytes();
        let app_len = app_bytes.len().min(self.config.app_id_length);
        payload.push(app_len as u8);
        payload.extend_from_slice(&app_bytes[..app_len]);
        if app_len < self.config.app_id_length {
            payload.extend(std::iter::repeat(0u8).take(self.config.app_id_length - app_len));
        }

        // part11：15 字节，env_table[0] ^ seed_byte + env_table[1..] ^ env_checks_default[1..]
        let mut part11 = Vec::with_capacity(15);
        part11.push(1u8);
        part11.push(self.config.env_table[0] ^ seed_byte);
        for i in 1..15 {
            part11.push(self.config.env_table[i] ^ self.config.env_checks_default[i]);
        }
        payload.extend_from_slice(&part11);

        // custom_hash_v2(ts_ms_le || md5_path_bytes)，前缀 A3_PREFIX。
        let mut ts_le_8 = vec![0u8; 8];
        for (i, b) in self.int_to_le_bytes(ts_ms as u32, 8).iter().enumerate().take(8) {
            ts_le_8[i] = *b;
        }
        let md5_path_bytes: Vec<u8> = (0..32)
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex_md5_path[i..i + 2], 16).unwrap())
            .collect();
        let hash_input: Vec<u8> = ts_le_8.into_iter().chain(md5_path_bytes.into_iter()).collect();
        let hash_out = self.custom_hash_v2(&hash_input);
        let xored_hash: Vec<u8> = hash_out.iter().map(|b| b ^ seed_byte).collect();
        payload.extend_from_slice(&self.config.a3_prefix);
        payload.extend_from_slice(&xored_hash);

        assert_eq!(payload.len(), self.config.payload_length, "payload must be 144 bytes");
        payload
    }
}

// ---- build_payload_array 用到的随机辅助 ------------------------------

/// 随机 u32 —— 包装一层以保持 `CryptoProcessor::build_payload_array` 自包含。
pub fn random_int() -> u32 {
    use rand::Rng;
    let mut rng = ::rand::thread_rng();
    rng.gen()
}

/// `[min, max]` 闭区间内的随机 u32。
pub fn random_byte_in_range(min: u32, max: u32) -> u32 {
    use rand::Rng;
    let mut rng = ::rand::thread_rng();
    rng.gen_range(min..=max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_to_le_bytes_basic() {
        let cfg = Arc::new(CryptoConfig::default());
        let cp = CryptoProcessor::new(cfg);
        assert_eq!(cp.int_to_le_bytes(0x1234_5678, 4), vec![0x78, 0x56, 0x34, 0x12]);
    }

    #[test]
    fn custom_hash_v2_known() {
        // Python 参考实现产出 16 字节摘要；这里做一次确定性 + 长度的健全性检查。
        // 真正的字节级锚点需要捕获一份实测向量。
        let cfg = Arc::new(CryptoConfig::default());
        let cp = CryptoProcessor::new(cfg);
        let input = vec![0u8; 8];
        let out = cp.custom_hash_v2(&input);
        assert_eq!(out.len(), 16);
        let out2 = cp.custom_hash_v2(&input);
        assert_eq!(out, out2);
    }

    #[test]
    fn build_payload_array_is_144_bytes() {
        let cfg = Arc::new(CryptoConfig::default());
        let cp = CryptoProcessor::new(cfg);
        let md5_hex = "0".repeat(32);
        let payload = cp.build_payload_array(&md5_hex, &md5_hex, "a1", "xhs-pc-web", "/", Some(0.0));
        assert_eq!(payload.len(), 144);
    }
}
