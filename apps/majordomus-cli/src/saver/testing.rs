//! What the saver's tests draw with: the scenes the tool ships, loaded as it loads them.

use std::sync::Arc;

use crate::capability::{builtin, scripted};

/// Every shipped scene; a definition that does not hold fails the test that asked.
pub(crate) fn scenes() -> Vec<Arc<scripted::Scripted>> {
    let share = crate::synthetic::crate_share();
    let modules = builtin::modules();
    let callable = modules.iter().flat_map(|m| &m.capabilities);
    let loaded = scripted::load(
        Some(&share),
        std::path::Path::new("/nonexistent"),
        callable.map(|e| &e.capability),
        true,
    );
    assert!(loaded.diagnostics.is_empty(), "{:#?}", loaded.diagnostics);
    let of = |s: &Arc<scripted::Scripted>| s.implements() == Some(super::scene::CONTRACT);
    loaded.scripted.into_iter().filter(of).collect()
}
