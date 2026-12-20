//! Extraction result types and the archive-level orchestration.

use std::collections::BTreeMap;
use std::io::{Read, Seek};

use zip::ZipArchive;

use crate::error::{CoreError, Result};

use super::adapters;

/// Filament consumption reported by the slicer (one entry per slot).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct FilamentUsage {
    /// 1-based filament slot id.
    pub slot: usize,
    pub material: Option<String>,
    pub color: Option<String>,
    pub weight_g: Option<f64>,
    pub length_m: Option<f64>,
    /// Purge/waste material (Orca/Bambu `flush_g`).
    pub purge_waste_g: Option<f64>,
}

/// Whatever could be pulled out of a 3MF file.
///
/// Missing values stay `None` — the UI shows them as manual-entry fields,
/// clearly distinguished from extracted ones.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct ExtractedMetadata {
    /// Slicer that produced the file, if identifiable.
    pub slicer: Option<String>,
    /// Printer name/model, if stored.
    pub printer: Option<String>,
    /// Estimated print duration in hours.
    pub duration_hours: Option<f64>,
    pub filaments: Vec<FilamentUsage>,
    /// Human-readable notes about missing/unsupported data.
    pub warnings: Vec<String>,
    /// Archive entries that contributed data (for transparency in the UI).
    pub sources: Vec<String>,
}

/// Run all adapters against the archive and merge their results.
///
/// Priority: `slice_info.config` (sliced results) wins for time and
/// consumption; config files fill in printer/filament identification;
/// the root model provides the application name.
pub fn extract<R: Read + Seek>(archive: &mut ZipArchive<R>) -> Result<ExtractedMetadata> {
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|s| s.ok())
        .map(|s| s.to_string())
        .collect();
    if names.is_empty() {
        return Err(CoreError::MalformedArchive("archive is empty".into()));
    }

    let mut out = ExtractedMetadata::default();

    // 1. Sliced results: time + filament usage (authoritative when present).
    if let Some(xml) = read_entry(archive, &names, "Metadata/slice_info.config") {
        if let Some(info) = adapters::slice_info::parse(&xml) {
            out.duration_hours = Some(info.duration_hours);
            out.filaments = info.filaments;
            out.sources.push("Metadata/slice_info.config".into());
            if info.plates > 1 {
                out.warnings.push(format!(
                    "{} plates found; time and filaments were summed",
                    info.plates
                ));
            }
        }
    }

    // 2. Project settings (JSON): printer + filament identification.
    let project = read_entry(archive, &names, "Metadata/project_settings.config")
        .and_then(|json| adapters::project_settings::parse(&json));
    if let Some(p) = &project {
        out.sources.push("Metadata/project_settings.config".into());
        if out.printer.is_none() {
            out.printer = p.printer.clone();
        }
        // Fallback filaments: types/colors known but no weights yet.
        if out.filaments.is_empty() && !p.filament_types.is_empty() {
            out.filaments = p.filament_types.iter().enumerate().map(|(i, t)| FilamentUsage {
                slot: i + 1,
                material: Some(t.clone()),
                color: p.filament_colors.get(i).cloned(),
                ..Default::default()
            }).collect();
            out.warnings.push(
                "Filament weights are missing from the file; enter them manually".into(),
            );
        }
    }

    // 3. PrusaSlicer INI config.
    if let Some(ini) = read_entry(archive, &names, "Metadata/Slic3r_PE.config") {
        let cfg = adapters::slic3r_ini::parse(&ini);
        out.sources.push("Metadata/Slic3r_PE.config".into());
        if out.printer.is_none() {
            out.printer = cfg.printer.clone();
        }
        if out.slicer.is_none() {
            out.slicer = cfg.application.clone();
        }
        if out.filaments.is_empty() && !cfg.filament_types.is_empty() {
            out.filaments = cfg
                .filament_types
                .iter()
                .enumerate()
                .map(|(i, t)| FilamentUsage {
                    slot: i + 1,
                    material: Some(t.clone()),
                    ..Default::default()
                })
                .collect();
            out.warnings.push(
                "Filament weights are missing from the file; enter them manually".into(),
            );
        }
    }

    // 4. Root model metadata: application name (and printer if nothing else).
    if let Some(name) = find_entry(&names, "3D/3dmodel.model") {
        if let Ok(file) = archive.by_name(name) {
            let meta = adapters::model_meta::parse(std::io::BufReader::new(file));
            out.sources.push("3D/3dmodel.model".into());
            if out.slicer.is_none() {
                out.slicer = meta.application;
            }
            if out.printer.is_none() {
                out.printer = meta.printer;
            }
        }
    }

    // 5. Infer slicer from which config files exist when nothing matched.
    if out.slicer.is_none() {
        out.slicer = if project.is_some() {
            Some("Bambu Studio / OrcaSlicer".into())
        } else if names.iter().any(|n| n.starts_with("Metadata/Slic3r_PE")) {
            Some("PrusaSlicer".into())
        } else if names.iter().any(|n| n.starts_with("Cura/")) {
            Some("Cura".into())
        } else {
            None
        };
    }

    // 6. Warnings for anything the user must fill in manually.
    if out.duration_hours.is_none() {
        out.warnings
            .push("Print time not found; enter it manually".into());
    }
    if out.filaments.is_empty() {
        out.warnings.push(
            "No filament information found in the file; enter it manually".into(),
        );
    }
    if out.slicer.is_none() && out.printer.is_none() && out.sources.len() <= 1 {
        out.warnings
            .push("No recognized slicer/printer metadata found".into());
    }

    Ok(out)
}

fn find_entry<'a>(names: &'a [String], wanted: &str) -> Option<&'a str> {
    names.iter().find(|n| n.as_str() == wanted).map(|s| s.as_str())
}

fn read_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    names: &[String],
    wanted: &str,
) -> Option<String> {
    let name = find_entry(names, wanted)?;
    let mut file = archive.by_name(name).ok()?;
    let mut buf = String::new();
    file.read_to_string(&mut buf).ok()?;
    Some(buf)
}

/// Aggregate helper used by tests: sum values per slot.
pub fn merge_slot(totals: &mut BTreeMap<usize, FilamentUsage>, usage: FilamentUsage) {
    let entry = totals.entry(usage.slot).or_insert_with(|| FilamentUsage {
        slot: usage.slot,
        material: usage.material.clone(),
        color: usage.color.clone(),
        ..Default::default()
    });
    if entry.material.is_none() {
        entry.material = usage.material.clone();
    }
    if entry.color.is_none() {
        entry.color = usage.color.clone();
    }
    if let Some(w) = usage.weight_g {
        entry.weight_g = Some(entry.weight_g.unwrap_or(0.0) + w);
    }
    if let Some(l) = usage.length_m {
        entry.length_m = Some(entry.length_m.unwrap_or(0.0) + l);
    }
    if let Some(p) = usage.purge_waste_g {
        entry.purge_waste_g = Some(entry.purge_waste_g.unwrap_or(0.0) + p);
    }
}
