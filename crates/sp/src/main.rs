mod cli;
mod cmd;
mod paths;

use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use crate::cli::Cli;
use crate::cli::Command;
use crate::cli::DaemonCommand;

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Daemon { command } => match command {
            DaemonCommand::Start { detach } => {
                if detach {
                    cmd::daemon::start_detached()
                } else {
                    init_tracing();
                    tokio::runtime::Builder::new_multi_thread()
                        .enable_all()
                        .build()?
                        .block_on(cmd::daemon::start())
                }
            }
            DaemonCommand::Stop => cmd::daemon::stop(),
            DaemonCommand::Status => cmd::daemon::status(),
        },
    }
}

fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
}
