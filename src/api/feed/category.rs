use axum::{
    extract::{Path, State},
    response::IntoResponse,
    Json,
};
use std::sync::Arc;
use crate::{
    api::XhsApiClient,
    models::feed::{HomefeedRequest, HomefeedResponse},
    server::AppState,
};

/// 获取指定频道的内容流（页面-主页发现-频道）
/// 路径参数: category（如 "fashion"、"food"、"travel"）
///
/// 用户可自定义分页参数（cursor_score、note_index 等）
/// 完整分页规则请参阅 doc/homefeed_pagination.md
#[utoipa::path(
    post,
    path = "/api/feed/homefeed/{category}",
    summary = "主页发现-频道",
    description = "获取指定频道的内容流。支持用户自定义分页参数。\n\n分页规则请参阅 doc/homefeed_pagination.md\n\n可用频道:\n- recommend: 推荐\n- fashion: 穿搭\n- food: 美食\n- cosmetics: 彩妆\n- movie_and_tv: 影视\n- career: 职场\n- love: 情感\n- household_product: 家居\n- gaming: 游戏\n- travel: 旅行\n- fitness: 健身",
    params(
        ("category" = String, Path, description = "频道名称: recommend/fashion/food/cosmetics/movie_and_tv/career/love/household_product/gaming/travel/fitness")
    ),
    request_body = HomefeedRequest,
    responses(
        (status = 200, description = "Success", body = HomefeedResponse),
        (status = 500, description = "Internal Error")
    ),
    tag = "Feed"
)]
pub async fn get_category_feed(
    State(state): State<Arc<AppState>>,
    Path(category): Path<String>,
    Json(req): Json<HomefeedRequest>,
) -> impl axum::response::IntoResponse {
    match fetch_category_feed(&state.api, &category, req).await {
        Ok(data) => Json(data).into_response(),
        Err(e) => Json(serde_json::json!({
            "code": -1,
            "success": false,
            "msg": e.to_string(),
            "data": null
        })).into_response(),
    }
}

/// 获取指定频道的内容流（供 MCP 等非 HTTP 调用复用）
pub async fn fetch_category_feed(
    api: &XhsApiClient,
    category: &str,
    mut req: HomefeedRequest,
) -> anyhow::Result<HomefeedResponse> {
    // 将 URL 中的频道名映射到内部格式
    req.category = map_category(category);

    get_feed_internal(api, category, req).await
}

/// 将路径中的 category 映射为 XHS 后端使用的 category 格式
fn map_category(category: &str) -> String {
    if category == "recommend" {
        "homefeed_recommend".to_string()
    } else {
        format!("homefeed.{}_v3", category)
    }
}

async fn get_feed_internal(
    api: &XhsApiClient,
    category: &str,
    req: HomefeedRequest,
) -> anyhow::Result<HomefeedResponse> {
    // 构造签名键：home_feed_fashion、home_feed_food 等
    let signature_key = if category == "recommend" {
        "home_feed_recommend".to_string()
    } else {
        format!("home_feed_{}", category)
    };

    // 把用户请求序列化为 payload
    let payload = serde_json::to_value(&req)?;

    // 使用 post_with_payload：携带用户提供的 payload 完成签名与发送
    let text = api.post_with_payload(&signature_key, payload).await?;
    let feed_resp: HomefeedResponse = serde_json::from_str(&text)?;
    Ok(feed_resp)
}
