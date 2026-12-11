//! Adapter for `Metadata/project_settings.config` (JSON) — used by
//! Bambu Studio, OrcaSlicer and Creality Print.
//!
//! Slicer writes many values as strings and vector options as arrays of
//! serialized strings, so values are interpreted by key, not by JSON type.
//! Example:
//! ```json
//! {
//!   "printer_model": "Bambu Lab X1 Carbon",
//!   "filament_type": ["PLA", "PETG"],
//!   "filament_colour": ["#FFFFFF", "#D32F2F"]
//! }
//! ```

use serde_json::Value;

/// Project-level identification extracted from the JSON config.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProjectSettings {
    pub printer: Option<String>,
    pub filament_types: Vec<String>,
    pub filament_colors: Vec<String>,
}

/// Parse the JSON; returns `None` for unparseable content.
pub fn parse(json: &str) -> Option<ProjectSettings> {
    let value: Value = serde_json::from_str(json).ok()?;
    let obj = value.as_object()?;

    let printer = ["printer_model", "printer_settings_id", "printer"]
        .iter()
        .find_map(|k| obj.get(*k).and_then(scalar_string));

    let filament_types = string_array(obj.get("filament_type"));
    let filament_colors = string_array(obj.get("filament_colour"))
        .into_iter()
        .chain(string_array(obj.get("filament_color")))
        .collect();

    Some(ProjectSettings {
        printer,
        filament_types,
        filament_colors,
    })
}

fn scalar_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Accepts both `["A", "B"]` and `"A;B"` (Prusa-style vector encoding).
fn string_array(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|i| i.as_str().map(str::to_string))
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) if !s.is_empty() => s
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bambu_style_config() {
        let json = r##"{
            "printer_model": "Bambu Lab X1 Carbon",
            "filament_type": ["PLA", "PETG"],
            "filament_colour": ["#FFFFFF", "#D32F2F"],
            "layer_height": "0.2"
        }"##;
        let s = parse(json).unwrap();
        assert_eq!(s.printer.as_deref(), Some("Bambu Lab X1 Carbon"));
        assert_eq!(s.filament_types, vec!["PLA", "PETG"]);
        assert_eq!(s.filament_colors, vec!["#FFFFFF", "#D32F2F"]);
    }

    #[test]
    fn accepts_semicolon_separated_strings() {
        let json = r##"{"filament_type": "PLA;PETG;ABS"}"##;
        let s = parse(json).unwrap();
        assert_eq!(s.filament_types, vec!["PLA", "PETG", "ABS"]);
    }

    #[test]
    fn missing_keys_stay_empty() {
        let s = parse(r#"{"layer_height": "0.2"}"#).unwrap();
        assert!(s.printer.is_none());
        assert!(s.filament_types.is_empty());
    }

    #[test]
    fn invalid_json_returns_none() {
        assert!(parse("{not json").is_none());
    }
}
