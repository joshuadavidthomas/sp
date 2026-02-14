use clap::Parser;
use clap::Subcommand;

#[derive(Debug, Parser)]
#[command(name = "sp", about = "Spotify TUI client", version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Manage authentication with music providers.
    Auth {
        #[command(subcommand)]
        command: AuthCommand,
    },
    /// Manage the background daemon.
    Daemon {
        #[command(subcommand)]
        command: DaemonCommand,
    },
}

#[derive(Debug, Subcommand)]
pub enum AuthCommand {
    /// Log in to a music provider.
    Login,
    /// Log out of a music provider.
    Logout,
    /// Show authentication status.
    Status,
}

#[derive(Debug, Subcommand)]
pub enum DaemonCommand {
    /// Start the daemon.
    Start {
        /// Run in the background (detach from terminal).
        #[arg(short, long)]
        detach: bool,
    },
    /// Stop a running daemon.
    Stop,
    /// Check whether the daemon is running.
    Status,
}

#[cfg(test)]
mod tests {
    use clap::error::ErrorKind;

    use super::*;

    #[test]
    fn parse_daemon_start() {
        let cli = Cli::try_parse_from(["sp", "daemon", "start"]).unwrap();
        match cli.command {
            Command::Daemon {
                command: DaemonCommand::Start { detach },
            } => assert!(!detach),
            other => panic!("expected Daemon Start, got {other:?}"),
        }
    }

    #[test]
    fn parse_daemon_start_detach_short() {
        let cli = Cli::try_parse_from(["sp", "daemon", "start", "-d"]).unwrap();
        match cli.command {
            Command::Daemon {
                command: DaemonCommand::Start { detach },
            } => assert!(detach),
            other => panic!("expected Daemon Start with detach, got {other:?}"),
        }
    }

    #[test]
    fn parse_daemon_start_detach_long() {
        let cli = Cli::try_parse_from(["sp", "daemon", "start", "--detach"]).unwrap();
        match cli.command {
            Command::Daemon {
                command: DaemonCommand::Start { detach },
            } => assert!(detach),
            other => panic!("expected Daemon Start with detach, got {other:?}"),
        }
    }

    #[test]
    fn parse_daemon_stop() {
        let cli = Cli::try_parse_from(["sp", "daemon", "stop"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Daemon {
                command: DaemonCommand::Stop,
            }
        ));
    }

    #[test]
    fn parse_daemon_status() {
        let cli = Cli::try_parse_from(["sp", "daemon", "status"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Daemon {
                command: DaemonCommand::Status,
            }
        ));
    }

    #[test]
    fn parse_auth_login() {
        let cli = Cli::try_parse_from(["sp", "auth", "login"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Auth {
                command: AuthCommand::Login,
            }
        ));
    }

    #[test]
    fn parse_auth_logout() {
        let cli = Cli::try_parse_from(["sp", "auth", "logout"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Auth {
                command: AuthCommand::Logout,
            }
        ));
    }

    #[test]
    fn parse_auth_status() {
        let cli = Cli::try_parse_from(["sp", "auth", "status"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Auth {
                command: AuthCommand::Status,
            }
        ));
    }

    #[test]
    fn unknown_auth_subcommand_produces_error() {
        let result = Cli::try_parse_from(["sp", "auth", "refresh"]);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidSubcommand);
    }

    #[test]
    fn unknown_subcommand_produces_error() {
        let result = Cli::try_parse_from(["sp", "foobar"]);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidSubcommand);
    }

    #[test]
    fn unknown_daemon_subcommand_produces_error() {
        let result = Cli::try_parse_from(["sp", "daemon", "restart"]);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidSubcommand);
    }
}
