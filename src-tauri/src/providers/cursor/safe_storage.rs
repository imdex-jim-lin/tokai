//! Cursor's sign-in when Cursor encrypts it at rest.
//!
//! Newer Cursor builds (`cursor.storage.authTokenEncryptionAtRest`) store the
//! token as `cursor-safe-storage:v1:<base64>` instead of plain text. The
//! payload is Electron safeStorage's: on Windows `v10`, a 12-byte nonce, then
//! AES-256-GCM ciphertext and tag, under a key kept in Cursor's `Local State`
//! file and protected for the signed-in Windows user (DPAPI).
//!
//! Read-only, like every other sign-in read: Tokai asks Windows to unprotect
//! the key in memory and writes nothing back.

use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;

use crate::providers::ProviderError;

const PREFIX: &str = "cursor-safe-storage:";
const UNREADABLE: &str =
    "Cursor keeps its sign-in encrypted on this computer, and Tokai could not read it.";

/// The usable token for a stored value: the value itself when Cursor stored
/// it plain, else the decrypted one. `cursor_dir` is Cursor's data folder
/// (the one holding `Local State`).
pub(super) fn token(stored: &str, cursor_dir: &Path) -> Result<String, ProviderError> {
    let Some(rest) = stored.strip_prefix(PREFIX) else {
        return Ok(stored.to_string());
    };
    let payload = rest
        .strip_prefix("v1:")
        .and_then(|b64| STANDARD.decode(b64.trim()).ok())
        .ok_or_else(|| {
            ProviderError::Auth(format!(
                "{UNREADABLE} Cursor uses a storage format Tokai does not know yet."
            ))
        })?;
    let key = master_key(cursor_dir)?;
    decrypt(&key, &payload)
        .ok_or_else(|| ProviderError::Auth(format!("{UNREADABLE} Open Cursor once and try again.")))
}

/// `v10` + nonce (12) + AES-256-GCM ciphertext and tag.
fn decrypt(key: &[u8], payload: &[u8]) -> Option<String> {
    let body = payload.strip_prefix(b"v10")?;
    if key.len() != 32 || body.len() < 12 + 16 {
        return None;
    }
    let (nonce, sealed) = body.split_at(12);
    let plain = Aes256Gcm::new_from_slice(key)
        .ok()?
        .decrypt(Nonce::from_slice(nonce), sealed)
        .ok()?;
    let token = String::from_utf8(plain).ok()?;
    let token = token.trim();
    (!token.is_empty()).then(|| token.to_string())
}

/// The safeStorage key from `Local State` (`os_crypt.encrypted_key`: base64 of
/// `DPAPI` + a blob only this Windows user can unprotect).
#[cfg(windows)]
fn master_key(cursor_dir: &Path) -> Result<Vec<u8>, ProviderError> {
    let fail = |why: &str| ProviderError::Auth(format!("{UNREADABLE} ({why})"));
    let text = std::fs::read_to_string(cursor_dir.join("Local State"))
        .map_err(|_| fail("Cursor's Local State file is missing"))?;
    let state: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| fail("Cursor's Local State file is damaged"))?;
    let wrapped = state
        .pointer("/os_crypt/encrypted_key")
        .and_then(|v| v.as_str())
        .and_then(|b64| STANDARD.decode(b64).ok())
        .ok_or_else(|| fail("Cursor's Local State file has no key"))?;
    let blob = wrapped
        .strip_prefix(b"DPAPI")
        .ok_or_else(|| fail("the key is not protected by Windows"))?;
    dpapi_unprotect(blob).ok_or_else(|| fail("Windows refused to unprotect the key"))
}

#[cfg(not(windows))]
fn master_key(_cursor_dir: &Path) -> Result<Vec<u8>, ProviderError> {
    Err(ProviderError::Auth(format!(
        "{UNREADABLE} Encrypted Cursor sign-ins are supported on Windows only for now."
    )))
}

#[cfg(windows)]
fn dpapi_unprotect(blob: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(blob.len()).ok()?,
        pbData: blob.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: `input` points at `blob` for the length given and is only read;
    // on success Windows allocates `output`, copied and freed below.
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        return None;
    }
    // SAFETY: Windows returned `cbData` readable bytes at `pbData`.
    let key = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    // SAFETY: `pbData` came from CryptUnprotectData, which asks for LocalFree.
    unsafe { LocalFree(output.pbData.cast()) };
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seal(key: &[u8; 32], token: &str) -> Vec<u8> {
        let nonce = [7u8; 12];
        let sealed = Aes256Gcm::new_from_slice(key)
            .unwrap()
            .encrypt(Nonce::from_slice(&nonce), token.as_bytes())
            .unwrap();
        [b"v10".as_slice(), &nonce, &sealed].concat()
    }

    #[test]
    fn a_plain_token_passes_through_untouched() {
        let dir = std::path::Path::new("no-such-folder");
        assert_eq!(token("a.b.c", dir).unwrap(), "a.b.c");
    }

    #[test]
    fn a_safe_storage_payload_decrypts_with_its_key() {
        let key = [9u8; 32];
        assert_eq!(
            decrypt(&key, &seal(&key, "a.b.c")).as_deref(),
            Some("a.b.c")
        );
    }

    #[test]
    fn a_wrong_key_or_a_damaged_payload_gives_nothing() {
        let key = [9u8; 32];
        let payload = seal(&key, "a.b.c");
        assert_eq!(decrypt(&[1u8; 32], &payload), None, "wrong key");
        let mut bent = payload.clone();
        *bent.last_mut().unwrap() ^= 1;
        assert_eq!(decrypt(&key, &bent), None, "damaged tag");
        assert_eq!(decrypt(&key, &payload[3..]), None, "no v10 marker");
        assert_eq!(decrypt(&key, b"v10short"), None, "too short");
        assert_eq!(decrypt(&key[..16], &payload), None, "short key");
    }

    #[test]
    fn an_unknown_format_is_an_error_not_a_token() {
        let dir = std::path::Path::new("no-such-folder");
        for stored in [
            "cursor-safe-storage:v2:AAAA",
            "cursor-safe-storage:v1:not base64!",
        ] {
            let err = token(stored, dir).expect_err("ciphertext was used as a token");
            assert!(matches!(err, ProviderError::Auth(_)));
            assert!(err.to_string().contains("encrypted"), "{err}");
        }
    }

    #[test]
    fn an_encrypted_sign_in_without_its_key_says_so() {
        let dir = std::env::temp_dir().join(format!("tokai-safe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let stored = format!(
            "cursor-safe-storage:v1:{}",
            STANDARD.encode(seal(&[9u8; 32], "a.b.c"))
        );
        let err = token(&stored, &dir).expect_err("no key, no token");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(matches!(err, ProviderError::Auth(_)));
        assert!(!err.to_string().contains("expired"), "{err}");
    }
}
