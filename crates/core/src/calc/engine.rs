//! The cost calculation engine.
//!
//! The engine knows *how to assemble inputs* and *how to explain results*;
//! the actual arithmetic comes from the user-editable formula set, so no
//! formula is hardcoded here.

use std::collections::BTreeMap;

use crate::error::CoreError;
use crate::formula::{EvaluationContext, FormulaSet};
use crate::model::{PrinterProfile, PrintFilamentUsage};

use super::trace::{CalculationResult, TraceEntry};

/// Everything needed to calculate one print.
#[derive(Debug, Clone)]
pub struct CalculationInput {
    pub printer: PrinterProfile,
    pub duration_hours: f64,
    /// Electricity price per kWh (from settings).
    pub electricity_price: f64,
    /// Waste allowance in percent (from settings).
    pub waste_rate: f64,
    /// Profit margin in percent (from settings).
    pub profit_rate: f64,
    pub filaments: Vec<PrintFilamentUsage>,
}

/// Calculate the full cost breakdown for a print.
///
/// 1. Builds engine inputs from the printer profile and settings.
/// 2. Evaluates `[per_filament]` formulas once per filament and sums the
///    outputs (supports multi-filament prints).
/// 3. Evaluates `[formulas]` once for the whole print.
/// 4. Produces a trace explaining every output.
pub fn calculate(input: &CalculationInput, formulas: &FormulaSet) -> Result<CalculationResult, CoreError> {
    if input.filaments.is_empty() {
        return Err(CoreError::Calculation(
            "at least one filament is required".into(),
        ));
    }
    if !(0.0..=100.0).contains(&input.waste_rate) || !(0.0..=100.0).contains(&input.profit_rate) {
        return Err(CoreError::Calculation(
            "waste and profit rates must be within 0–100%".into(),
        ));
    }

    let base = base_inputs(input);

    // --- Per-filament section: evaluate per filament, sum the outputs ---
    let mut aggregates: BTreeMap<String, f64> = BTreeMap::new();
    for usage in &input.filaments {
        let mut ctx = base.clone();
        ctx.insert("filament_weight_g".into(), usage.weight_g);
        ctx.insert("purge_waste_g".into(), usage.purge_waste_g);
        ctx.insert("filament_price_per_kg".into(), usage.price_per_kg);

        let per = formulas
            .evaluate_per_filament(&ctx)
            .map_err(|e| CoreError::Calculation(format!("filament '{}': {e}", usage.filament_name)))?;

        for name in formulas.per_filament.formulas.iter().map(|f| &f.name) {
            if let Some(v) = per.get(name) {
                *aggregates.entry(name.clone()).or_default() += v;
            }
        }
    }

    // --- Print-level section ---
    let mut all = base;
    all.extend(aggregates.clone());
    let outputs = formulas.evaluate(&all)?;

    // --- Assemble result values (inputs + aggregates + outputs) ---
    let mut values: BTreeMap<String, f64> = BTreeMap::new();
    values.extend(base_inputs(input));
    values.extend(aggregates);
    values.extend(outputs);

    // --- Trace ---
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

/// Engine-provided inputs shared by both formula sections.
fn base_inputs(input: &CalculationInput) -> EvaluationContext {
    let total_weight: f64 = input.filaments.iter().map(|f| f.weight_g).sum();
    let weighted_price: f64 = if total_weight > 0.0 {
        input
            .filaments
            .iter()
            .map(|f| f.weight_g * f.price_per_kg)
            .sum::<f64>()
            / total_weight
    } else {
        0.0
    };

    let mut m = EvaluationContext::new();
    m.insert("filament_weight_g".into(), total_weight);
    m.insert(
        "purge_waste_g".into(),
        input.filaments.iter().map(|f| f.purge_waste_g).sum(),
    );
    m.insert("filament_price_per_kg".into(), weighted_price);
    m.insert("power_watts".into(), input.printer.power_watts);
    m.insert("duration_hours".into(), input.duration_hours);
    m.insert("electricity_price".into(), input.electricity_price);
    m.insert(
        "printer_purchase_price".into(),
        input.printer.purchase_price,
    );
    m.insert("printer_lifetime_hours".into(), input.printer.lifetime_hours);
    m.insert("amortization_rate".into(), input.printer.amortization_rate);
    m.insert("waste_rate".into(), input.waste_rate);
    m.insert("profit_rate".into(), input.profit_rate);
    // Plain prints carry no discount; quotes override this value.
    m.insert("discount_rate".into(), 0.0);
    m
}

pub(crate) fn label_for(name: &str) -> String {
    crate::formula::schema::all_documented()
        .find(|(n, _)| *n == name)
        .map(|(_, desc)| desc.to_string())
        .unwrap_or_else(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::parse_formulas;
    use crate::formula::schema::default_formulas_toml;
    use crate::model::PrinterProfile;

    fn printer() -> PrinterProfile {
        PrinterProfile {
            id: None,
            name: "Test Printer".into(),
            power_watts: 200.0,
            purchase_price: 12000.0,
            lifetime_hours: 10000.0,
            amortization_rate: 100.0,
            other_params: Default::default(),
        }
    }

    fn filament(name: &str, grams: f64, price: f64) -> PrintFilamentUsage {
        PrintFilamentUsage {
            filament_id: None,
            filament_name: name.into(),
            weight_g: grams,
            purge_waste_g: 0.0,
            price_per_kg: price,
        }
    }

    fn input() -> CalculationInput {
        CalculationInput {
            printer: printer(),
            duration_hours: 5.0,
            electricity_price: 3.0,
            waste_rate: 5.0,
            profit_rate: 30.0,
            filaments: vec![filament("PLA", 100.0, 400.0)],
        }
    }

    fn formulas() -> FormulaSet {
        parse_formulas(default_formulas_toml()).expect("defaults valid")
    }

    #[test]
    fn single_filament_calculation_is_correct() {
        let result = calculate(&input(), &formulas()).unwrap();
        assert!((result.get("filament_cost").unwrap() - 40.0).abs() < 1e-9);
        assert!((result.get("electricity_cost").unwrap() - 3.0).abs() < 1e-9);
        assert!((result.get("amortization_cost").unwrap() - 6.0).abs() < 1e-9);
        // total: 40 + 2 + 3 + 6 = 51
        assert!((result.get("total_cost").unwrap() - 51.0).abs() < 1e-9);
        assert!((result.get("selling_price").unwrap() - 66.3).abs() < 1e-9);
    }

    #[test]
    fn multi_filament_sums_costs() {
        let mut inp = input();
        inp.filaments = vec![
            filament("PLA", 100.0, 400.0),  // 40
            filament("PETG", 50.0, 600.0),  // 30
        ];
        let result = calculate(&inp, &formulas()).unwrap();
        // 40 + 30 = 70 filament, waste 5% → 3.5
        assert!((result.get("filament_cost").unwrap() - 70.0).abs() < 1e-9);
        assert!((result.get("waste_cost").unwrap() - 3.5).abs() < 1e-9);
        // total: 70 + 3.5 + 3 + 6 = 82.5
        assert!((result.get("total_cost").unwrap() - 82.5).abs() < 1e-9);
    }

    #[test]
    fn trace_explains_every_output() {
        let result = calculate(&input(), &formulas()).unwrap();
        assert!(!result.trace.is_empty());
        for entry in &result.trace {
            assert!(!entry.expression.is_empty(), "{} has no expression", entry.name);
            assert!(!entry.label.is_empty());
        }
        let total = result.trace.iter().find(|t| t.name == "total_cost").unwrap();
        assert!(total.expression.contains("filament_cost"));
    }

    #[test]
    fn rejects_empty_filaments() {
        let mut inp = input();
        inp.filaments.clear();
        assert!(calculate(&inp, &formulas()).is_err());
    }
}
