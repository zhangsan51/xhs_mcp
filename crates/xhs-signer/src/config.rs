//! 常量与查表 —— 直接移植自 `xhshow/config/config.py`。

/// 签名算法用到的全部常量。
///
/// 字段布局与 Python 源中的 `CryptoConfig` 一一对应，逐字段拷贝。
#[derive(Debug, Clone)]
pub struct CryptoConfig {
    // ----- 位运算边界 -----
    pub max_32bit: u32,
    pub max_signed_32bit: u32,
    pub max_byte: u32,

    // ----- Base64 字母表 -----
    pub standard_base64_alphabet: String,
    pub custom_base64_alphabet: String,
    pub x3_base64_alphabet: String,

    // ----- 载荷变换用的 144 字节 XOR key -----
    pub hex_key: Vec<u8>,

    // ----- 载荷构造 -----
    pub version_bytes: [u8; 4],
    pub payload_length: usize,
    pub a1_length: usize,
    pub app_id_length: usize,
    pub md5_xor_length: usize,
    pub a3_prefix: [u8; 4],
    pub timestamp_le_length: usize,

    // ----- 随机值范围 -----
    pub sequence_value_min: u32,
    pub sequence_value_max: u32,
    pub window_props_length_min: u32,
    pub window_props_length_max: u32,

    pub session_window_props_init_min: u32,
    pub session_window_props_init_max: u32,
    pub session_sequence_init_min: u32,
    pub session_sequence_init_max: u32,
    pub session_sequence_step_min: u32,
    pub session_sequence_step_max: u32,
    pub session_window_props_step_min: u32,
    pub session_window_props_step_max: u32,

    // ----- 校验和常量 -----
    pub checksum_version: u8,
    pub checksum_xor_key: u8,
    pub checksum_fixed_tail: [u8; 14],

    // ----- 环境检测（part11 XOR 共 15 个） -----
    pub env_table: [u8; 15],
    pub env_checks_default: [u8; 15],

    // ----- custom_hash_v2 初始向量 -----
    pub hash_iv: [u32; 4],

    // ----- 环境指纹参数 -----
    pub env_fingerprint_xor_key: u8,
    pub env_fingerprint_time_offset_min: u32,
    pub env_fingerprint_time_offset_max: u32,

    // ----- 签名数据模板（按插入序） -----
    pub signature_data_template: Vec<(String, String)>,

    // ----- 前缀 -----
    pub x3_prefix: String,
    pub xys_prefix: String,

    // ----- Trace IDs -----
    pub hex_chars: [char; 16],
    pub xray_trace_id_seq_max: u32,
    pub xray_trace_id_timestamp_shift: u32,
    pub xray_trace_id_part1_length: usize,
    pub xray_trace_id_part2_length: usize,
    pub b3_trace_id_length: usize,

    // ----- B1 密钥 -----
    pub b1_secret_key: String,

    // ----- x-rap-param 协议版本 -----
    pub xrap_sdk_version: u32,

    // ----- x-s-common 模板（按插入序） -----
    pub signature_xscommon_template: Vec<(String, XSCommonField)>,

    // ----- 其它 -----
    pub public_user_agent: String,
}

#[derive(Debug, Clone)]
pub enum XSCommonField {
    Str(String),
    Int(i64),
}

/// 默认配置（与 xhshow 的 `CryptoConfig()` 1:1 对齐）。
impl Default for CryptoConfig {
    fn default() -> Self {
        Self {
            max_32bit: 0xFFFF_FFFF,
            max_signed_32bit: 0x7FFF_FFFF,
            max_byte: 0xFF,

            standard_base64_alphabet: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".into(),
            custom_base64_alphabet: "ZmserbBoHQtNP+wOcza/LpngG8yJq42KWYj0DSfdikx3VT16IlUAFM97hECvuRX5".into(),
            x3_base64_alphabet: "MfgqrsbcyzPQRStuvC7mn501HIJBo2DEFTKdeNOwxWXYZap89+/A4UVLhijkl63G".into(),

            hex_key: hex::decode(
                "71a302257793271ddd273bcee3e4b98d9d7935e1da33f5765e2ea8afb6dc77a51a499d23b67c20660025860cbf13d4540d92497f58686c574e508f46e1956344f39139bf4faf22a3eef120b79258145b2feb5193b6478669961298e79bedca646e1a693a926154a5a7a1bd1cf0dedb742f917a747a1e388b234f2277516db7116035439730fa61e9822a0eca7bff72d8",
            ).expect("valid hex"),

            version_bytes: [121, 104, 96, 41],
            payload_length: 144,
            a1_length: 52,
            app_id_length: 10,
            md5_xor_length: 8,
            a3_prefix: [2, 97, 51, 16],
            timestamp_le_length: 8,

            sequence_value_min: 15,
            sequence_value_max: 50,
            window_props_length_min: 1000,
            window_props_length_max: 1200,

            session_window_props_init_min: 1000,
            session_window_props_init_max: 2000,
            session_sequence_init_min: 15,
            session_sequence_init_max: 17,
            session_sequence_step_min: 0,
            session_sequence_step_max: 1,
            session_window_props_step_min: 1,
            session_window_props_step_max: 10,

            checksum_version: 1,
            checksum_xor_key: 115,
            checksum_fixed_tail: [249, 65, 103, 103, 201, 181, 131, 99, 94, 7, 68, 250, 132, 21],

            env_table: [115, 248, 83, 102, 103, 201, 181, 131, 99, 94, 4, 68, 250, 132, 21],
            env_checks_default: [0, 1, 18, 1, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0],

            hash_iv: [1831565813, 461845907, 2246822507, 3266489909],

            env_fingerprint_xor_key: 41,
            env_fingerprint_time_offset_min: 10,
            env_fingerprint_time_offset_max: 50,

            signature_data_template: vec![
                ("x0".into(), "4.3.5".into()),
                ("x1".into(), "xhs-pc-web".into()),
                ("x2".into(), "Windows".into()),
                ("x3".into(), String::new()),
                ("x4".into(), "object".into()),
            ],

            x3_prefix: "mns0301_".into(),
            xys_prefix: "XYS_".into(),

            hex_chars: ['0','1','2','3','4','5','6','7','8','9','a','b','c','d','e','f'],
            xray_trace_id_seq_max: 0x7F_FFFF, // 2^23 - 1
            xray_trace_id_timestamp_shift: 23,
            xray_trace_id_part1_length: 16,
            xray_trace_id_part2_length: 16,
            b3_trace_id_length: 16,

            b1_secret_key: "xhswebmplfbt".into(),

            xrap_sdk_version: 10300,

            signature_xscommon_template: vec![
                ("s0".into(), XSCommonField::Int(5)),
                ("s1".into(), XSCommonField::Str(String::new())),
                ("x0".into(), XSCommonField::Str("1".into())),
                ("x1".into(), XSCommonField::Str("4.3.5".into())),
                ("x2".into(), XSCommonField::Str("Windows".into())),
                ("x3".into(), XSCommonField::Str("xhs-pc-web".into())),
                ("x4".into(), XSCommonField::Str("4.86.0".into())),
                ("x5".into(), XSCommonField::Str(String::new())),
                ("x6".into(), XSCommonField::Str(String::new())),
                ("x7".into(), XSCommonField::Str(String::new())),
                ("x8".into(), XSCommonField::Str(String::new())),
                ("x9".into(), XSCommonField::Int(-596800761)),
                ("x10".into(), XSCommonField::Int(0)),
                ("x11".into(), XSCommonField::Str("normal".into())),
            ],

            public_user_agent:
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
                 Chrome/142.0.0.0 Safari/537.36 Edg/142.0.0.0"
                    .into(),
        }
    }
}
