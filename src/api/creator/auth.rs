//! 创作者中心认证 API —— 纯 Rust 实现。

use anyhow::{anyhow, Result};
use reqwest::header::{HeaderValue, CONTENT_TYPE};
use serde::Deserialize;
use std::collections::HashMap;

use crate::api::creator::utils::{sign_request, build_creator_headers, cookies_to_string};
use crate::api::login::QrCodeCreateResponse;

const QRCODE_CREATE_URL: &str = "https://customer.xiaohongshu.com/api/cas/customer/web/qr-code";

pub async fn create_creator_qrcode(cookies: &HashMap<String, String>) -> Result<QrCodeCreateResponse> {
    let uri = "/api/cas/customer/web/qr-code";
    let payload = serde_json::json!({"service": "https://creator.xiaohongshu.com"});

    let (x_s, x_t, x_s_common) = sign_request(cookies, "POST", uri, Some(payload.clone()))?;

    let mut headers = build_creator_headers();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json;charset=UTF-8"));
    headers.insert("x-s", HeaderValue::from_str(&x_s)?);
    headers.insert("x-t", HeaderValue::from_str(&x_t)?);
    headers.insert("x-s-common", HeaderValue::from_str(&x_s_common)?);
    headers.insert("cookie", HeaderValue::from_str(&cookies_to_string(cookies))?);

    let client = reqwest::Client::builder().default_headers(headers).build()?;

    tracing::info!("Creating Creator QR code...");

    let response = client.post(QRCODE_CREATE_URL).json(&payload).send().await?;
    let status = response.status();
    let text = response.text().await?;

    if status.as_u16() >= 400 {
        return Err(anyhow!("API Error ({}): {}", status, text));
    }

    #[derive(Debug, Deserialize)]
    struct RawCreatorQrResponse {
        success: bool,
        code: i32,
        msg: Option<String>,
        data: Option<RawCreatorQrData>,
    }
    #[derive(Debug, Deserialize)]
    struct RawCreatorQrData {
        url: String,
        id: String,
    }

    let raw: RawCreatorQrResponse = serde_json::from_str(&text)
        .map_err(|e| anyhow!("Parse error: {} - Body: {}", e, text))?;

    let data = raw.data.map(|d| crate::api::login::QrCodeCreateData {
        url: d.url,
        qr_id: d.id,
        code: String::new(),
    });

    Ok(QrCodeCreateResponse { success: raw.success, code: raw.code, msg: raw.msg, data })
}

pub async fn check_creator_qrcode_status(
    qr_id: &str,
    cookies: &HashMap<String, String>,
) -> Result<(serde_json::Value, Option<HashMap<String, String>>)> {
    let uri = "/api/cas/customer/web/qr-code";

    let service = "https://creator.xiaohongshu.com";
    let query = format!("service={}&qr_code_id={}&source=", urlencoding::encode(service), qr_id);
    let full_uri = format!("{}?{}", uri, query);

    let (x_s, x_t, x_s_common) = sign_request(cookies, "GET", &full_uri, None)?;

    let mut headers = build_creator_headers();
    headers.insert("x-s", HeaderValue::from_str(&x_s)?);
    headers.insert("x-t", HeaderValue::from_str(&x_t)?);
    headers.insert("x-s-common", HeaderValue::from_str(&x_s_common)?);
    headers.insert("cookie", HeaderValue::from_str(&cookies_to_string(cookies))?);

    let client = reqwest::Client::builder().default_headers(headers).build()?;
    let url = format!("{}?{}", QRCODE_CREATE_URL, query);
    tracing::debug!("Polling Creator QR: {}", url);

    let response = client.get(&url).send().await?;

    let mut new_cookies: HashMap<String, String> = HashMap::new();
    for value in response.headers().get_all("set-cookie").iter() {
        if let Ok(v) = value.to_str() {
            if let Some(main) = v.split(';').next() {
                let mut parts = main.splitn(2, '=');
                if let (Some(k), Some(val)) = (parts.next(), parts.next()) {
                    new_cookies.insert(k.trim().to_string(), val.trim().to_string());
                }
            }
        }
    }

    let status = response.status();
    let text = response.text().await?;

    if status.as_u16() >= 400 {
        return Err(anyhow!("API Error ({}): {}", status, text));
    }

    let json: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| anyhow!("Parse error: {} - Body: {}", e, text))?;

    let cookies_to_return = if new_cookies.is_empty() { None } else { Some(new_cookies) };
    Ok((json, cookies_to_return))
}
