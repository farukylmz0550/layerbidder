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
    #[serde(default)]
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

/// A customer quote derived from a saved print.
///
/// The profit rate defaults from settings and can be adjusted per quote;
/// the discount is entered by hand. The final price comes from the formula
/// set, and the calculation snapshot is stored so the quote stays truthful
/// if profiles or formulas change later.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    pub id: Option<i64>,
    pub title: String,
    pub customer: Option<String>,
    /// The print this quote was derived from (snapshot survives deletion).
    pub print_id: Option<i64>,
    pub discount_rate: f64,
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
    /// UI language code (`tr`, `en`, `es`, `de`, `fr`, `ru`).
    pub language: String,
    pub electricity_price: f64,
    /// Waste allowance in percent applied to material costs (0–100).
    pub waste_rate: f64,
    /// Profit margin in percent added on top of the total cost (0–100).
    pub profit_rate: f64,
    pub theme: ThemePreference,
    pub formula_path: Option<String>,
    /// Company info shown on reports; edited once in settings, then
    /// persisted forever.
    pub company_name: String,
    pub company_address: String,
    /// Vergi dairesi / vergi numarası.
    pub company_tax_id: String,
    pub company_phone: String,
    pub company_email: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            currency: "TRY".to_string(),
            language: "tr".to_string(),
            electricity_price: 0.0,
            waste_rate: 5.0,
            profit_rate: 30.0,
            theme: ThemePreference::System,
            formula_path: None,
            company_name: String::new(),
            company_address: String::new(),
            company_tax_id: String::new(),
            company_phone: String::new(),
            company_email: String::new(),
        }
    }
}

impl AppSettings {
    /// Read a company field by index (0=name, 1=address, 2=tax_id,
    /// 3=phone, 4=email). Used by the settings form rows.
    pub fn company_field(&self, index: u8) -> &str {
        match index {
            0 => &self.company_name,
            1 => &self.company_address,
            2 => &self.company_tax_id,
            3 => &self.company_phone,
            _ => &self.company_email,
        }
    }

    /// Write a company field by index (see [`Self::company_field`]).
    pub fn set_company_field(&mut self, index: u8, value: String) {
        match index {
            0 => self.company_name = value,
            1 => self.company_address = value,
            2 => self.company_tax_id = value,
            3 => self.company_phone = value,
            _ => self.company_email = value,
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
