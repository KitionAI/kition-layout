//! Placed files by reference (the kit asset standard): an `Asset` object stores
//! `ref: "kition-asset:<sha256>"` with the properties of the reference (`mime`, `size`, `name`,
//! `pixels`, `page`, `link`); the bytes are the host's (`asset.put`, `asset.get`) and are never in
//! the replica, a change or a `.klayout` file.
//!
//! The engine draws, exports and checks placed files from their bytes, so the bytes it has are
//! kept by hash while some document of this process still holds them ([`remember`], [`recall`]):
//! a replica read again (an undo, a peer's change, a file reopened) finds them there; the bytes
//! of a reference nobody here holds are asked of the host by the editor and handed back through
//! [`crate::LayoutSession::add_blobs`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// The prefix of a reference (`ASSET_REF_PREFIX` of the Kit UI protocol).
pub const ASSET_REF_PREFIX: &str = "kition-asset:";

/// `kition-asset:<hash>`.
pub fn asset_ref(hash: &str) -> String {
    format!("{ASSET_REF_PREFIX}{hash}")
}

/// The hash a reference names: 64 lower-case hex digits after the prefix.
pub fn asset_hash_of(reference: &str) -> Option<&str> {
    let hash = reference.strip_prefix(ASSET_REF_PREFIX)?;
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then_some(hash)
}

fn known() -> &'static Mutex<HashMap<String, Weak<[u8]>>> {
    static KNOWN: OnceLock<Mutex<HashMap<String, Weak<[u8]>>>> = OnceLock::new();
    KNOWN.get_or_init(Mutex::default)
}

/// Keeps `bytes` findable by `hash` while anything holds them.
pub fn remember(hash: &str, bytes: &Arc<[u8]>) {
    if let Ok(mut known) = known().lock() {
        known.retain(|_, weak| weak.strong_count() > 0);
        known.insert(hash.to_owned(), Arc::downgrade(bytes));
    }
}

/// The bytes of `hash` some document of this process still holds.
pub fn recall(hash: &str) -> Option<Arc<[u8]>> {
    known().lock().ok()?.get(hash)?.upgrade()
}
