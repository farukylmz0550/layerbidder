//! Application-wide state shared by every page: database handle,
//! persisted settings, the active formula set and the toast overlay.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use layerledger_core::formula::{default_formulas_toml, parse_formulas, FormulaSet};
use layerledger_core::model::{AppSettings, ThemePreference};
use layerledger_db::Store;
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

/// `~/.local/share/layer-ledger/layerledger.db`
pub fn db_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_default()
        .join("layer-ledger")
        .join("layerledger.db")
}

/// `~/.config/layer-ledger/`
pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("layer-ledger")
}

/// `~/.config/layer-ledger/formulas.toml`
pub fn formula_file() -> PathBuf {
    config_dir().join("formulas.toml")
}

impl AppCtx {
    /// Open the database and load settings plus formulas. Never fails:
    /// a broken user formula file falls back to the embedded defaults and
    /// is reported through `formula_error`.
    pub fn open() -> Rc<Self> {
        let store = Store::open(&db_path()).expect("veritabanı açılamadı");
        let settings = store
            .get_settings()
            .unwrap_or_else(|_| AppSettings::default());

        let ctx = Rc::new(Self {
            store: RefCell::new(store),
            settings: RefCell::new(settings),
            formulas: RefCell::new(parse_formulas(default_formulas_toml()).expect("gömülü formüller")),
            formula_source: RefCell::new("Gömülü varsayılan".into()),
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
            self.toast(&format!("Ayarlar kaydedilemedi: {e}"));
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
        *self.formula_source.borrow_mut() = "Gömülü varsayılan".into();
        *self.formula_error.borrow_mut() = last_error;
    }

    /// Delete the custom formula file and clear the override, restoring
    /// the embedded defaults.
    pub fn restore_default_formulas(&self) -> Result<(), String> {
        let path = formula_file();
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|e| format!("dosya silinemedi: {e}"))?;
        }
        self.settings.borrow_mut().formula_path = None;
        self.persist();
        self.reload_formulas();
        Ok(())
    }
}
