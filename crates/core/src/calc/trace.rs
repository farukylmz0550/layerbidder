//! Calculation trace — every result explains how it was computed.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One explained cost component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceEntry {
    /// Variable name, e.g. `electricity_cost`.
    pub name: String,
    /// Human-readable Turkish label.
    pub label: String,
    /// The formula expression that produced this value.
    pub expression: String,
    /// Computed value.
    pub value: f64,
}

/// Full result of a calculation: values plus an explanatory trace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CalculationResult {
    /// Every known variable (inputs and outputs), sorted by name.
    pub values: BTreeMap<String, f64>,
    /// Ordered explanation entries for computed outputs.
    pub trace: Vec<TraceEntry>,
}

impl CalculationResult {
    /// Look up a computed value.
    pub fn get(&self, name: &str) -> Option<f64> {
        self.values.get(name).copied()
    }
}
