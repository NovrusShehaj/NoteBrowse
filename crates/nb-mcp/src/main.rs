//! `notebrowse-mcp` — a Model Context Protocol server over a NoteBrowse vault.
//!
//! Launched by an MCP client (Claude Code, Codex CLI, Gemini CLI, or anything
//! speaking the protocol) as a child process, talking JSON-RPC over stdin and
//! stdout.
//!
//! Two operational rules follow from that:
//!
//! - **stdout is the protocol.** Every log line goes to stderr. A stray
//!   `println!` would corrupt the stream and the client would simply fail to
//!   connect, so there is exactly one thing writing to stdout: the transport.
//! - **Write access is a launch decision.** `--mode read-only` is the default.
//!   Making a server writable means editing the client's config file, which is
//!   outside the vault, so a vault can never arrange to be writable.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{anyhow, Result};
use clap::Parser;
use rmcp::ServiceExt;

use nb_mcp::audit::AuditSink;
use nb_mcp::policy::{Mode, Policy};
use nb_mcp::schemas;
use nb_mcp::server::NoteBrowseServer;
use nb_mcp::vault::{cache_root, VaultSession};

#[derive(Parser, Debug)]
#[command(
    name = "notebrowse-mcp",
    version,
    about = "Expose a NoteBrowse vault to MCP clients over stdio."
)]
struct Args {
    /// The vault to serve. Required unless `--describe` is given.
    #[arg(long, value_name = "PATH")]
    vault: Option<PathBuf>,

    /// What the server may do. Defaults to read-only.
    #[arg(long, value_name = "MODE", default_value = "read-only")]
    mode: String,

    /// An explicit policy file, overriding `<vault>/.notebrowse/mcp-policy.json`.
    #[arg(long, value_name = "PATH")]
    policy: Option<PathBuf>,

    /// Print what this server exposes as JSON and exit, without serving.
    #[arg(long)]
    describe: bool,
}

fn main() -> Result<()> {
    let args = Args::parse();

    // stderr only: stdout carries the protocol.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("NB_MCP_LOG")
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let mode = Mode::parse(&args.mode)
        .ok_or_else(|| anyhow!("--mode must be `read-only` or `write`, not `{}`", args.mode))?;

    if args.describe {
        return describe(mode);
    }

    let requested = args
        .vault
        .ok_or_else(|| anyhow!("--vault <PATH> is required when serving"))?;
    let vault = requested
        .canonicalize()
        .map_err(|e| anyhow!("{}: {e}", requested.display()))?;

    let cache = cache_root(&vault);
    let policy = match &args.policy {
        Some(path) => {
            let text =
                std::fs::read_to_string(path).map_err(|e| anyhow!("{}: {e}", path.display()))?;
            Policy::with_file(mode, serde_json::from_str(&text)?)
        }
        None => {
            // Loaded through `VaultRoot`, so a symlinked policy file pointing
            // outside the vault is not read.
            let root = nb_core::vault::VaultRoot::open(&vault)?;
            Policy::load(&root, mode)
        }
    };

    let audit = AuditSink::open(&cache.join("mcp-audit.jsonl"));
    let session = Arc::new(VaultSession::open(&vault, policy, &cache, audit)?);

    tracing::info!(
        vault = %vault.display(),
        mode = args.mode,
        "notebrowse-mcp ready"
    );

    // A current-thread runtime: this process serves one client over one pipe,
    // and a thread pool would be cost without a use.
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async move {
            let service = NoteBrowseServer::new(session)
                .serve(rmcp::transport::stdio())
                .await?;
            service.waiting().await?;
            Ok::<(), anyhow::Error>(())
        })
}

/// `--describe`: what this build exposes, without opening a vault.
///
/// Lets a client (or a user writing a config) see the tool surface and which
/// half of it the current mode allows, before wiring anything up.
fn describe(mode: Mode) -> Result<()> {
    let tools: Vec<serde_json::Value> = schemas::all()
        .into_iter()
        .map(|schema| {
            serde_json::json!({
                "name": schema.name,
                "description": schema.description,
                "inputSchema": schema.input_schema,
                "writes": schemas::is_write_tool(&schema.name),
                "available": !schemas::is_write_tool(&schema.name) || mode == Mode::Write,
            })
        })
        .collect();

    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "name": "notebrowse-mcp",
            "version": env!("CARGO_PKG_VERSION"),
            "mode": if mode == Mode::Write { "write" } else { "read-only" },
            "transport": "stdio",
            "tools": tools,
            "resources": { "uriPrefix": "notebrowse://vault/" },
            "prompts": ["summarize_note", "review_styles"],
            "policyFile": nb_mcp::policy::POLICY_PATH,
        }))?
    );
    Ok(())
}
