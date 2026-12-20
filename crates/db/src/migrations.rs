//! Versioned schema migrations.
//!
//! Migrations run inside a transaction and are recorded in `schema_version`.

use crate::error::Result;
use rusqlite::Connection;

/// Ordered migrations: index 0 is the initial schema.
pub(crate) const MIGRATIONS: &[&str] = &[
    // 1: initial schema
    r#"
    CREATE TABLE printers (
        id                  INTEGER PRIMARY KEY AUTOINCREMENT,
        name                TEXT NOT NULL UNIQUE,
        power_watts         REAL NOT NULL CHECK (power_watts >= 0),
        purchase_price      REAL NOT NULL CHECK (purchase_price >= 0),
        lifetime_hours      REAL NOT NULL CHECK (lifetime_hours > 0),
        amortization_rate   REAL NOT NULL DEFAULT 100 CHECK (amortization_rate >= 0 AND amortization_rate <= 100),
        other_params        TEXT NOT NULL DEFAULT '{}',
        created_at          TEXT NOT NULL DEFAULT (datetime('now')),
        updated_at          TEXT NOT NULL DEFAULT (datetime('now'))
    );

    CREATE TABLE filaments (
        id                  INTEGER PRIMARY KEY AUTOINCREMENT,
        name                TEXT NOT NULL UNIQUE,
        material            TEXT NOT NULL,
        price_per_kg        REAL NOT NULL CHECK (price_per_kg >= 0),
        spool_grams         REAL CHECK (spool_grams IS NULL OR spool_grams > 0),
        density_g_cm3       REAL CHECK (density_g_cm3 IS NULL OR density_g_cm3 > 0),
        color               TEXT,
        created_at          TEXT NOT NULL DEFAULT (datetime('now')),
        updated_at          TEXT NOT NULL DEFAULT (datetime('now'))
    );

    CREATE TABLE batches (
        id                  INTEGER PRIMARY KEY AUTOINCREMENT,
        name                TEXT NOT NULL,
        notes               TEXT,
        created_at          TEXT NOT NULL DEFAULT (datetime('now'))
    );

    CREATE TABLE prints (
        id                  INTEGER PRIMARY KEY AUTOINCREMENT,
        title               TEXT NOT NULL,
        printer_id          INTEGER REFERENCES printers(id) ON DELETE SET NULL,
        batch_id            INTEGER REFERENCES batches(id) ON DELETE SET NULL,
        duration_hours      REAL CHECK (duration_hours IS NULL OR duration_hours >= 0),
        source_3mf          TEXT,
        notes               TEXT,
        -- Snapshot of inputs and results at save time (JSON), for transparency.
        calculation_json    TEXT NOT NULL,
        created_at          TEXT NOT NULL DEFAULT (datetime('now')),
        updated_at          TEXT NOT NULL DEFAULT (datetime('now'))
    );

    CREATE TABLE print_filaments (
        id                  INTEGER PRIMARY KEY AUTOINCREMENT,
        print_id            INTEGER NOT NULL REFERENCES prints(id) ON DELETE CASCADE,
        filament_id         INTEGER REFERENCES filaments(id) ON DELETE SET NULL,
        -- Denormalized snapshot so history survives filament edits/deletion.
        filament_name       TEXT NOT NULL,
        weight_g            REAL NOT NULL CHECK (weight_g >= 0),
        purge_waste_g       REAL NOT NULL DEFAULT 0 CHECK (purge_waste_g >= 0),
        price_per_kg        REAL NOT NULL CHECK (price_per_kg >= 0)
    );

    CREATE TABLE settings (
        key                 TEXT PRIMARY KEY,
        value               TEXT NOT NULL
    );

    CREATE INDEX idx_prints_created_at ON prints(created_at);
    CREATE INDEX idx_prints_batch ON prints(batch_id);
    CREATE INDEX idx_print_filaments_print ON print_filaments(print_id);
    "#,
    // 2: customer quotes (pricing snapshots with a per-quote discount)
    r#"
    CREATE TABLE quotes (
        id                  INTEGER PRIMARY KEY AUTOINCREMENT,
        title               TEXT NOT NULL,
        customer            TEXT,
        print_id            INTEGER REFERENCES prints(id) ON DELETE SET NULL,
        discount_rate       REAL NOT NULL DEFAULT 0 CHECK (discount_rate >= 0 AND discount_rate <= 100),
        -- Snapshot of the priced calculation (JSON), for transparency.
        calculation_json    TEXT NOT NULL,
        created_at          TEXT NOT NULL DEFAULT (datetime('now')),
        updated_at          TEXT NOT NULL DEFAULT (datetime('now'))
    );

    CREATE INDEX idx_quotes_created_at ON quotes(created_at);
    "#,
];

/// Apply all pending migrations.
pub fn migrate(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL);",
    )?;

    let current: i64 = conn
        .query_row("SELECT COALESCE(MAX(version), 0) FROM schema_version", [], |r| {
            r.get(0)
        })?;

    for (idx, sql) in MIGRATIONS.iter().enumerate() {
        let version = (idx + 1) as i64;
        if version > current {
            conn.execute_batch("BEGIN")?;
            match conn.execute_batch(sql) {
                Ok(()) => {
                    conn.execute("INSERT INTO schema_version (version) VALUES (?1)", [version])?;
                    conn.execute_batch("COMMIT")?;
                    log::info!("migration {version} applied");
                }
                Err(e) => {
                    let _ = conn.execute_batch("ROLLBACK");
                    return Err(e.into());
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_creates_schema_and_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap(); // second run must be a no-op

        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();

        for expected in ["filaments", "prints", "print_filaments", "printers", "batches", "settings"] {
            assert!(tables.contains(&expected.to_string()), "missing table {expected}");
        }
    }
}
