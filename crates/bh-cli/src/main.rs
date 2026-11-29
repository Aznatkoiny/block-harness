//! `bh`: the block-harness command line tool.

use std::io::Write;

use anyhow::{Context, Result};
use bh_core::provider::anthropic::{AnthropicConfig, AnthropicProvider};
use bh_core::{Agent, AgentConfig, AgentEvent, NoTools, ToolRouter};
use bh_mcp::McpClient;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "bh", version, about = "block-harness: an agent harness")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the agent on one prompt and print the answer.
    Run(RunArgs),
}

#[derive(clap::Args)]
struct RunArgs {
    /// The prompt for the agent.
    prompt: String,
    /// The model to use.
    #[arg(long, env = "BH_MODEL")]
    model: Option<String>,
    /// The most model calls in one run.
    #[arg(long, default_value_t = 20)]
    max_steps: usize,
    /// A system prompt.
    #[arg(long)]
    system: Option<String>,
    /// The URL of a Streamable HTTP MCP server. Its tools are offered to the model.
    #[arg(long, value_name = "URL")]
    mcp: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    // A missing .env file is fine. The key can also come from the shell.
    let _ = dotenvy::dotenv();
    let cli = Cli::parse();
    match cli.command {
        Command::Run(args) => run(args).await,
    }
}

async fn run(args: RunArgs) -> Result<()> {
    let config = AnthropicConfig::from_env(args.model)?;
    let provider = AnthropicProvider::new(config)?;
    match args.mcp {
        Some(url) => {
            let client = McpClient::connect(&url).await?;
            let names: Vec<String> = client.tools().into_iter().map(|t| t.name).collect();
            eprintln!(
                "[mcp] {} offers {} tool(s): {}",
                client.url(),
                names.len(),
                names.join(", ")
            );
            let result = run_agent(
                &provider,
                &client,
                &args.prompt,
                args.max_steps,
                args.system,
            )
            .await;
            client.close().await;
            result
        }
        None => {
            run_agent(
                &provider,
                &NoTools,
                &args.prompt,
                args.max_steps,
                args.system,
            )
            .await
        }
    }
}

async fn run_agent(
    provider: &AnthropicProvider,
    tools: &dyn ToolRouter,
    prompt: &str,
    max_steps: usize,
    system: Option<String>,
) -> Result<()> {
    let config = AgentConfig {
        system,
        max_steps,
        ..AgentConfig::default()
    };
    let agent = Agent::new(provider, tools, config);
    let mut at_line_start = true;
    let outcome = agent
        .run(prompt, &mut |event| print_event(event, &mut at_line_start))
        .await
        .context("the run failed")?;
    if !at_line_start {
        println!();
    }
    eprintln!(
        "[done] model {}, {} step(s), {} input tokens, {} output tokens",
        provider.model(),
        outcome.steps,
        outcome.usage.input_tokens,
        outcome.usage.output_tokens
    );
    Ok(())
}

/// Answer text goes to stdout. Tool calls and results go to stderr.
fn print_event(event: AgentEvent, at_line_start: &mut bool) {
    match event {
        AgentEvent::TextDelta(text) => {
            print!("{text}");
            let _ = std::io::stdout().flush();
            *at_line_start = text.ends_with('\n');
        }
        AgentEvent::ToolCall { name, input } => {
            if !*at_line_start {
                println!();
                *at_line_start = true;
            }
            eprintln!("[tool call] {name} {input}");
        }
        AgentEvent::ToolResult { name, output } => {
            let label = if output.is_error {
                "tool error"
            } else {
                "tool result"
            };
            eprintln!("[{label}] {name}: {}", truncate(&output.content, 500));
        }
        AgentEvent::StepDone { .. } => {}
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let head: String = s.chars().take(max).collect();
        format!("{head}... ({} chars)", s.chars().count())
    }
}
