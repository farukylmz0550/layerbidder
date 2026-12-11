//! Headless command-line interface.
//!
//! Used by the Python test suite (`tests/python`) and for scripting.
//! Never initializes GTK, so it is safe to run anywhere — including
//! hostile environments (missing display, corrupt files, tiny limits).
//!
//! Exit codes: 0 = success, 1 = runtime/IO error, 2 = validation error,
//! 101 = panic (a bug — tests assert this never happens).

use std::path::{Path, PathBuf};

use layerledger_core::calc::{self, CalculationInput};
use layerledger_core::formula::{default_formulas_toml, parse_formulas};
use layerledger_core::model::{PrinterProfile, PrintFilamentUsage};
use layerledger_core::threemf;
use layerledger_db::Store;
use serde::Deserialize;

const HELP: &str = "\
LayerLedger — komut satırı (GTK başlatmaz)

Kullanım:
  layerledger                                    arayüzü başlat
  layerledger --import <dosya.3mf>               3MF metadata çıkar (JSON)
  layerledger --validate-formulas <dosya.toml>   formülleri doğrula
  layerledger --db-check [--db <yol>]            veritabanını aç / migrate et
  layerledger --calc <girdi.json> [--formulas <dosya.toml>]
                                                 maliyeti hesapla (JSON)
  layerledger --help | --version
";

/// Entry point: returns `None` when the GUI should start, otherwise the
/// process exit code for the requested command.
pub fn run(args: impl IntoIterator<Item = String>) -> Option<i32> {
    let args: Vec<String> = args.into_iter().collect();
    let first = args.first()?;
    // Anything that is not a known flag → let the GUI handle it.
    if !first.starts_with('-') {
        return None;
    }

    let code = match first.as_str() {
        "--help" | "-h" => {
            print!("{HELP}");
            0
        }
        "--version" | "-V" => {
            println!("layerledger {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "--import" => cmd_import(&args[1..]),
        "--validate-formulas" => cmd_validate_formulas(&args[1..]),
        "--db-check" => cmd_db_check(&args[1..]),
        "--calc" => cmd_calc(&args[1..]),
        other => {
            eprintln!("Bilinmeyen komut: {other}\n\n{HELP}");
            1
        }
    };
    Some(code)
}

/// `--import <file.3mf>` → pretty JSON metadata on stdout.
fn cmd_import(args: &[String]) -> i32 {
    let [path] = args else {
        eprintln!("Kullanım: layerledger --import <dosya.3mf>");
        return 1;
    };
    match threemf::parse_file(Path::new(path)) {
        Ok(meta) => match serde_json::to_string_pretty(&meta) {
            Ok(json) => {
                println!("{json}");
                0
            }
            Err(e) => {
                eprintln!("JSON oluşturulamadı: {e}");
                1
            }
        },
        Err(e) => {
            eprintln!("Hata: {e}");
            1
        }
    }
}

/// `--validate-formulas <file.toml>` (or the literal `default`).
fn cmd_validate_formulas(args: &[String]) -> i32 {
    let [path] = args else {
        eprintln!("Kullanım: layerledger --validate-formulas <dosya.toml>");
        return 1;
    };

    let source = if path == "default" {
        default_formulas_toml().to_string()
    } else {
        match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Hata: {path}: {e}");
                return 1;
            }
        }
    };

    match parse_formulas(&source) {
        Ok(set) => {
            println!(
                "OK: {} formül ({} filament-başı, {} baskı-seviyesi)",
                set.per_filament.formulas.len() + set.formulas.formulas.len(),
                set.per_filament.formulas.len(),
                set.formulas.formulas.len()
            );
            0
        }
        Err(errs) => {
            eprintln!("{} hata:", errs.len());
            for e in &errs {
                eprintln!("  - {e}");
            }
            2
        }
    }
}

/// `--db-check [--db <path>]` → open, migrate, report schema version.
fn cmd_db_check(args: &[String]) -> i32 {
    let mut path: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--db" => {
                i += 1;
                match args.get(i) {
                    Some(p) => path = Some(PathBuf::from(p)),
                    None => {
                        eprintln!("--db bir yol bekliyor");
                        return 1;
                    }
                }
            }
            other => {
                eprintln!("Bilinmeyen argüman: {other}");
                return 1;
            }
        }
        i += 1;
    }
    let path = path.unwrap_or_else(crate::state::db_path);

    match Store::open(&path) {
        Ok(store) => {
            let version: i64 = store
                .conn()
                .query_row("SELECT COALESCE(MAX(version), 0) FROM schema_version", [], |r| {
                    r.get(0)
                })
                .unwrap_or(-1);
            println!("OK: {} (şema {})", path.display(), version);
            0
        }
        Err(e) => {
            eprintln!("Hata: {e}");
            1
        }
    }
}

/// Input JSON for `--calc`.
#[derive(Debug, Deserialize)]
struct CalcInput {
    printer: PrinterProfile,
    #[serde(default)]
    duration_hours: f64,
    #[serde(default)]
    electricity_price: f64,
    #[serde(default)]
    waste_rate: f64,
    #[serde(default)]
    profit_rate: f64,
    #[serde(default)]
    filaments: Vec<PrintFilamentUsage>,
}

/// `--calc <girdi.json> [--formulas <file.toml>]` → calculation JSON.
fn cmd_calc(args: &[String]) -> i32 {
    let mut input_path: Option<&str> = None;
    let mut formulas_path: Option<&str> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--formulas" => {
                i += 1;
                match args.get(i) {
                    Some(p) => formulas_path = Some(p),
                    None => {
                        eprintln!("--formulas bir yol bekliyor");
                        return 1;
                    }
                }
            }
            flag if flag.starts_with('-') => {
                eprintln!("Bilinmeyen argüman: {flag}");
                return 1;
            }
            positional => {
                if input_path.is_some() {
                    eprintln!("Fazladan argüman: {positional}");
                    return 1;
                }
                input_path = Some(positional);
            }
        }
        i += 1;
    }
    let Some(input_path) = input_path else {
        eprintln!("Kullanım: layerledger --calc <girdi.json> [--formulas <dosya.toml>]");
        return 1;
    };

    let raw = match std::fs::read_to_string(input_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Hata: {input_path}: {e}");
            return 1;
        }
    };
    let input: CalcInput = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Geçersiz girdi JSON: {e}");
            return 1;
        }
    };

    let formula_source = match formulas_path {
        Some(p) => match std::fs::read_to_string(p) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Hata: {p}: {e}");
                return 1;
            }
        },
        None => default_formulas_toml().to_string(),
    };
    let formulas = match parse_formulas(&formula_source) {
        Ok(f) => f,
        Err(errs) => {
            eprintln!("Formül hataları:");
            for e in &errs {
                eprintln!("  - {e}");
            }
            return 2;
        }
    };

    let calculation = CalculationInput {
        printer: input.printer,
        duration_hours: input.duration_hours,
        electricity_price: input.electricity_price,
        waste_rate: input.waste_rate,
        profit_rate: input.profit_rate,
        filaments: input.filaments,
    };

    match calc::calculate(&calculation, &formulas) {
        Ok(result) => match serde_json::to_string_pretty(&result) {
            Ok(json) => {
                println!("{json}");
                0
            }
            Err(e) => {
                eprintln!("JSON oluşturulamadı: {e}");
                1
            }
        },
        Err(e) => {
            eprintln!("Hata: {e}");
            1
        }
    }
}
