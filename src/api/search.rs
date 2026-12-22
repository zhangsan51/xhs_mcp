use anyhow::Result;
use crate::api::XhsApiClient;
use crate::models::search::*;
use rand::{Rng, distributions::Alphanumeric};
use std::time::{SystemTime, UNIX_EPOCH};

/// 猜你想搜
///
/// 获取小红书首页搜索框的热门搜索推荐词
pub async fn query_trending(api: &XhsApiClient) -> Result<QueryTrendingResponse> {
    let uri = "/api/sns/web/v1/search/querytrending";
    let text = api.get_algo(uri).await?;
    let result = serde_json::from_str::<QueryTrendingResponse>(&text)?;
    Ok(result)
}

/// 搜索推荐（联想词）
///
/// 根据关键词获取搜索建议
pub async fn recommend_search(api: &XhsApiClient, keyword: &str) -> Result<SearchRecommendResponse> {
    let encoded_keyword = urlencoding::encode(keyword);
    let url = format!("https://edith.xiaohongshu.com/api/sns/web/v1/search/recommend?keyword={}", encoded_keyword);

    // 使用 get_with_url 处理动态参数并完成纯算法签名
    let text = api.get_with_url("search_recommend", &url).await?;
    let result = serde_json::from_str::<SearchRecommendResponse>(&text)?;
    Ok(result)
}

/// 生成 Search ID（格式: 2fvzx + 16 位随机字符，共 21 位）
///
/// 用于所有搜索接口。真实 search_id 格式为：2fvzx 前缀 + 16 位随机小写字母和数字。
pub fn generate_search_id() -> String {
    let suffix: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(16)
        .map(char::from)
        .collect::<String>()
        .to_lowercase();
    format!("2fvzx{}", suffix)
}

/// 生成 Request ID（10 位随机数-时间戳）
fn generate_request_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let prefix: u64 = rand::thread_rng().gen_range(1_000_000_000..10_000_000_000);
    format!("{}-{}", prefix, now)
}

/// 生成会话 ID（UUID v4 格式，搜索 v2 请求需要）
fn generate_session_id() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{:02x}", b)).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// 搜索笔记列表
pub async fn search_notes(api: &XhsApiClient, mut req: SearchNotesRequest) -> Result<SearchNotesResponse> {
    // 自动补全 search_id（格式: xxx@xxx）
    if req.search_id.is_none() || req.search_id.as_ref().is_some_and(|s| s.is_empty()) {
        req.search_id = Some(generate_search_id());
    }

    // 记录最终使用的 search_id
    let used_search_id = req.search_id.clone();

    let path = "/api/sns/web/v2/search/notes";

    // 2026-12 起网页端搜索走 so.xiaohongshu.com 的 v2 接口，payload 不含 filters，需 session_id
    // 顺序：keyword → page → page_size → search_id → sort → note_type → ext_flags → geo → image_formats → session_id
    let payload = serde_json::json!({
        "keyword": req.keyword,
        "page": req.page,
        "page_size": req.page_size,
        "search_id": req.search_id,
        "sort": req.sort,
        "note_type": req.note_type,
        "ext_flags": req.ext_flags,
        "geo": req.geo,
        "image_formats": req.image_formats,
        "session_id": generate_session_id()
    });

    // 通过 post_algo_host 访问搜索专用域名
    let text = api
        .post_algo_host("https://so.xiaohongshu.com", path, payload)
        .await?;
    let mut result = serde_json::from_str::<SearchNotesResponse>(&text)?;

    // 把 search_id 回填到响应中，客户端可继续用于 onebox 等后续请求
    if let Some(ref mut data) = result.data {
        data.search_id = used_search_id;
    }

    Ok(result)
}

/// 搜索 OneBox（聚合结果）
///
/// 注意：onebox 应使用与 search/notes 相同的 search_id 来关联搜索会话
pub async fn search_onebox(api: &XhsApiClient, mut req: SearchOneboxRequest) -> Result<SearchOneboxResponse> {
    // search_id 为空时才自动生成，从而保留与 notes 的会话关联
    if req.search_id.is_empty() {
        req.search_id = generate_search_id();
    }
    // 补全 request_id
    if req.request_id.is_none() {
        req.request_id = Some(generate_request_id());
    }

    let path = "/api/sns/web/v1/search/onebox";
    let payload = serde_json::to_value(&req)?;

    let text = api.post_algo(path, payload).await?;
    let result = serde_json::from_str::<SearchOneboxResponse>(&text)?;
    Ok(result)
}

/// 搜索筛选器
pub async fn search_filter(api: &XhsApiClient, keyword: &str, search_id: &str) -> Result<SearchFilterResponse> {
    let encoded_kw = urlencoding::encode(keyword);
    let encoded_sid = urlencoding::encode(search_id);
    let url = format!("https://edith.xiaohongshu.com/api/sns/web/v1/search/filter?keyword={}&search_id={}", encoded_kw, encoded_sid);

    // get_with_url 可用于任何 edith URL，只要路径正确即可
    let text = api.get_with_url("search_filter", &url).await?;
    let result = serde_json::from_str::<SearchFilterResponse>(&text)?;
    Ok(result)
}

/// 搜索用户列表
pub async fn search_user(api: &XhsApiClient, mut req: SearchUserRequest) -> Result<SearchUserResponse> {
    // 补全 search_id（使用简单格式）
    if req.search_id.is_none() || req.search_id.as_ref().map(|s| s.starts_with("demo")).unwrap_or(false) {
        req.search_id = Some(generate_search_id());
    }
    if req.request_id.is_none() {
        req.request_id = Some(generate_request_id());
    }

    let path = "/api/sns/web/v1/search/usersearch";

    // 包装请求
    let request_wrapper = SearchUserRequestBody {
        search_user_request: req,
    };

    let payload = serde_json::to_value(&request_wrapper)?;
    let text = api.post_algo(path, payload).await?;
    let result = serde_json::from_str::<SearchUserResponse>(&text)?;
    Ok(result)
}
