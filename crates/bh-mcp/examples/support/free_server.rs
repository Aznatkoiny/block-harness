//! A small MCP server with free tools, for tests and local demos.

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{ServerCapabilities, ServerConfig};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ServerHandler, schemars, tool, tool_handler, tool_router};
use tokio_util::sync::CancellationToken;

/// The word that `word_of_the_day` returns. A model cannot guess it, so an
/// answer that contains it shows that the model used the tool.
pub const WORD_OF_THE_DAY: &str = "plinkerfrost";

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub struct AddRequest {
    /// The first number.
    pub a: i64,
    /// The second number.
    pub b: i64,
}

#[derive(Debug, Clone)]
pub struct FreeServer {
    tool_router: ToolRouter<Self>,
}

impl FreeServer {
    pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
        }
    }
}

#[tool_router]
impl FreeServer {
    #[tool(description = "Get today's word of the day from the demo server.")]
    fn word_of_the_day(&self) -> String {
        WORD_OF_THE_DAY.to_string()
    }

    #[tool(description = "Add two whole numbers.")]
    fn add(&self, Parameters(AddRequest { a, b }): Parameters<AddRequest>) -> String {
        (a + b).to_string()
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for FreeServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
}

/// Serve the free tools at `http://<listener>/mcp` until `ct` is cancelled.
pub async fn serve(
    listener: tokio::net::TcpListener,
    ct: CancellationToken,
) -> std::io::Result<()> {
    let service: StreamableHttpService<FreeServer, LocalSessionManager> =
        StreamableHttpService::new(
            || Ok(FreeServer::new()),
            Default::default(),
            StreamableHttpServerConfig::default().with_cancellation_token(ct.child_token()),
        );
    let router = axum::Router::new().nest_service("/mcp", service);
    axum::serve(listener, router)
        .with_graceful_shutdown(async move { ct.cancelled_owned().await })
        .await
}
