//! 笔记详情接口
//!
//! 拉取笔记的实际内容（标题、正文、图片等）

use axum::{
    extract::State,
    response::IntoResponse,
    Json,
};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use url::Url;
use utoipa::ToSchema;
use crate::server::AppState;

/// 笔记详情请求参数
#[derive(Debug, Clone, Deserialize, Serialize, ToSchema, JsonSchema)]
pub struct NoteDetailRequest {
    /// 笔记 ID（必填），例如 "6965aba6000000000e03c2a2"
    pub source_note_id: String,
    /// 图片格式（默认: ["jpg", "webp", "avif"]）
    #[serde(default = "default_image_formats")]
    pub image_formats: Vec<String>,
    /// 额外参数（可选），例如 {"need_body_topic": "1"}
    #[serde(default)]
    pub extra: Option<serde_json::Value>,
    /// xsec_source（默认: pc_feed）
    #[serde(default = "default_xsec_source")]
    pub xsec_source: String,
    /// xsec_token（必填，从 feed 接口返回的笔记信息中获取）
    pub xsec_token: String,
}

fn default_image_formats() -> Vec<String> {
    vec!["jpg".to_string(), "webp".to_string(), "avif".to_string()]
}

fn default_xsec_source() -> String {
    "pc_feed".to_string()
}

/// 笔记详情响应（简化）
#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct NoteDetailResponse {
    pub code: i32,
    pub success: bool,
    #[serde(default)]
    pub msg: Option<String>,
    #[serde(default)]
    pub data: Option<serde_json::Value>,
}

/// 获取笔记详情
///
/// 获取指定笔记的完整内容，包括标题、正文、图片、标签、互动数据等。
/// 这是点击 Feed 中某篇笔记后弹出的详情页内容。
///
/// 参数说明：
/// - `source_note_id`：笔记 ID，从 Feed 或搜索结果中获取
/// - `xsec_token`：安全令牌，从 Feed 返回的笔记信息中获取
#[utoipa::path(
    post,
    path = "/api/note/detail",
    tag = "Note",
    summary = "笔记详情",
    description = "获取笔记完整内容（标题、正文、图片、标签、互动数据）。",
    request_body = NoteDetailRequest,
    responses(
        (status = 200, description = "笔记详情", body = NoteDetailResponse),
        (status = 500, description = "请求失败")
    )
)]
pub async fn get_note_detail(
    State(state): State<Arc<AppState>>,
    Json(req): Json<NoteDetailRequest>,
) -> impl IntoResponse {
    match fetch_note_detail(&state.api, req).await {
        Ok(data) => Json(data).into_response(),
        Err(e) => Json(serde_json::json!({
            "code": -1,
            "success": false,
            "msg": e.to_string(),
            "data": null
        })).into_response(),
    }
}

pub async fn fetch_note_detail(
    api: &crate::api::XhsApiClient,
    req: NoteDetailRequest,
) -> anyhow::Result<NoteDetailResponse> {
    let path = "/api/sns/web/v1/feed";

    // 构造请求体
    let mut payload = serde_json::json!({
        "source_note_id": req.source_note_id,
        "image_formats": req.image_formats,
        "xsec_source": req.xsec_source,
        "xsec_token": req.xsec_token,
    });

    // 注入 extra 字段（如有）
    if let Some(extra) = req.extra {
        payload["extra"] = extra;
    }

    let text = api.post_algo(path, payload).await?;
    let response: NoteDetailResponse = serde_json::from_str(&text)?;
    Ok(response)
}

/// 通过分享链接请求笔记详情
#[derive(Debug, Clone, Deserialize, Serialize, ToSchema, JsonSchema)]
pub struct NoteByShareUrlRequest {
    /// 完整的小红书分享 URL，例如
    /// `https://www.xiaohongshu.com/discovery/item/6a58c15e000000000f033f2b?xsec_token=...&xsec_source=pc_share`
    pub url: String,
    /// 图片格式（默认: ["jpg", "webp", "avif"]）
    #[serde(default = "default_image_formats")]
    pub image_formats: Vec<String>,
}

/// 通过分享链接获取笔记详情
///
/// 自动从分享链接中解析 `note_id` / `xsec_token` / `xsec_source`，
/// 然后调用 `/api/sns/web/v1/feed` 拉取笔记正文。
///
/// 注意：`xsec_token` 与生成它的会话绑定，跨账号使用会被 XHS 拒绝（返回 461）。
#[utoipa::path(
    post,
    path = "/api/note/by-share-url",
    tag = "Note",
    summary = "笔记详情（通过分享链接）",
    description = "从 xiaohongshu.com 分享 URL 自动解析 note_id/xsec_token/xsec_source 并获取笔记详情",
    request_body = NoteByShareUrlRequest,
    responses(
        (status = 200, description = "笔记详情", body = NoteDetailResponse),
        (status = 400, description = "URL 解析失败"),
        (status = 500, description = "请求失败")
    )
)]
pub async fn get_note_detail_by_share_url(
    State(state): State<Arc<AppState>>,
    Json(req): Json<NoteByShareUrlRequest>,
) -> impl IntoResponse {
    match fetch_note_detail_by_share_url(&state.api, req).await {
        Ok(data) => Json(data).into_response(),
        Err(e) => Json(serde_json::json!({
            "code": -1,
            "success": false,
            "msg": e.to_string(),
            "data": null
        })).into_response(),
    }
}

pub async fn fetch_note_detail_by_share_url(
    api: &crate::api::XhsApiClient,
    req: NoteByShareUrlRequest,
) -> anyhow::Result<NoteDetailResponse> {
    let (note_id, xsec_token, xsec_source) = parse_share_url(&req.url)?;
    let detail_req = NoteDetailRequest {
        source_note_id: note_id,
        image_formats: req.image_formats,
        extra: None,
        xsec_source,
        xsec_token,
    };
    fetch_note_detail(api, detail_req).await
}

/// 把 XHS 分享 URL 解析为 (note_id, xsec_token, xsec_source)。
///
/// 支持 `/discovery/item/{note_id}`（笔记）和 `/user/profile/{user_id}` 路径
/// （用户 URL 时 note_id 为空 —— 调用方需自行检查）。
/// 分享 URL 缺省 `xsec_source` 时默认填 `pc_share`。
fn parse_share_url(url: &str) -> anyhow::Result<(String, String, String)> {
    let parsed = Url::parse(url)
        .map_err(|e| anyhow::anyhow!("invalid share URL: {}", e))?;

    let mut note_id = String::new();
    let path = parsed.path();
    // /discovery/item/{note_id}  或  /explore/{note_id}
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    if segments.len() >= 3 && segments[0] == "discovery" && segments[1] == "item" {
        note_id = segments[2].to_string();
    } else if segments.len() >= 2 && segments[0] == "explore" {
        note_id = if segments[1] == "item" && segments.len() >= 3 {
            segments[2].to_string()
        } else {
            segments[1].to_string()
        };
    }

    let mut xsec_token = String::new();
    let mut xsec_source = String::new();
    for (k, v) in parsed.query_pairs() {
        match k.as_ref() {
            "xsec_token" => xsec_token = v.into_owned(),
            "xsec_source" => xsec_source = v.into_owned(),
            _ => {}
        }
    }
    if xsec_source.is_empty() {
        xsec_source = "pc_share".to_string();
    }

    if note_id.is_empty() {
        anyhow::bail!("could not extract note_id from URL path: {}", path);
    }
    if xsec_token.is_empty() {
        anyhow::bail!("xsec_token missing from URL query string");
    }

    Ok((note_id, xsec_token, xsec_source))
}

#[cfg(test)]
mod tests {
    use super::parse_share_url;

    #[test]
    fn parses_discovery_share_url() {
        let url = "https://www.xiaohongshu.com/discovery/item/6a58c15e000000000f033f2b?source=webshare&xhsshare=pc_web&xsec_token=ABC=&xsec_source=pc_share";
        let (id, tok, src) = parse_share_url(url).unwrap();
        assert_eq!(id, "6a58c15e000000000f033f2b");
        assert_eq!(tok, "ABC=");
        assert_eq!(src, "pc_share");
    }

    #[test]
    fn defaults_xsec_source_when_missing() {
        let url = "https://www.xiaohongshu.com/explore/abc123?xsec_token=T";
        let (id, _tok, src) = parse_share_url(url).unwrap();
        assert_eq!(id, "abc123");
        assert_eq!(src, "pc_share");
    }

    #[test]
    fn rejects_url_without_note_id() {
        let url = "https://www.xiaohongshu.com/";
        assert!(parse_share_url(url).is_err());
    }

    #[test]
    fn rejects_url_without_xsec_token() {
        let url = "https://www.xiaohongshu.com/discovery/item/abc?xsec_source=pc_share";
        assert!(parse_share_url(url).is_err());
    }
}
