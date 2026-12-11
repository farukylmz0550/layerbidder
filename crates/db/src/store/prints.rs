//! Print record persistence (history).
//!
//! Saves store a full calculation snapshot as JSON so history stays
//! truthful even if formulas or profiles change later.

use layerledger_core::model::{PrintFilamentUsage, PrintRecord};
use rusqlite::params;

use crate::error::{DbError, Result};
use crate::store::Store;

impl Store {
    /// Save a print calculation with its filament rows; returns the id.
    pub fn save_print(&mut self, record: &PrintRecord) -> Result<i64> {
        validate(record)?;
        let calculation_json = Store::to_json(&record.calculation)?;

        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO prints
                (title, printer_id, batch_id, duration_hours, source_3mf, notes, calculation_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                record.title,
                record.printer_id,
                record.batch_id,
                record.duration_hours,
                record.source_3mf,
                record.notes,
                calculation_json,
            ],
        )?;
        let id = tx.last_insert_rowid();

        for f in &record.filaments {
            tx.execute(
                "INSERT INTO print_filaments
                    (print_id, filament_id, filament_name, weight_g, purge_waste_g, price_per_kg)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    id,
                    f.filament_id,
                    f.filament_name,
                    f.weight_g,
                    f.purge_waste_g,
                    f.price_per_kg,
                ],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }

    /// List all prints (newest first) with their filament rows.
    pub fn list_prints(&self) -> Result<Vec<PrintRecord>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, title, printer_id, batch_id, duration_hours, source_3mf, notes,
                    calculation_json, created_at, updated_at
             FROM prints ORDER BY created_at DESC, id DESC",
        )?;
        let rows = stmt.query_map([], row_to_print_header)?;
        let mut out = Vec::new();
        for row in rows {
            let mut record = row?;
            record.filaments = self.filaments_for_print(record.id.unwrap())?;
            out.push(record);
        }
        Ok(out)
    }

    /// Fetch one print with its filament rows.
    pub fn get_print(&self, id: i64) -> Result<PrintRecord> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, title, printer_id, batch_id, duration_hours, source_3mf, notes,
                    calculation_json, created_at, updated_at
             FROM prints WHERE id = ?1",
        )?;
        let mut record = stmt
            .query_row([id], row_to_print_header)
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => {
                    DbError::NotFound(format!("baskı #{id}"))
                }
                other => other.into(),
            })?;
        record.filaments = self.filaments_for_print(id)?;
        Ok(record)
    }

    /// Delete a print (cascades to its filament rows).
    pub fn delete_print(&mut self, id: i64) -> Result<()> {
        let changed = self
            .conn
            .execute("DELETE FROM prints WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(DbError::NotFound(format!("baskı #{id}")));
        }
        Ok(())
    }

    /// Simple search over title and notes (case-insensitive).
    pub fn search_prints(&self, query: &str) -> Result<Vec<PrintRecord>> {
        let pattern = format!("%{}%", query.trim());
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, title, printer_id, batch_id, duration_hours, source_3mf, notes,
                    calculation_json, created_at, updated_at
             FROM prints
             WHERE title LIKE ?1 COLLATE NOCASE OR notes LIKE ?1 COLLATE NOCASE
             ORDER BY created_at DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![pattern], row_to_print_header)?;
        let mut out = Vec::new();
        for row in rows {
            let mut record = row?;
            record.filaments = self.filaments_for_print(record.id.unwrap())?;
            out.push(record);
        }
        Ok(out)
    }

    fn filaments_for_print(&self, print_id: i64) -> Result<Vec<PrintFilamentUsage>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT filament_id, filament_name, weight_g, purge_waste_g, price_per_kg
             FROM print_filaments WHERE print_id = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([print_id], |row| {
            Ok(PrintFilamentUsage {
                filament_id: row.get(0)?,
                filament_name: row.get(1)?,
                weight_g: row.get(2)?,
                purge_waste_g: row.get(3)?,
                price_per_kg: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

fn validate(record: &PrintRecord) -> Result<()> {
    if record.title.trim().is_empty() {
        return Err(DbError::Validation("baskı başlığı boş olamaz".into()));
    }
    if record.filaments.is_empty() {
        return Err(DbError::Validation(
            "baskı kaydı en az bir filament içermeli".into(),
        ));
    }
    for f in &record.filaments {
        if f.weight_g < 0.0 || f.purge_waste_g < 0.0 || f.price_per_kg < 0.0 {
            return Err(DbError::Validation(format!(
                "filament '{}': ağırlık, fire ve fiyat negatif olamaz",
                f.filament_name
            )));
        }
    }
    if let Some(h) = record.duration_hours {
        if h < 0.0 {
            return Err(DbError::Validation("süre negatif olamaz".into()));
        }
    }
    Ok(())
}

fn row_to_print_header(row: &rusqlite::Row<'_>) -> rusqlite::Result<PrintRecord> {
    let calculation_json: String = row.get(7)?;
    let calculation = serde_json::from_str(&calculation_json).unwrap_or_default();
    Ok(PrintRecord {
        id: Some(row.get(0)?),
        title: row.get(1)?,
        printer_id: row.get(2)?,
        batch_id: row.get(3)?,
        duration_hours: row.get(4)?,
        source_3mf: row.get(5)?,
        notes: row.get(6)?,
        calculation,
        filaments: Vec::new(),
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use layerledger_core::calc::CalculationResult;
    use layerledger_core::model::{Filament, PrinterProfile, PrintFilamentUsage};

    fn sample_print(title: &str) -> PrintRecord {
        PrintRecord {
            id: None,
            title: title.into(),
            printer_id: None,
            batch_id: None,
            duration_hours: Some(2.5),
            source_3mf: None,
            notes: None,
            filaments: vec![PrintFilamentUsage {
                filament_id: None,
                filament_name: "PLA".into(),
                weight_g: 42.0,
                purge_waste_g: 1.5,
                price_per_kg: 400.0,
            }],
            calculation: CalculationResult::default(),
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn save_list_get_delete() {
        let mut store = Store::open_in_memory().unwrap();
        let id = store.save_print(&sample_print("Vazo")).unwrap();

        let all = store.list_prints().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].title, "Vazo");
        assert_eq!(all[0].filaments.len(), 1);
        assert_eq!(all[0].filaments[0].weight_g, 42.0);

        let got = store.get_print(id).unwrap();
        assert_eq!(got.id, Some(id));

        store.delete_print(id).unwrap();
        assert!(store.list_prints().unwrap().is_empty());
        assert!(store.get_print(id).is_err());
    }

    #[test]
    fn search_matches_title_and_notes() {
        let mut store = Store::open_in_memory().unwrap();
        let mut a = sample_print("Kapak");
        a.notes = Some("PETG ile".into());
        store.save_print(&a).unwrap();
        store.save_print(&sample_print("Vazo")).unwrap();

        assert_eq!(store.search_prints("kapak").unwrap().len(), 1);
        assert_eq!(store.search_prints("PETG").unwrap().len(), 1);
        assert_eq!(store.search_prints("yok").unwrap().len(), 0);
    }

    #[test]
    fn rejects_empty_prints() {
        let mut store = Store::open_in_memory().unwrap();
        let mut p = sample_print("  ");
        assert!(store.save_print(&p).is_err());

        p.title = "Geçerli".into();
        p.filaments.clear();
        assert!(store.save_print(&p).is_err());
    }

    #[test]
    fn snapshot_survives_formula_changes() {
        // The stored calculation JSON must deserialize back into a result.
        let mut store = Store::open_in_memory().unwrap();
        let mut p = sample_print("Snapshot");
        let mut calc = CalculationResult::default();
        calc.values.insert("total_cost".into(), 51.0);
        p.calculation = calc;
        let id = store.save_print(&p).unwrap();
        let loaded = store.get_print(id).unwrap();
        assert_eq!(loaded.calculation.get("total_cost"), Some(51.0));
    }

    #[test]
    fn references_printer_and_filament() {
        // Ensure foreign keys are wired (SET NULL on delete).
        let mut store = Store::open_in_memory().unwrap();
        let printer_id = store
            .insert_printer(&PrinterProfile {
                id: None,
                name: "P".into(),
                power_watts: 1.0,
                purchase_price: 1.0,
                lifetime_hours: 1.0,
                amortization_rate: 100.0,
                other_params: Default::default(),
            })
            .unwrap();
        let filament_id = store
            .insert_filament(&Filament {
                id: None,
                name: "F".into(),
                material: "PLA".into(),
                price_per_kg: 1.0,
                spool_grams: None,
                density_g_cm3: None,
                color: None,
            })
            .unwrap();

        let mut p = sample_print("FK");
        p.printer_id = Some(printer_id);
        p.filaments[0].filament_id = Some(filament_id);
        let id = store.save_print(&p).unwrap();

        store.delete_printer(printer_id).unwrap();
        store.delete_filament(filament_id).unwrap();

        let loaded = store.get_print(id).unwrap();
        assert_eq!(loaded.printer_id, None);
        assert_eq!(loaded.filaments[0].filament_id, None);
        assert_eq!(loaded.filaments[0].filament_name, "PLA"); // snapshot survives
    }
}
