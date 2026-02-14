use clap::Parser;
use clap::Subcommand;

#[derive(Debug, Parser)]
#[command(name = "sp", about = "Spotify TUI client", version)]
pub struct Cli {
    /// Subcommand to run. If omitted, launches the TUI.
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Run TUI in fullscreen mode (alternate screen buffer).
    #[arg(long, global = true)]
    pub fullscreen: bool,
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
    /// Toggle play/pause.
    Play,
    /// Skip to the next track.
    Next,
    /// Go back to the previous track.
    Prev,
    /// Show current playback status.
    Status,
    /// Search for tracks.
    Search {
        /// Search query.
        #[arg(required = true, num_args = 1..)]
        query: Vec<String>,
    },
    /// Show the playback queue.
    Queue,
    /// Get or set the volume (0–100).
    Volume {
        /// Volume level to set. Omit to show current volume.
        #[arg(value_parser = clap::value_parser!(u8).range(0..=100))]
        level: Option<u8>,
    },
    /// List available playback devices.
    Devices,
    /// Transfer playback to a device.
    Transfer {
        /// Device name or ID.
        device: String,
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
            Some(Command::Daemon {
                command: DaemonCommand::Start { detach },
            }) => assert!(!detach),
            other => panic!("expected Daemon Start, got {other:?}"),
        }
    }

    #[test]
    fn parse_daemon_start_detach_short() {
        let cli = Cli::try_parse_from(["sp", "daemon", "start", "-d"]).unwrap();
        match cli.command {
            Some(Command::Daemon {
                command: DaemonCommand::Start { detach },
            }) => assert!(detach),
            other => panic!("expected Daemon Start with detach, got {other:?}"),
        }
    }

    #[test]
    fn parse_daemon_start_detach_long() {
        let cli = Cli::try_parse_from(["sp", "daemon", "start", "--detach"]).unwrap();
        match cli.command {
            Some(Command::Daemon {
                command: DaemonCommand::Start { detach },
            }) => assert!(detach),
            other => panic!("expected Daemon Start with detach, got {other:?}"),
        }
    }

    #[test]
    fn parse_daemon_stop() {
        let cli = Cli::try_parse_from(["sp", "daemon", "stop"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Daemon {
                command: DaemonCommand::Stop,
            })
        ));
    }

    #[test]
    fn parse_daemon_status() {
        let cli = Cli::try_parse_from(["sp", "daemon", "status"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Daemon {
                command: DaemonCommand::Status,
            })
        ));
    }

    #[test]
    fn parse_auth_login() {
        let cli = Cli::try_parse_from(["sp", "auth", "login"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Auth {
                command: AuthCommand::Login,
            })
        ));
    }

    #[test]
    fn parse_auth_logout() {
        let cli = Cli::try_parse_from(["sp", "auth", "logout"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Auth {
                command: AuthCommand::Logout,
            })
        ));
    }

    #[test]
    fn parse_auth_status() {
        let cli = Cli::try_parse_from(["sp", "auth", "status"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Auth {
                command: AuthCommand::Status,
            })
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
    fn no_subcommand_launches_tui() {
        let cli = Cli::try_parse_from(["sp"]).unwrap();
        assert!(cli.command.is_none());
        assert!(!cli.fullscreen);
    }

    #[test]
    fn fullscreen_flag() {
        let cli = Cli::try_parse_from(["sp", "--fullscreen"]).unwrap();
        assert!(cli.command.is_none());
        assert!(cli.fullscreen);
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

    #[test]
    fn parse_play() {
        let cli = Cli::try_parse_from(["sp", "play"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Play)));
    }

    #[test]
    fn parse_next() {
        let cli = Cli::try_parse_from(["sp", "next"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Next)));
    }

    #[test]
    fn parse_prev() {
        let cli = Cli::try_parse_from(["sp", "prev"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Prev)));
    }

    #[test]
    fn parse_status() {
        let cli = Cli::try_parse_from(["sp", "status"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Status)));
    }

    #[test]
    fn parse_search_single_word() {
        let cli = Cli::try_parse_from(["sp", "search", "hello"]).unwrap();
        match cli.command {
            Some(Command::Search { query }) => assert_eq!(query, vec!["hello"]),
            other => panic!("expected Search, got {other:?}"),
        }
    }

    #[test]
    fn parse_search_multiple_words() {
        let cli = Cli::try_parse_from(["sp", "search", "hello", "world"]).unwrap();
        match cli.command {
            Some(Command::Search { query }) => assert_eq!(query, vec!["hello", "world"]),
            other => panic!("expected Search, got {other:?}"),
        }
    }

    #[test]
    fn search_requires_query() {
        let result = Cli::try_parse_from(["sp", "search"]);
        assert!(result.is_err());
    }

    #[test]
    fn parse_queue() {
        let cli = Cli::try_parse_from(["sp", "queue"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Queue)));
    }

    #[test]
    fn parse_volume_no_arg() {
        let cli = Cli::try_parse_from(["sp", "volume"]).unwrap();
        match cli.command {
            Some(Command::Volume { level }) => assert!(level.is_none()),
            other => panic!("expected Volume, got {other:?}"),
        }
    }

    #[test]
    fn parse_volume_with_level() {
        let cli = Cli::try_parse_from(["sp", "volume", "75"]).unwrap();
        match cli.command {
            Some(Command::Volume { level }) => assert_eq!(level, Some(75)),
            other => panic!("expected Volume, got {other:?}"),
        }
    }

    #[test]
    fn volume_rejects_over_100() {
        let result = Cli::try_parse_from(["sp", "volume", "150"]);
        assert!(result.is_err());
    }

    #[test]
    fn parse_devices() {
        let cli = Cli::try_parse_from(["sp", "devices"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Devices)));
    }

    #[test]
    fn parse_transfer() {
        let cli = Cli::try_parse_from(["sp", "transfer", "Living Room Speaker"]).unwrap();
        match cli.command {
            Some(Command::Transfer { device }) => assert_eq!(device, "Living Room Speaker"),
            other => panic!("expected Transfer, got {other:?}"),
        }
    }

    #[test]
    fn transfer_requires_device() {
        let result = Cli::try_parse_from(["sp", "transfer"]);
        assert!(result.is_err());
    }
}
