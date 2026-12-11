//! Report error types.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReportError {
    #[error("Rapor oluşturma hatası: {0}")]
    Generate(String),

    #[error("Dosya yazılamadı: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, ReportError>;
