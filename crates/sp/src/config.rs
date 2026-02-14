use std::path::Path;

use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use serde::Deserialize;
use sp_daemon::DaemonConfig;
use sp_spotify::SpotifyConfig;

use crate::paths;

/// Top-level config file structure (`config.toml`).
#[derive(Debug, Deserialize)]
struct ConfigFile {
    spotify: Option<SpotifySection>,
}

/// `[spotify]` section.
#[derive(Debug, Deserialize)]
struct SpotifySection {
    client_id: Option<String>,
}

/// Parsed, validated application config.
#[derive(Debug)]
pub struct Config {
    pub client_id: String,
}

impl Config {
    /// Load config from `$XDG_CONFIG_HOME/sp/config.toml`.
    ///
    /// # Errors
    ///
    /// Returns an error if the file can't be read, can't be parsed,
    /// or is missing required fields.
    pub fn load() -> Result<Self> {
        let path = paths::config_path()?;
        Self::load_from(&path)
    }

    fn load_from(path: &Path) -> Result<Self> {
        let contents = std::fs::read_to_string(path).with_context(|| {
            format!(
                "could not read config file at {} — see docs/spotify-setup.md",
                path.display()
            )
        })?;

        let file: ConfigFile = toml::from_str(&contents)
            .with_context(|| format!("failed to parse {}", path.display()))?;

        let client_id = file.spotify.and_then(|s| s.client_id).unwrap_or_default();

        if client_id.is_empty() {
            bail!(
                "spotify.client_id not set in {} — see docs/spotify-setup.md",
                path.display()
            );
        }

        Ok(Self { client_id })
    }

    /// Build a [`DaemonConfig`] from this config and resolved paths.
    pub fn daemon_config(&self) -> Result<DaemonConfig> {
        let runtime = paths::RuntimePaths::resolve()?;
        let data_dir = paths::spotify_data_dir()?;

        Ok(DaemonConfig {
            socket_path: runtime.socket,
            pid_path: runtime.pid,
            client_id: self.client_id.clone(),
            data_dir,
            spotify: SpotifyConfig::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn write_config(dir: &Path, contents: &str) -> PathBuf {
        let path = dir.join("config.toml");
        std::fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn load_valid_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(
            dir.path(),
            r#"
[spotify]
client_id = "abc123"
"#,
        );

        let config = Config::load_from(&path).unwrap();
        assert_eq!(config.client_id, "abc123");
    }

    #[test]
    fn missing_client_id_is_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(
            dir.path(),
            r#"
[spotify]
"#,
        );

        let err = Config::load_from(&path).unwrap_err();
        assert!(
            err.to_string().contains("spotify.client_id not set"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn empty_client_id_is_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(
            dir.path(),
            r#"
[spotify]
client_id = ""
"#,
        );

        let err = Config::load_from(&path).unwrap_err();
        assert!(
            err.to_string().contains("spotify.client_id not set"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn missing_spotify_section_is_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(dir.path(), "");

        let err = Config::load_from(&path).unwrap_err();
        assert!(
            err.to_string().contains("spotify.client_id not set"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn missing_file_is_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nonexistent.toml");

        let err = Config::load_from(&path).unwrap_err();
        assert!(
            err.to_string().contains("could not read config file"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn invalid_toml_is_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(dir.path(), "not valid [[[toml");

        let err = Config::load_from(&path).unwrap_err();
        assert!(
            err.to_string().contains("failed to parse"),
            "unexpected error: {err}"
        );
    }
}
