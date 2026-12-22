//! URL 工具 —— 移植自 `xhshow/utils/url_utils.py`。
//!
//! 提供：
//! - `extract_uri` —— 去掉完整 URL 的 scheme/host，返回 path+query
//! - `build_url` —— 按有序 query 字典拼接成完整 URL
//! - 兼容 Python 的 query 编码（列表用逗号连接，按 `quote(s, safe=",")`）

/// 从 URL/URI 字符串中提取 path（可附带 query）。
pub fn extract_uri(uri: &str) -> &str {
    // 去掉可选的 scheme://host
    if let Some(idx) = uri.find("://") {
        let after = &uri[idx + 3..];
        if let Some(slash) = after.find('/') {
            return &after[slash..];
        }
        return "/";
    }
    uri
}

/// 通过附加 `?k=v&...` 拼出完整 URL。
///
/// - 列表型值：用逗号连接，再做百分号编码，`,` 视为安全字符
/// - 空值：直接省略（与 Python `parse_qs` 默认一致）
/// - `None` 值：省略
pub fn build_url(base: &str, params: &std::collections::BTreeMap<String, String>) -> String {
    if params.is_empty() {
        return base.to_string();
    }
    let mut parts = Vec::with_capacity(params.len());
    for (k, v) in params {
        if v.is_empty() {
            continue;
        }
        let encoded = percent_encode_keep_comma(v);
        parts.push(format!("{k}={encoded}"));
    }
    if parts.is_empty() {
        base.to_string()
    } else {
        format!("{}?{}", base, parts.join("&"))
    }
}

/// 对 `s` 做百分号编码，把 `,` 视为安全字符（与 Python 的
/// `urllib.parse.quote(s, safe=",")` 行为一致）。
pub fn percent_encode_keep_comma(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b',') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_uri_strips_scheme_and_host() {
        assert_eq!(
            extract_uri("https://edith.xiaohongshu.com/api/sns/web/v1/user_posted"),
            "/api/sns/web/v1/user_posted"
        );
        assert_eq!(extract_uri("/api/sns/web/v1/user_posted"), "/api/sns/web/v1/user_posted");
        assert_eq!(
            extract_uri("https://edith.xiaohongshu.com/api/sns/web/v1/user_posted?num=30"),
            "/api/sns/web/v1/user_posted?num=30"
        );
    }

    #[test]
    fn build_url_joins_params() {
        let mut p = std::collections::BTreeMap::new();
        p.insert("num".into(), "30".into());
        p.insert("cursor".into(), String::new());
        assert_eq!(
            build_url("/api/foo", &p),
            "/api/foo?num=30"
        );
    }

    #[test]
    fn build_url_keeps_comma_safe() {
        let mut p = std::collections::BTreeMap::new();
        p.insert("ids".into(), "1,2,3".into());
        assert_eq!(build_url("/api/foo", &p), "/api/foo?ids=1,2,3");
    }
}
