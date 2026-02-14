use anyhow::Result;
use anyhow::bail;

use crate::config::Config;
use crate::provider;
use crate::provider::Provider;

/// Log in to a provider.
///
/// With a single provider available, auto-selects it. When multiple
/// providers exist, a selection prompt will be shown.
pub async fn login(config: &Config) -> Result<()> {
    let provider = select_provider(config)?;

    println!("logging in to {}...", provider.name());
    print!("press Enter to open the login page in your browser...");
    std::io::Write::flush(&mut std::io::stdout())?;
    let _ = std::io::stdin().read_line(&mut String::new());
    provider.login().await?;

    match provider.username() {
        Some(username) => println!("logged in as {username}"),
        None => println!("logged in"),
    }

    Ok(())
}

/// Log out of a provider.
pub fn logout(config: &Config) -> Result<()> {
    let provider = select_provider(config)?;

    provider.logout()?;
    println!("logged out of {}", provider.name());

    Ok(())
}

/// Show authentication status for all providers.
pub fn status(config: &Config) -> Result<()> {
    let providers = provider::available(config)?;

    if providers.is_empty() {
        println!("no providers configured");
        return Ok(());
    }

    for provider in &providers {
        match provider.username() {
            Some(username) => println!("{}: authenticated ({username})", provider.name()),
            None => println!("{}: not authenticated", provider.name()),
        }
    }

    Ok(())
}

/// Pick the provider to operate on.
///
/// Auto-selects when there's exactly one. Returns an error when none
/// are configured. When multiple providers are available, this will
/// eventually show a selection prompt — for now it picks the first.
fn select_provider(config: &Config) -> Result<Provider> {
    let mut providers = provider::available(config)?;

    match providers.len() {
        0 => bail!("no providers configured"),
        1 => Ok(providers.remove(0)),
        _ => {
            // TODO: interactive selection prompt
            Ok(providers.remove(0))
        }
    }
}
