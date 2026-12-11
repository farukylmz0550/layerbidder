//! Per-slicer metadata adapters.
//!
//! Each slicer stores print information differently; every adapter converts
//! its own format into plain structs. The orchestrator in
//! [`crate::threemf::metadata`] merges the results.

pub mod model_meta;
pub mod project_settings;
pub mod slic3r_ini;
pub mod slice_info;
