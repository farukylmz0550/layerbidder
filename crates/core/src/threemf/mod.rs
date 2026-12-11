//! 3MF archive parsing.
//!
//! The parser is independent from the calculation engine: it only extracts
//! what the file contains. Slicer-specific metadata layouts are handled by
//! per-slicer adapters behind a common interface.
//!
//! Known layouts (researched, see docs/threemf.md):
//! - Bambu Studio / OrcaSlicer / Creality Print: `Metadata/slice_info.config`
//!   (XML: per-plate `prediction` seconds, `weight`, per-filament `used_g`,
//!   `used_m`, purge `flush_g`) and `Metadata/project_settings.config` (JSON).
//! - PrusaSlicer: `Metadata/Slic3r_PE.config` (INI).
//! - Cura: metadata inside `3D/3dmodel.model` (XML).
//! - Application name: `<metadata name="Application">` in `3D/3dmodel.model`.

pub mod adapters;
pub mod metadata;

pub use metadata::{extract, ExtractedMetadata, FilamentUsage};

/// Parse a 3MF file at `path` and return whatever metadata could be extracted.
pub fn parse_file(path: &std::path::Path) -> crate::error::Result<ExtractedMetadata> {
    let file = std::fs::File::open(path)
        .map_err(|e| crate::error::CoreError::Archive(format!("{}: {e}", path.display())))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| crate::error::CoreError::Archive(e.to_string()))?;
    extract(&mut archive)
}
