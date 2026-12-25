//! The kit's fonts, read where its repository has them: for the tests that draw with no host to
//! bring them (feature `testing`). They are read at run time: a test build has one set of features
//! for every crate, and the executable it builds is to hold no more than the released one.

use std::path::Path;
use std::sync::OnceLock;

use kition_resources::RepositoryFiles;

/// Every font of the kit but the one compiled in, in the order of [`crate::to_come::PACKAGE`], by its
/// name there. Without a kition-resources checkout (`KITION_RESOURCES_DIR`, or the one beside the repository)
/// only the kit's own.
pub(crate) fn fonts() -> &'static [(&'static str, &'static [u8])] {
    static FONTS: OnceLock<Vec<(&'static str, &'static [u8])>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let files = RepositoryFiles::of(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")).ok();
        let read = |file: &str| files.as_ref()?.read(&format!("fonts/{file}")).ok();
        crate::to_come::PACKAGE.iter().filter_map(|font| Some((font.file, &*Box::leak(read(font.file)?.into_boxed_slice())))).collect()
    })
}
