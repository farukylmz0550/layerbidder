//! Printer profile persistence.

use layerledger_core::model::PrinterProfile;
use rusqlite::params;

use crate::error::{DbError, Result};
use crate::store::{json_map_or_empty, Store};

impl Store {
    /// Insert a new printer profile; returns the new id.
    pub fn insert_printer(&mut self, p: &PrinterProfile) -> Result<i64> {
        validate(p)?;
        self.conn.execute(
            "INSERT INTO printers
                (name, power_watts, purchase_price, lifetime_hours, amortization_rate, other_params)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                p.name,
                p.power_watts,
                p.purchase_price,
                p.lifetime_hours,
                p.amortization_rate,
                Store::to_json(&p.other_params)?,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Update an existing printer profile.
    pub fn update_printer(&mut self, p: &PrinterProfile) -> Result<()> {
        validate(p)?;
        let id = p.id.ok_or_else(|| DbError::Validation("yazıcı id'si yok".into()))?;
        let changed = self.conn.execute(
            "UPDATE printers SET
                name = ?2, power_watts = ?3, purchase_price = ?4,
                lifetime_hours = ?5, amortization_rate = ?6, other_params = ?7,
                updated_at = datetime('now')
             WHERE id = ?1",
            params![
                id,
                p.name,
                p.power_watts,
                p.purchase_price,
                p.lifetime_hours,
                p.amortization_rate,
                Store::to_json(&p.other_params)?,
            ],
        )?;
        if changed == 0 {
            return Err(DbError::NotFound(format!("yazıcı #{id}")));
        }
        Ok(())
    }

    /// All printers, newest first.
    pub fn list_printers(&self) -> Result<Vec<PrinterProfile>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, name, power_watts, purchase_price, lifetime_hours,
                    amortization_rate, other_params
             FROM printers ORDER BY name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], row_to_printer)?;
        rows.collect::<std::result::Result<_, _>>().map_err(Into::into)
    }

    /// Fetch a single printer by id.
    pub fn get_printer(&self, id: i64) -> Result<PrinterProfile> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, name, power_watts, purchase_price, lifetime_hours,
                    amortization_rate, other_params
             FROM printers WHERE id = ?1",
        )?;
        stmt.query_row([id], row_to_printer)
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => {
                    DbError::NotFound(format!("yazıcı #{id}"))
                }
                other => other.into(),
            })
    }

    /// Delete a printer. Prints referencing it keep their snapshot data
    /// (foreign key is ON DELETE SET NULL).
    pub fn delete_printer(&mut self, id: i64) -> Result<()> {
        let changed = self
            .conn
            .execute("DELETE FROM printers WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(DbError::NotFound(format!("yazıcı #{id}")));
        }
        Ok(())
    }
}

fn validate(p: &PrinterProfile) -> Result<()> {
    if p.name.trim().is_empty() {
        return Err(DbError::Validation("yazıcı adı boş olamaz".into()));
    }
    if p.power_watts < 0.0
        || p.purchase_price < 0.0
        || p.lifetime_hours <= 0.0
        || !(0.0..=100.0).contains(&p.amortization_rate)
    {
        return Err(DbError::Validation(
            "güç, fiyat ≥ 0; ömür > 0; amortisman oranı %0–100 aralığında olmalı".into(),
        ));
    }
    Ok(())
}

fn row_to_printer(row: &rusqlite::Row<'_>) -> rusqlite::Result<PrinterProfile> {
    let other: Option<String> = row.get(6)?;
    Ok(PrinterProfile {
        id: Some(row.get(0)?),
        name: row.get(1)?,
        power_watts: row.get(2)?,
        purchase_price: row.get(3)?,
        lifetime_hours: row.get(4)?,
        amortization_rate: row.get(5)?,
        other_params: json_map_or_empty(other.as_deref()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PrinterProfile {
        PrinterProfile {
            id: None,
            name: "MK4".into(),
            power_watts: 200.0,
            purchase_price: 45000.0,
            lifetime_hours: 8000.0,
            amortization_rate: 100.0,
            other_params: Default::default(),
        }
    }

    #[test]
    fn printer_crud_roundtrip() {
        let mut store = Store::open_in_memory().unwrap();

        let id = store.insert_printer(&sample()).unwrap();
        let mut p = store.get_printer(id).unwrap();
        assert_eq!(p.name, "MK4");
        assert!((p.purchase_price - 45000.0).abs() < 1e-9);

        p.name = "MK4S".into();
        p.power_watts = 250.0;
        store.update_printer(&p).unwrap();
        assert_eq!(store.list_printers().unwrap()[0].name, "MK4S");

        store.delete_printer(id).unwrap();
        assert!(store.list_printers().unwrap().is_empty());
        assert!(store.get_printer(id).is_err());
    }

    #[test]
    fn rejects_invalid_printer() {
        let mut store = Store::open_in_memory().unwrap();
        let mut p = sample();
        p.name = "  ".into();
        assert!(store.insert_printer(&p).is_err());

        let mut p = sample();
        p.lifetime_hours = 0.0;
        assert!(store.insert_printer(&p).is_err());
    }
}
