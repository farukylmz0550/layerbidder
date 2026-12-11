//! Configurable formula system.
//!
//! Formulas live in an external TOML file so users can change calculation
//! logic without recompiling. Everything is validated before use:
//! unknown variables, circular dependencies and syntax errors produce
//! human-readable messages.

pub mod evaluator;
pub mod parser;
pub mod schema;

pub use evaluator::{evaluate, EvaluationContext, FormulaSet};
pub use parser::parse_formulas;
pub use schema::{default_formulas_toml, FORMULA_VARIABLES};
