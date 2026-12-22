//! Backup & restore (AGENTS.md: “Yedek: ZIP içinde DB + formüller +
//! ayarlar (manifest + sürüm)”).
//!
//! Settings live inside the database, so a backup is:
//! - `manifest.json` — versioned manifest (files + creation time),
//! - `layerbidder.db` (+ `-wal` when present),
//! - `formulas.toml` — the active formula file, when one exists.
//!
//! Restore is deliberately strict: the manifest is validated *before*
//! anything on disk is touched, stale WAL sidecar files are removed so
//! an old journal can never replay onto the restored database, and the
//! caller is responsible for closing the open `Store` first.

use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{CoreError, Result};

/// Entry name of the manifest inside the archive.
pub const MANIFEST_NAME: &str = "manifest.json";
/// Entry name of the database file inside the archive.
pub const DB_ENTRY: &str = "layerbidder.db";
/// Entry name of the formula file inside the archive.
pub const FORMULA_ENTRY: &str = "formulas.toml";

/// Bumped whenever the archive layout changes; restore refuses newer
/// versions it cannot understand.
pub const BACKUP_VERSION: u32 = 1;

/// Contents of `manifest.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupManifest {
    pub version: u32,
    /// Creation timestamp (UTC, `YYYY-MM-DD HH:MM:SS` — SQLite style).
    pub created_at: String,
    /// Entry names stored in the archive.
    pub files: Vec<String>,
}

fn backup_err(msg: impl Into<String>) -> CoreError {
    CoreError::Backup(msg.into())
}

fn file_options() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
}

/// Create a backup ZIP at `out_path` from the database and the active
/// formula file. `created_at` is supplied by the caller (the core crate
/// has no clock dependency). Returns the manifest that was written.
///
/// The database file must exist; the formula file is optional.
pub fn create(
    db_path: &Path,
    formula_path: &Path,
    created_at: &str,
    out_path: &Path,
) -> Result<BackupManifest> {
    let db_bytes = std::fs::read(db_path)
        .map_err(|e| backup_err(format!("failed to read database ({}): {e}", db_path.display())))?;

    let mut files = vec![DB_ENTRY.to_string()];
    let mut entries: Vec<(String, Vec<u8>)> = vec![(DB_ENTRY.to_string(), db_bytes)];

    // WAL sidecar (if the caller did not checkpoint) travels along so
    // no committed transaction is lost.
    let wal_name = format!("{DB_ENTRY}-wal");
    let wal_path_str = format!("{}-wal", db_path.display());
    let wal_path = Path::new(&wal_path_str);
    if wal_path.exists() {
        let wal = std::fs::read(wal_path)
            .map_err(|e| backup_err(format!("failed to read WAL: {e}")))?;
        files.push(wal_name.clone());
        entries.push((wal_name, wal));
    }

    if formula_path.exists() {
        let formulas = std::fs::read(formula_path)
            .map_err(|e| backup_err(format!("failed to read formula file: {e}")))?;
        files.push(FORMULA_ENTRY.to_string());
        entries.push((FORMULA_ENTRY.to_string(), formulas));
    }

    let manifest = BackupManifest {
        version: BACKUP_VERSION,
        created_at: created_at.to_string(),
        files,
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| backup_err(format!("failed to build manifest: {e}")))?;

    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| backup_err(format!("failed to create directory: {e}")))?;
    }
    let file = std::fs::File::create(out_path)
        .map_err(|e| backup_err(format!("failed to open backup file: {e}")))?;
    let mut zip = ZipWriter::new(std::io::BufWriter::new(file));

    zip.start_file(MANIFEST_NAME, file_options())
        .map_err(|e| backup_err(format!("failed to write zip: {e}")))?;
    zip.write_all(manifest_json.as_bytes())
        .map_err(|e| backup_err(format!("failed to write zip: {e}")))?;

    for (name, bytes) in &entries {
        zip.start_file(name.as_str(), file_options())
            .map_err(|e| backup_err(format!("failed to write zip: {e}")))?;
        zip.write_all(bytes)
            .map_err(|e| backup_err(format!("failed to write zip: {e}")))?;
    }

    zip.finish()
        .map_err(|e| backup_err(format!("failed to finish zip: {e}")))?;
    Ok(manifest)
}

/// Read and validate the manifest of an existing backup without
/// touching any other file (safe pre-flight check before restore).
pub fn inspect(zip_path: &Path) -> Result<BackupManifest> {
    let file = std::fs::File::open(zip_path)
        .map_err(|e| backup_err(format!("failed to open backup ({}): {e}", zip_path.display())))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| backup_err(format!("invalid backup archive: {e}")))?;

    let mut manifest_entry = archive
        .by_name(MANIFEST_NAME)
        .map_err(|e| backup_err(format!("manifest missing: {e}")))?;
    let mut json = String::new();
    manifest_entry
        .read_to_string(&mut json)
        .map_err(|e| backup_err(format!("failed to read manifest: {e}")))?;

    let manifest: BackupManifest = serde_json::from_str(&json)
        .map_err(|e| backup_err(format!("corrupt manifest: {e}")))?;

    if manifest.version > BACKUP_VERSION {
        return Err(backup_err(format!(
            "unsupported backup version: {} (max {BACKUP_VERSION})",
            manifest.version
        )));
    }
    Ok(manifest)
}

/// Restore a backup: validate first, then replace the database (and its
/// stale WAL sidecars) and the config formula file.
///
/// **The caller must close the open database connection first.**
pub fn restore(zip_path: &Path, db_out: &Path, formula_out: &Path) -> Result<BackupManifest> {
    // Validate before touching anything on disk.
    let manifest = inspect(zip_path)?;

    let file = std::fs::File::open(zip_path)
        .map_err(|e| backup_err(format!("failed to open backup: {e}")))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| backup_err(format!("invalid backup archive: {e}")))?;

    // Never let an old WAL journal replay onto the restored database.
    for suffix in ["", "-wal", "-shm"] {
        let stale_name = format!("{}{suffix}", db_out.display());
        let stale = Path::new(&stale_name);
        if stale.exists() {
            std::fs::remove_file(stale)
                .map_err(|e| backup_err(format!("failed to delete old database: {e}")))?;
        }
    }
    if let Some(parent) = db_out.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| backup_err(format!("failed to create directory: {e}")))?;
    }

    // Database (required — inspect() already validated the manifest).
    let mut db_bytes = Vec::new();
    {
        let mut db_entry = archive
            .by_name(DB_ENTRY)
            .map_err(|e| backup_err(format!("backup contains no database: {e}")))?;
        db_entry
            .read_to_end(&mut db_bytes)
            .map_err(|e| backup_err(format!("failed to read database: {e}")))?;
    }
    std::fs::write(db_out, &db_bytes)
        .map_err(|e| backup_err(format!("failed to write database: {e}")))?;

    // WAL sidecar, when the archive carries one.
    let wal_entry_name = format!("{DB_ENTRY}-wal");
    if let Ok(mut wal_entry) = archive.by_name(&wal_entry_name) {
        let mut wal_bytes = Vec::new();
        wal_entry
            .read_to_end(&mut wal_bytes)
            .map_err(|e| backup_err(format!("failed to read WAL: {e}")))?;
        drop(wal_entry);
        let wal_out = format!("{}-wal", db_out.display());
        std::fs::write(Path::new(&wal_out), &wal_bytes)
            .map_err(|e| backup_err(format!("failed to write WAL: {e}")))?;
    }

    // Formula file, when the archive carries one.
    if let Ok(mut formula_entry) = archive.by_name(FORMULA_ENTRY) {
        let mut formula_bytes = Vec::new();
        formula_entry
            .read_to_end(&mut formula_bytes)
            .map_err(|e| backup_err(format!("failed to read formulas: {e}")))?;
        drop(formula_entry);
        if let Some(parent) = formula_out.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| backup_err(format!("failed to create directory: {e}")))?;
        }
        std::fs::write(formula_out, &formula_bytes)
            .map_err(|e| backup_err(format!("failed to write formulas: {e}")))?;
    }

    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ll-backup-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_db(dir: &Path) -> std::path::PathBuf {
        let db = dir.join("layerbidder.db");
        std::fs::write(&db, b"SQLite format 3\0 fake db bytes").unwrap();
        db
    }

    #[test]
    fn create_and_restore_roundtrip() {
        let dir = tmpdir("roundtrip");
        let db = make_db(&dir);
        let formulas = dir.join("formulas.toml");
        std::fs::write(&formulas, b"[formulas]\nx = \"1\"\n").unwrap();
        let out = dir.join("yedek.zip");

        let manifest = create(&db, &formulas, "2026-12-11 21:00:00", &out).unwrap();
        assert_eq!(manifest.version, BACKUP_VERSION);
        assert!(manifest.files.contains(&DB_ENTRY.to_string()));
        assert!(manifest.files.contains(&FORMULA_ENTRY.to_string()));

        let inspected = inspect(&out).unwrap();
        assert_eq!(inspected, manifest);

        // Restore into a fresh location.
        let target = tmpdir("roundtrip-target");
        let db2 = target.join("restored.db");
        let formulas2 = target.join("restored.toml");
        let restored = restore(&out, &db2, &formulas2).unwrap();
        assert_eq!(restored.version, BACKUP_VERSION);
        assert_eq!(std::fs::read(&db2).unwrap(), std::fs::read(&db).unwrap());
        assert_eq!(
            std::fs::read(&formulas2).unwrap(),
            std::fs::read(&formulas).unwrap()
        );
        // Stale sidecars must be gone.
        assert!(!std::path::Path::new(&format!("{}-wal", db2.display())).exists());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&target);
    }

    #[test]
    fn formula_file_is_optional() {
        let dir = tmpdir("nofml");
        let db = make_db(&dir);
        let missing = dir.join("yok.toml");
        let out = dir.join("yedek.zip");
        let manifest = create(&db, &missing, "now", &out).unwrap();
        assert!(!manifest.files.contains(&FORMULA_ENTRY.to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_database_is_an_error() {
        let dir = tmpdir("nodb");
        let out = dir.join("yedek.zip");
        let err = create(&dir.join("yok.db"), &dir.join("yok.toml"), "now", &out);
        assert!(err.is_err());
        assert!(!out.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_archive_is_rejected_before_restore() {
        let dir = tmpdir("corrupt");
        let bogus = dir.join("bozuk.zip");
        std::fs::write(&bogus, b"this is not a zip file at all").unwrap();
        assert!(inspect(&bogus).is_err());
        assert!(restore(&bogus, &dir.join("db"), &dir.join("f.toml")).is_err());
        // Nothing was written.
        assert!(!dir.join("db").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn newer_manifest_version_is_refused() {
        let dir = tmpdir("future");
        let db = make_db(&dir);
        let out = dir.join("yedek.zip");
        create(&db, &dir.join("yok.toml"), "now", &out).unwrap();

        // Rewrite the manifest with a future version.
        let json = serde_json::to_string(&BackupManifest {
            version: BACKUP_VERSION + 1,
            created_at: "now".into(),
            files: vec![DB_ENTRY.into()],
        })
        .unwrap();
        let file = std::fs::File::create(&out).unwrap();
        let mut zip = ZipWriter::new(std::io::BufWriter::new(file));
        zip.start_file(MANIFEST_NAME, file_options()).unwrap();
        zip.write_all(json.as_bytes()).unwrap();
        zip.start_file(DB_ENTRY, file_options()).unwrap();
        zip.write_all(b"db").unwrap();
        zip.finish().unwrap();

        let err = inspect(&out).unwrap_err();
        assert!(err.to_string().contains("version"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_removes_stale_wal_before_writing() {
        let dir = tmpdir("stale");
        let db = make_db(&dir);
        let out = dir.join("yedek.zip");
        create(&db, &dir.join("yok.toml"), "now", &out).unwrap();

        let target = tmpdir("stale-target");
        let db2 = target.join("restored.db");
        // Simulate leftovers from a previous database.
        std::fs::write(&db2, b"OLD").unwrap();
        std::fs::write(format!("{}-wal", db2.display()), b"STALE WAL").unwrap();

        restore(&out, &db2, &target.join("f.toml")).unwrap();
        assert_ne!(std::fs::read(&db2).unwrap(), b"OLD");
        assert!(!std::path::Path::new(&format!("{}-wal", db2.display())).exists());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&target);
    }
}
