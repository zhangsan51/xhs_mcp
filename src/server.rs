//! 服务端核心模块
//!
//! 包含 AppState、路由配置和服务器启动逻辑。
//! 所有 HTTP 处理器都委托给 `handlers` 模块。

use axum::{
    routing::{get, post},
    Router,
};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use crate::{
    api::{self, XhsApiClient},
    api::login::LoginVerification,
    auth::AuthService,
    client::XhsClient,
    handlers,
    openapi::ApiDoc,
};

// ============================================================================
// 应用状态
// ============================================================================

pub struct AppState {
    pub api: XhsApiClient,
    pub auth: Arc<AuthService>,
    pub creator_auth: Arc<AuthService>,
    /// 游客 cookies，二维码登录时使用（由 guest-init 填充）
    pub guest_cookies: Arc<RwLock<Option<std::collections::HashMap<String, String>>>>,
    /// 当前二维码信息（qr_id、code）
    pub qrcode_info: Arc<RwLock<Option<(String, String)>>>,
    /// 风控 471 触发的 App 二次验证会话
    pub login_verification: Arc<RwLock<Option<LoginVerification>>>,
}

pub async fn init_state() -> anyhow::Result<Arc<AppState>> {
    // 初始化 AuthService（使用 JSON 文件存储）
    tracing::info!("正在初始化 AuthService（JSON 文件存储）...");
    let auth = Arc::new(AuthService::new(PathBuf::from("cookie.json")).await?);

    tracing::info!("正在初始化 CreatorAuthService（cookie-creator.json）...");
    let creator_auth = Arc::new(AuthService::new(PathBuf::from("cookie-creator.json")).await?);

    let client = XhsClient::new()?;
    let api = XhsApiClient::new(client, auth.clone());

    // 为登录流程初始化共享状态
    let guest_cookies = Arc::new(RwLock::new(None));
    let qrcode_info = Arc::new(RwLock::new(None));
    let login_verification = Arc::new(RwLock::new(None));

    Ok(Arc::new(AppState {
        api,
        auth,
        creator_auth,
        guest_cookies,
        qrcode_info,
        login_verification,
    }))
}

pub async fn start_server() -> anyhow::Result<()> {
    let state = init_state().await?;

    let app = Router::new()
        // Swagger UI
        .merge(SwaggerUi::new("/docs").url("/api-docs/openapi.json", ApiDoc::openapi()))
        
        // 搜索相关路由
        .route("/api/search/trending", get(handlers::query_trending_handler))
        .route("/api/search/recommend", get(handlers::search_recommend_handler))
        .route("/api/search/notes", post(handlers::search_notes_handler))
        .route("/api/search/onebox", post(handlers::search_onebox_handler))
        .route("/api/search/filter", get(handlers::search_filter_handler))
        .route("/api/search/usersearch", post(handlers::search_user_handler))
        
        // 用户相关路由
        .route("/api/user/me", get(handlers::user_me_handler))
        .route("/api/user/profile", post(handlers::user_profile_handler))
        
        // Feed 相关路由
        .route("/api/feed/homefeed/recommend", post(handlers::homefeed_recommend_handler))
        .route("/api/feed/homefeed/{category}", post(api::feed::category::get_category_feed))
        
        // 笔记相关路由
        .route("/api/note/page", get(api::note::page::get_note_page))
        .route("/api/note/detail", post(api::note::detail::get_note_detail))
        .route("/api/note/by-share-url", post(api::note::detail::get_note_detail_by_share_url))
        
        // 通知相关路由
        .route("/api/notification/mentions", get(handlers::mentions_handler))
        .route("/api/notification/connections", get(handlers::connections_handler))
        .route("/api/notification/likes", get(handlers::likes_handler))
        
        // 媒体相关路由
        .route("/api/note/video", post(handlers::video_handler))
        .route("/api/note/images", post(handlers::images_handler))
        .route("/api/media/download", post(handlers::download_handler))
        
        // 认证相关路由
        .route("/api/auth/guest-init", post(handlers::guest_init_handler))
        .route("/api/auth/qrcode/create", post(handlers::create_qrcode_handler))
        .route("/api/auth/qrcode/status", get(handlers::poll_qrcode_status_handler))
        
        // 创作者中心相关路由
        .route("/api/creator/auth/guest-init", post(handlers::creator_guest_init_handler))
        .route("/api/creator/auth/qrcode/create", post(handlers::creator_create_qrcode_handler))
        .route("/api/creator/auth/qrcode/status", post(handlers::creator_check_qrcode_status))
        
        // 创作者信息相关路由
        .route("/api/galaxy/user/info", get(handlers::creator_user_info_handler))
        .route("/api/galaxy/creator/home/personal_info", get(handlers::creator_home_info_handler))
        
        // 中间件
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state);

    // 从配置中取端口
    let port = crate::config::api_port();
    let addr = format!("0.0.0.0:{}", port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    
    tracing::info!("服务已启动: http://127.0.0.1:{}/docs", port);
    axum::serve(listener, app).await?;

    Ok(())
}
