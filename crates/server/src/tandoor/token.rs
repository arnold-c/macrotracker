//! Tandoor API tokens sealed with AES-256-GCM. The key is derived from the
//! server vault key (`TRACKER_AI_VAULT_KEY`) with a purpose label, and the
//! user ID is authenticated data, so a sealed token only opens for its owner.
use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{io, sync::OnceLock};

type Key = [u8; 32];
static KEY: OnceLock<Option<Key>> = OnceLock::new();

/// Read the vault key once at startup. Without it, connections are unavailable
/// rather than kept in memory and lost on restart.
pub(crate) fn initialize() -> io::Result<()> {
    let key = match std::env::var("TRACKER_AI_VAULT_KEY") {
        Ok(hex) => Some(derive(&hex)?),
        Err(_) => None,
    };
    KEY.set(key)
        .map_err(|_| io::Error::other("Tandoor token key already initialized"))
}

fn derive(hex: &str) -> io::Result<Key> {
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "TRACKER_AI_VAULT_KEY must be 64 hex characters",
        ));
    }
    let mut hasher = Sha256::new();
    hasher.update(b"tracker tandoor token v1\0");
    hasher.update(hex.to_ascii_lowercase().as_bytes());
    Ok(hasher.finalize().into())
}

/// Tests use a fixed key instead of the environment.
fn key() -> Option<Key> {
    #[cfg(test)]
    let key = *KEY.get_or_init(|| Some([7; 32]));
    #[cfg(not(test))]
    let key = KEY.get().copied().flatten();
    key
}

pub(crate) fn available() -> bool {
    key().is_some()
}

pub(crate) fn seal(user_id: &str, token: &str) -> Option<String> {
    seal_with(&key()?, user_id, token)
}

pub(crate) fn open(user_id: &str, sealed: &str) -> Option<String> {
    open_with(&key()?, user_id, sealed)
}

fn seal_with(key: &Key, user_id: &str, token: &str) -> Option<String> {
    let nonce: [u8; 12] = rand::random();
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let sealed = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: token.as_bytes(),
                aad: user_id.as_bytes(),
            },
        )
        .ok()?;
    Some(STANDARD.encode([nonce.as_slice(), &sealed].concat()))
}

fn open_with(key: &Key, user_id: &str, sealed: &str) -> Option<String> {
    let bytes = STANDARD.decode(sealed).ok()?;
    if bytes.len() < 12 {
        return None;
    }
    let (nonce, ciphertext) = bytes.split_at(12);
    let plaintext = Aes256Gcm::new_from_slice(key)
        .ok()?
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: ciphertext,
                aad: user_id.as_bytes(),
            },
        )
        .ok()?;
    String::from_utf8(plaintext).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_tokens_open_only_for_their_owner_and_key() {
        let key = derive(&"ab".repeat(32)).unwrap();
        let sealed = seal_with(&key, "alice", "tda_secret").unwrap();
        assert!(!sealed.contains("tda_secret"));
        assert_eq!(open_with(&key, "alice", &sealed).unwrap(), "tda_secret");
        assert!(open_with(&key, "bob", &sealed).is_none());
        let other = derive(&"cd".repeat(32)).unwrap();
        assert!(open_with(&other, "alice", &sealed).is_none());
        assert_ne!(sealed, seal_with(&key, "alice", "tda_secret").unwrap());
        assert!(derive("short").is_err());
    }
}
