//! What several modules of the `pins` program share (WP0.12).

use std::sync::OnceLock;

use sf_model_gen::kit::Model;

/// Every model of the set (`sf_model_gen::set::all`), built once per test run and only read.
/// `generator.rs` does not use it: its second build is the determinism check.
pub fn model_set() -> &'static [Model] {
    static M: OnceLock<Vec<Model>> = OnceLock::new();
    M.get_or_init(sf_model_gen::set::all)
}
