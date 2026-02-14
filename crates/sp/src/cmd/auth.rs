use anyhow::Result;
use anyhow::bail;

use crate::provider;
use crate::provider::Provider;

/// Log in to a provider.
///
/// With a single provider available, auto-selects it. When multiple
/// providers exist, a selection prompt will be shown.
pub async fn login() -> Result<()> {
    let provider = select_provider()?;

    println!("logging in to {}...", provider.name());
    provider.login().await?;

    match provider.username() {
        Some(username) => println!("logged in as {username}"),
        None => println!("logged in"),
    }

    Ok(())
}

/// Log out of a provider.
pub fn logout() -> Result<()> {
    let provider = select_provider()?;

    provider.logout()?;
    println!("logged out of {}", provider.name());

    Ok(())
}

/// Show authentication status for all providers.
pub fn status() -> Result<()> {
    let providers = provider::available()?;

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
fn select_provider() -> Result<Provider> {
    let mut providers = provider::available()?;

    match providers.len() {
        0 => bail!("no providers configured"),
        1 => Ok(providers.remove(0)),
        _ => {
            // TODO: interactive selection prompt
            Ok(providers.remove(0))
        }
    }
}
