//! Documentation of every formula variable and the embedded defaults.

/// Input variables provided by the calculation engine.
///
/// `(name, Turkish description)`
pub const FORMULA_VARIABLES: &[(&str, &str)] = &[
    ("filament_weight_g", "Baskıda kullanılan filament ağırlığı (gram)"),
    ("purge_waste_g", "Purge/fire malzemesi ağırlığı (gram)"),
    ("filament_price_per_kg", "Filament kilogram fiyatı"),
    ("power_watts", "Yazıcı güç tüketimi (watt)"),
    ("duration_hours", "Baskı süresi (saat)"),
    ("electricity_price", "Elektrik kilovat-saat fiyatı"),
    ("printer_purchase_price", "Yazıcı satın alma bedeli"),
    ("printer_lifetime_hours", "Yazıcı beklenen ömrü (baskı saati)"),
    ("amortization_rate", "Amortisman oranı (%0–100)"),
    ("waste_rate", "Fire oranı (%)"),
    ("profit_rate", "Kâr oranı (%)"),
    ("discount_rate", "Teklif iskonto oranı (%)"),
];

/// Outputs of the `[per_filament]` section (summed across filaments).
pub const PER_FILAMENT_OUTPUTS: &[(&str, &str)] = &[
    ("filament_weight_kg", "Filament ağırlığı (kg)"),
    ("filament_cost", "Filament maliyeti"),
    ("waste_cost", "Fire/purge maliyeti"),
];

/// Outputs of the `[formulas]` section.
pub const FORMULA_OUTPUTS: &[(&str, &str)] = &[
    ("electricity_cost", "Elektrik maliyeti"),
    ("amortization_cost", "Amortisman maliyeti"),
    ("total_cost", "Toplam baskı maliyeti (kâr hariç)"),
    ("profit_amount", "Kâr tutarı"),
    ("selling_price", "Önerilen satış fiyatı"),
    ("discount_amount", "İskonto tutarı"),
    ("final_price", "Teklif fiyatı (iskonto sonrası)"),
];

/// All documented names for UI help panes.
pub fn all_documented() -> impl Iterator<Item = (&'static str, &'static str)> {
    FORMULA_VARIABLES
        .iter()
        .chain(PER_FILAMENT_OUTPUTS.iter())
        .chain(FORMULA_OUTPUTS.iter())
        .copied()
}

/// The embedded default formula set.
pub fn default_formulas_toml() -> &'static str {
    include_str!("../../../../formulas/default.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_toml_is_nonempty() {
        assert!(!default_formulas_toml().trim().is_empty());
    }
}
