//! 用户相关 HTTP 处理器
//!
//! 处理：user/me, user/profile

use axum::{
    extract::State,
    response::IntoResponse,
    Json,
};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use std::sync::Arc;
use utoipa::ToSchema;

use crate::api;
use crate::server::AppState;
use crate::models::user::UserMeResponse;

// ============================================================================
// 处理器
// ============================================================================

/// 页面-我
///
/// 获取当前登录用户的个人信息
#[utoipa::path(
    get,
    path = "/api/user/me",
    tag = "xhs",
    summary = "页面-我",
    responses(
        (status = 200, description = "当前用户信息（未登录时返回 Not logged in）", body = UserMeResponse)
    )
)]
pub async fn user_me_handler(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    match api::user::get_current_user(&state.api).await {
        Ok(res) => Json(res).into_response(),
        Err(e) => Json(serde_json::json!({
            "code": -1,
            "success": false,
            "msg": e.to_string(),
            "data": null
        })).into_response(),
    }
}

/// 用户公开资料（按 user_id）
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[derive(JsonSchema)]
pub struct UserProfileRequest {
    /// XHS user_id，例如 `61d6b1d7000000001000fb41`
    pub user_id: String,
}

/// 通过 user_id 获取任意用户的公开资料（nickname/red_id/fans/follows/notes 等）。
/// 需要登录态。
#[utoipa::path(
    post,
    path = "/api/user/profile",
    tag = "xhs",
    summary = "用户公开资料",
    description = "按 user_id 查询任意用户的公开资料，需要主站登录态",
    request_body = UserProfileRequest,
    responses(
        (status = 200, description = "用户公开资料（原始 JSON）"),
        (status = 500, description = "请求失败")
    )
)]
pub async fn user_profile_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<UserProfileRequest>,
) -> impl IntoResponse {
    match api::user::get_user_profile(&state.api, &req.user_id).await {
        Ok(data) => Json(serde_json::json!({
            "code": 0,
            "success": true,
            "msg": "ok",
            "data": data,
        })).into_response(),
        Err(e) => Json(serde_json::json!({
            "code": -1,
            "success": false,
            "msg": e.to_string(),
            "data": null
        })).into_response(),
    }
}
