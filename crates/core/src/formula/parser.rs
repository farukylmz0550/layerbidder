//! Parses and validates the external formula TOML file.
//!
//! Validation happens before any formula is used:
//! - syntax errors (via the expression parser),
//! - unknown variables,
//! - missing required inputs,
//! - circular dependencies.
//!
//! All problems are collected and returned together so the UI can show
//! every issue at once.

use std::collections::{BTreeMap, HashMap, HashSet};

use evalexpr::{build_operator_tree, DefaultNumericTypes, Node};
use serde::Deserialize;

use super::evaluator::{CompiledFormula, FormulaSection, FormulaSet};
use super::schema;
use crate::error::CoreError;

/// A single human-readable validation problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormulaError {
    /// `per_filament` or `formulas` (or `genel` for file-level problems).
    pub section: String,
    /// Formula name, if the problem belongs to one.
    pub formula: Option<String>,
    pub message: String,
}

impl std::fmt::Display for FormulaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.formula {
            Some(name) => write!(f, "[{}] '{}': {}", self.section, name, self.message),
            None => write!(f, "[{}] {}", self.section, self.message),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct FormulaFile {
    #[serde(default)]
    per_filament: BTreeMap<String, String>,
    #[serde(default)]
    formulas: BTreeMap<String, String>,
}

/// evalexpr builtin function names and namespaces that are not variables.
const BUILTINS: &[&str] = &[
    "min", "max", "len", "floor", "round", "ceil", "if", "contains", "contains_any", "typeof",
    "random", "bitand", "bitor", "bitxor", "bitnot", "shl", "shr", "math", "str",
];

/// Parse and validate a formula configuration.
///
/// On success returns a ready-to-evaluate [`FormulaSet`]; on failure returns
/// every problem found, in file order.
pub fn parse_formulas(source: &str) -> Result<FormulaSet, Vec<FormulaError>> {
    let mut errors = Vec::new();

    let file: FormulaFile = match toml::from_str(source) {
        Ok(f) => f,
        Err(e) => {
            return Err(vec![FormulaError {
                section: "general".into(),
                formula: None,
                message: format!("failed to parse TOML: {e}"),
            }]);
        }
    };

    if file.per_filament.is_empty() && file.formulas.is_empty() {
        errors.push(FormulaError {
            section: "general".into(),
            formula: None,
            message: "no formulas defined".into(),
        });
        return Err(errors);
    }

    // Inputs are always available (provided by the calculation engine).
    let inputs: HashSet<String> = schema::FORMULA_VARIABLES.iter().map(|(n, _)| n.to_string()).collect();

    // Section 1: per-filament formulas. Allowed: engine inputs + own definitions.
    let per_filament = compile_section(
        "per_filament",
        &file.per_filament,
        &inputs,
        &mut errors,
    );

    // Section 2: print-level formulas. Allowed: engine inputs + per-filament outputs + own definitions.
    let mut allowed = inputs.clone();
    allowed.extend(
        file.per_filament
            .keys()
            .cloned()
            .chain(schema::PER_FILAMENT_OUTPUTS.iter().map(|(n, _)| n.to_string())),
    );
    let formulas = compile_section("formulas", &file.formulas, &allowed, &mut errors);

    if errors.is_empty() {
        Ok(FormulaSet {
            per_filament: per_filament.expect("no errors implies section compiled"),
            formulas: formulas.expect("no errors implies section compiled"),
        })
    } else {
        Err(errors)
    }
}

fn compile_section(
    section: &str,
    defs: &BTreeMap<String, String>,
    allowed: &HashSet<String>,
    errors: &mut Vec<FormulaError>,
) -> Option<FormulaSection> {
    let section_errors_before = errors.len();

    // 1. Syntax check + dependency extraction.
    let mut deps_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut trees: HashMap<String, Node<DefaultNumericTypes>> = HashMap::new();

    for (name, expr) in defs {
        match build_operator_tree::<DefaultNumericTypes>(expr) {
            Ok(tree) => {
                trees.insert(name.clone(), tree);
            }
            Err(e) => errors.push(FormulaError {
                section: section.into(),
                formula: Some(name.clone()),
                message: if expr.trim().is_empty() {
                    "expression is empty".into()
                } else {
                    format!("invalid expression '{expr}': {e}")
                },
            }),
        }

        let mut deps = Vec::new();
        for ident in identifiers(expr) {
            if defs.contains_key(&ident) {
                if !deps.contains(&ident) {
                    deps.push(ident);
                }
            } else if !allowed.contains(&ident) && !BUILTINS.contains(&ident.as_str()) {
                errors.push(FormulaError {
                    section: section.into(),
                    formula: Some(name.clone()),
                    message: format!("unknown variable '{ident}'"),
                });
            }
        }
        deps_map.insert(name.clone(), deps);
    }

    // 2. Circular dependency detection.
    if let Some(cycle) = find_cycle(&deps_map) {
        errors.push(FormulaError {
            section: section.into(),
            formula: None,
            message: format!("circular dependency: {}", cycle.join(" → ")),
        });
    }

    // 3. Topological order (deterministic: alphabetical DFS post-order).
    let ordered = topo_order(&deps_map);

    if errors.len() > section_errors_before {
        return None;
    }

    Some(FormulaSection {
        formulas: ordered
            .into_iter()
            .map(|name| CompiledFormula {
                deps: deps_map.get(&name).cloned().unwrap_or_default(),
                expression: defs.get(&name).cloned().unwrap_or_default(),
                tree: trees.remove(&name).expect("tree compiled without error"),
                name,
            })
            .collect(),
    })
}

/// Extract variable identifiers from an expression.
///
/// Skips comments, string literals, numbers and function calls
/// (including namespaced ones such as `math::sqrt(x)`).
fn identifiers(expr: &str) -> Vec<String> {
    let chars: Vec<char> = expr.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
        } else if c == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();

            // Skip whitespace to classify the identifier.
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let followed_by = chars.get(j).copied();

            if followed_by == Some('(') || followed_by == Some(':') {
                // Function call or namespace (math::x) — not a variable.
                if followed_by == Some(':') {
                    // Consume `::identifier`.
                    i = j + 2;
                    while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                        i += 1;
                    }
                }
            } else {
                out.push(word);
            }
        } else {
            i += 1;
        }
    }
    out
}

/// DFS cycle detection; returns the cycle path if one exists.
fn find_cycle(deps: &BTreeMap<String, Vec<String>>) -> Option<Vec<String>> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        White,
        Grey,
        Black,
    }
    let mut state: HashMap<&str, State> = deps.keys().map(|k| (k.as_str(), State::White)).collect();
    let mut path: Vec<String> = Vec::new();

    fn dfs<'a>(
        node: &'a str,
        deps: &'a BTreeMap<String, Vec<String>>,
        state: &mut HashMap<&'a str, State>,
        path: &mut Vec<String>,
    ) -> Option<Vec<String>>
    where
        State: Copy,
    {
        match state.get(node) {
            Some(State::Black) => return None,
            Some(State::Grey) => {
                // Found a cycle: trim path to start at `node`.
                let start = path.iter().position(|n| n == node).unwrap_or(0);
                let mut cycle: Vec<String> = path[start..].to_vec();
                cycle.push(node.to_string());
                return Some(cycle);
            }
            _ => {}
        }
        state.insert(node, State::Grey);
        path.push(node.to_string());
        if let Some(children) = deps.get(node) {
            for child in children {
                if let Some(cycle) = dfs(child, deps, state, path) {
                    return Some(cycle);
                }
            }
        }
        path.pop();
        state.insert(node, State::Black);
        None
    }

    for name in deps.keys() {
        if let Some(cycle) = dfs(name, deps, &mut state, &mut path) {
            return Some(cycle);
        }
    }
    None
}

/// Topological ordering (dependencies first), deterministic.
fn topo_order(deps: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let mut visited: HashSet<&str> = HashSet::new();
    let mut order: Vec<String> = Vec::new();

    fn visit<'a>(
        node: &'a str,
        deps: &'a BTreeMap<String, Vec<String>>,
        visited: &mut HashSet<&'a str>,
        order: &mut Vec<String>,
    ) {
        if !visited.insert(node) {
            return;
        }
        if let Some(children) = deps.get(node) {
            for child in children {
                visit(child, deps, visited, order);
            }
        }
        order.push(node.to_string());
    }

    for name in deps.keys() {
        visit(name, deps, &mut visited, &mut order);
    }
    order
}

/// Convenience wrapper used by callers that only accept [`CoreError`].
pub fn parse_or_error(source: &str) -> Result<FormulaSet, CoreError> {
    parse_formulas(source).map_err(|errors| {
        CoreError::FormulaInvalid(errors.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::schema::default_formulas_toml;

    #[test]
    fn default_formulas_parse() {
        let set = parse_formulas(default_formulas_toml()).expect("defaults must validate");
        assert!(!set.per_filament.formulas.is_empty());
        assert!(!set.formulas.formulas.is_empty());
    }

    #[test]
    fn unknown_variable_is_reported() {
        let src = "[formulas]\ntotal_cost = \"filament_cost + typo_cost\"";
        let errs = parse_formulas(src).unwrap_err();
        assert!(errs.iter().any(|e| e.message.contains("typo_cost")));
    }

    #[test]
    fn syntax_error_is_reported() {
        let src = "[formulas]\ntotal_cost = \"1 + (2\"";
        let errs = parse_formulas(src).unwrap_err();
        assert!(errs.iter().any(|e| e.formula.as_deref() == Some("total_cost")));
    }

    #[test]
    fn circular_dependency_is_detected() {
        let src = "[formulas]\na = \"b + 1\"\nb = \"a + 1\"";
        let errs = parse_formulas(src).unwrap_err();
        assert!(errs.iter().any(|e| e.message.contains("circular")));
    }

    #[test]
    fn identifiers_skip_functions_and_strings() {
        let ids = identifiers("max(a, b) + math::sqrt(c) + \"quoted_text\" + d // e");
        assert_eq!(ids, vec!["a", "b", "c", "d"]);
    }

    #[test]
    fn formulas_section_may_reference_per_filament_outputs() {
        let src = "[per_filament]\nfilament_cost = \"filament_weight_g * 2\"\n[formulas]\ntotal_cost = \"filament_cost + 1\"";
        assert!(parse_formulas(src).is_ok());
    }
}
