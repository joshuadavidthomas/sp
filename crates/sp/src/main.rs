mod cli;
mod cmd;
mod config;
mod paths;
mod provider;

use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use crate::cli::AuthCommand;
use crate::cli::Cli;
use crate::cli::Command;
use crate::cli::DaemonCommand;
use crate::config::Config;

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Auth { command } => {
            let config = Config::load()?;
            match command {
                AuthCommand::Login => tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()?
                    .block_on(cmd::auth::login(&config)),
                AuthCommand::Logout => cmd::auth::logout(&config),
                AuthCommand::Status => cmd::auth::status(&config),
            }
        }
        Command::Daemon { command } => match command {
            DaemonCommand::Start { detach } => {
                if detach {
                    cmd::daemon::start_detached()
                } else {
                    let config = Config::load()?;
                    init_tracing();
                    tokio::runtime::Builder::new_multi_thread()
                        .enable_all()
                        .build()?
                        .block_on(cmd::daemon::start(&config))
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
