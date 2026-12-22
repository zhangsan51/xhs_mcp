//! 指纹常量数据 —— 移植自 `xhshow/data/fingerprint_data.py`。
//!
//! canvas 指纹生成器使用的硬编码列表（GPU 字符串、屏幕分辨率、插件 mime 类型等）。

pub const WEBGL_VENDORS: &[&str] = &[
    "Google Inc. (NVIDIA)",
    "Google Inc. (Intel)",
    "Google Inc. (AMD)",
];

pub const WEBGL_RENDERERS: &[&str] = &[
    "ANGLE (NVIDIA, NVIDIA GeForce RTX 3060 Direct3D11 vs_5_0 ps_5_0, D3D11)",
    "ANGLE (Intel, Intel(R) UHD Graphics 630 Direct3D11 vs_5_0 ps_5_0, D3D11)",
];

pub const SCREEN_RESOLUTIONS: &[&str] = &[
    "1920x1080",
    "2560x1440",
    "1366x768",
    "1536x864",
    "1280x720",
];

pub const FONTS: &[&str] = &[
    "Arial",
    "Helvetica",
    "Times New Roman",
    "Courier New",
    "Verdana",
    "Georgia",
    "Tahoma",
    "Microsoft YaHei",
];

pub const PLUGIN_MIME_TYPES: &[&str] = &[
    "application/pdf",
    "application/x-google-chrome-pdf",
    "application/x-nacl",
    "application/x-pnacl",
];
