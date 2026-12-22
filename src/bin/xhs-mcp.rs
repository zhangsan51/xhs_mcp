use rmcp::ServiceExt;
use time::UtcOffset;
use tracing_subscriber::fmt::time::OffsetTime;
use xhs_rs::{mcp::XhsMcpServer, server};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let offset = UtcOffset::current_local_offset()
        .unwrap_or_else(|_| UtcOffset::from_hms(8, 0, 0).unwrap());
    let timer = OffsetTime::new(offset, time::macros::format_description!(
        "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]"
    ));
    tracing_subscriber::fmt()
        .with_timer(timer)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let state = server::init_state().await?;
    let service = XhsMcpServer::new(state)
        .serve(rmcp::transport::stdio())
        .await?;
    service.waiting().await?;
    Ok(())
}
