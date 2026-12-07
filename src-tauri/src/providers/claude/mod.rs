//! Claude Code adapters.
//!
//! Prefer the live OAuth usage endpoint (same as `/usage`). Fall back to the
//! local `~/.claude.json` cache when the network/auth path fails.

mod account;
mod local;
mod map;
mod oauth;

pub use local::ClaudeLocalProvider;
pub use oauth::ClaudeOauthProvider;

use crate::providers::{ProviderBundle, ProviderError, UsageProvider};

/// Collect Claude usage: OAuth first, local cache as redundancy.
pub fn collect_claude() -> Result<ProviderBundle, ProviderError> {
    match ClaudeOauthProvider.collect() {
        Ok(bundle) => Ok(bundle),
        Err(err) => {
            eprintln!("[tokai] claude oauth failed ({err}); falling back to local cache");
            ClaudeLocalProvider.collect()
        }
    }
}
