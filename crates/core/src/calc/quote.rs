//! Quote pricing: apply a discount to an already-calculated print.
//!
//! A quote re-evaluates the `[formulas]` section with the saved print
//! snapshot as inputs plus a `discount_rate` override, so the discount
//! math also lives in the user-editable TOML file (no hardcoded formula).

use crate::error::CoreError;
use crate::formula::FormulaSet;

use super::engine::label_for;
use super::trace::{CalculationResult, TraceEntry};

/// Recalculate `base` (a saved print snapshot) with `discount_rate`
/// applied. Returns the full result with the new trace.
pub fn calculate_quote(
    base: &CalculationResult,
    discount_rate: f64,
    formulas: &FormulaSet,
) -> Result<CalculationResult, CoreError> {
    if !(0.0..=100.0).contains(&discount_rate) {
        return Err(CoreError::Calculation(
            "iskonto oranı %0–100 aralığında olmalı".into(),
        ));
    }
    if base.values.is_empty() {
        return Err(CoreError::Calculation(
            "teklif için hesaplanmış bir baskı gerekli".into(),
        ));
    }

    // Snapshots store a sorted map; the evaluator works on a hash map.
    let mut context: crate::formula::EvaluationContext = base
        .values
        .iter()
        .map(|(name, value)| (name.clone(), *value))
        .collect();
    context.insert("discount_rate".into(), discount_rate);

    let outputs = formulas.evaluate(&context)?;

    let mut values: std::collections::BTreeMap<String, f64> =
        context.into_iter().collect();
    values.extend(outputs);

    let trace = formulas
        .formula_names()
        .into_iter()
        .filter_map(|name| {
            let value = values.get(&name).copied()?;
            Some(TraceEntry {
                label: label_for(&name),
                expression: formulas.expression_of(&name)?.to_string(),
                name,
                value,
            })
        })
        .collect();

    Ok(CalculationResult { values, trace })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calc::{calculate, CalculationInput};
    use crate::formula::parse_formulas;
    use crate::formula::schema::default_formulas_toml;
    use crate::model::{PrinterProfile, PrintFilamentUsage};

    fn print_result() -> CalculationResult {
        let input = CalculationInput {
            printer: PrinterProfile {
                id: None,
                name: "Test".into(),
                power_watts: 200.0,
                purchase_price: 12000.0,
                lifetime_hours: 10000.0,
                amortization_rate: 100.0,
                other_params: Default::default(),
            },
            duration_hours: 5.0,
            electricity_price: 3.0,
            waste_rate: 5.0,
            profit_rate: 30.0,
            filaments: vec![PrintFilamentUsage {
                filament_id: None,
                filament_name: "PLA".into(),
                weight_g: 100.0,
                purge_waste_g: 0.0,
                price_per_kg: 400.0,
            }],
        };
        calculate(&input, &formulas()).unwrap()
    }

    fn formulas() -> FormulaSet {
        parse_formulas(default_formulas_toml()).unwrap()
    }

    #[test]
    fn discount_reduces_the_selling_price() {
        let base = print_result();
        let selling = base.get("selling_price").unwrap();

        let quoted = calculate_quote(&base, 10.0, &formulas()).unwrap();
        let discount = quoted.get("discount_amount").unwrap();
        let final_price = quoted.get("final_price").unwrap();

        assert!((discount - selling * 0.10).abs() < 1e-9);
        assert!((final_price - selling * 0.90).abs() < 1e-9);
    }

    #[test]
    fn zero_discount_keeps_the_price() {
        let base = print_result();
        let quoted = calculate_quote(&base, 0.0, &formulas()).unwrap();
        assert!(
            (quoted.get("final_price").unwrap() - base.get("selling_price").unwrap()).abs() < 1e-9
        );
    }

    #[test]
    fn out_of_range_discount_is_rejected() {
        let base = print_result();
        assert!(calculate_quote(&base, -1.0, &formulas()).is_err());
        assert!(calculate_quote(&base, 101.0, &formulas()).is_err());
    }

    #[test]
    fn empty_snapshot_is_rejected() {
        let empty = CalculationResult::default();
        assert!(calculate_quote(&empty, 5.0, &formulas()).is_err());
    }
}
