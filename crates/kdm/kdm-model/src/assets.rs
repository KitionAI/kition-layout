//! Placed files by reference (the kit asset standard): an `Asset` object is an asset reference
//! (kition-sdk KitModel M30: `asset`, `kition-asset:<sha256>`, with `mime`, `name` and `size`) with
//! the members that describe the bytes for the layout beside it (`pixels`, `page`, `link`); the
//! bytes are the host's (`asset.put`, `asset.get`) and are never in the KDM state or a change, and in a
//! `.klayout` file only as a package's copies ([`crate::file`]). The reference's prefix and hash are kition-kdm's ([`kition_kit::kdm::asset`]).
//!
//! The engine draws, exports and checks placed files from their bytes, so the bytes it has are
//! kept by hash while some document of this process still holds them ([`remember`], [`recall`]):
//! a KDM state read again (an undo, a peer's change, a file reopened) finds them there; the bytes
//! of a reference nobody here holds are asked of the host by the editor and handed back through
//! [`crate::LayoutSession::add_blobs`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};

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
