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
use crate::paths::RuntimePaths;

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        None => launch_tui(cli.fullscreen),
        Some(command) => run_command(command),
    }
}

/// Launch the TUI as the default action.
fn launch_tui(fullscreen: bool) -> Result<()> {
    let runtime = RuntimePaths::resolve()?;

    if fullscreen {
        sp_tui::run_fullscreen(runtime.socket)?;
    } else {
        sp_tui::run_inline(runtime.socket)?;
    }
    Ok(())
}

/// Dispatch an explicit subcommand.
fn run_command(command: Command) -> Result<()> {
    match command {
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
        Command::Play => run_async(cmd::player::play()),
        Command::Next => run_async(cmd::player::next()),
        Command::Prev => run_async(cmd::player::prev()),
        Command::Status => run_async(cmd::player::status()),
        Command::Search { query } => run_async(cmd::player::search(&query.join(" "))),
        Command::Queue => run_async(cmd::player::queue()),
        Command::Volume { level } => run_async(cmd::player::volume(level)),
        Command::Devices => run_async(cmd::player::devices()),
        Command::Transfer { device } => run_async(cmd::player::transfer(&device)),
    }
}

/// Build a tokio runtime and block on an async future.
fn run_async<F: std::future::Future<Output = Result<()>>>(fut: F) -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(fut)
}

fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
}
