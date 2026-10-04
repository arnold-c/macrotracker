//! Ephemeral upload retention, separate from durable Library repair staging.
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

const TTL: Duration = Duration::from_secs(30 * 60);
const MAX_BYTES: usize = 128 * 1024 * 1024;
const MAX_OWNER_UPLOADS: usize = 2;

#[derive(Clone, PartialEq, Eq)]
struct Identity {
    database: PathBuf,
    user_id: String,
}
struct Upload {
    owner: Identity,
    bytes: Arc<Vec<u8>>,
    expires: Instant,
    busy: bool,
}
#[derive(Default)]
struct Store {
    uploads: HashMap<String, Upload>,
}
impl Store {
    fn prune(&mut self, now: Instant) {
        self.uploads
            .retain(|_, upload| upload.busy || upload.expires > now);
    }
    fn insert(&mut self, owner: Identity, bytes: Vec<u8>, now: Instant) -> Result<String, String> {
        self.prune(now);
        if self
            .uploads
            .values()
            .filter(|upload| upload.owner == owner)
            .count()
            >= MAX_OWNER_UPLOADS
        {
            return Err("Two workbook previews are already retained; wait for expiry before uploading another".into());
        }
        if self.uploads.len() >= 64 {
            return Err("Workbook preview storage is full; try again after expiry".into());
        }
        let used: usize = self.uploads.values().map(|upload| upload.bytes.len()).sum();
        if bytes.len() > 32 * 1024 * 1024 || used.saturating_add(bytes.len()) > MAX_BYTES {
            return Err("Workbook preview storage is full; try again after expiry".into());
        }
        let id = uuid::Uuid::now_v7().to_string();
        self.uploads.insert(
            id.clone(),
            Upload {
                owner,
                bytes: Arc::new(bytes),
                expires: now + TTL,
                busy: false,
            },
        );
        Ok(id)
    }
    fn acquire(
        &mut self,
        owner: &Identity,
        id: &str,
        now: Instant,
    ) -> Result<Arc<Vec<u8>>, String> {
        self.prune(now);
        let upload = self
            .uploads
            .get_mut(id)
            .filter(|upload| &upload.owner == owner && upload.expires > now)
            .ok_or("Workbook preview expired or unavailable; upload it again")?;
        if upload.busy {
            return Err("Workbook confirmation is already running".into());
        }
        upload.busy = true;
        Ok(upload.bytes.clone())
    }
}
fn store() -> &'static Mutex<Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(Store::default()))
}
pub(crate) fn retain(database: PathBuf, user_id: String, bytes: Vec<u8>) -> Result<String, String> {
    store()
        .lock()
        .map_err(|_| "Workbook preview storage unavailable")?
        .insert(Identity { database, user_id }, bytes, Instant::now())
}
pub(crate) struct Lease {
    id: String,
    pub bytes: Arc<Vec<u8>>,
}
impl Drop for Lease {
    fn drop(&mut self) {
        if let Ok(mut store) = store().lock() {
            if let Some(upload) = store.uploads.get_mut(&self.id) {
                upload.busy = false;
            }
            store.prune(Instant::now());
        }
    }
}
pub(crate) fn acquire(database: PathBuf, user_id: String, id: &str) -> Result<Lease, String> {
    let bytes = store()
        .lock()
        .map_err(|_| "Workbook preview storage unavailable")?
        .acquire(&Identity { database, user_id }, id, Instant::now())?;
    Ok(Lease {
        id: id.into(),
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn owner(user: &str) -> Identity {
        Identity {
            database: "synthetic.sqlite".into(),
            user_id: user.into(),
        }
    }
    #[test]
    fn global_entry_limit_is_bounded_even_for_empty_uploads() {
        let now = Instant::now();
        let mut store = Store::default();
        for index in 0..64 {
            store
                .insert(owner(&index.to_string()), vec![], now)
                .unwrap();
        }
        assert!(store.insert(owner("overflow"), vec![], now).is_err());
        assert!(
            store
                .insert(owner("after-expiry"), vec![], now + TTL)
                .is_ok()
        );
    }

    #[test]
    fn isolation_expiry_limits_and_concurrent_confirmation() {
        let now = Instant::now();
        let mut store = Store::default();
        let id = store.insert(owner("a"), vec![1, 2], now).unwrap();
        assert!(store.acquire(&owner("b"), &id, now).is_err());
        let mut other_database = owner("a");
        other_database.database = "other.sqlite".into();
        assert!(store.acquire(&other_database, &id, now).is_err());
        assert_eq!(
            store.acquire(&owner("a"), &id, now).unwrap().as_slice(),
            &[1, 2]
        );
        assert!(store.acquire(&owner("a"), &id, now).is_err());
        store.uploads.get_mut(&id).unwrap().busy = false;
        assert!(store.acquire(&owner("a"), &id, now + TTL).is_err());
        assert!(store.uploads.is_empty());
        store.insert(owner("a"), vec![], now).unwrap();
        store.insert(owner("a"), vec![], now).unwrap();
        assert!(store.insert(owner("a"), vec![], now).is_err());
        assert!(
            store
                .insert(owner("b"), vec![0; 32 * 1024 * 1024 + 1], now)
                .is_err()
        );
    }
}
