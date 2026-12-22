//! 公共 API 请求模块
//!
//! 所有 XHS API 接口共享相同的认证层结构（Cookie + Headers + Signature）。
//! 此模块抽离了"读取签名 → 构建 Headers → 发送请求"的公共逻辑，
//! 使得每个具体接口只需关注 URL 和 Payload 的构造。

use crate::auth::AuthService;
use crate::client::XhsClient;
use crate::signature::{SignatureService, Signature, parse_cookie_string};
use anyhow::{Result, anyhow};
use std::sync::Arc;

const ORIGIN: &str = "https://www.xiaohongshu.com";
const REFERER: &str = "https://www.xiaohongshu.com/";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";

/// XHS API 公共客户端
///
/// 封装了所有 API 请求的公共逻辑：
/// - 从 AuthService 获取 Cookie
/// - 通过 `xhs_signer` crate 同步生成签名
/// - 构建标准浏览器 Headers
pub struct XhsApiClient {
    http_client: XhsClient,
    auth: Arc<AuthService>,
    signature_service: SignatureService,
}

impl XhsApiClient {
    /// 创建新的 API 客户端
    pub fn new(http_client: XhsClient, auth: Arc<AuthService>) -> Self {
        Self {
            http_client,
            auth,
            signature_service: SignatureService::new(),
        }
    }

    /// 获取认证服务引用
    pub fn auth(&self) -> &Arc<AuthService> {
        &self.auth
    }

    /// 执行 GET 请求（纯算法签名）
    ///
    /// # Arguments
    /// * `uri` - API 路径（如 "/api/sns/web/v1/user/selfinfo"）
    pub async fn get_algo(&self, uri: &str) -> Result<String> {
        let credentials = self.auth.try_get_credentials().await?
            .ok_or_else(|| anyhow!("Not logged in. Please call /api/auth/login-session first."))?;

        let cookie_str = credentials.cookie_string();
        let url = format!("https://edith.xiaohongshu.com{}", uri);

        match self.get_algo_signature("GET", uri, &cookie_str, None) {
            Ok(signature) => {
                tracing::info!("[XhsApiClient] GET {} using ALGO signature", uri);
                let response = self.build_get_request_algo(&url, &signature, &cookie_str)
                    .send()
                    .await?;
                self.handle_response(response, uri).await
            }
            Err(algo_err) => {
                tracing::warn!("[XhsApiClient] Algo failed for {}: {}", uri, algo_err);
                Err(algo_err)
            }
        }
    }

    /// 执行带动态查询参数的 GET 请求（纯算法签名）
    ///
    /// 用于需要动态构造查询参数的接口（如 notification）
    pub async fn get_with_query(&self, uri: &str) -> Result<String> {
        let credentials = self.auth.try_get_credentials().await?
            .ok_or_else(|| anyhow!("Not logged in. Please call /api/auth/login-session first."))?;

        let cookie_str = credentials.cookie_string();

        let (path, params) = parse_uri_with_params(uri);
        let base_url = format!("https://edith.xiaohongshu.com{}", path);

        match self.get_algo_signature("GET", uri, &cookie_str, None) {
            Ok(signature) => {
                tracing::info!("[XhsApiClient] GET {} using ALGO (path: {}, params: {:?})", uri, path, params);
                let response = self.build_get_request_algo(&base_url, &signature, &cookie_str)
                    .query(&params)
                    .send()
                    .await?;
                self.handle_response(response, uri).await
            }
            Err(algo_err) => {
                tracing::warn!("[XhsApiClient] Algo failed for {}: {}", uri, algo_err);
                Err(algo_err)
            }
        }
    }

    /// 执行带自定义 URL 的 GET 请求（纯算法签名）
    ///
    /// 用于需要动态构造 URL 参数的接口（如 note_page）
    pub async fn get_with_url(&self, endpoint_key: &str, url: &str) -> Result<String> {
        let credentials = self.auth.try_get_credentials().await?
            .ok_or_else(|| anyhow!("Not logged in. Please call /api/auth/login-session first."))?;

        let cookie_str = credentials.cookie_string();

        if let Some(idx) = url.find("edith.xiaohongshu.com") {
            let uri_start = url[idx..].find('/').map(|i| idx + i).unwrap_or(url.len());
            let uri = &url[uri_start..];

            match self.get_algo_signature("GET", uri, &cookie_str, None) {
                Ok(signature) => {
                    tracing::info!("[XhsApiClient] GET {} using ALGO (url: {})", endpoint_key, url);
                    let response = self.build_get_request_algo(url, &signature, &cookie_str)
                        .send()
                        .await?;
                    return self.handle_response(response, endpoint_key).await;
                }
                Err(algo_err) => {
                    tracing::warn!("[XhsApiClient] Algo failed for {}: {}", endpoint_key, algo_err);
                    return Err(algo_err);
                }
            }
        }

        Err(anyhow!("Invalid URL (expected edith.xiaohongshu.com host): {}", url))
    }

    /// 执行 POST 请求（使用用户提供的 payload）
    ///
    /// 用于 homefeed 等需要用户控制分页参数的接口
    ///
    /// # Arguments
    /// * `endpoint_key` - 签名存储的 key（如 "home_feed_fashion"）
    /// * `payload` - 用户提供的完整请求体
    pub async fn post_with_payload(&self, endpoint_key: &str, payload: serde_json::Value) -> Result<String> {
        let credentials = self.auth.try_get_credentials().await?
            .ok_or_else(|| anyhow!("Not logged in. Please call /api/auth/login-session first."))?;

        let cookie_str = credentials.cookie_string();

        // Home feed endpoints are the only ones routed through this method.
        let url = "https://edith.xiaohongshu.com/api/sns/web/v1/homefeed".to_string();
        let body = serde_json::to_string(&payload)?;

        tracing::info!("[XhsApiClient] POST {} body: {}", endpoint_key, body);

        match self.get_algo_signature_with_xrap("POST", "/api/sns/web/v1/homefeed", &cookie_str, Some(payload), true) {
            Ok(signature) => {
                tracing::info!("[XhsApiClient] POST {} with custom payload using ALGO", endpoint_key);
                let response = self.build_post_request_algo(&url, &signature, &cookie_str, body)
                    .send()
                    .await?;
                return self.handle_response(response, endpoint_key).await;
            }
            Err(algo_err) => {
                tracing::warn!("[XhsApiClient] Algo failed for {}: {}", endpoint_key, algo_err);
                return Err(algo_err);
            }
        }
    }

    /// 执行 POST 请求（纯算法签名）
    ///
    /// # Arguments
    /// * `uri` - API 路径（如 "/api/sns/web/v1/homefeed"）
    /// * `payload` - JSON 请求体
    pub async fn post_algo(&self, uri: &str, payload: serde_json::Value) -> Result<String> {
        self.post_algo_host("https://edith.xiaohongshu.com", uri, payload).await
    }

    /// 执行指定域名的 POST 请求（纯算法签名）
    pub async fn post_algo_host(
        &self,
        host: &str,
        uri: &str,
        payload: serde_json::Value,
    ) -> Result<String> {
        let credentials = self.auth.try_get_credentials().await?
            .ok_or_else(|| anyhow!("Not logged in. Please call /api/auth/login-session first."))?;

        let cookie_str = credentials.cookie_string();
        let url = format!("{}{}", host, uri);
        let body = serde_json::to_string(&payload)?;

        tracing::info!("[XhsApiClient] POST {} payload: {}", uri, body);

        match self.get_algo_signature_with_xrap("POST", uri, &cookie_str, Some(payload), true) {
            Ok(signature) => {
                tracing::info!("[XhsApiClient] POST {} using ALGO signature", uri);
                let response = self.build_post_request_algo(&url, &signature, &cookie_str, body)
                    .send()
                    .await?;
                self.handle_response(response, uri).await
            }
            Err(algo_err) => {
                tracing::warn!("[XhsApiClient] Algo failed for {}: {}", uri, algo_err);
                Err(algo_err)
            }
        }
    }

    // ==================== 私有辅助方法 ====================

    /// 获取纯算法签名 (synchronous — calls `xhs_signer::Xhshow` directly).
    fn get_algo_signature(
        &self,
        method: &str,
        uri: &str,
        cookie_str: &str,
        payload: Option<serde_json::Value>,
    ) -> Result<Signature> {
        self.get_algo_signature_with_xrap(method, uri, cookie_str, payload, false)
    }

    /// Same as `get_algo_signature`, but emits `x-rap-param` header for
    /// endpoints that need it (feed / search / publish).
    fn get_algo_signature_with_xrap(
        &self,
        method: &str,
        uri: &str,
        cookie_str: &str,
        payload: Option<serde_json::Value>,
        x_rap: bool,
    ) -> Result<Signature> {
        let cookies = parse_cookie_string(cookie_str);
        self.signature_service
            .sign_with_xrap(method, uri, cookies, payload, x_rap)
    }

    /// 构建 GET 请求（使用纯算法签名）
    fn build_get_request_algo(&self, url: &str, signature: &Signature, cookie: &str) -> reqwest::RequestBuilder {
        let mut rb = self.http_client.get_client()
            .get(url)
            .header("accept", "application/json, text/plain, */*")
            .header("accept-language", "zh-CN,zh;q=0.9")
            .header("cache-control", "no-cache")
            .header("pragma", "no-cache")
            .header("priority", "u=1, i")
            .header("sec-ch-ua", r#""Google Chrome";v="143", "Chromium";v="143", "Not A(Brand";v="24""#)
            .header("sec-ch-ua-mobile", "?0")
            .header("sec-ch-ua-platform", r#""Windows""#)
            .header("sec-fetch-dest", "empty")
            .header("sec-fetch-mode", "cors")
            .header("sec-fetch-site", "same-site")
            .header("user-agent", USER_AGENT)
            .header("origin", ORIGIN)
            .header("referer", REFERER)
            .header("x-s", &signature.x_s)
            .header("x-t", &signature.x_t)
            .header("x-s-common", &signature.x_s_common)
            .header("x-b3-traceid", &signature.x_b3_traceid)
            .header("x-xray-traceid", &signature.x_xray_traceid)
            .header("cookie", cookie);
        if !signature.x_rap_param.is_empty() {
            rb = rb.header("x-rap-param", &signature.x_rap_param);
        }
        rb
    }

    /// 构建 POST 请求（使用纯算法签名）
    fn build_post_request_algo(&self, url: &str, signature: &Signature, cookie: &str, body: String) -> reqwest::RequestBuilder {
        let mut rb = self.http_client.get_client()
            .post(url)
            .header("accept", "application/json, text/plain, */*")
            .header("accept-language", "zh-CN,zh;q=0.9")
            .header("cache-control", "no-cache")
            .header("content-type", "application/json;charset=UTF-8")
            .header("pragma", "no-cache")
            .header("priority", "u=1, i")
            .header("sec-ch-ua", r#""Google Chrome";v="143", "Chromium";v="143", "Not A(Brand";v="24""#)
            .header("sec-ch-ua-mobile", "?0")
            .header("sec-ch-ua-platform", r#""Windows""#)
            .header("sec-fetch-dest", "empty")
            .header("sec-fetch-mode", "cors")
            .header("sec-fetch-site", "same-site")
            .header("user-agent", USER_AGENT)
            .header("origin", ORIGIN)
            .header("referer", REFERER)
            .header("x-s", &signature.x_s)
            .header("x-t", &signature.x_t)
            .header("x-s-common", &signature.x_s_common)
            .header("x-b3-traceid", &signature.x_b3_traceid)
            .header("x-xray-traceid", &signature.x_xray_traceid)
            .header("cookie", cookie);
        if !signature.x_rap_param.is_empty() {
            rb = rb.header("x-rap-param", &signature.x_rap_param);
        }
        rb.body(body)
    }

    /// 处理响应（日志 + 错误状态码处理）
    async fn handle_response(&self, response: reqwest::Response, endpoint_key: &str) -> Result<String> {
        let status = response.status();
        let text = response.text().await?;

        tracing::info!("[XhsApiClient] {} Response [{}]: {} chars", endpoint_key, status, text.len());

        match status.as_u16() {
             406 => {
                tracing::warn!(
                    "[XhsApiClient] {} received 406 - signature may be invalid (cookies are still valid)",
                    endpoint_key
                );
                return Err(anyhow!(
                    "XHS API 拒绝 (406): signature invalid. Response: {}",
                    text
                ));
            }
            461 => {
                tracing::warn!(
                    "[XhsApiClient] {} received 461 - XHS rate limit or risk control triggered",
                    endpoint_key
                );
                return Err(anyhow!(
                    "XHS 风控触发 (461): 请稍后重试或更换关键词。Response: {}",
                    text
                ));
            }
            status_code if status_code >= 400 => {
                tracing::warn!(
                    "[XhsApiClient] {} received {} - request failed",
                    endpoint_key, status_code
                );
                return Err(anyhow!(
                    "XHS API 错误 ({}): {}",
                    status_code, text
                ));
            }
            _ => {}
        }

        Ok(text)
    }
}

/// 解析 URI，分离 path 和 query params
/// 保留空值参数（如 `cursor=`），确保实际请求 URL 与参与签名的 URI 一致
fn parse_uri_with_params(uri: &str) -> (&str, Vec<(&str, &str)>) {
    if let Some(idx) = uri.find('?') {
        let path = &uri[..idx];
        let query = &uri[idx + 1..];
        let params: Vec<(&str, &str)> = query
            .split('&')
            .filter(|s| !s.is_empty())
            .filter_map(|kv| {
                let mut parts = kv.splitn(2, '=');
                match (parts.next(), parts.next()) {
                    (Some(k), Some(v)) => Some((k, v)),
                    (Some(k), None) => Some((k, "")),
                    _ => None,
                }
            })
            .collect();
        (path, params)
    } else {
        (uri, vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::parse_uri_with_params;

    #[test]
    fn preserves_empty_query_params() {
        let (path, params) =
            parse_uri_with_params("/api/sns/web/v1/you/mentions?num=5&cursor=");
        assert_eq!(path, "/api/sns/web/v1/you/mentions");
        assert_eq!(params, vec![("num", "5"), ("cursor", "")]);
    }
}