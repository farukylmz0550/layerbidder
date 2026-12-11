//! Adapter for `Metadata/slice_info.config` (Bambu Studio / OrcaSlicer /
//! Creality Print, and sliced projects generally).
//!
//! Structure (XML):
//! ```xml
//! <config>
//!   <plate>
//!     <metadata key="index" value="1"/>
//!     <metadata key="prediction" value="7200"/>  <!-- seconds -->
//!     <metadata key="weight" value="42.5"/>      <!-- grams -->
//!     <filament id="1" type="PLA" color="#FFFFFF"
//!               used_m="14.2" used_g="42.5" flush_g="1.2"/>
//!   </plate>
//! </config>
//! ```
//!
//! Values are summed across plates so a multi-plate job yields one total.

use std::collections::BTreeMap;

use quick_xml::events::Event;
use quick_xml::Reader;

use super::super::metadata::{merge_slot, FilamentUsage};

/// Parsed slice results (aggregated over all plates).
#[derive(Debug, Clone, PartialEq)]
pub struct SliceInfo {
    /// Total estimated print time in hours.
    pub duration_hours: f64,
    pub plates: usize,
    /// Per-slot totals across plates.
    pub filaments: Vec<FilamentUsage>,
}

/// Parse the XML; returns `None` when no usable plate result exists
/// (e.g. the project was saved before slicing).
pub fn parse(xml: &str) -> Option<SliceInfo> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut plates = 0usize;
    let mut total_seconds = 0.0f64;
    let mut prediction_s: Option<f64> = None;
    let mut totals: BTreeMap<usize, FilamentUsage> = BTreeMap::new();
    let mut in_plate = false;

    loop {
        let event = match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(e) => e,
            Err(_) => return None, // malformed XML → treat as absent
        };

        match event {
            Event::Start(ref e) if e.name().as_ref() == "plate" => {
                in_plate = true;
                prediction_s = None;
            }
            Event::End(ref e) if e.name().as_ref() == "plate" => {
                if in_plate {
                    plates += 1;
                    total_seconds += prediction_s.take().unwrap_or(0.0);
                }
                in_plate = false;
            }
            Event::Empty(ref e) if e.name().as_ref() == "filament" => {
                let mut usage = FilamentUsage::default();
                for attr in e.attributes().flatten() {
                    let key = attr.key.as_ref().to_string();
                    let value = attr.value.to_string();
                    match key.as_str() {
                        "id" => usage.slot = value.parse().unwrap_or(0),
                        "type" => usage.material = Some(value),
                        "color" => usage.color = Some(value),
                        "used_m" => usage.length_m = value.parse().ok(),
                        "used_g" => usage.weight_g = value.parse().ok(),
                        "flush_g" => usage.purge_waste_g = value.parse().ok(),
                        _ => {}
                    }
                }
                if usage.slot > 0 {
                    merge_slot(&mut totals, usage);
                }
            }
            Event::Start(ref e) | Event::Empty(ref e)
                if in_plate && e.name().as_ref() == "metadata" =>
            {
                let mut key = String::new();
                let mut value = String::new();
                for attr in e.attributes().flatten() {
                    match attr.key.as_ref() {
                        "key" => key = attr.value.to_string(),
                        "value" => value = attr.value.to_string(),
                        _ => {}
                    }
                }
                if key == "prediction" {
                    prediction_s = value.parse().ok();
                }
            }
            _ => {}
        }
    }

    if plates == 0 {
        return None;
    }
    // A plate block without predictions or filament usage means the project
    // was saved before slicing — there is nothing to report.
    if total_seconds <= 0.0 && totals.is_empty() {
        return None;
    }

    Some(SliceInfo {
        duration_hours: total_seconds / 3600.0,
        plates,
        filaments: totals.into_values().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<config>
  <plate>
    <metadata key="index" value="1"/>
    <metadata key="prediction" value="7200"/>
    <metadata key="weight" value="42.5"/>
    <filament id="1" type="PLA" color="#FFFFFF" used_m="14.2" used_g="42.5" flush_g="1.5"/>
    <filament id="2" type="PETG" color="#FF0000" used_m="3.1" used_g="9.0" flush_g="0.5"/>
  </plate>
  <plate>
    <metadata key="index" value="2"/>
    <metadata key="prediction" value="3600"/>
    <metadata key="weight" value="20.0"/>
    <filament id="1" type="PLA" color="#FFFFFF" used_m="8.0" used_g="20.0" flush_g="1.0"/>
  </plate>
</config>"##;

    #[test]
    fn parses_single_plate() {
        let single = SAMPLE.replace(
            r##"  <plate>
    <metadata key="index" value="2"/>
    <metadata key="prediction" value="3600"/>
    <metadata key="weight" value="20.0"/>
    <filament id="1" type="PLA" color="#FFFFFF" used_m="8.0" used_g="20.0" flush_g="1.0"/>
  </plate>
"##,
            "",
        );
        let info = parse(&single).unwrap();
        assert_eq!(info.plates, 1);
        assert!((info.duration_hours - 2.0).abs() < 1e-9);
        assert_eq!(info.filaments.len(), 2);

        let f1 = info.filaments.iter().find(|f| f.slot == 1).unwrap();
        assert_eq!(f1.material.as_deref(), Some("PLA"));
        assert!((f1.weight_g.unwrap() - 42.5).abs() < 1e-9);
        assert!((f1.purge_waste_g.unwrap() - 1.5).abs() < 1e-9);
    }

    #[test]
    fn sums_across_plates() {
        let info = parse(SAMPLE).unwrap();
        assert_eq!(info.plates, 2);
        assert!((info.duration_hours - 3.0).abs() < 1e-9);

        let f1 = info.filaments.iter().find(|f| f.slot == 1).unwrap();
        assert!((f1.weight_g.unwrap() - 62.5).abs() < 1e-9);
        assert!((f1.purge_waste_g.unwrap() - 2.5).abs() < 1e-9);
        assert!((f1.length_m.unwrap() - 22.2).abs() < 1e-9);
    }

    #[test]
    fn unsliced_project_returns_none() {
        let xml = r#"<config><plate><metadata key="index" value="1"/></plate></config>"#;
        assert!(parse(xml).is_none());
    }

    #[test]
    fn malformed_xml_returns_none() {
        assert!(parse("<config><plate>").is_none());
    }
}
