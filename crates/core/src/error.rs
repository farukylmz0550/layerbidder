//! Error types for the core crate.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("failed to read 3MF file: {0}")]
    Archive(String),

    #[error("unexpected structure in 3MF: {0}")]
    MalformedArchive(String),

    #[error("formula configuration error: {0}")]
    FormulaConfig(String),

    #[error("invalid formula: {0}")]
    FormulaInvalid(String),

    #[error("failed to evaluate formula: {0}")]
    FormulaEval(String),

    #[error("calculation error: {0}")]
    Calculation(String),

    #[error("backup error: {0}")]
    Backup(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
