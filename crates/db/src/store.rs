//! Data access layer — thin, typed wrappers over SQLite.
//!
//! The connection is owned here; write operations take `&mut self` so they
//! can run inside transactions. Row ↔ model conversion lives next to the
//! queries it serves (SRP: one file per entity family).

mod filaments;
mod printers;
mod prints;
mod quotes;

use crate::error::{DbError, Result};
use layerbidder_core::model::{AppSettings, ThemePreference};
use rusqlite::Connection;
use serde_json::Value;

/// Owns the database connection and exposes high-level operations.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open (creating if needed) the database at `path` and run migrations.
    pub fn open(path: &std::path::Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| DbError::Backup(format!("veri dizini oluşturulamadı: {e}")))?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// In-memory store, used by tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA busy_timeout = 5000;",
        )?;
        crate::migrations::migrate(&conn)?;
        Ok(Self { conn })
    }

    /// Expose the raw connection for backup/restore and advanced queries.
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    // ---- Settings -------------------------------------------------------

    /// Read a raw setting value.
    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT value FROM settings WHERE key = ?1")?;
        let mut rows = stmt.query([key])?;
        match rows.next()? {
            Some(row) => Ok(Some(row.get(0)?)),
            None => Ok(None),
        }
    }

    /// Create or overwrite a setting.
    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![key, value],
        )?;
        Ok(())
    }

    /// Load the typed application settings, falling back to defaults for
    /// anything not stored yet.
    pub fn get_settings(&self) -> Result<AppSettings> {
        let mut settings = AppSettings::default();

        if let Some(v) = self.get_setting("currency")? {
            settings.currency = v;
        }
        if let Some(v) = self.get_setting("language")? {
            settings.language = v;
        }
        if let Some(v) = self.get_setting("electricity_price")? {
            if let Ok(n) = v.parse() {
                settings.electricity_price = n;
            }
        }
        if let Some(v) = self.get_setting("waste_rate")? {
            if let Ok(n) = v.parse() {
                settings.waste_rate = n;
            }
        }
        if let Some(v) = self.get_setting("profit_rate")? {
            if let Ok(n) = v.parse() {
                settings.profit_rate = n;
            }
        }
        if let Some(v) = self.get_setting("theme")? {
            settings.theme = match v.as_str() {
                "light" => ThemePreference::Light,
                "dark" => ThemePreference::Dark,
                _ => ThemePreference::System,
            };
        }
        settings.formula_path = self.get_setting("formula_path")?;
        settings.company_name = self.get_setting("company_name")?.unwrap_or_default();
        settings.company_address = self.get_setting("company_address")?.unwrap_or_default();
        settings.company_tax_id = self.get_setting("company_tax_id")?.unwrap_or_default();
        settings.company_phone = self.get_setting("company_phone")?.unwrap_or_default();
        settings.company_email = self.get_setting("company_email")?.unwrap_or_default();
        Ok(settings)
    }

    /// Persist typed application settings.
    pub fn save_settings(&mut self, settings: &AppSettings) -> Result<()> {
        self.set_setting("currency", &settings.currency)?;
        self.set_setting("language", &settings.language)?;
        self.set_setting(
            "electricity_price",
            &settings.electricity_price.to_string(),
        )?;
        self.set_setting("waste_rate", &settings.waste_rate.to_string())?;
        self.set_setting("profit_rate", &settings.profit_rate.to_string())?;
        self.set_setting("theme", match settings.theme {
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
            ThemePreference::System => "system",
        })?;
        match &settings.formula_path {
            Some(p) => self.set_setting("formula_path", p)?,
            None => {
                self.conn
                    .execute("DELETE FROM settings WHERE key = 'formula_path'", [])?;
            }
        }
        self.set_setting("company_name", &settings.company_name)?;
        self.set_setting("company_address", &settings.company_address)?;
        self.set_setting("company_tax_id", &settings.company_tax_id)?;
        self.set_setting("company_phone", &settings.company_phone)?;
        self.set_setting("company_email", &settings.company_email)?;
        Ok(())
    }

    /// Shared helper: serialize a value to JSON for snapshot columns.
    pub(crate) fn to_json<T: serde::Serialize>(value: &T) -> Result<String> {
        serde_json::to_string(value)
            .map_err(|e| DbError::Validation(format!("JSON oluşturulamadı: {e}")))
    }
}

/// Parse a nullable TEXT column holding JSON (used for `other_params`).
pub(crate) fn json_map_or_empty(v: Option<&str>) -> serde_json::Map<String, Value> {
    v.and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use layerbidder_core::model::ThemePreference;

    #[test]
    fn in_memory_store_migrates() {
        let store = Store::open_in_memory().unwrap();
        let version: i64 = store
            .conn()
            .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, crate::migrations::MIGRATIONS.len() as i64);
    }

    #[test]
    fn settings_roundtrip_with_defaults() {
        let mut store = Store::open_in_memory().unwrap();

        let defaults = store.get_settings().unwrap();
        assert_eq!(defaults.currency, "TRY");
        assert_eq!(defaults.theme, ThemePreference::System);

        let mut changed = defaults;
        changed.currency = "USD".into();
        changed.language = "en".into();
        changed.electricity_price = 4.5;
        changed.waste_rate = 7.5;
        changed.profit_rate = 25.0;
        changed.theme = ThemePreference::Dark;
        changed.formula_path = Some("/tmp/f.toml".into());
        store.save_settings(&changed).unwrap();

        let loaded = store.get_settings().unwrap();
        assert_eq!(loaded.currency, "USD");
        assert_eq!(loaded.language, "en");
        assert!((loaded.electricity_price - 4.5).abs() < 1e-9);
        assert!((loaded.waste_rate - 7.5).abs() < 1e-9);
        assert!((loaded.profit_rate - 25.0).abs() < 1e-9);
        assert_eq!(loaded.theme, ThemePreference::Dark);
        assert_eq!(loaded.formula_path.as_deref(), Some("/tmp/f.toml"));
    }
}
