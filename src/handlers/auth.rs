//! 认证相关 HTTP 处理器
//!
//! 处理：guest-init、qrcode/create、qrcode/status

use axum::{
    extract::State,
    response::IntoResponse,
    Json,
};
use std::sync::Arc;

use crate::api;
use crate::server::AppState;
use crate::api::login::{GuestInitResponse, CreateQrCodeResponse, PollStatusResponse};

// ============================================================================
// 处理器
// ============================================================================

/// 初始化访客登录会话
///
/// 通过 Playwright 获取访客 Cookie，存储到内存中供后续 QR 登录使用
#[utoipa::path(
    post,
    path = "/api/auth/guest-init",
    tag = "auth",
    summary = "初始化访客会话",
    description = "获取访客 Cookie，这是 QR 登录的第一步",
    responses(
        (status = 200, description = "访客 Cookie", body = GuestInitResponse)
    )
)]
pub async fn guest_init_handler(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    Json(run_guest_init(state.as_ref()).await).into_response()
}

/// 初始化访客登录会话（供 MCP 等非 HTTP 调用复用）
pub async fn run_guest_init(state: &AppState) -> GuestInitResponse {
    tracing::info!("Guest init requested");

    match api::login::fetch_guest_cookies().await {
        Ok(cookies) => {
            // 把 cookies 存到 state 里
            {
                let mut guest = state.guest_cookies.write().await;
                *guest = Some(cookies.clone());
            }
            {
                *state.qrcode_info.write().await = None;
                *state.login_verification.write().await = None;
            }

            tracing::info!("Guest cookies obtained successfully");
            GuestInitResponse {
                success: true,
                cookies: Some(cookies),
                error: None,
            }
        }
        Err(e) => {
            tracing::error!("Failed to get guest cookies: {}", e);
            GuestInitResponse {
                success: false,
                cookies: None,
                error: Some(e.to_string()),
            }
        }
    }
}

/// 创建登录二维码
///
/// 使用访客 Cookie 调用官方 API 创建二维码
#[utoipa::path(
    post,
    path = "/api/auth/qrcode/create",
    tag = "auth",
    summary = "创建登录二维码",
    description = "需要先调用 guest-init 获取访客 Cookie",
    responses(
        (status = 200, description = "二维码信息", body = CreateQrCodeResponse)
    )
)]
pub async fn create_qrcode_handler(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    Json(run_qrcode_create(state.as_ref()).await).into_response()
}

/// 创建登录二维码（供 MCP 等非 HTTP 调用复用）
pub async fn run_qrcode_create(state: &AppState) -> CreateQrCodeResponse {
    // 取访客 cookies
    let cookies = {
        let guard = state.guest_cookies.read().await;
        guard.clone()
    };

    let cookies = match cookies {
        Some(c) => c,
        None => {
            return CreateQrCodeResponse {
                success: false,
                qr_url: None,
                qr_id: None,
                code: None,
                error: Some("请先调用 /api/auth/guest-init 获取访客 Cookie".to_string()),
            };
        }
    };

    match api::login::create_qrcode(&cookies).await {
        Ok((resp, new_cookies)) => {
            {
                let mut guest = state.guest_cookies.write().await;
                if let Some(c) = guest.as_mut() {
                    c.extend(new_cookies);
                }
            }
            if resp.success {
                if let Some(data) = resp.data {
                    // 暂存 qr_id 和 code 以便后续轮询
                    {
                        let mut info = state.qrcode_info.write().await;
                        *info = Some((data.qr_id.clone(), data.code.clone()));
                    }
                    *state.login_verification.write().await = None;

                    CreateQrCodeResponse {
                        success: true,
                        qr_url: Some(data.url),
                        qr_id: Some(data.qr_id),
                        code: Some(data.code),
                        error: None,
                    }
                } else {
                    CreateQrCodeResponse {
                        success: false,
                        qr_url: None,
                        qr_id: None,
                        code: None,
                        error: Some("QR code data missing".to_string()),
                    }
                }
            } else {
                CreateQrCodeResponse {
                    success: false,
                    qr_url: None,
                    qr_id: None,
                    code: None,
                    error: resp.msg,
                }
            }
        }
        Err(e) => {
            CreateQrCodeResponse {
                success: false,
                qr_url: None,
                qr_id: None,
                code: None,
                error: Some(e.to_string()),
            }
        }
    }
}

/// 轮询二维码登录状态
///
/// - code_status=0：等待扫码
/// - code_status=1：已扫码，等待确认
/// - code_status=2：登录成功
#[utoipa::path(
    get,
    path = "/api/auth/qrcode/status",
    tag = "auth",
    summary = "轮询二维码状态",
    description = "轮询直到 code_status=2 表示登录成功",
    responses(
        (status = 200, description = "二维码状态", body = PollStatusResponse)
    )
)]
pub async fn poll_qrcode_status_handler(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    Json(run_qrcode_status(state.as_ref()).await).into_response()
}

/// 轮询二维码登录状态（供 MCP 等非 HTTP 调用复用）
pub async fn run_qrcode_status(state: &AppState) -> PollStatusResponse {
    // 取访客 cookies
    let cookies = {
        let guard = state.guest_cookies.read().await;
        guard.clone()
    };

    let cookies = match cookies {
        Some(c) => c,
        None => {
            return PollStatusResponse {
                success: false,
                code_status: -1,
                login_info: None,
                new_cookies: None,
                error: Some("请先调用 /api/auth/guest-init".to_string()),
                verify_url: None,
                verify_nickname: None,
            };
        }
    };

    // 取 qr_id 和 code
    let qrcode_info = {
        let guard = state.qrcode_info.read().await;
        guard.clone()
    };

    let (qr_id, code) = match qrcode_info {
        Some(info) => info,
        None => {
            return PollStatusResponse {
                success: false,
                code_status: -1,
                login_info: None,
                new_cookies: None,
                error: Some("请先调用 /api/auth/qrcode/create".to_string()),
                verify_url: None,
                verify_nickname: None,
            };
        }
    };

    // 如果上一次轮询触发了 471 风控，先轮询 App 二次验证二维码状态。
    let pending_verification = state.login_verification.read().await.clone();
    if let Some(verification) = pending_verification {
        match api::login::poll_verification(&cookies, &verification).await {
            Ok(api::login::VerificationState::Waiting) => {
                return PollStatusResponse {
                    success: true,
                    code_status: 1,
                    login_info: None,
                    new_cookies: None,
                    error: None,
                    verify_url: Some(verification.url.clone()),
                    verify_nickname: verification.nickname.clone(),
                };
            }
            Ok(api::login::VerificationState::Confirmed) => {
                tracing::info!("Login secondary verification confirmed by user");
                *state.login_verification.write().await = None;
            }
            Err(e) => {
                tracing::warn!("Poll login verification failed: {}", e);
                return PollStatusResponse {
                    success: true,
                    code_status: 1,
                    login_info: None,
                    new_cookies: None,
                    error: Some(e.to_string()),
                    verify_url: Some(verification.url.clone()),
                    verify_nickname: verification.nickname.clone(),
                };
            }
        }
    }

    match api::login::check_qrcode_status(&cookies, &qr_id, &code).await {
        Ok(poll) => {
            let api::login::QrStatusPoll {
                response: resp,
                new_cookies,
                verification,
            } = poll;
            let code_status = resp.data
                .as_ref()
                .and_then(|d| d.code_status)
                .unwrap_or(-1);

            let login_info = resp.data.as_ref().and_then(|d| d.login_info.clone());

            // 保持与浏览器一致的 cookie jar：把本轮响应下发的 cookies 合并进访客会话。
            let mut merged_cookies = cookies.clone();
            if let Some(nc) = &new_cookies {
                merged_cookies.extend(nc.clone());
            }
            {
                let mut guest = state.guest_cookies.write().await;
                *guest = Some(merged_cookies.clone());
            }

            if let Some(challenge) = verification {
                match api::login::start_verification(&merged_cookies, challenge).await {
                    Ok(verification) => {
                        let url = verification.url.clone();
                        let nickname = verification.nickname.clone();
                        *state.login_verification.write().await = Some(verification);
                        return PollStatusResponse {
                            success: true,
                            code_status: 1,
                            login_info,
                            new_cookies,
                            error: None,
                            verify_url: Some(url),
                            verify_nickname: nickname,
                        };
                    }
                    Err(e) => {
                        tracing::error!("Failed to start login verification: {}", e);
                        return PollStatusResponse {
                            success: false,
                            code_status: -1,
                            login_info,
                            new_cookies,
                            error: Some(format!("触发风控二次验证，但初始化验证二维码失败: {}", e)),
                            verify_url: None,
                            verify_nickname: None,
                        };
                    }
                }
            }

            let mut error = None;
            if code_status == 2 {
                let session_issued = new_cookies
                    .as_ref()
                    .and_then(|nc| nc.get("web_session"))
                    .is_some_and(|v| !v.is_empty());
                if session_issued {
                    let user_id = login_info
                        .as_ref()
                        .and_then(|info| info.user_id.clone())
                        .unwrap_or_else(|| "unknown".to_string());
                    let creds = crate::auth::credentials::UserCredentials::new(
                        user_id.clone(),
                        merged_cookies,
                        None,
                    );
                    match state.auth.save_credentials(&creds).await {
                        Ok(_) => {
                            tracing::info!("Login successful! Credentials saved for user: {}", user_id);
                        }
                        Err(e) => {
                            tracing::error!("Failed to save credentials: {}", e);
                            error = Some(e.to_string());
                        }
                    }
                } else {
                    let msg = "QR confirmed but server issued no web_session cookie".to_string();
                    tracing::error!("{}", msg);
                    error = Some(msg);
                }
            }

            PollStatusResponse {
                success: resp.success && error.is_none(),
                code_status,
                login_info,
                new_cookies,
                error,
                verify_url: None,
                verify_nickname: None,
            }
        }
        Err(e) => {
            PollStatusResponse {
                success: false,
                code_status: -1,
                login_info: None,
                new_cookies: None,
                error: Some(e.to_string()),
                verify_url: None,
                verify_nickname: None,
            }
        }
    }
}
