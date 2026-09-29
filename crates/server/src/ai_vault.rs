//! Age-encrypted credential vault under .env/. The Proton Pass master key is
//! supplied at launch; legacy AES-GCM files are migrated without plaintext files.
use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use age::secrecy::SecretString;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

const LEGACY_MAGIC: &[u8] = b"FTAI1";
const LEGACY_CONTEXT: &[u8] = b"fitness-tracker AI credentials v1";

pub struct Vault {
    path: PathBuf,
    key: SecretString,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

impl Vault {
    pub fn from_env() -> io::Result<Option<Self>> {
        let configured = std::env::var_os("TRACKER_AI_VAULT_PATH").map(PathBuf::from);
        let path = configured.unwrap_or_else(|| PathBuf::from(".env/ai-keys.age"));
        // Honour an old path override as the migration source, writing age
        // to the same directory with a .age extension.
        let path = if path.extension().is_some_and(|ext| ext == "ai-vault") {
            path.with_extension("age")
        } else {
            path
        };
        let legacy = legacy_path(&path)?;
        let Some(hex_key) = std::env::var_os("TRACKER_AI_VAULT_KEY") else {
            if path.exists() || legacy.is_some() {
                return Err(invalid(
                    "AI vault exists but TRACKER_AI_VAULT_KEY is missing",
                ));
            }
            return Ok(None);
        };
        let hex_key = hex_key
            .to_str()
            .ok_or_else(|| invalid("AI vault key must be 64 hex characters"))?;
        Ok(Some(Self::new(path, hex_key, legacy)?))
    }

    pub(crate) fn new(path: PathBuf, hex_key: &str, legacy: Option<PathBuf>) -> io::Result<Self> {
        if hex_key.len() != 64 || !hex_key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid("AI vault key must be 64 hex characters"));
        }
        let vault = Self {
            path,
            key: SecretString::from(hex_key.to_owned()),
        };
        if !vault.path.exists() {
            if let Some(legacy) = legacy {
                let plaintext = read_legacy(&legacy, hex_key)?;
                vault.save(&plaintext)?;
                // Verify the age file before removing the old vault.
                if vault.load()?.as_deref() != Some(plaintext.as_slice()) {
                    return Err(invalid("AI vault migration verification failed"));
                }
                fs::remove_file(legacy)?;
            }
        }
        Ok(vault)
    }

    pub fn load(&self) -> io::Result<Option<Vec<u8>>> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err),
        };
        age::decrypt(&age::scrypt::Identity::new(self.key.clone()), &bytes)
            .map(Some)
            .map_err(|_| invalid("Cannot decrypt AI age vault: wrong key or damaged file"))
    }

    pub fn save(&self, plaintext: &[u8]) -> io::Result<()> {
        let ciphertext = age::encrypt(&age::scrypt::Recipient::new(self.key.clone()), plaintext)
            .map_err(|_| invalid("Could not encrypt AI age vault"))?;
        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        temp.write_all(&ciphertext)?;
        temp.as_file().sync_all()?;
        temp.persist(&self.path).map_err(|err| err.error)?;
        Ok(())
    }
}

fn legacy_path(path: &Path) -> io::Result<Option<PathBuf>> {
    if path.exists() {
        return Ok(None);
    }
    let candidates = [
        path.with_extension("ai-vault"),
        PathBuf::from("env/ai-keys.ai-vault"),
        PathBuf::from(".env/ai-keys.ai-vault"),
    ];
    let mut found = None;
    for candidate in candidates {
        if candidate.exists() && found.as_ref() != Some(&candidate) {
            if found.is_some() {
                return Err(invalid(
                    "Multiple old AI vaults found; set TRACKER_AI_VAULT_PATH",
                ));
            }
            found = Some(candidate);
        }
    }
    Ok(found)
}

fn read_legacy(path: &Path, hex_key: &str) -> io::Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    if bytes.len() < LEGACY_MAGIC.len() + 12 || !bytes.starts_with(LEGACY_MAGIC) {
        return Err(invalid("Unrecognized old AI vault format"));
    }
    let mut key = [0_u8; 32];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex_key[i * 2..i * 2 + 2], 16)
            .map_err(|_| invalid("Invalid AI vault key"))?;
    }
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| invalid("Invalid AI vault key"))?;
    key.fill(0);
    cipher
        .decrypt(
            Nonce::from_slice(&bytes[LEGACY_MAGIC.len()..LEGACY_MAGIC.len() + 12]),
            Payload {
                msg: &bytes[LEGACY_MAGIC.len() + 12..],
                aad: LEGACY_CONTEXT,
            },
        )
        .map_err(|_| invalid("Cannot decrypt old AI vault: wrong key or damaged file"))
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn encrypts_age_file_and_reopens_without_leaking_plaintext() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".env/ai-keys.age");
        let vault = Vault::new(path.clone(), KEY, None).unwrap();
        assert!(vault.load().unwrap().is_none());
        vault.save(b"secret api key").unwrap();
        let file = fs::read(&path).unwrap();
        assert!(file.starts_with(b"age-encryption.org/v1\n"));
        assert!(!file.windows(6).any(|w| w == b"secret"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
            assert_eq!(
                fs::metadata(path.parent().unwrap())
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o077,
                0
            );
        }
        assert_eq!(
            Vault::new(path.clone(), KEY, None)
                .unwrap()
                .load()
                .unwrap()
                .unwrap(),
            b"secret api key"
        );
        let wrong = Vault::new(path.clone(), &"a".repeat(64), None).unwrap();
        assert!(wrong.load().is_err());
        fs::write(&path, b"corrupt").unwrap();
        assert!(vault.load().is_err());
    }

    #[test]
    fn migrates_old_vault_without_losing_keys_or_writing_plaintext() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("env/ai-keys.ai-vault");
        let new = dir.path().join(".env/ai-keys.age");
        fs::create_dir(old.parent().unwrap()).unwrap();
        let key: Vec<u8> = (0..32)
            .map(|i| u8::from_str_radix(&KEY[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
        let nonce = [3u8; 12];
        let ciphertext = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: b"saved tokens",
                    aad: LEGACY_CONTEXT,
                },
            )
            .unwrap();
        let old_file = [LEGACY_MAGIC, &nonce, &ciphertext].concat();
        fs::write(&old, old_file).unwrap();
        assert!(Vault::new(new.clone(), &"a".repeat(64), Some(old.clone())).is_err());
        assert!(old.exists() && !new.exists());
        let vault = Vault::new(new.clone(), KEY, Some(old.clone())).unwrap();
        assert!(!old.exists());
        assert!(
            fs::read(&new)
                .unwrap()
                .starts_with(b"age-encryption.org/v1\n")
        );
        assert_eq!(vault.load().unwrap().unwrap(), b"saved tokens");
    }

    #[test]
    fn invalid_keys_are_rejected() {
        assert!(Vault::new(PathBuf::from("keys"), "not a key", None).is_err());
    }
}
