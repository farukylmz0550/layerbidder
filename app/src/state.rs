//! Application-wide state shared by every page: database handle,
//! persisted settings, the active formula set and the toast overlay.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use layerbidder_core::formula::{default_formulas_toml, parse_formulas, FormulaSet};
use layerbidder_core::model::{AppSettings, ThemePreference};
use layerbidder_db::Store;
use libadwaita::{ColorScheme, StyleManager, Toast, ToastOverlay};

/// Shared, single-threaded application context.
pub struct AppCtx {
    pub store: RefCell<Store>,
    pub settings: RefCell<AppSettings>,
    pub formulas: RefCell<FormulaSet>,
    /// Human-readable description of where the formulas came from.
    pub formula_source: RefCell<String>,
    /// Set when the user's formula file is broken; shown on the settings page.
    pub formula_error: RefCell<Option<String>>,
    toast_overlay: RefCell<Option<ToastOverlay>>,
}

/// `~/.local/share/layer-bidder/layerbidder.db`
pub fn db_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_default()
        .join("layer-bidder")
        .join("layerbidder.db")
}

/// `~/.config/layer-bidder/`
pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("layer-bidder")
}

/// `~/.config/layer-bidder/formulas.toml`
pub fn formula_file() -> PathBuf {
    config_dir().join("formulas.toml")
}

impl AppCtx {
    /// Open the database and load settings plus formulas. Never fails:
    /// a broken user formula file falls back to the embedded defaults and
    /// is reported through `formula_error`.
    pub fn open() -> Rc<Self> {
        let store = Store::open(&db_path()).expect("veritabanı açılamadı");
        let mut settings = store
            .get_settings()
            .unwrap_or_else(|_| AppSettings::default());
        // First run: follow the system language until the user picks one.
        if store.get_setting("language").ok().flatten().is_none() {
            settings.language = crate::i18n::system_locale().to_string();
        }
        crate::i18n::set_locale(&settings.language);

        let ctx = Rc::new(Self {
            store: RefCell::new(store),
            settings: RefCell::new(settings),
            formulas: RefCell::new(parse_formulas(default_formulas_toml()).expect("gömülü formüller")),
            formula_source: RefCell::new(crate::i18n::tr("Gömülü varsayılan")),
            formula_error: RefCell::new(None),
            toast_overlay: RefCell::new(None),
        });
        ctx.reload_formulas();
        ctx
    }

    /// Wire the window's toast overlay so any page can show messages.
    pub fn attach_toasts(&self, overlay: ToastOverlay) {
        *self.toast_overlay.borrow_mut() = Some(overlay);
    }

    /// Show a short-lived toast (HIG: simple feedback, not a dialog).
    pub fn toast(&self, message: &str) {
        if let Some(overlay) = self.toast_overlay.borrow().as_ref() {
            overlay.add_toast(Toast::new(message));
        }
    }

    /// Apply the theme preference to libadwaita.
    pub fn apply_theme(&self) {
        let scheme = match self.settings.borrow().theme {
            ThemePreference::Light => ColorScheme::ForceLight,
            ThemePreference::Dark => ColorScheme::ForceDark,
            ThemePreference::System => ColorScheme::Default,
        };
        StyleManager::default().set_color_scheme(scheme);
    }

    /// Persist the in-memory settings to SQLite and apply the theme.
    pub fn persist(&self) {
        let settings = self.settings.borrow().clone();
        if let Err(e) = self.store.borrow_mut().save_settings(&settings) {
            self.toast(&crate::i18n::trf(
                "Ayarlar kaydedilemedi: {e}",
                &[("e", &e.to_string())],
            ));
        }
        self.apply_theme();
    }

    /// (Re)load the formula set from the user's file, the config default
    /// path, or the embedded defaults — in that order.
    pub fn reload_formulas(&self) {
        let settings = self.settings.borrow().clone();

        let candidates: Vec<(String, String)> = {
            let mut v = Vec::new();
            if let Some(path) = &settings.formula_path {
                v.push((path.clone(), path.clone()));
            }
            let default_path = formula_file();
            if let Some(p) = default_path.to_str() {
                v.push((p.to_string(), p.to_string()));
            }
            v
        };

        let mut last_error: Option<String> = None;
        for (label, path) in candidates {
            match std::fs::read_to_string(&path) {
                Ok(src) => match parse_formulas(&src) {
                    Ok(set) => {
                        *self.formulas.borrow_mut() = set;
                        *self.formula_source.borrow_mut() = label;
                        *self.formula_error.borrow_mut() = None;
                        return;
                    }
                    Err(errs) => {
                        let msg = errs
                            .iter()
                            .map(|e| e.to_string())
                            .collect::<Vec<_>>()
                            .join("\n");
                        last_error = Some(format!("{label}:\n{msg}"));
                    }
                },
                Err(_) => continue, // file not present → try next source
            }
        }

        // Nothing usable: fall back to the embedded defaults.
        *self.formulas.borrow_mut() =
            parse_formulas(default_formulas_toml()).expect("gömülü formüller");
        *self.formula_source.borrow_mut() = crate::i18n::tr("Gömülü varsayılan");
        *self.formula_error.borrow_mut() = last_error;
    }

    /// Delete the custom formula file and clear the override, restoring
    /// the embedded defaults.
    pub fn restore_default_formulas(&self) -> Result<(), String> {
        let path = formula_file();
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| {
                crate::i18n::trf("dosya silinemedi: {e}", &[("e", &e.to_string())])
            })?;
        }
        self.settings.borrow_mut().formula_path = None;
        self.persist();
        self.reload_formulas();
        Ok(())
    }

    /// Create a backup ZIP (database + active formula file + settings)
    /// at `out_path`. Returns a short summary for the toast.
    pub fn create_backup(&self, out_path: &std::path::Path) -> Result<String, String> {
        // Make sure every committed transaction lives in the main file.
        let _ = self
            .store
            .borrow()
            .conn()
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
        let created_at: String = self
            .store
            .borrow()
            .conn()
            .query_row("SELECT datetime('now')", [], |r| r.get(0))
            .unwrap_or_else(|_| "bilinmiyor".into());

        // Active formula file: the override when set, else the config default.
        let active_formula = self
            .settings
            .borrow()
            .formula_path
            .clone()
            .map(PathBuf::from)
            .unwrap_or_else(formula_file);

        let manifest = layerbidder_core::backup::create(
            &db_path(),
            &active_formula,
            &created_at,
            out_path,
        )
        .map_err(|e| e.to_string())?;
        Ok(crate::i18n::trf(
            "{path} — {count} bileşen yedeklendi",
            &[
                ("path", &out_path.display().to_string()),
                ("count", &manifest.files.len().to_string()),
            ],
        ))
    }

    /// Restore a backup ZIP over the current database and formula file.
    ///
    /// Order matters: validate the archive first, close the open
    /// connection, replace the files, then reopen and reload settings,
    /// formulas and theme so the running app reflects the restore.
    pub fn restore_backup(&self, zip_path: &std::path::Path) -> Result<(), String> {
        // 1. Validate before touching anything on disk.
        layerbidder_core::backup::inspect(zip_path).map_err(|e| e.to_string())?;

        // 2. Close the current connection (drops the WAL cleanly).
        *self.store.borrow_mut() = Store::open_in_memory().map_err(|e| e.to_string())?;

        // 3. Replace files (also removes stale -wal/-shm sidecars).
        let restored = layerbidder_core::backup::restore(zip_path, &db_path(), &formula_file());

        // 4. Reopen no matter what, so the app never holds a dead store.
        match Store::open(&db_path()) {
            Ok(store) => *self.store.borrow_mut() = store,
            Err(e) => {
                return Err(match restored {
                    Ok(_) => crate::i18n::trf(
                        "Veritabanı açılamadı: {e}",
                        &[("e", &e.to_string())],
                    ),
                    Err(e2) => crate::i18n::trf(
                        "{first}; ayrıca veritabanı açılamadı: {second}",
                        &[("first", &e2.to_string()), ("second", &e.to_string())],
                    ),
                });
            }
        }
        restored.map_err(|e| e.to_string())?;

        // 5. Reload everything derived from the database.
        let settings = self.store.borrow().get_settings().map_err(|e| e.to_string())?;
        *self.settings.borrow_mut() = settings;
        self.reload_formulas();
        self.apply_theme();
        Ok(())
    }
}
