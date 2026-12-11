//! Filament persistence.

use layerledger_core::model::Filament;
use rusqlite::params;

use crate::error::{DbError, Result};
use crate::store::Store;

impl Store {
    /// Insert a new filament type; returns the new id.
    pub fn insert_filament(&mut self, f: &Filament) -> Result<i64> {
        validate(f)?;
        self.conn.execute(
            "INSERT INTO filaments (name, material, price_per_kg, spool_grams, density_g_cm3, color)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                f.name,
                f.material,
                f.price_per_kg,
                f.spool_grams,
                f.density_g_cm3,
                f.color,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Update an existing filament.
    pub fn update_filament(&mut self, f: &Filament) -> Result<()> {
        validate(f)?;
        let id = f.id.ok_or_else(|| DbError::Validation("filament id'si yok".into()))?;
        let changed = self.conn.execute(
            "UPDATE filaments SET
                name = ?2, material = ?3, price_per_kg = ?4,
                spool_grams = ?5, density_g_cm3 = ?6, color = ?7,
                updated_at = datetime('now')
             WHERE id = ?1",
            params![
                id,
                f.name,
                f.material,
                f.price_per_kg,
                f.spool_grams,
                f.density_g_cm3,
                f.color,
            ],
        )?;
        if changed == 0 {
            return Err(DbError::NotFound(format!("filament #{id}")));
        }
        Ok(())
    }

    /// All filaments, newest first.
    pub fn list_filaments(&self) -> Result<Vec<Filament>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, name, material, price_per_kg, spool_grams, density_g_cm3, color
             FROM filaments ORDER BY name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], row_to_filament)?;
        rows.collect::<std::result::Result<_, _>>().map_err(Into::into)
    }

    /// Fetch a single filament by id.
    pub fn get_filament(&self, id: i64) -> Result<Filament> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, name, material, price_per_kg, spool_grams, density_g_cm3, color
             FROM filaments WHERE id = ?1",
        )?;
        stmt.query_row([id], row_to_filament).map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound(format!("filament #{id}"))
            }
            other => other.into(),
        })
    }

    /// Delete a filament. Prints keep their snapshot rows.
    pub fn delete_filament(&mut self, id: i64) -> Result<()> {
        let changed = self
            .conn
            .execute("DELETE FROM filaments WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(DbError::NotFound(format!("filament #{id}")));
        }
        Ok(())
    }
}

fn validate(f: &Filament) -> Result<()> {
    if f.name.trim().is_empty() {
        return Err(DbError::Validation("filament adı boş olamaz".into()));
    }
    if f.material.trim().is_empty() {
        return Err(DbError::Validation("malzeme türü boş olamaz".into()));
    }
    if f.price_per_kg < 0.0 {
        return Err(DbError::Validation("kg fiyatı negatif olamaz".into()));
    }
    if let Some(s) = f.spool_grams {
        if s <= 0.0 {
            return Err(DbError::Validation("makara ağırlığı 0'dan büyük olmalı".into()));
        }
    }
    Ok(())
}

fn row_to_filament(row: &rusqlite::Row<'_>) -> rusqlite::Result<Filament> {
    Ok(Filament {
        id: Some(row.get(0)?),
        name: row.get(1)?,
        material: row.get(2)?,
        price_per_kg: row.get(3)?,
        spool_grams: row.get(4)?,
        density_g_cm3: row.get(5)?,
        color: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Filament {
        Filament {
            id: None,
            name: "Beyaz PLA".into(),
            material: "PLA".into(),
            price_per_kg: 420.0,
            spool_grams: Some(1000.0),
            density_g_cm3: Some(1.24),
            color: Some("#FFFFFF".into()),
        }
    }

    #[test]
    fn filament_crud_roundtrip() {
        let mut store = Store::open_in_memory().unwrap();

        let id = store.insert_filament(&sample()).unwrap();
        let mut f = store.get_filament(id).unwrap();
        assert_eq!(f.name, "Beyaz PLA");
        assert_eq!(f.spool_grams, Some(1000.0));

        f.price_per_kg = 450.0;
        store.update_filament(&f).unwrap();
        assert!((store.list_filaments().unwrap()[0].price_per_kg - 450.0).abs() < 1e-9);

        store.delete_filament(id).unwrap();
        assert!(store.list_filaments().unwrap().is_empty());
    }

    #[test]
    fn rejects_invalid_filament() {
        let mut store = Store::open_in_memory().unwrap();
        let mut f = sample();
        f.price_per_kg = -1.0;
        assert!(store.insert_filament(&f).is_err());
    }
}
