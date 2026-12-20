//! Safe evaluation of compiled formulas.
//!
//! Nothing here executes shell commands or arbitrary code: expressions are
//! pure arithmetic trees built by `evalexpr` and evaluated against a numeric
//! context of known variables.

use std::collections::HashMap;

use evalexpr::{ContextWithMutableVariables, DefaultNumericTypes, EvalexprError, HashMapContext, Node, Value};

use crate::error::CoreError;

/// One compiled formula: pre-parsed tree plus provenance for traces.
#[derive(Debug)]
pub struct CompiledFormula {
    pub name: String,
    pub expression: String,
    /// Names of other formulas this one references.
    pub deps: Vec<String>,
    pub tree: Node<DefaultNumericTypes>,
}

/// An ordered group of formulas (dependencies first).
#[derive(Debug, Default)]
pub struct FormulaSection {
    pub formulas: Vec<CompiledFormula>,
}

/// A validated, ready-to-evaluate formula configuration.
#[derive(Debug, Default)]
pub struct FormulaSet {
    pub per_filament: FormulaSection,
    pub formulas: FormulaSection,
}

/// Numeric inputs for one evaluation, keyed by variable name.
pub type EvaluationContext = HashMap<String, f64>;

impl FormulaSet {
    /// Evaluate the `[per_filament]` section for a single filament.
    pub fn evaluate_per_filament(&self, inputs: &EvaluationContext) -> Result<EvaluationContext, CoreError> {
        evaluate_section(&self.per_filament, inputs)
    }

    /// Evaluate the `[formulas]` section (print-level).
    ///
    /// `inputs` must contain the engine inputs plus the aggregated
    /// per-filament outputs (`filament_cost`, `waste_cost`, …).
    pub fn evaluate(&self, inputs: &EvaluationContext) -> Result<EvaluationContext, CoreError> {
        evaluate_section(&self.formulas, inputs)
    }

    /// The original expression for `name`, used to build calculation traces.
    pub fn expression_of(&self, name: &str) -> Option<&str> {
        self.per_filament
            .formulas
            .iter()
            .chain(self.formulas.formulas.iter())
            .find(|f| f.name == name)
            .map(|f| f.expression.as_str())
    }

    /// Names of all formulas in evaluation order (per-filament first).
    pub fn formula_names(&self) -> Vec<String> {
        self.per_filament
            .formulas
            .iter()
            .chain(self.formulas.formulas.iter())
            .map(|f| f.name.clone())
            .collect()
    }
}

fn evaluate_section(
    section: &FormulaSection,
    inputs: &EvaluationContext,
) -> Result<EvaluationContext, CoreError> {
    let mut ctx = HashMapContext::<DefaultNumericTypes>::new();
    for (name, value) in inputs {
        ctx.set_value(name.clone(), Value::from_float(*value))
            .map_err(|e| CoreError::FormulaEval(format!("{name}: {e}")))?;
    }

    let mut results = inputs.clone();
    for formula in &section.formulas {
        let value = formula
            .tree
            .eval_number_with_context(&ctx)
            .map_err(|e| match &e {
                EvalexprError::VariableIdentifierNotFound(var) => CoreError::FormulaInvalid(format!(
                    "formula '{}': variable '{}' was not provided",
                    formula.name, var
                )),
                _ => CoreError::FormulaEval(format!("formula '{}': {e}", formula.name)),
            })?;

        if !value.is_finite() {
            return Err(CoreError::FormulaEval(format!(
                "formula '{}': result is infinite or NaN (possible division by zero)",
                formula.name
            )));
        }

        ctx.set_value(formula.name.clone(), Value::from_float(value))
            .map_err(|e| CoreError::FormulaEval(format!("{}: {e}", formula.name)))?;
        results.insert(formula.name.clone(), value);
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::parse_formulas;
    use crate::formula::schema::default_formulas_toml;

    fn default_set() -> FormulaSet {
        parse_formulas(default_formulas_toml()).expect("defaults valid")
    }

    fn base_inputs() -> EvaluationContext {
        let mut m = EvaluationContext::new();
        m.insert("filament_weight_g".into(), 100.0);
        m.insert("purge_waste_g".into(), 5.0);
        m.insert("filament_price_per_kg".into(), 400.0);
        m.insert("power_watts".into(), 200.0);
        m.insert("duration_hours".into(), 5.0);
        m.insert("electricity_price".into(), 3.0);
        m.insert("printer_purchase_price".into(), 12000.0);
        m.insert("printer_lifetime_hours".into(), 10000.0);
        m.insert("amortization_rate".into(), 100.0);
        m.insert("waste_rate".into(), 5.0);
        m.insert("profit_rate".into(), 30.0);
        m.insert("discount_rate".into(), 0.0);
        m
    }

    #[test]
    fn default_formulas_produce_expected_numbers() {
        let set = default_set();
        let inputs = base_inputs();

        let per = set.evaluate_per_filament(&inputs).unwrap();
        // 100 g = 0.1 kg × 400 = 40
        assert!((per["filament_cost"] - 40.0).abs() < 1e-9);
        // purge 5 g → 0.005 × 400 = 2, waste 5% of 40 = 2 → 4
        assert!((per["waste_cost"] - 4.0).abs() < 1e-9);

        let mut all = inputs.clone();
        all.insert("filament_cost".into(), per["filament_cost"]);
        all.insert("waste_cost".into(), per["waste_cost"]);
        let out = set.evaluate(&all).unwrap();

        // electricity: 0.2 kW × 5 h × 3 = 3
        assert!((out["electricity_cost"] - 3.0).abs() < 1e-9);
        // amortization: 12000 × 100% × (5/10000) = 6
        assert!((out["amortization_cost"] - 6.0).abs() < 1e-9);
        // total: 40 + 4 + 3 + 6 = 53
        assert!((out["total_cost"] - 53.0).abs() < 1e-9);
        // profit 30%: 15.9; selling: 68.9
        assert!((out["profit_amount"] - 15.9).abs() < 1e-9);
        assert!((out["selling_price"] - 68.9).abs() < 1e-9);
    }

    #[test]
    fn missing_input_gives_readable_error() {
        let set = default_set();
        let inputs = base_inputs();
        inputs_removed(&set, inputs);
    }

    fn inputs_removed(set: &FormulaSet, mut inputs: EvaluationContext) {
        inputs.remove("electricity_price");
        // per-filament section does not need it
        let per = set.evaluate_per_filament(&inputs).unwrap();
        let mut all = inputs;
        all.insert("filament_cost".into(), per["filament_cost"]);
        all.insert("waste_cost".into(), per["waste_cost"]);
        let err = set.evaluate(&all).unwrap_err();
        assert!(err.to_string().contains("electricity_price"));
    }

    #[test]
    fn division_by_zero_is_caught() {
        let set = default_set();
        let mut inputs = base_inputs();
        inputs.insert("printer_lifetime_hours".into(), 0.0);
        let per = set.evaluate_per_filament(&inputs).unwrap();
        let mut all = inputs;
        all.insert("filament_cost".into(), per["filament_cost"]);
        all.insert("waste_cost".into(), per["waste_cost"]);
        assert!(set.evaluate(&all).is_err());
    }
}
