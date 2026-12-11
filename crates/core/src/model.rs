//! Plain data types shared across the application.
//!
//! These are UI-free value objects. They intentionally carry no behavior
//! beyond light validation helpers — business rules live in `calc`.

use serde::{Deserialize, Serialize};

/// A 3D printer profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrinterProfile {
    pub id: Option<i64>,
    pub name: String,
    /// Power consumption in watts (used for electricity cost).
    pub power_watts: f64,
    /// Purchase price of the printer.
    pub purchase_price: f64,
    /// Expected lifetime in printing hours.
    pub lifetime_hours: f64,
    /// How much of the purchase price is amortized over the lifetime (0–100%).
    pub amortization_rate: f64,
    /// Additional printer-specific parameters for formulas.
    pub other_params: serde_json::Map<String, serde_json::Value>,
}

/// A filament type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Filament {
    pub id: Option<i64>,
    pub name: String,
    pub material: String,
    /// Price per kilogram.
    pub price_per_kg: f64,
    /// Spool size in grams, if known.
    pub spool_grams: Option<f64>,
    /// Material density in g/cm³, if known (enables volume-based calcs).
    pub density_g_cm3: Option<f64>,
    pub color: Option<String>,
}

/// Filament usage within a single print (snapshot semantics).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrintFilamentUsage {
    pub filament_id: Option<i64>,
    pub filament_name: String,
    /// Filament consumed by the model itself, in grams.
    pub weight_g: f64,
    /// Purge / waste material in grams.
    pub purge_waste_g: f64,
    /// Price per kg at the time of the calculation.
    pub price_per_kg: f64,
}

/// A saved print calculation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrintRecord {
    pub id: Option<i64>,
    pub title: String,
    pub printer_id: Option<i64>,
    pub batch_id: Option<i64>,
    /// Estimated print duration in hours.
    pub duration_hours: Option<f64>,
    /// Path of the imported 3MF file, if any.
    pub source_3mf: Option<String>,
    pub notes: Option<String>,
    pub filaments: Vec<PrintFilamentUsage>,
    /// The full calculation snapshot (inputs + results + trace).
    pub calculation: crate::calc::CalculationResult,
    pub created_at: String,
    pub updated_at: String,
}

/// A batch of prints for combined cost calculation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Batch {
    pub id: Option<i64>,
    pub name: String,
    pub notes: Option<String>,
    pub created_at: String,
}

/// Application-wide settings (currency, theme, electricity price, …).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    pub currency: String,
    pub electricity_price: f64,
    pub theme: ThemePreference,
    pub formula_path: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            currency: "TRY".to_string(),
            electricity_price: 0.0,
            theme: ThemePreference::System,
            formula_path: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreference {
    Light,
    Dark,
    System,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_default_currency_is_try() {
        assert_eq!(AppSettings::default().currency, "TRY");
    }
}
