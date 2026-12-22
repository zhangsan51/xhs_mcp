//! 兼容 JS 的 CRC32 —— 移植自 `xhshow/core/crc32_encrypt.py`。
//!
//! 字符串输入支持两种模式：
//! - `"js"`：`ord(c) & 0xFF`（Unicode 码点的低字节）
//! - `"utf8"`：先按 UTF-8 编码，再计算字节流
//!
//! 仅含 ASCII 的字符串两种模式结果一致（`a1` 始终如此）。

use crate::config::CryptoConfig;

const MASK32: u32 = 0xFFFF_FFFF;
const POLY: u32 = 0xEDB8_8320;

fn make_table() -> [u32; 256] {
    let mut tbl = [0u32; 256];
    for d in 0..256u32 {
        let mut r = d;
        for _ in 0..8 {
            r = if r & 1 != 0 { (r >> 1) ^ POLY } else { r >> 1 };
        }
        tbl[d as usize] = r;
    }
    tbl
}

static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();

fn table() -> &'static [u32; 256] {
    TABLE.get_or_init(make_table)
}

fn crc32_core(bytes: &[u8]) -> u32 {
    let mut c: u32 = MASK32;
    for &b in bytes {
        let idx = ((c ^ b as u32) & 0xFF) as usize;
        c = (table()[idx] ^ (c >> 8)) & MASK32;
    }
    c
}

fn to_signed32(u: u32) -> i32 {
    if u & 0x8000_0000 != 0 {
        (u as i64 - 0x1_0000_0000) as i32
    } else {
        u as i32
    }
}

/// 对应 `CRC32.crc32_js_int(data, string_mode='js', signed=True)`。
pub fn crc32_js_int(data: &[u8], _cfg: &CryptoConfig) -> i32 {
    let c = crc32_core(data);
    let u = ((MASK32 ^ c) ^ POLY) & MASK32;
    to_signed32(u)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_binascii_signed_for_abc() {
        // Python: binascii.crc32(b"abc") & 0xFFFFFFFF == 891568578
        //         转为有符号：-660815134
        let cfg = CryptoConfig::default();
        assert_eq!(crc32_js_int(b"abc", &cfg), -660815134);
    }

    #[test]
    fn matches_empty_input() {
        // xhshow 的 `crc32_js_int` 与 `binascii.crc32` 在空输入下结果不同：
        // xhshow 额外做了与多项式的 NOT-XOR，从而得到非零值。
        // 这里对齐 xhshow 的行为作为算法事实来源。
        let cfg = CryptoConfig::default();
        // (0xFFFFFFFF ^ 0xFFFFFFFF) ^ 0xEDB88320 == 0xEDB88320 == -306674912（带符号）
        assert_eq!(crc32_js_int(b"", &cfg), -306674912);
    }

    #[test]
    fn matches_python_reference_for_known_string() {
        // 锚点：Python `CRC32.crc32_js_int(b"19ab...1046", string_mode='js', signed=True)`
        // == -488094500。（SIGNATURE_XSCOMMON_TEMPLATE 中的 -596800761 只是模板默认值，
        // 并不是该字符串的哈希结果。）
        let cfg = CryptoConfig::default();
        let s = b"19ab1e5ce48c3b3c5c50e2c040a801cfcca0a4ac50000571046";
        assert_eq!(crc32_js_int(s, &cfg), -488094500);
    }
}
