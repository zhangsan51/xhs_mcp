use crate::api::XhsApiClient;
use crate::models::user::UserMeResponse;
use anyhow::Result;

/// 页面-我
///
/// 获取当前登录用户的个人信息
pub async fn get_current_user(api: &XhsApiClient) -> Result<UserMeResponse> {
    let uri = "/api/sns/web/v2/user/me";
    let text = api.get_algo(uri).await?;

    let result = serde_json::from_str::<UserMeResponse>(&text)?;
    Ok(result)
}

/// 按 user_id 查询任意用户的公开资料
///
/// 走 XHS `/api/sns/web/v1/user/otherinfo?target_user_id=...`，需要登录态。
/// 返回原始 JSON（避免 lock-in 到内部 schema，XHS 字段变动时无需修改本工具）。
pub async fn get_user_profile(api: &XhsApiClient, user_id: &str) -> Result<serde_json::Value> {
    let uri = format!(
        "/api/sns/web/v1/user/otherinfo?target_user_id={}",
        urlencoding::encode(user_id)
    );
    let text = api.get_algo(&uri).await?;
    let value: serde_json::Value = serde_json::from_str(&text)?;
    Ok(value)
}
