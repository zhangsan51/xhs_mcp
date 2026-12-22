//! 创作者中心接口的请求/响应模型
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use utoipa::ToSchema;

/// 创建创作者中心二维码的请求体
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[derive(JsonSchema)]
pub struct CreatorQrcodeCreateRequest {
    /// 通过 /api/creator/auth/guest-init 获取的游客 cookies
    #[schema(example = json!({"web_session": "xxxxx", "xsecappid": "ugc"}))]
    pub cookies: HashMap<String, String>,
}

/// 轮询创作者中心二维码状态的请求体
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[derive(JsonSchema)]
pub struct CreatorQrcodeStatusRequest {
    /// 创建步骤返回的二维码 ID
    #[schema(example = "68c517598657858235023360")]
    pub qr_id: String,

    /// 游客 cookies
    #[schema(example = json!({"web_session": "xxxxx", "xsecappid": "ugc"}))]
    pub cookies: HashMap<String, String>,
}

/// 创作者用户信息响应（/api/galaxy/user/info）
#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct CreatorUserInfo {
    #[serde(rename = "userId")]
    pub user_id: Option<String>,
    #[serde(rename = "userName")]
    pub user_name: Option<String>,
    #[serde(rename = "userAvatar")]
    pub user_avatar: Option<String>,
    pub role: Option<String>,
    pub permissions: Option<Vec<String>>,
}

/// 创作者主页信息响应（/api/galaxy/creator/home/personal_info）
#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct CreatorHomeInfo {
    pub name: Option<String>,
    pub avatar: Option<String>,
    pub follow_count: Option<i32>,
    pub fans_count: Option<i32>,
    pub faved_count: Option<i32>,
    pub red_num: Option<String>,
    pub personal_desc: Option<String>,
    pub grow_info: Option<CreatorGrowInfo>,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct CreatorGrowInfo {
    pub level: Option<i32>,
    pub fans_count: Option<i32>,
    pub max_fans_count: Option<i32>,
}
