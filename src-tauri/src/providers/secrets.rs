//! Read-only lookups in the OS credential store: macOS Keychain, Windows
//! Credential Manager, Linux Secret Service. Tokai never writes or deletes
//! another tool's entry.
//!
//! On macOS the first read asks the user to let Tokai use the entry; "Always
//! Allow" keeps it working after that.

/// The secret stored under `service` / `account`, or None when there is no
/// such entry or the store cannot be reached.
pub fn read(service: &str, account: &str) -> Option<String> {
    let entry = match keyring::Entry::new(service, account) {
        Ok(entry) => entry,
        Err(err) => {
            eprintln!("[tokai] keyring entry {service:?}: {err}");
            return None;
        }
    };
    match entry.get_password() {
        Ok(secret) => Some(secret),
        Err(keyring::Error::NoEntry) => None,
        Err(err) => {
            eprintln!("[tokai] keyring read {service:?}: {err}");
            None
        }
    }
}
