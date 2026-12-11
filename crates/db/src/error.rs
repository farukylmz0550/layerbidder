//! Database error types.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("Veritabanı hatası: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("Geçersiz veri: {0}")]
    Validation(String),

    #[error("Kayıt bulunamadı: {0}")]
    NotFound(String),

    #[error("Yedekleme hatası: {0}")]
    Backup(String),
}

pub type Result<T> = std::result::Result<T, DbError>;
