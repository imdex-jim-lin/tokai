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

/// Collect Claude usage: OAuth first, local cache as redundancy. A machine that
/// only has a Console API login still gets an API account instead of an error.
pub fn collect_claude() -> Result<ProviderBundle, ProviderError> {
    let oauth_err = match ClaudeOauthProvider.collect() {
        Ok(bundle) => return Ok(bundle),
        Err(err) => err,
    };
    eprintln!("[tokai] claude oauth failed ({oauth_err}); falling back to local cache");
    let local_err = match ClaudeLocalProvider.collect() {
        Ok(bundle) => return Ok(bundle),
        Err(err) => err,
    };
    let signals = account::load_account_signals();
    let has_plan_login = signals.organization_type.is_some()
        || signals.plan_display_name.is_some();
    if signals.has_api && !has_plan_login {
        return Ok(map::api_only_bundle("Claude Console API login"));
    }
    eprintln!("[tokai] claude local cache failed ({local_err})");
    Err(match oauth_err {
        ProviderError::Missing(_) => ProviderError::Missing(if claude_installed() {
            "Claude Code is installed but not signed in. Run claude /login.".into()
        } else {
            "Install Claude Code, then run claude /login.".into()
        }),
        other => other,
    })
}

/// Claude Code leaves `~/.claude/` or `~/.claude.json` behind once it has run.
fn claude_installed() -> bool {
    std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .is_some_and(|home| home.join(".claude").exists() || home.join(".claude.json").exists())
}
