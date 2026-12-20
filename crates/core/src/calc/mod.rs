//! Cost calculation engine.
//!
//! Every cost component is computed by calling into the configurable
//! [`crate::formula`] system — no formula is hardcoded here. Each result
//! carries a [`TraceEntry`] explaining how it was calculated.

pub mod engine;
pub mod quote;
pub mod trace;

pub use engine::{calculate, CalculationInput};
pub use quote::calculate_quote;
pub use trace::{CalculationResult, TraceEntry};
