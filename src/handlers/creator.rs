//! 创作者中心认证相关的 HTTP 处理器
//!
//! 暴露创作者中心登录流程的 REST 接口。

use axum::{Json, response::IntoResponse, extract::State};
use std::collections::HashMap;
use std::sync::Arc;
use crate::server::AppState;
use crate::api::creator::{auth, models::{CreatorQrcodeCreateRequest, CreatorQrcodeStatusRequest}};
use crate::api::login::{GuestInitResponse, CreateQrCodeResponse};

/// 1. 初始化创作者访客会话
///
/// 获取创作者中心的访客 Cookie（xsecappid=ugc）
#[utoipa::path(
    post,
    path = "/api/creator/auth/guest-init",
    tag = "Creator",
    responses(
        (status = 200, description = "Guest session initialized", body = GuestInitResponse)
    )
)]
pub async fn creator_guest_init_handler() -> impl IntoResponse {
    Json(run_creator_guest_init().await).into_response()
}

/// 初始化创作者访客会话（供 MCP 等非 HTTP 调用复用）
pub async fn run_creator_guest_init() -> GuestInitResponse {
    match crate::api::login::fetch_guest_cookies().await {
        Ok(cookies) => GuestInitResponse {
            success: true,
            cookies: Some(cookies),
            error: None,
        },
        Err(e) => {
            let resp = GuestInitResponse {
                success: false,
                cookies: None,
                error: Some(e.to_string()),
            };
            resp
        },
    }
}

/// 2. 申请创作者登录二维码
///
/// 使用访客 Cookie 申请创作者登录二维码
#[utoipa::path(
    post,
    path = "/api/creator/auth/qrcode/create",
    tag = "Creator",
    request_body = CreatorQrcodeCreateRequest,
    responses(
        (status = 200, description = "QR Code created", body = CreateQrCodeResponse)
    )
)]
pub async fn creator_create_qrcode_handler(
    Json(payload): Json<CreatorQrcodeCreateRequest>
) -> impl IntoResponse {
    Json(run_creator_qrcode_create(&payload.cookies).await).into_response()
}

/// 申请创作者登录二维码（供 MCP 等非 HTTP 调用复用）
pub async fn run_creator_qrcode_create(cookies: &HashMap<String, String>) -> CreateQrCodeResponse {
    match auth::create_creator_qrcode(cookies).await {
        Ok(response) => {
            let resp = CreateQrCodeResponse {
                success: response.success,
                qr_url: response.data.as_ref().map(|d| d.url.clone()),
                qr_id: response.data.as_ref().map(|d| d.qr_id.clone()),
                code: response.data.as_ref().map(|d| d.code.clone()),
                error: response.msg,
            };
            resp
        }
        Err(e) => {
            tracing::error!("Create QR failed: {}", e);
            let resp = CreateQrCodeResponse {
                success: false,
                qr_url: None,
                qr_id: None,
                code: None,
                error: Some(e.to_string()),
            };
            resp
        }
    }
}


/// 3. 轮询创作者登录状态
///
/// 轮询创作者登录状态（Status 1 = 登录成功）
#[utoipa::path(
    post,
    path = "/api/creator/auth/qrcode/status",
    tag = "Creator",
    request_body = CreatorQrcodeStatusRequest,
    responses(
        (status = 200, description = "Status checked", body = serde_json::Value)
    )
)]
pub async fn creator_check_qrcode_status(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreatorQrcodeStatusRequest>
) -> impl IntoResponse {
    Json(run_creator_qrcode_status(&state, &payload.qr_id, payload.cookies).await).into_response()
}

/// 轮询创作者登录状态（供 MCP 等非 HTTP 调用复用）
pub async fn run_creator_qrcode_status(
    state: &AppState,
    qr_id: &str,
    cookies: HashMap<String, String>,
) -> serde_json::Value {
    match auth::check_creator_qrcode_status(qr_id, &cookies).await {
        Ok((mut json, new_cookies)) => {
            if let Some(nc) = new_cookies {
                // 把凭据持久化到 cookie-creator.json
                let user_id = json.get("data")
                    .and_then(|d| d.get("user_id"))
                    .and_then(|u| u.as_str())
                    .unwrap_or("unknown")
                    .to_string();

                let creds = crate::auth::credentials::UserCredentials::new(
                    user_id.clone(),
                    nc.clone(),
                    None,
                );

                if let Err(e) = state.creator_auth.save_credentials(&creds).await {
                    tracing::error!("Failed to save Creator credentials: {}", e);
                } else {
                    tracing::info!("Saved Creator credentials for user: {}", user_id);
                }

                if let Some(obj) = json.as_object_mut() {
                    obj.insert("new_cookies".to_string(), serde_json::to_value(nc).unwrap_or_default());
                }
            }
            json
        },
        Err(e) => serde_json::json!({
            "success": false,
            "error": e.to_string()
        }),
    }
}

// 引入创作者信息相关处理器
use crate::api::creator::{info, models::{CreatorUserInfo, CreatorHomeInfo}};

/// 4. 获取创作者用户信息
///
/// 获取创作者中心用户基础信息
#[utoipa::path(
    get,
    path = "/api/galaxy/user/info",
    tag = "Creator",
    responses(
        (status = 200, description = "User info retrieved", body = CreatorUserInfo)
    )
)]
pub async fn creator_user_info_handler(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    Json(run_creator_user_info(&state).await).into_response()
}

/// 获取创作者用户信息（供 MCP 等非 HTTP 调用复用）
pub async fn run_creator_user_info(state: &AppState) -> serde_json::Value {
    // 1. 从 creator_auth 取凭据
    let cookies_result = state.creator_auth.try_get_credentials().await;

    let cookies = match cookies_result {
        Ok(Some(creds)) => creds.cookies.clone(),
        Ok(None) => return serde_json::json!({
            "success": false,
            "error": "Not logged in (Creator). Please login first."
        }),
        Err(e) => return serde_json::json!({
            "success": false,
            "error": e.to_string()
        }),
    };

    // 2. 调 API
    match info::get_creator_user_info(&cookies).await {
        Ok(info) => serde_json::json!({
            "success": true,
            "data": info
        }),
        Err(e) => serde_json::json!({
            "success": false,
            "error": e.to_string()
        }),
    }
}

/// 5. 获取创作者主页信息
///
/// 获取创作者中心个人主页信息
#[utoipa::path(
    get,
    path = "/api/galaxy/creator/home/personal_info",
    tag = "Creator",
    responses(
        (status = 200, description = "Home info retrieved", body = CreatorHomeInfo)
    )
)]
pub async fn creator_home_info_handler(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    Json(run_creator_home_info(&state).await).into_response()
}

/// 获取创作者主页信息（供 MCP 等非 HTTP 调用复用）
pub async fn run_creator_home_info(state: &AppState) -> serde_json::Value {
    // 1. 从 creator_auth 取凭据
    let cookies_result = state.creator_auth.try_get_credentials().await;

    let cookies = match cookies_result {
        Ok(Some(creds)) => creds.cookies.clone(),
        Ok(None) => return serde_json::json!({
            "success": false,
            "error": "Not logged in (Creator). Please login first."
        }),
        Err(e) => return serde_json::json!({
            "success": false,
            "error": e.to_string()
        }),
    };

    // 2. 调 API
    match info::get_creator_home_info(&cookies).await {
        Ok(info) => serde_json::json!({
            "success": true,
            "data": info
        }),
        Err(e) => serde_json::json!({
            "success": false,
            "error": e.to_string()
        }),
    }
}
