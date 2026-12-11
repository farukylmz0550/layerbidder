//! Error types for the core crate.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("3MF dosyası okunamadı: {0}")]
    Archive(String),

    #[error("3MF içinde beklenmeyen yapı: {0}")]
    MalformedArchive(String),

    #[error("Formül yapılandırma hatası: {0}")]
    FormulaConfig(String),

    #[error("Formül geçersiz: {0}")]
    FormulaInvalid(String),

    #[error("Formül değerlendirilemedi: {0}")]
    FormulaEval(String),

    #[error("Hesaplama hatası: {0}")]
    Calculation(String),

    #[error("Yedekleme hatası: {0}")]
    Backup(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
