//! Customer quote persistence.
//!
//! Each quote stores the priced calculation snapshot (including the
//! discount) so it survives print deletion and formula changes.

use layerledger_core::model::Quote;
use rusqlite::params;

use crate::error::{DbError, Result};
use crate::store::Store;

impl Store {
    /// Save a new quote with its calculation snapshot; returns the id.
    pub fn save_quote(&mut self, quote: &Quote) -> Result<i64> {
        validate(quote)?;
        let calculation_json = Store::to_json(&quote.calculation)?;
        self.conn.execute(
            "INSERT INTO quotes (title, customer, print_id, discount_rate, calculation_json)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                quote.title,
                quote.customer,
                quote.print_id,
                quote.discount_rate,
                calculation_json,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Update an existing quote (title, customer, discount, snapshot).
    pub fn update_quote(&mut self, quote: &Quote) -> Result<()> {
        validate(quote)?;
        let id = quote
            .id
            .ok_or_else(|| DbError::Validation("teklif id'si yok".into()))?;
        let calculation_json = Store::to_json(&quote.calculation)?;
        let changed = self.conn.execute(
            "UPDATE quotes SET
                title = ?2, customer = ?3, print_id = ?4,
                discount_rate = ?5, calculation_json = ?6,
                updated_at = datetime('now')
             WHERE id = ?1",
            params![
                id,
                quote.title,
                quote.customer,
                quote.print_id,
                quote.discount_rate,
                calculation_json,
            ],
        )?;
        if changed == 0 {
            return Err(DbError::NotFound(format!("teklif #{id}")));
        }
        Ok(())
    }

    /// All quotes, newest first.
    pub fn list_quotes(&self) -> Result<Vec<Quote>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, title, customer, print_id, discount_rate, calculation_json,
                    created_at, updated_at
             FROM quotes ORDER BY created_at DESC, id DESC",
        )?;
        let rows = stmt.query_map([], row_to_quote)?;
        rows.collect::<std::result::Result<_, _>>().map_err(Into::into)
    }

    /// Fetch one quote by id.
    pub fn get_quote(&self, id: i64) -> Result<Quote> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, title, customer, print_id, discount_rate, calculation_json,
                    created_at, updated_at
             FROM quotes WHERE id = ?1",
        )?;
        stmt.query_row([id], row_to_quote).map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => DbError::NotFound(format!("teklif #{id}")),
            other => other.into(),
        })
    }

    /// Delete a quote.
    pub fn delete_quote(&mut self, id: i64) -> Result<()> {
        let changed = self.conn.execute("DELETE FROM quotes WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(DbError::NotFound(format!("teklif #{id}")));
        }
        Ok(())
    }
}

fn validate(quote: &Quote) -> Result<()> {
    if quote.title.trim().is_empty() {
        return Err(DbError::Validation("teklif başlığı boş olamaz".into()));
    }
    if !(0.0..=100.0).contains(&quote.discount_rate) {
        return Err(DbError::Validation(
            "iskonto oranı %0–100 aralığında olmalı".into(),
        ));
    }
    Ok(())
}

fn row_to_quote(row: &rusqlite::Row<'_>) -> rusqlite::Result<Quote> {
    let calculation_json: String = row.get(5)?;
    Ok(Quote {
        id: Some(row.get(0)?),
        title: row.get(1)?,
        customer: row.get(2)?,
        print_id: row.get(3)?,
        discount_rate: row.get(4)?,
        calculation: serde_json::from_str(&calculation_json).unwrap_or_default(),
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use layerledger_core::calc::CalculationResult;
    use layerledger_core::model::{PrintFilamentUsage, PrintRecord};

    fn sample_quote() -> Quote {
        let mut calculation = CalculationResult::default();
        calculation.values.insert("total_cost".into(), 51.0);
        calculation.values.insert("final_price".into(), 60.0);
        Quote {
            id: None,
            title: "Müşteri A — vazo".into(),
            customer: Some("Müşteri A".into()),
            print_id: None,
            discount_rate: 10.0,
            calculation,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn quote_crud_roundtrip() {
        let mut store = Store::open_in_memory().unwrap();

        let id = store.save_quote(&sample_quote()).unwrap();
        let mut q = store.get_quote(id).unwrap();
        assert_eq!(q.title, "Müşteri A — vazo");
        assert_eq!(q.calculation.get("final_price"), Some(60.0));

        q.discount_rate = 20.0;
        q.calculation.values.insert("final_price".into(), 55.0);
        store.update_quote(&q).unwrap();
        assert_eq!(store.list_quotes().unwrap()[0].discount_rate, 20.0);

        store.delete_quote(id).unwrap();
        assert!(store.list_quotes().unwrap().is_empty());
        assert!(store.get_quote(id).is_err());
    }

    #[test]
    fn rejects_invalid_quote() {
        let mut store = Store::open_in_memory().unwrap();

        let mut q = sample_quote();
        q.title = "  ".into();
        assert!(store.save_quote(&q).is_err());

        let mut q = sample_quote();
        q.discount_rate = 150.0;
        assert!(store.save_quote(&q).is_err());
    }

    #[test]
    fn print_deletion_keeps_the_quote_snapshot() {
        let mut store = Store::open_in_memory().unwrap();
        let print_id = store
            .save_print(&PrintRecord {
                id: None,
                title: "Vazo".into(),
                printer_id: None,
                batch_id: None,
                duration_hours: Some(1.0),
                source_3mf: None,
                notes: None,
                filaments: vec![PrintFilamentUsage {
                    filament_id: None,
                    filament_name: "PLA".into(),
                    weight_g: 10.0,
                    purge_waste_g: 0.0,
                    price_per_kg: 400.0,
                }],
                calculation: CalculationResult::default(),
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();

        let mut q = sample_quote();
        q.print_id = Some(print_id);
        let quote_id = store.save_quote(&q).unwrap();

        store.delete_print(print_id).unwrap();
        let loaded = store.get_quote(quote_id).unwrap();
        assert_eq!(loaded.print_id, None);
        assert_eq!(loaded.calculation.get("final_price"), Some(60.0));
    }
}
