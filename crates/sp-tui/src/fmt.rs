//! Re-export of core formatting helpers.
//!
//! These live in [`sp_core::fmt`] so they can be shared with the CLI
//! binary. This module re-exports them for convenience within the TUI
//! crate.

pub(crate) use sp_core::fmt::format_artists;
pub(crate) use sp_core::fmt::format_duration;
