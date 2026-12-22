//! 哈希辅助 —— 移植自 `xhshow/utils/hash.py`。
use xxhash_rust::xxh32;

/// xxh32 包装函数，返回一个 u32 哈希值。
#[inline]
pub fn xxh32_hash(input: &[u8], seed: u32) -> u32 {
    xxh32::xxh32(input, seed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xxh32_known_value() {
        // xxh32("", seed=0) == 0x02CC5D05
        assert_eq!(xxh32_hash(b"", 0), 0x02CC5D05);
        // xxh32("abc", seed=0) == 0x32D153FF
        assert_eq!(xxh32_hash(b"abc", 0), 0x32D153FF);
    }
}
