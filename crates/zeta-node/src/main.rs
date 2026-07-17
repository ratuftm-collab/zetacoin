//! ZetaCoin daemon — main binary entry point.
//!
//! Starts the node, waits for SIGINT/SIGTERM, then performs a graceful shutdown.

use tokio::sync::oneshot;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

use zeta_node::{NodeBuilder, NodeConfig};

#[tokio::main]
async fn main() {
    // ── Logging ───────────────────────────────────────────────────────────────
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .with_thread_ids(false)
        .compact()
        .init();

    if let Err(e) = run().await {
        error!("Fatal error: {}", e);
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    info!("ZetaCoin {} starting up...", env!("CARGO_PKG_VERSION"));

    // ── Configuration ─────────────────────────────────────────────────────────
    // In production this would be loaded from a file or CLI flags (clap).
    // For now use defaults which are suitable for a local devnet.
    let config = NodeConfig::default();
    info!("Using data directory: {}", config.data_dir.display());

    // Ensure data directory exists
    std::fs::create_dir_all(&config.data_dir)?;

    // ── Build node ────────────────────────────────────────────────────────────
    let node = NodeBuilder::new().with_config(config).build()?;

    // ── Shutdown channel ──────────────────────────────────────────────────────
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

    // ── Signal handling ───────────────────────────────────────────────────────
    tokio::spawn(async move {
        wait_for_shutdown_signal().await;
        info!("Shutdown signal received — stopping node...");
        // Ignore error: receiver may already be gone if node exits first.
        let _ = shutdown_tx.send(());
    });

    // ── Run node (blocks until shutdown) ──────────────────────────────────────
    node.run(shutdown_rx).await?;

    info!("ZetaCoin node exited cleanly");
    Ok(())
}

/// Wait for SIGINT (Ctrl-C) or SIGTERM.
async fn wait_for_shutdown_signal() {
    use tokio::signal;

    #[cfg(unix)]
    {
        use signal::unix::{signal, SignalKind};

        let mut sigint = match signal(SignalKind::interrupt()) {
            Ok(s) => s,
            Err(e) => {
                error!("Failed to register SIGINT handler: {}", e);
                // Fall back to ctrl_c
                let _ = signal::ctrl_c().await;
                return;
            }
        };

        let mut sigterm = match signal(SignalKind::terminate()) {
            Ok(s) => s,
            Err(e) => {
                error!("Failed to register SIGTERM handler: {}", e);
                let _ = sigint.recv().await;
                return;
            }
        };

        tokio::select! {
            _ = sigint.recv() => {
                info!("Received SIGINT");
            }
            _ = sigterm.recv() => {
                info!("Received SIGTERM");
            }
        }
    }

    #[cfg(not(unix))]
    {
        let _ = signal::ctrl_c().await;
        info!("Received Ctrl-C");
    }
}
