use xhs_rs::server;
use tracing::{info, error};
use tracing_subscriber::fmt::time::OffsetTime;
use time::UtcOffset;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // dotenv::dotenv().expect("不存在.env文件");

    let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::from_hms(8, 0, 0).unwrap());
    let timer = OffsetTime::new(offset, time::macros::format_description!(
        "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]"
    ));
    tracing_subscriber::fmt().with_timer(timer).init();

    info!("启动 xhs_mcp HTTP 服务（纯 Rust 签名）...");

    let shutdown = tokio::signal::ctrl_c();
    tokio::select! {
        result = server::start_server() => {
            if let Err(e) = result {
                error!("服务异常: {}", e);
            }
        }
        _ = shutdown => {
            info!("收到关闭信号，正在退出...");
        }
    }

    info!("服务已停止");
    Ok(())
}
