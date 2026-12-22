//! MCP stdio 服务器
//!
//! 将现有小红书 API 封装为 27 个 MCP tools，复用 `AppState` 登录状态。

use std::io::Cursor;
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    schemars::{self, JsonSchema},
    tool, tool_handler, tool_router, ErrorData,
};
use serde::Serialize;
use serde_json::Value;

use crate::{
    api::{
        self,
        creator::models::{CreatorQrcodeCreateRequest, CreatorQrcodeStatusRequest},
        media::{
            download::DownloadRequest,
            images::ImagesRequest,
            video::VideoRequest,
        },
        note::{
            detail::{NoteByShareUrlRequest, NoteDetailRequest},
            page::NotePageParams,
        },
        notification::{
            connections::ConnectionsParams,
            likes::LikesParams,
            mentions::MentionsParams,
        },
    },
    handlers,
    models::{
        feed::HomefeedRequest,
        search::{SearchNotesRequest, SearchOneboxRequest, SearchUserRequest},
    },
    server::AppState,
};

// ============================================================================
// 结果辅助函数
// ============================================================================

fn tool_error(msg: impl std::fmt::Display) -> CallToolResult {
    let value = serde_json::json!({
        "success": false,
        "msg": msg.to_string(),
    });
    let text = serde_json::to_string(&value).unwrap_or_else(|_| value.to_string());
    CallToolResult::error(vec![ContentBlock::text(text)])
}

fn value_result(value: Value) -> CallToolResult {
    let text = match serde_json::to_string(&value) {
        Ok(text) => text,
        Err(e) => return tool_error(e),
    };
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        CallToolResult::error(vec![ContentBlock::text(text)])
    } else {
        CallToolResult::success(vec![ContentBlock::text(text)])
    }
}

fn json_result<T: Serialize>(result: anyhow::Result<T>) -> CallToolResult {
    match result {
        Ok(value) => match serde_json::to_value(value) {
            Ok(value) => value_result(value),
            Err(e) => tool_error(e),
        },
        Err(e) => tool_error(e),
    }
}

fn render_qr_png_base64(text: &str) -> anyhow::Result<String> {
    let code = qrcode::QrCode::new(text.as_bytes())?;
    let image = code
        .render::<image::Luma<u8>>()
        .min_dimensions(512, 512)
        .quiet_zone(true)
        .build();
    let dynamic = image::DynamicImage::ImageLuma8(image);
    let mut bytes = Vec::new();
    dynamic.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// 把二维码 PNG 嵌入本地 HTML，供默认浏览器直接展示。
fn write_qr_page(png_base64: &str, hint: &str) -> anyhow::Result<std::path::PathBuf> {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    png_base64.hash(&mut hasher);
    let dir = std::env::temp_dir().join("xhs-mcp");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("qr-{:016x}.html", hasher.finish()));
    let html = format!(
        "<!doctype html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n\
<title>小红书登录二维码</title>\n<style>\n\
html,body{{height:100%;margin:0}}\n\
body{{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;background:#fff;color:#222;font-family:system-ui,sans-serif}}\n\
img{{width:min(80vmin,480px);height:min(80vmin,480px);image-rendering:pixelated}}\n\
</style>\n</head>\n<body>\n<img src=\"data:image/png;base64,{png_base64}\" alt=\"登录二维码\">\n\
<p>{hint}</p>\n</body>\n</html>\n"
    );
    std::fs::write(&path, html)?;
    Ok(path)
}

fn open_path_in_default_browser(path: &std::path::Path) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    let status = {
        let path_str = path.to_string_lossy();
        std::process::Command::new("cmd")
            .args(["/C", "start", "", path_str.as_ref()])
            .status()?
    };
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").arg(path).status()?;
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = std::process::Command::new("xdg-open").arg(path).status()?;
    if !status.success() {
        anyhow::bail!("启动默认浏览器失败: {status}");
    }
    Ok(())
}

// ============================================================================
// Feed 频道参数
// ============================================================================

#[derive(Debug, serde::Deserialize, JsonSchema)]
pub struct FeedCategoryParams {
    /// 频道名: recommend/fashion/food/cosmetics/movie_and_tv/career/love/household_product/gaming/travel/fitness
    pub category: String,
    #[serde(default)]
    pub cursor_score: String,
    #[serde(default = "default_feed_num")]
    pub num: i32,
    #[serde(default = "default_feed_refresh_type")]
    pub refresh_type: i32,
    #[serde(default)]
    pub note_index: i32,
    #[serde(default)]
    pub unread_begin_note_id: String,
    #[serde(default)]
    pub unread_end_note_id: String,
    #[serde(default)]
    pub unread_note_count: i32,
    #[serde(default)]
    pub search_key: String,
    #[serde(default = "default_feed_need_num")]
    pub need_num: i32,
    #[serde(default = "default_feed_image_formats")]
    pub image_formats: Vec<String>,
    #[serde(default)]
    pub need_filter_image: bool,
}

fn default_feed_num() -> i32 {
    47
}

fn default_feed_refresh_type() -> i32 {
    1
}

fn default_feed_need_num() -> i32 {
    22
}

fn default_feed_image_formats() -> Vec<String> {
    vec!["jpg".to_string(), "webp".to_string(), "avif".to_string()]
}

impl FeedCategoryParams {
    fn into_homefeed_request(self) -> HomefeedRequest {
        HomefeedRequest {
            cursor_score: self.cursor_score,
            num: self.num,
            refresh_type: self.refresh_type,
            note_index: self.note_index,
            unread_begin_note_id: self.unread_begin_note_id,
            unread_end_note_id: self.unread_end_note_id,
            unread_note_count: self.unread_note_count,
            category: self.category,
            search_key: self.search_key,
            need_num: self.need_num,
            image_formats: self.image_formats,
            need_filter_image: self.need_filter_image,
        }
    }
}

// ============================================================================
// MCP 服务
// ============================================================================

#[derive(Clone)]
pub struct XhsMcpServer {
    state: Arc<AppState>,
    last_opened_qr: Arc<Mutex<Option<String>>>,
}

impl XhsMcpServer {
    pub fn new(state: Arc<AppState>) -> Self {
        Self {
            state,
            last_opened_qr: Arc::new(Mutex::new(None)),
        }
    }

    /// 二维码工具的统一返回：成功且对应 URL 存在时，返回 JSON 文本 + PNG 图片块，
    /// 并在默认浏览器打开二维码页面（同一 URL 只打开一次）。
    fn qr_result<T: Serialize>(&self, resp: T, url_field: &str) -> CallToolResult {
        let value = match serde_json::to_value(resp) {
            Ok(value) => value,
            Err(e) => return tool_error(e),
        };
        let success = value.get("success").and_then(Value::as_bool) == Some(true);
        let url = value.get(url_field).and_then(Value::as_str);
        if success {
            if let Some(url) = url {
                let text = match serde_json::to_string(&value) {
                    Ok(text) => text,
                    Err(e) => return tool_error(e),
                };
                let png = match render_qr_png_base64(url) {
                    Ok(png) => png,
                    Err(e) => return tool_error(format!("生成二维码图片失败: {e}")),
                };
                self.open_qr_in_browser_once(url, &png, url_field);
                return CallToolResult::success(vec![
                    ContentBlock::text(text),
                    ContentBlock::image(png, "image/png"),
                ]);
            }
        }
        value_result(value)
    }

    fn open_qr_in_browser_once(&self, url: &str, png_base64: &str, url_field: &str) {
        let mut last = self
            .last_opened_qr
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if last.as_deref() == Some(url) {
            return;
        }
        *last = Some(url.to_string());

        let hint = if url_field == "verify_url" {
            "请使用小红书 App 扫码完成二次验证"
        } else {
            "请使用小红书 App 扫码并确认登录"
        };
        match write_qr_page(png_base64, hint).and_then(|path| {
            open_path_in_default_browser(&path)?;
            Ok(path)
        }) {
            Ok(path) => tracing::info!("已在默认浏览器打开二维码页面: {}", path.display()),
            Err(e) => {
                tracing::warn!("无法在默认浏览器打开二维码页面: {e}");
                *last = None;
            }
        }
    }
}

#[tool_router]
impl XhsMcpServer {
    // ---------------- 搜索 ----------------

    #[tool(description = "猜你想搜")]
    pub async fn xhs_search_trending(&self) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(api::search::query_trending(&self.state.api).await))
    }

    #[tool(description = "搜索推荐")]
    pub async fn xhs_search_recommend(
        &self,
        Parameters(p): Parameters<crate::handlers::search::SearchParams>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::search::recommend_search(&self.state.api, &p.keyword).await,
        ))
    }

    #[tool(description = "搜索笔记；page_size 建议 20")]
    pub async fn xhs_search_notes(
        &self,
        Parameters(p): Parameters<SearchNotesRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(api::search::search_notes(&self.state.api, p).await))
    }

    #[tool(description = "搜索 OneBox")]
    pub async fn xhs_search_onebox(
        &self,
        Parameters(p): Parameters<SearchOneboxRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(api::search::search_onebox(&self.state.api, p).await))
    }

    #[tool(description = "搜索筛选器")]
    pub async fn xhs_search_filter(
        &self,
        Parameters(p): Parameters<crate::handlers::search::SearchFilterParams>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::search::search_filter(&self.state.api, &p.keyword, &p.search_id).await,
        ))
    }

    #[tool(description = "搜索用户")]
    pub async fn xhs_search_users(
        &self,
        Parameters(p): Parameters<SearchUserRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(api::search::search_user(&self.state.api, p).await))
    }

    // ---------------- 用户 ----------------

    #[tool(description = "页面-我")]
    pub async fn xhs_user_me(&self) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(api::user::get_current_user(&self.state.api).await))
    }

    #[tool(description = "用户公开资料")]
    pub async fn xhs_user_profile(
        &self,
        Parameters(p): Parameters<crate::handlers::user::UserProfileRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::user::get_user_profile(&self.state.api, &p.user_id).await,
        ))
    }

    // ---------------- Feed ----------------

    #[tool(description = "主页发现-推荐（固定参数）")]
    pub async fn xhs_feed_recommend(&self) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::feed::recommend::get_homefeed_recommend(&self.state.api).await,
        ))
    }

    #[tool(
        description = "主页发现-频道；可用频道: recommend/fashion/food/cosmetics/movie_and_tv/career/love/household_product/gaming/travel/fitness"
    )]
    pub async fn xhs_feed_category(
        &self,
        Parameters(p): Parameters<FeedCategoryParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let category = p.category.clone();
        Ok(json_result(
            api::feed::category::fetch_category_feed(
                &self.state.api,
                &category,
                p.into_homefeed_request(),
            )
            .await,
        ))
    }

    // ---------------- 笔记 ----------------

    #[tool(description = "笔记评论列表")]
    pub async fn xhs_note_page(
        &self,
        Parameters(p): Parameters<NotePageParams>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::note::page::fetch_note_page(&self.state.api, p).await,
        ))
    }

    #[tool(description = "笔记详情")]
    pub async fn xhs_note_detail(
        &self,
        Parameters(p): Parameters<NoteDetailRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::note::detail::fetch_note_detail(&self.state.api, p).await,
        ))
    }

    #[tool(description = "笔记详情（通过分享链接）")]
    pub async fn xhs_note_by_share_url(
        &self,
        Parameters(p): Parameters<NoteByShareUrlRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::note::detail::fetch_note_detail_by_share_url(&self.state.api, p).await,
        ))
    }

    // ---------------- 通知 ----------------

    #[tool(description = "通知页-评论和@")]
    pub async fn xhs_notification_mentions(
        &self,
        Parameters(p): Parameters<MentionsParams>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::notification::mentions::get_mentions_with_params(&self.state.api, p).await,
        ))
    }

    #[tool(description = "通知页-新增关注")]
    pub async fn xhs_notification_connections(
        &self,
        Parameters(p): Parameters<ConnectionsParams>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::notification::connections::get_connections_with_params(&self.state.api, p).await,
        ))
    }

    #[tool(description = "通知页-赞和收藏")]
    pub async fn xhs_notification_likes(
        &self,
        Parameters(p): Parameters<LikesParams>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::notification::likes::get_likes_with_params(&self.state.api, p).await,
        ))
    }

    // ---------------- 媒体 ----------------

    #[tool(description = "视频地址解析")]
    pub async fn xhs_note_video(
        &self,
        Parameters(p): Parameters<VideoRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::media::video::get_video_urls(&self.state.api, p).await,
        ))
    }

    #[tool(description = "图片地址解析")]
    pub async fn xhs_note_images(
        &self,
        Parameters(p): Parameters<ImagesRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(
            api::media::images::get_image_urls(&self.state.api, p).await,
        ))
    }

    #[tool(description = "媒体下载")]
    pub async fn xhs_media_download(
        &self,
        Parameters(p): Parameters<DownloadRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(json_result(api::media::download::download_media(p).await))
    }

    // ---------------- 登录 ----------------

    #[tool(description = "初始化访客会话")]
    pub async fn xhs_auth_guest_init(&self) -> Result<CallToolResult, ErrorData> {
        let resp = handlers::auth::run_guest_init(&self.state).await;
        Ok(json_result(Ok(resp)))
    }

    #[tool(description = "创建登录二维码；成功时额外返回 image/png 图片内容，并在默认浏览器打开")]
    pub async fn xhs_auth_qrcode_create(&self) -> Result<CallToolResult, ErrorData> {
        let resp = handlers::auth::run_qrcode_create(&self.state).await;
        Ok(self.qr_result(resp, "qr_url"))
    }

    #[tool(description = "轮询二维码状态；出现 verify_url 时额外返回二次验证二维码 image/png，并在默认浏览器打开")]
    pub async fn xhs_auth_qrcode_status(&self) -> Result<CallToolResult, ErrorData> {
        let resp = handlers::auth::run_qrcode_status(&self.state).await;
        Ok(self.qr_result(resp, "verify_url"))
    }

    // ---------------- 创作者中心 ----------------

    #[tool(description = "初始化创作者访客会话")]
    pub async fn xhs_creator_guest_init(&self) -> Result<CallToolResult, ErrorData> {
        let resp = handlers::creator::run_creator_guest_init().await;
        Ok(json_result(Ok(resp)))
    }

    #[tool(description = "申请创作者登录二维码；成功时额外返回 image/png 图片内容，并在默认浏览器打开")]
    pub async fn xhs_creator_qrcode_create(
        &self,
        Parameters(p): Parameters<CreatorQrcodeCreateRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        let resp = handlers::creator::run_creator_qrcode_create(&p.cookies).await;
        Ok(self.qr_result(resp, "qr_url"))
    }

    #[tool(description = "轮询创作者登录状态")]
    pub async fn xhs_creator_qrcode_status(
        &self,
        Parameters(p): Parameters<CreatorQrcodeStatusRequest>,
    ) -> Result<CallToolResult, ErrorData> {
        let value = handlers::creator::run_creator_qrcode_status(&self.state, &p.qr_id, p.cookies).await;
        Ok(value_result(value))
    }

    #[tool(description = "获取创作者用户信息")]
    pub async fn xhs_creator_user_info(&self) -> Result<CallToolResult, ErrorData> {
        let value = handlers::creator::run_creator_user_info(&self.state).await;
        Ok(value_result(value))
    }

    #[tool(description = "获取创作者主页信息")]
    pub async fn xhs_creator_home_info(&self) -> Result<CallToolResult, ErrorData> {
        let value = handlers::creator::run_creator_home_info(&self.state).await;
        Ok(value_result(value))
    }
}

#[tool_handler(
    name = "xhs-rs",
    version = "0.1.0",
    instructions = "小红书 Web API 工具集（搜索、Feed、笔记、用户、通知、媒体下载、二维码登录、创作者中心）。所有工具返回 JSON 文本；登录二维码工具额外返回 PNG 图片内容。"
)]
impl rmcp::ServerHandler for XhsMcpServer {}

#[cfg(test)]
mod tests {
    use super::render_qr_png_base64;
    use base64::Engine as _;

    #[test]
    fn render_qr_png_base64_returns_png() {
        let b64 = render_qr_png_base64("https://example.com/qr").unwrap();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    }
}
