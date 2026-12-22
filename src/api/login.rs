//! 登录 API - 二维码登录流程（纯 Rust 实现，不依赖 Python Agent）。
//!
//! 流程：
//! 1. 调用 `xhs_signer` 在本地生成游客 cookies（a1 / webId / gid），
//!    再调用 `/api/sns/web/v1/login/activate` 换取游客 `web_session`
//! 2. 调用官方接口创建二维码
//! 3. 轮询 `qrcode/userinfo` + `qrcode/status` 直到登录成功
//! 4. 登录成功后，将各响应 Set-Cookie 合并进本地凭证

use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use rand::Rng;
use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT, CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use xhs_signer::Xhshow;

// ============================================================================
// 常量
// ============================================================================

const API_BASE: &str = "https://edith.xiaohongshu.com";
const XHS_ORIGIN: &str = "https://www.xiaohongshu.com";
const XHS_REFERER: &str = "https://www.xiaohongshu.com/";
const XHS_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";

const LOGIN_ACTIVATE_URI: &str = "/api/sns/web/v1/login/activate";
const QRCODE_CREATE_URI: &str = "/api/sns/web/v1/login/qrcode/create";
const QRCODE_USERINFO_URI: &str = "/api/qrcode/userinfo";
const QRCODE_STATUS_URI: &str = "/api/sns/web/v1/login/qrcode/status";

// ============================================================================
// 小红书接口响应模型
// ============================================================================

#[derive(Debug, Deserialize, Serialize)]
pub struct QrCodeCreateResponse {
    pub success: bool,
    pub code: i32,
    pub msg: Option<String>,
    pub data: Option<QrCodeCreateData>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct QrCodeCreateData {
    pub url: String,
    pub qr_id: String,
    pub code: String,
}

#[derive(Debug, Deserialize, Serialize, Clone, utoipa::ToSchema)]
pub struct QrCodeStatusResponse {
    pub success: bool,
    pub code: i32,
    pub msg: Option<String>,
    pub data: Option<QrCodeStatusData>,
}

#[derive(Debug, Deserialize, Serialize, Clone, utoipa::ToSchema)]
pub struct QrCodeStatusData {
    pub code_status: Option<i32>,
    pub login_info: Option<LoginInfo>,
}

#[derive(Debug, Deserialize, Serialize, Clone, utoipa::ToSchema)]
pub struct LoginInfo {
    pub user_id: Option<String>,
    pub session: Option<String>,
}

// ============================================================================
// 对外响应模型
// ============================================================================

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct GuestInitResponse {
    pub success: bool,
    pub cookies: Option<HashMap<String, String>>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct CreateQrCodeResponse {
    pub success: bool,
    pub qr_url: Option<String>,
    pub qr_id: Option<String>,
    pub code: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PollStatusResponse {
    pub success: bool,
    pub code_status: i32,
    pub login_info: Option<LoginInfo>,
    pub new_cookies: Option<HashMap<String, String>>,
    pub error: Option<String>,
    /// 触发风控 471 时，需要用户用小红书 App 扫码确认的二次验证二维码链接
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify_nickname: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VerifyChallenge {
    pub verify_uuid: String,
    pub verify_type: String,
    pub verify_biz: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LoginVerification {
    pub verify_uuid: String,
    pub verify_type: String,
    pub verify_biz: String,
    pub rid: String,
    pub url: String,
    pub nickname: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationState {
    Waiting,
    Confirmed,
}

pub struct QrStatusPoll {
    pub response: QrCodeStatusResponse,
    pub new_cookies: Option<HashMap<String, String>>,
    pub verification: Option<VerifyChallenge>,
}

// ============================================================================
// 内部辅助
// ============================================================================

fn build_common_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static("application/json, text/plain, */*"));
    headers.insert(ORIGIN, HeaderValue::from_static(XHS_ORIGIN));
    headers.insert(REFERER, HeaderValue::from_static(XHS_REFERER));
    headers.insert(USER_AGENT, HeaderValue::from_static(XHS_USER_AGENT));
    headers.insert("accept-language", HeaderValue::from_static("zh-CN,zh;q=0.9"));
    headers.insert("priority", HeaderValue::from_static("u=1, i"));
    headers.insert(
        "sec-ch-ua",
        HeaderValue::from_static("\"Google Chrome\";v=\"143\", \"Chromium\";v=\"143\", \"Not A(Brand\";v=\"24\""),
    );
    headers.insert("sec-ch-ua-mobile", HeaderValue::from_static("?0"));
    headers.insert("sec-ch-ua-platform", HeaderValue::from_static("\"Windows\""));
    headers.insert("sec-fetch-dest", HeaderValue::from_static("empty"));
    headers.insert("sec-fetch-mode", HeaderValue::from_static("cors"));
    headers.insert("sec-fetch-site", HeaderValue::from_static("same-site"));
    headers
}

/// 通过本地 `SignatureService` 为请求生成完整签名 headers。
fn build_signed_headers(
    cookies: &HashMap<String, String>,
    method: &str,
    uri: &str,
    payload: Option<serde_json::Value>,
    json_body: bool,
) -> Result<HeaderMap> {
    let svc = crate::signature::SignatureService::new();
    let sig = svc.sign(method, uri, cookies.clone(), payload)?;

    let mut headers = build_common_headers();
    if json_body {
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json;charset=UTF-8"));
    }
    headers.insert("x-s", HeaderValue::from_str(&sig.x_s)?);
    headers.insert("x-t", HeaderValue::from_str(&sig.x_t)?);
    headers.insert("x-s-common", HeaderValue::from_str(&sig.x_s_common)?);
    headers.insert("x-b3-traceid", HeaderValue::from_str(&sig.x_b3_traceid)?);
    headers.insert("x-xray-traceid", HeaderValue::from_str(&sig.x_xray_traceid)?);
    headers.insert("cookie", HeaderValue::from_str(&cookies_to_string(cookies))?);
    Ok(headers)
}

fn cookies_to_string(cookies: &HashMap<String, String>) -> String {
    cookies
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("; ")
}

/// 解析响应中的 `Set-Cookie`，提取 name=value。
fn extract_set_cookies(headers: &HeaderMap) -> HashMap<String, String> {
    let mut cookies = HashMap::new();
    for value in headers.get_all("set-cookie").iter() {
        let Ok(v) = value.to_str() else { continue };
        let Some(main) = v.split(';').next() else { continue };
        let Some((k, val)) = main.split_once('=') else { continue };
        let k = k.trim();
        if !k.is_empty() {
            cookies.insert(k.to_string(), val.trim().to_string());
        }
    }
    cookies
}

fn parse_json(text: &str) -> Result<serde_json::Value> {
    serde_json::from_str(text).map_err(|e| anyhow!("Parse error: {} - Body: {}", e, text))
}

fn random_public_key_base64() -> String {
    let mut secret = [0u8; 32];
    rand::thread_rng().fill(&mut secret);
    let public = curve25519_dalek::montgomery::MontgomeryPoint::mul_base_clamped(secret);
    BASE64.encode(public.0)
}

/// 解析 `/api/qrcode/userinfo` 响应。
struct UserInfoPoll {
    success: bool,
    code_status: Option<i32>,
    user_id: Option<String>,
    new_cookies: HashMap<String, String>,
}

fn parse_userinfo_json(value: &serde_json::Value) -> (Option<i32>, Option<String>) {
    let mut data = value.get("data").unwrap_or(value);
    // 兼容 data.data 包裹的响应。
    if data.get("codeStatus").is_none()
        && data.get("code_status").is_none()
        && data.get("data").is_some()
    {
        data = &data["data"];
    }
    let code_status = data
        .get("codeStatus")
        .or_else(|| data.get("code_status"))
        .and_then(|v| v.as_i64())
        .map(|v| v as i32);
    let user_id = data
        .get("userId")
        .or_else(|| data.get("user_id"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    (code_status, user_id)
}

// ============================================================================
// 核心函数
// ============================================================================

/// 生成游客 cookies，并调用官方 `login/activate` 换取游客 `web_session`。
pub async fn fetch_guest_cookies() -> Result<HashMap<String, String>> {
    let a1 = Xhshow::generate_a1();
    let web_id = Xhshow::generate_web_id(&a1);
    let gid: String = {
        let mut rng = rand::thread_rng();
        (0..24)
            .map(|_| {
                let idx = rng.gen_range(0..36);
                b"0123456789abcdefghijklmnopqrstuvwxyz"[idx] as char
            })
            .collect()
    };

    let mut cookies = HashMap::from([
        ("a1".to_string(), a1),
        ("webId".to_string(), web_id),
        ("gid".to_string(), gid),
    ]);
    let payload = serde_json::json!({
        "client_public_key_base64": random_public_key_base64(),
    });
    let headers = build_signed_headers(
        &cookies,
        "POST",
        LOGIN_ACTIVATE_URI,
        Some(payload.clone()),
        true,
    )?;
    let client = reqwest::Client::builder().default_headers(headers).build()?;
    let response = client
        .post(format!("{}{}", API_BASE, LOGIN_ACTIVATE_URI))
        .json(&payload)
        .send()
        .await?;
    let status = response.status();
    let new_cookies = extract_set_cookies(response.headers());
    cookies.extend(new_cookies);
    let text = response.text().await?;
    tracing::debug!("Activate response [{}]: {}", status, text);

    if status.as_u16() == 406 {
        return Err(anyhow!("Signature rejected (406) during guest activate"));
    }
    if !status.is_success() {
        return Err(anyhow!("Guest activate failed ({}): {}", status, text));
    }
    let value = parse_json(&text)?;
    if value.get("success").and_then(|v| v.as_bool()) != Some(true) {
        return Err(anyhow!("Guest activate unsuccessful: {}", text));
    }
    if let Some(session) = value.pointer("/data/session").and_then(|v| v.as_str()) {
        cookies
            .entry("web_session".to_string())
            .or_insert_with(|| session.to_string());
    }
    if !cookies.get("web_session").is_some_and(|v| !v.is_empty()) {
        return Err(anyhow!("Guest activate returned no web_session: {}", text));
    }

    Ok(cookies)
}

pub async fn create_qrcode(
    cookies: &HashMap<String, String>,
) -> Result<(QrCodeCreateResponse, HashMap<String, String>)> {
    let payload = serde_json::json!({"qr_type": 1});
    let headers = build_signed_headers(
        cookies,
        "POST",
        QRCODE_CREATE_URI,
        Some(payload.clone()),
        true,
    )?;
    let client = reqwest::Client::builder().default_headers(headers).build()?;

    tracing::info!("Creating QR code...");
    let response = client
        .post(format!("{}{}", API_BASE, QRCODE_CREATE_URI))
        .json(&payload)
        .send()
        .await?;
    let status = response.status();
    let new_cookies = extract_set_cookies(response.headers());
    let text = response.text().await?;
    tracing::debug!("QR Create Response [{}]: {}", status, text);

    if status.as_u16() == 406 {
        return Err(anyhow!("Signature rejected (406): cookies may be invalid"));
    }
    let parsed = serde_json::from_str(&text)
        .map_err(|e| anyhow!("Parse error: {} - Body: {}", e, text))?;
    Ok((parsed, new_cookies))
}

async fn poll_userinfo(
    cookies: &HashMap<String, String>,
    qr_id: &str,
    code: &str,
) -> Result<UserInfoPoll> {
    let payload = serde_json::json!({"qrId": qr_id, "code": code});
    let headers = build_signed_headers(
        cookies,
        "POST",
        QRCODE_USERINFO_URI,
        Some(payload.clone()),
        true,
    )?;
    let client = reqwest::Client::builder().default_headers(headers).build()?;
    let response = client
        .post(format!("{}{}", API_BASE, QRCODE_USERINFO_URI))
        .json(&payload)
        .send()
        .await?;
    let status = response.status();
    let new_cookies = extract_set_cookies(response.headers());
    let text = response.text().await?;
    tracing::debug!("QR userinfo [{}]: {}", status, text);

    if status.as_u16() == 406 {
        return Err(anyhow!("Signature rejected (406) during qrcode/userinfo"));
    }
    if !status.is_success() {
        return Err(anyhow!("qrcode/userinfo failed ({}): {}", status, text));
    }
    let value = parse_json(&text)?;
    let success = value.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
    if !success {
        return Err(anyhow!("qrcode/userinfo unsuccessful: {}", text));
    }
    let (code_status, user_id) = parse_userinfo_json(&value);
    Ok(UserInfoPoll {
        success,
        code_status,
        user_id,
        new_cookies,
    })
}

struct LegacyStatusPoll {
    response: Option<QrCodeStatusResponse>,
    new_cookies: HashMap<String, String>,
    verification: Option<VerifyChallenge>,
}

async fn poll_legacy_status(
    cookies: &HashMap<String, String>,
    qr_id: &str,
    code: &str,
    client_public_key_base64: &str,
) -> Result<LegacyStatusPoll> {
    let uri = format!(
        "{}?qr_id={}&code={}&client_public_key_base64={}",
        QRCODE_STATUS_URI,
        urlencoding::encode(qr_id),
        urlencoding::encode(code),
        urlencoding::encode(client_public_key_base64)
    );
    let mut headers = build_signed_headers(cookies, "GET", &uri, None, false)?;
    headers.insert(
        "x-pc-login-params",
        HeaderValue::from_static("platform=Windows&browser=Chrome&type=0"),
    );
    headers.insert("x-login-mode", HeaderValue::from_static(""));
    let client = reqwest::Client::builder().default_headers(headers).build()?;
    let response = client
        .get(format!("{}{}", API_BASE, uri))
        .send()
        .await?;
    let status = response.status();
    let new_cookies = extract_set_cookies(response.headers());
    let verify_type = response
        .headers()
        .get("verifytype")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let verify_uuid = response
        .headers()
        .get("verifyuuid")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let text = response.text().await?;
    tracing::debug!("QR legacy status [{}]: {}", status, text);

    if !status.is_success() {
        let verification = match (verify_type, verify_uuid) {
            (Some(verify_type), Some(verify_uuid))
                if status.as_u16() == 461 || status.as_u16() == 471 =>
            {
                Some(VerifyChallenge {
                    verify_uuid,
                    verify_type,
                    verify_biz: status.as_u16().to_string(),
                })
            }
            _ => None,
        };
        tracing::warn!(
            "Legacy qrcode status HTTP {}: {} (verify={:?})",
            status,
            text,
            verification
        );
        return Ok(LegacyStatusPoll {
            response: None,
            new_cookies,
            verification,
        });
    }
    let parsed: QrCodeStatusResponse = serde_json::from_str(&text)
        .map_err(|e| anyhow!("Parse legacy status error: {} - Body: {}", e, text))?;
    Ok(LegacyStatusPoll {
        response: Some(parsed),
        new_cookies,
        verification: None,
    })
}

fn normalize_verify_uuid(uuid: &str) -> String {
    for prefix in ["sg__", "ae__", "gcp__"] {
        if let Some(rest) = uuid.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    uuid.to_string()
}

fn verification_payload(verification: &LoginVerification, include_rid: bool) -> serde_json::Value {
    let mut value = serde_json::json!({
        "verifyType": verification.verify_type,
        "verifyUuid": verification.verify_uuid,
        "verifyBiz": verification.verify_biz,
        "sourceSite": "xhs-pc-web",
    });
    if include_rid {
        value["rid"] = serde_json::Value::String(verification.rid.clone());
    }
    value
}

fn verification_url(challenge: &VerifyChallenge, rid: &str, web_id: &str) -> String {
    let uuid = normalize_verify_uuid(&challenge.verify_uuid);
    format!(
        "https://www.xiaohongshu.com/web-login/qrcode-transfer?rid={}&verifyUuid={}&verifyBiz={}&verifyType={}&webid={}",
        urlencoding::encode(rid),
        urlencoding::encode(&uuid),
        urlencoding::encode(&challenge.verify_biz),
        urlencoding::encode(&challenge.verify_type),
        urlencoding::encode(web_id),
    )
}

async fn redcaptcha_post(
    cookies: &HashMap<String, String>,
    uri: &str,
    payload: &serde_json::Value,
) -> Result<serde_json::Value> {
    let headers = build_signed_headers(cookies, "POST", uri, Some(payload.clone()), true)?;
    let client = reqwest::Client::builder().default_headers(headers).build()?;
    let response = client
        .post(format!("{}{}", API_BASE, uri))
        .json(payload)
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    tracing::debug!("redcaptcha {} [{}]: {}", uri, status, text);
    if !status.is_success() {
        return Err(anyhow!("redcaptcha {} failed ({}): {}", uri, status, text));
    }
    let value = parse_json(&text)?;
    if value.get("code").and_then(|v| v.as_i64()) != Some(0) {
        return Err(anyhow!(
            "redcaptcha {} error: {}",
            uri,
            value
                .get("msg")
                .and_then(|v| v.as_str())
                .unwrap_or(&text)
        ));
    }
    Ok(value)
}

/// 471 风控：初始化 App 扫码二次验证（verifyType=124）。
pub async fn start_verification(
    cookies: &HashMap<String, String>,
    challenge: VerifyChallenge,
) -> Result<LoginVerification> {
    let normalized_uuid = normalize_verify_uuid(&challenge.verify_uuid);
    let payload = serde_json::json!({
        "verifyType": challenge.verify_type,
        "verifyUuid": normalized_uuid,
        "verifyBiz": challenge.verify_biz,
        "sourceSite": "xhs-pc-web",
    });
    let response = redcaptcha_post(
        cookies,
        "/api/redcaptcha/v2/qr/init",
        &payload,
    )
    .await?;
    let data = response.get("data").cloned().unwrap_or_default();
    let rid = data
        .get("rid")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("redcaptcha qr/init did not return rid"))?;
    let nickname = data
        .get("nickName")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let web_id = cookies.get("webId").map(String::as_str).unwrap_or("");
    let url = verification_url(&challenge, &rid, web_id);
    Ok(LoginVerification {
        verify_uuid: normalized_uuid,
        verify_type: challenge.verify_type,
        verify_biz: challenge.verify_biz,
        rid,
        url,
        nickname,
    })
}

/// 轮询二次验证二维码状态：`status == 4` 表示手机已确认。
pub async fn poll_verification(
    cookies: &HashMap<String, String>,
    verification: &LoginVerification,
) -> Result<VerificationState> {
    let payload = verification_payload(verification, true);
    let response = redcaptcha_post(
        cookies,
        "/api/redcaptcha/v2/qr/status/query",
        &payload,
    )
    .await?;
    let status = response
        .pointer("/data/status")
        .map(|v| {
            v.as_i64()
                .map(|n| n.to_string())
                .or_else(|| v.as_str().map(str::to_string))
                .unwrap_or_default()
        })
        .unwrap_or_default();
    if status == "4" {
        Ok(VerificationState::Confirmed)
    } else {
        Ok(VerificationState::Waiting)
    }
}

pub async fn check_qrcode_status(
    cookies: &HashMap<String, String>,
    qr_id: &str,
    code: &str,
) -> Result<QrStatusPoll> {
    let user_info = poll_userinfo(cookies, qr_id, code).await?;

    let mut new_cookies = user_info.new_cookies.clone();
    let mut response = QrCodeStatusResponse {
        success: user_info.success,
        code: 0,
        msg: Some("成功".to_string()),
        data: None,
    };
    let user_status = user_info.code_status;
    let mut effective_status = user_status.unwrap_or(-1);
    let mut verification = None;

    // 与网页版一致：仅当 userinfo 确认登录（codeStatus = 2）时才请求旧 status 接口。
    if user_status == Some(2) {
        let mut session_cookies = cookies.clone();
        session_cookies.extend(user_info.new_cookies.clone());
        let client_public_key_base64 = random_public_key_base64();
        let legacy = poll_legacy_status(
            &session_cookies,
            qr_id,
            code,
            &client_public_key_base64,
        )
        .await?;
        new_cookies.extend(legacy.new_cookies);
        verification = legacy.verification;
        if let Some(legacy_response) = legacy.response {
            effective_status = legacy_response
                .data
                .as_ref()
                .and_then(|d| d.code_status)
                .unwrap_or(effective_status);
            response = legacy_response;
        } else if verification.is_some() {
            // 风控 471：登录确认已完成，但还需要 App 二次扫码验证。
            effective_status = 1;
        }
    }

    let data = response
        .data
        .get_or_insert_with(|| QrCodeStatusData {
            code_status: None,
            login_info: None,
        });
    data.code_status = Some(effective_status);
    if data.login_info.is_none() && user_info.user_id.is_some() {
        data.login_info = Some(LoginInfo {
            user_id: user_info.user_id.clone(),
            session: None,
        });
    }
    if effective_status == 2 {
        if let Some(session) = data.login_info.as_ref().and_then(|i| i.session.clone()) {
            new_cookies.insert("web_session".to_string(), session);
        }
    }

    let cookies_to_return = if new_cookies.is_empty() {
        None
    } else {
        Some(new_cookies)
    };
    Ok(QrStatusPoll {
        response,
        new_cookies: cookies_to_return,
        verification,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_multiple_set_cookie_headers() {
        let mut headers = HeaderMap::new();
        headers.append(
            "set-cookie",
            HeaderValue::from_static("web_session=abc123; Path=/; Domain=xiaohongshu.com; HttpOnly"),
        );
        headers.append("set-cookie", HeaderValue::from_static("acw_tc=xyz; path=/; HttpOnly"));
        let cookies = extract_set_cookies(&headers);
        assert_eq!(cookies.get("web_session").map(String::as_str), Some("abc123"));
        assert_eq!(cookies.get("acw_tc").map(String::as_str), Some("xyz"));
    }

    #[test]
    fn parses_userinfo_camel_and_legacy_shapes() {
        let camel = serde_json::json!({
            "success": true,
            "data": {
                "codeStatus": 2,
                "userId": "u1"
            }
        });
        let (status, uid) = parse_userinfo_json(&camel);
        assert_eq!(status, Some(2));
        assert_eq!(uid.as_deref(), Some("u1"));

        let wrapped = serde_json::json!({
            "success": true,
            "data": { "data": { "code_status": 1, "user_id": "u2" } }
        });
        let (status, uid) = parse_userinfo_json(&wrapped);
        assert_eq!(status, Some(1));
        assert_eq!(uid.as_deref(), Some("u2"));
    }

    #[test]
    fn builds_and_normalizes_verification_url() {
        let challenge = VerifyChallenge {
            verify_uuid: "sg__781ee36d-a4a3-48a8-9177-2b474d8726f2".to_string(),
            verify_type: "124".to_string(),
            verify_biz: "471".to_string(),
        };
        let url = verification_url(&challenge, "rid123", "webid456");
        assert_eq!(
            url,
            "https://www.xiaohongshu.com/web-login/qrcode-transfer?rid=rid123&verifyUuid=781ee36d-a4a3-48a8-9177-2b474d8726f2&verifyBiz=471&verifyType=124&webid=webid456"
        );
    }
}
