use super::{AppResult, OptionalExtension, SqliteFlowerStore};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS gallery(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 fingerprint INTEGER NOT NULL,
 png BLOB NOT NULL,
 saved INTEGER NOT NULL,
 displayed INTEGER,
 favorite INTEGER NOT NULL DEFAULT 0,
 title TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS gallery_match ON gallery(fingerprint);
CREATE INDEX IF NOT EXISTS gallery_order ON gallery(saved DESC,id DESC);
";

pub struct GalleryItem {
    pub id: i64,
    pub saved: i64,
    pub displayed: Option<i64>,
    pub favorite: bool,
    pub title: String,
}

fn trim(db: &rusqlite::Connection) -> AppResult<()> {
    db.execute("DELETE FROM gallery WHERE id IN (SELECT id FROM gallery WHERE favorite=0 ORDER BY saved DESC,id DESC LIMIT -1 OFFSET 90)",[])?;
    Ok(())
}

impl SqliteFlowerStore {
    pub fn archive(&self, png: &[u8], now: i64, displayed: bool) -> AppResult<i64> {
        // The fingerprint shortlists matches. Compare the complete PNG before reusing an ID.
        let key = png.iter().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        }) as i64;
        let tx = rusqlite::Transaction::new_unchecked(
            &self.0,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let existing: Option<i64> = tx
            .query_row(
                "SELECT id FROM gallery WHERE fingerprint=?1 AND png=?2",
                (key, png),
                |r| r.get(0),
            )
            .optional()?;
        let id = if let Some(id) = existing {
            if displayed {
                tx.execute(
                    "UPDATE gallery SET saved=?1,displayed=?1 WHERE id=?2",
                    (now, id),
                )?;
            }
            id
        } else {
            tx.execute(
                "INSERT INTO gallery(fingerprint,png,saved,displayed) VALUES(?1,?2,?3,?4)",
                (key, png, now, displayed.then_some(now)),
            )?;
            let id = tx.last_insert_rowid();
            trim(&tx)?;
            id
        };
        tx.commit()?;
        Ok(id)
    }

    pub fn gallery(&self, favorites: bool, offset: u32, limit: u32) -> AppResult<Vec<GalleryItem>> {
        let mut query=self.0.prepare("SELECT id,saved,displayed,favorite,title FROM gallery WHERE favorite>=?1 ORDER BY saved DESC,id DESC LIMIT ?2 OFFSET ?3")?;
        Ok(query
            .query_map((favorites, limit, offset), |r| {
                Ok(GalleryItem {
                    id: r.get(0)?,
                    saved: r.get(1)?,
                    displayed: r.get(2)?,
                    favorite: r.get(3)?,
                    title: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?)
    }

    pub fn gallery_image(&self, id: i64) -> AppResult<Option<Vec<u8>>> {
        Ok(self
            .0
            .query_row("SELECT png FROM gallery WHERE id=?1", [id], |r| r.get(0))
            .optional()?)
    }
    pub fn favorite(&self, id: i64, on: bool) -> AppResult<bool> {
        let tx = self.0.unchecked_transaction()?;
        let found = tx.execute("UPDATE gallery SET favorite=?1 WHERE id=?2", (on, id))? > 0;
        if !on {
            trim(&tx)?;
        }
        tx.commit()?;
        Ok(found)
    }
    pub fn name_image(&self, id: i64, name: &str) -> AppResult<bool> {
        if name.chars().count() > 40 {
            return Err("title too long".into());
        }
        Ok(self
            .0
            .execute("UPDATE gallery SET title=?1 WHERE id=?2", (name.trim(), id))?
            > 0)
    }
}

#[test]
fn favorites_survive_pruning_and_replays_preserve_names() -> AppResult<()> {
    let db = SqliteFlowerStore::open(":memory:")?;
    let id = db.archive(&[0], 1, false)?;
    assert!(db.favorite(id, true)?);
    assert!(db.name_image(id, "第一束")?);
    for i in 1..=100u8 {
        db.archive(&[i], i.into(), false)?;
    }
    assert_eq!(db.gallery(false, 0, 200)?.len(), 91);
    assert_eq!(db.gallery_image(id)?, Some(vec![0]));
    assert_eq!(db.archive(&[0], 150, true)?, id);
    let items = db.gallery(true, 0, 10)?;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "第一束");
    assert_eq!(items[0].displayed, Some(150));
    assert!(db.favorite(id, false)?);
    assert_eq!(db.gallery(false, 0, 200)?.len(), 90);
    assert!(db.gallery(true, 0, 10)?.is_empty());
    Ok(())
}
