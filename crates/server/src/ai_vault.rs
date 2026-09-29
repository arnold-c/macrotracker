//! Optional encrypted-at-rest credential vault. The key must come from
//! outside the repository (e.g. pass-cli); the vault file alone is useless.
use std::{fs, io::{self, Write}, path::{Path, PathBuf}};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::{Aead, AeadCore, OsRng, Payload}};

const MAGIC: &[u8] = b"FTAI1";
const CONTEXT: &[u8] = b"fitness-tracker AI credentials v1";

pub struct Vault { path: PathBuf, cipher: Aes256Gcm }

fn invalid(message: &'static str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, message) }

impl Vault {
    pub fn from_env() -> io::Result<Option<Self>> {
        let path = std::env::var_os("TRACKER_AI_VAULT_PATH").map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("env/ai-keys.ai-vault"));
        let Some(hex_key) = std::env::var_os("TRACKER_AI_VAULT_KEY") else {
            if path.exists() { return Err(invalid("AI vault exists but TRACKER_AI_VAULT_KEY is missing")); }
            return Ok(None);
        };
        let hex_key = hex_key.to_str().ok_or_else(|| invalid("AI vault key must be 64 hex characters"))?;
        Ok(Some(Self::new(path, hex_key)?))
    }

    pub(crate) fn new(path: PathBuf, hex_key: &str) -> io::Result<Self> {
        if hex_key.len() != 64 { return Err(invalid("AI vault key must be 64 hex characters")); }
        let mut key = [0_u8; 32];
        for (i, byte) in key.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex_key[i * 2..i * 2 + 2], 16)
                .map_err(|_| invalid("AI vault key must be 64 hex characters"))?;
        }
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| invalid("Invalid AI vault key"))?;
        key.fill(0);
        Ok(Self { path, cipher })
    }

    pub fn load(&self) -> io::Result<Option<Vec<u8>>> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err),
        };
        if bytes.len() < MAGIC.len() + 12 || !bytes.starts_with(MAGIC) {
            return Err(invalid("Unrecognized AI vault format"));
        }
        let nonce = Nonce::from_slice(&bytes[MAGIC.len()..MAGIC.len() + 12]);
        self.cipher.decrypt(nonce, Payload { msg: &bytes[MAGIC.len() + 12..], aad: CONTEXT })
            .map(Some).map_err(|_| invalid("Cannot decrypt AI vault: wrong key or damaged file"))
    }

    pub fn save(&self, plaintext: &[u8]) -> io::Result<()> {
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = self.cipher.encrypt(&nonce, Payload { msg: plaintext, aad: CONTEXT })
            .map_err(|_| invalid("Could not encrypt AI vault"))?;
        let parent = self.path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)] {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        temp.write_all(MAGIC)?;
        temp.write_all(&nonce)?;
        temp.write_all(&ciphertext)?;
        temp.as_file().sync_all()?;
        temp.persist(&self.path).map_err(|err| err.error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn encrypts_and_reopens_without_leaking_plaintext() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("env/keys.ai-vault");
        let vault = Vault::new(path.clone(), KEY).unwrap();
        assert!(vault.load().unwrap().is_none());
        vault.save(b"secret api key").unwrap();
        let file = fs::read(&path).unwrap();
        assert!(!file.windows(6).any(|w| w == b"secret"));
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
            assert_eq!(fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o077, 0);
        }
        assert_eq!(Vault::new(path.clone(), KEY).unwrap().load().unwrap().unwrap(), b"secret api key");
        let wrong = Vault::new(path.clone(), &"a".repeat(64)).unwrap();
        assert!(wrong.load().is_err());
        fs::write(&path, b"corrupt").unwrap();
        assert!(vault.load().is_err());
    }

    #[test]
    fn invalid_keys_are_rejected() {
        assert!(Vault::new(PathBuf::from("keys"), "not a key").is_err());
    }
}
