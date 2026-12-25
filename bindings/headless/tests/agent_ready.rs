//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through kition-sdk's shared check
//! (`kition_headless::agent_ready`), against the backend `kition-layout` serves over the Kit
//! Protocol, on the fixtures in `conformance/`.
#![allow(clippy::unwrap_used, clippy::panic)]

mod given_fonts;

use std::path::Path;

const MANIFEST: &str = include_str!("../../../kit.json");

#[test]
fn passes_the_shared_agent_ready_check() {
    given_fonts::give();
    let info = kition_layout::kit().unwrap();
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Err(failures) = kition_headless::agent_ready::check(MANIFEST, repo, || kition_layout::backend(&info)) {
        panic!("{failures:#?}");
    }
}
