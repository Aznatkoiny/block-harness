//! Run a local MCP server with free tools.
//!
//! ```sh
//! cargo run -p bh-mcp --example free-tool-server
//! ```
//!
//! It listens on `http://127.0.0.1:8787/mcp`. Set `BH_DEMO_ADDR` to change
//! the address.

#[path = "support/free_server.rs"]
mod free_server;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let addr = std::env::var("BH_DEMO_ADDR").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    eprintln!(
        "free MCP server on http://{addr}/mcp (tools: word_of_the_day, add). Ctrl-C stops it."
    );
    let ct = tokio_util::sync::CancellationToken::new();
    let stop = ct.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        stop.cancel();
    });
    free_server::serve(listener, ct).await?;
    Ok(())
}
