mod cli;
mod cmd;
mod paths;
mod provider;

use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use crate::cli::AuthCommand;
use crate::cli::Cli;
use crate::cli::Command;
use crate::cli::DaemonCommand;

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Auth { command } => match command {
            AuthCommand::Login => tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?
                .block_on(cmd::auth::login()),
            AuthCommand::Logout => cmd::auth::logout(),
            AuthCommand::Status => cmd::auth::status(),
        },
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
