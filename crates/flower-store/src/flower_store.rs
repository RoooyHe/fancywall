use std::path::Path;

use rusqlite::{Connection, OptionalExtension};

use flower_data::DemoFlowerRepository;
use flower_domain::{
    AppResult, FlowerRepository,
    domain::{BouquetDesign, BouquetStyle, DisplayMode, PlateLayout, Vessel},
    flower::Flower,
};

pub struct SqliteFlowerStore(Connection);

mod gallery;
pub use gallery::GalleryItem;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BouquetChoice {
    pub offset: u32,
    pub locked_day: Option<i32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanelOptions {
    pub brightness: i16,
    pub contrast: i16,
    pub native: bool,
    // -1 manual, None hourly, 0..=23 local hour in China
    pub hour: Option<i8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameRuntime {
    pub last_success_at: Option<i64>,
    pub error: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct FramePreferences {
    pub calendar: bool,
    pub design: BouquetDesign,
    pub daily: bool,
    pub mode: DisplayMode,
    pub layout: PlateLayout,
    pub region: Option<String>,
    pub month: Option<u8>,
    pub mock_snapshot: Option<u8>,
}

impl FramePreferences {
    pub fn validate(&self) -> AppResult<()> {
        if self.region.as_ref().is_some_and(|region| {
            region.trim().is_empty()
                || region.chars().count() > 32
                || region.chars().any(char::is_control)
        }) {
            return Err("地区请输入 1–32 个字符".into());
        }
        if self.month.is_some_and(|month| !(1..=12).contains(&month)) {
            return Err("月份必须在 1–12 之间".into());
        }
        if self.mock_snapshot.is_some_and(|snapshot| snapshot > 2) {
            return Err("请选择有效的模拟销量选项".into());
        }
        Ok(())
    }
}

impl SqliteFlowerStore {
    pub fn open(path: impl AsRef<Path>) -> AppResult<Self> {
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.pragma_update(None, "foreign_keys", true)?;
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS frame_preferences (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                region TEXT,
                month INTEGER CHECK (month BETWEEN 1 AND 12),
                mock_snapshot INTEGER CHECK (mock_snapshot BETWEEN 0 AND 2)
            );
            CREATE TABLE IF NOT EXISTS bouquet_choice (
                id INTEGER PRIMARY KEY CHECK(id=1),
                rotation INTEGER NOT NULL DEFAULT 0,
                locked_day INTEGER
            );
            CREATE TABLE IF NOT EXISTS panel_options (
                id INTEGER PRIMARY KEY CHECK(id=1),
                brightness INTEGER NOT NULL CHECK(brightness BETWEEN -50 AND 50),
                contrast INTEGER NOT NULL CHECK(contrast BETWEEN -50 AND 50),
                native INTEGER NOT NULL,
                hour INTEGER CHECK(hour BETWEEN -1 AND 23)
            );
            CREATE TABLE IF NOT EXISTS frame_runtime (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                last_success_at INTEGER,
                error TEXT
            );",
        )?;
        transaction.execute_batch(gallery::SCHEMA)?;
        crate::records::migrate(&transaction)?;
        let has_mode: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('frame_preferences') WHERE name = 'mode')",
            [],
            |row| row.get(0),
        )?;
        if !has_mode {
            transaction.execute_batch(
                "ALTER TABLE frame_preferences ADD COLUMN mode TEXT NOT NULL DEFAULT 'seasonal'
                 CHECK (mode IN ('seasonal', 'market', 'botanical'));",
            )?;
        }
        for (column, default) in [("bouquet_style", "round"), ("vessel", "auto")] {
            let exists: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('frame_preferences') WHERE name=?1)",
                [column],
                |row| row.get(0),
            )?;
            if !exists {
                transaction.execute_batch(&format!("ALTER TABLE frame_preferences ADD COLUMN {column} TEXT NOT NULL DEFAULT '{default}'"))?;
            }
        }
        let has_calendar:bool=transaction.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('frame_preferences') WHERE name='calendar')",[],|row|row.get(0))?;
        if !has_calendar {
            transaction.execute_batch("ALTER TABLE frame_preferences ADD COLUMN calendar INTEGER NOT NULL DEFAULT 0 CHECK(calendar IN (0,1))")?;
        }
        let has_daily: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('frame_preferences') WHERE name = 'daily')",
            [], |row| row.get(0),
        )?;
        if !has_daily {
            transaction.execute_batch("ALTER TABLE frame_preferences ADD COLUMN daily INTEGER NOT NULL DEFAULT 0 CHECK(daily IN (0,1))")?;
        }
        let has_layout: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('frame_preferences') WHERE name = 'layout')",
            [],
            |row| row.get(0),
        )?;
        if !has_layout {
            transaction.execute_batch(
                "ALTER TABLE frame_preferences ADD COLUMN layout TEXT NOT NULL DEFAULT 'tiled'
                 CHECK (layout IN ('tiled', 'bouquet'));",
            )?;
        }
        transaction.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS reset_bouquet_choice
             AFTER UPDATE ON frame_preferences
             WHEN NEW.daily=0 OR NEW.region IS NOT OLD.region OR NEW.month IS NOT OLD.month
                  OR NEW.mode<>OLD.mode OR NEW.layout<>OLD.layout
             BEGIN DELETE FROM bouquet_choice WHERE id=1; END;",
        )?;
        for flower in DemoFlowerRepository.list()? {
            crate::records::seed_if_missing(&transaction, &flower)?;
        }
        transaction.commit()?;
        Ok(Self(connection))
    }

    pub fn frame_runtime(&self) -> AppResult<FrameRuntime> {
        Ok(self
            .0
            .query_row(
                "SELECT last_success_at, error FROM frame_runtime WHERE id = 1",
                [],
                |row| {
                    Ok(FrameRuntime {
                        last_success_at: row.get(0)?,
                        error: row.get(1)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_default())
    }

    pub fn save_frame_runtime(&self, runtime: &FrameRuntime) -> AppResult<()> {
        self.0.execute(
            "INSERT INTO frame_runtime (id, last_success_at, error) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET last_success_at=COALESCE(excluded.last_success_at, frame_runtime.last_success_at),
                 error=excluded.error",
            (&runtime.last_success_at, &runtime.error),
        )?;
        Ok(())
    }

    pub fn frame_preferences(&self) -> AppResult<FramePreferences> {
        Ok(self
            .0
            .query_row(
                "SELECT region, month, mock_snapshot, mode, layout, daily, bouquet_style,vessel,calendar FROM frame_preferences WHERE id = 1",
                [],
                |row| {
                    Ok(FramePreferences {
                        calendar:row.get(8)?,daily: row.get(5)?,design:BouquetDesign{style:BouquetStyle::from_key(&row.get::<_,String>(6)?).unwrap_or_default(),vessel:Vessel::from_key(&row.get::<_,String>(7)?).unwrap_or_default()},
                        region: row.get(0)?,
                        month: row.get(1)?,
                        mock_snapshot: row.get(2)?,
                        mode: DisplayMode::from_key(&row.get::<_, String>(3)?).unwrap_or_default(),
                        layout: PlateLayout::from_key(&row.get::<_, String>(4)?).unwrap_or_default(),
                    })
                },
            )
            .optional()?
            .unwrap_or_default())
    }

    pub fn bouquet_choice(&self) -> AppResult<BouquetChoice> {
        Ok(self
            .0
            .query_row(
                "SELECT rotation,locked_day FROM bouquet_choice WHERE id=1",
                [],
                |row| {
                    Ok(BouquetChoice {
                        offset: row.get(0)?,
                        locked_day: row.get(1)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_default())
    }

    pub fn change_bouquet(
        &self,
        expected: BouquetChoice,
        choice: BouquetChoice,
    ) -> AppResult<bool> {
        let tx = self.0.unchecked_transaction()?;
        let prefs = self.frame_preferences()?;
        if !prefs.daily || self.bouquet_choice()? != expected {
            return Ok(false);
        }
        tx.execute(
            "INSERT OR REPLACE INTO bouquet_choice(id,rotation,locked_day) VALUES(1,?1,?2)",
            (choice.offset, choice.locked_day),
        )?;
        tx.commit()?;
        Ok(true)
    }

    pub fn panel_options(&self) -> AppResult<PanelOptions> {
        Ok(self
            .0
            .query_row(
                "SELECT brightness,contrast,native,hour FROM panel_options WHERE id=1",
                [],
                |r| {
                    Ok(PanelOptions {
                        brightness: r.get(0)?,
                        contrast: r.get(1)?,
                        native: r.get(2)?,
                        hour: r.get(3)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_default())
    }

    pub fn save_panel(&self, prefs: &FramePreferences, options: PanelOptions) -> AppResult<()> {
        let tx = self.0.unchecked_transaction()?;
        self.save_frame_preferences(prefs)?;
        tx.execute(
            "INSERT OR REPLACE INTO panel_options VALUES(1,?1,?2,?3,?4)",
            (
                options.brightness,
                options.contrast,
                options.native,
                options.hour,
            ),
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_frame_preferences(&self, preferences: &FramePreferences) -> AppResult<()> {
        preferences.validate()?;
        self.0.execute(
            "INSERT INTO frame_preferences (id, region, month, mock_snapshot, mode, layout, daily, bouquet_style,vessel,calendar) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET region = excluded.region,
                month = excluded.month, mock_snapshot = excluded.mock_snapshot, mode = excluded.mode, layout = excluded.layout, daily = excluded.daily, bouquet_style=excluded.bouquet_style,vessel=excluded.vessel,calendar=excluded.calendar",
            (&preferences.region, preferences.month, preferences.mock_snapshot, preferences.mode.key(), preferences.layout.key(), preferences.daily,preferences.design.style.key(),preferences.design.vessel.key(),preferences.calendar),
        )?;
        Ok(())
    }

    pub fn save(&self, flower: &Flower) -> AppResult<()> {
        let transaction = self.0.unchecked_transaction()?;
        crate::records::write(&transaction, flower)?;
        transaction.commit()?;
        Ok(())
    }
}

impl FlowerRepository for SqliteFlowerStore {
    fn list(&self) -> AppResult<Vec<Flower>> {
        crate::records::read(&self.0, None)
    }

    fn find_by_id(&self, id: &str) -> AppResult<Option<Flower>> {
        Ok(crate::records::read(&self.0, Some(id))?.pop())
    }
}

pub fn project_database() -> AppResult<SqliteFlowerStore> {
    SqliteFlowerStore::open(
        std::env::var_os("FLOWER_DB").unwrap_or_else(|| "flowers.sqlite3".into()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_changes_survive_reopen_and_seed() -> AppResult<()> {
        let path =
            std::env::temp_dir().join(format!("flower-store-{}.sqlite3", std::process::id()));
        let result = (|| -> AppResult<()> {
            let store = SqliteFlowerStore::open(&path)?;
            let mut flower = store.find_by_id("camellia-reticulata")?.unwrap();
            flower.common_name = "滇山茶测试".into();
            flower.image.as_mut().unwrap().commercial_use_allowed = Some(false);
            store.save(&flower)?;
            drop(store);

            let reopened = SqliteFlowerStore::open(&path)?;
            assert_eq!(reopened.find_by_id(&flower.id)?, Some(flower));
            assert!(reopened.find_by_id("missing")?.is_none());
            Ok(())
        })();
        let cleanup = std::fs::remove_file(path);
        result?;
        cleanup?;
        Ok(())
    }

    #[test]
    fn old_frame_preferences_gain_default_mode_and_keep_existing_fields() -> AppResult<()> {
        let path =
            std::env::temp_dir().join(format!("flower-preferences-{}.sqlite3", std::process::id()));
        let result = (|| -> AppResult<()> {
            let legacy = Connection::open(&path)?;
            legacy.execute_batch(
                "CREATE TABLE frame_preferences (id INTEGER PRIMARY KEY, region TEXT, month INTEGER, mock_snapshot INTEGER);
                 INSERT INTO frame_preferences VALUES (1, '昆明', 12, 2);"
            )?;
            drop(legacy);
            let store = SqliteFlowerStore::open(&path)?;
            let mut prefs = store.frame_preferences()?;
            assert_eq!(prefs.mode, DisplayMode::Seasonal);
            assert_eq!(prefs.layout, PlateLayout::Tiled);
            assert_eq!(prefs.region.as_deref(), Some("昆明"));
            assert_eq!(prefs.month, Some(12));
            assert_eq!(prefs.mock_snapshot, Some(2));

            prefs.layout = PlateLayout::Bouquet;
            for mode in DisplayMode::ALL {
                prefs.mode = mode;
                store.save_frame_preferences(&prefs)?;
                assert_eq!(SqliteFlowerStore::open(&path)?.frame_preferences()?, prefs);
            }
            Ok(())
        })();
        let cleanup = std::fs::remove_file(path);
        result?;
        cleanup?;
        Ok(())
    }

    #[test]
    fn legacy_json_migrates_all_fields_and_seeds_new_specimens() -> AppResult<()> {
        let path = std::env::temp_dir().join(format!(
            "flower-record-migration-{}.sqlite3",
            std::process::id()
        ));
        let result = (|| -> AppResult<()> {
            let legacy = Connection::open(&path)?;
            legacy.execute_batch(
                "CREATE TABLE flowers (id TEXT PRIMARY KEY NOT NULL, record TEXT NOT NULL)",
            )?;
            let mut custom = DemoFlowerRepository
                .find_by_id("camellia-reticulata")?
                .unwrap();
            custom.common_name = "自定义山茶".into();
            custom.distribution.reverse();
            custom.source.source_name = Some("本地资料".into());
            custom.source.source_url = Some("https://example.com/flower".into());
            custom.source.license = Some("自定义授权".into());
            custom.source.verified = true;
            custom.image.as_mut().unwrap().commercial_use_allowed = Some(false);
            legacy.execute(
                "INSERT INTO flowers VALUES (?1, ?2)",
                (&custom.id, serde_json::to_string(&custom)?),
            )?;
            drop(legacy);
            let store = SqliteFlowerStore::open(&path)?;
            assert_eq!(store.list()?.len(), 19);
            assert_eq!(store.find_by_id(&custom.id)?, Some(custom));
            assert_eq!(
                store
                    .find_by_id("sample-rose-demo")?
                    .unwrap()
                    .image
                    .unwrap()
                    .relative_path,
                "assets/flowers/plate-rose-demo.png"
            );
            assert!(!store.0.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('flowers') WHERE name='record')",
                [],
                |row| row.get::<_, bool>(0)
            )?);
            assert_eq!(SqliteFlowerStore::open(&path)?.list()?.len(), 19);
            Ok(())
        })();
        let cleanup = std::fs::remove_file(path);
        result?;
        cleanup?;
        Ok(())
    }

    #[test]
    fn failed_refresh_preserves_the_last_success_timestamp() -> AppResult<()> {
        let store = SqliteFlowerStore::open(":memory:")?;
        assert_eq!(store.frame_runtime()?, FrameRuntime::default());
        store.save_frame_runtime(&FrameRuntime {
            last_success_at: Some(123),
            error: None,
        })?;
        store.save_frame_runtime(&FrameRuntime {
            last_success_at: None,
            error: Some("测试故障".into()),
        })?;
        assert_eq!(
            store.frame_runtime()?,
            FrameRuntime {
                last_success_at: Some(123),
                error: Some("测试故障".into())
            }
        );
        store.save_frame_runtime(&FrameRuntime {
            last_success_at: None,
            error: None,
        })?;
        assert_eq!(
            store.frame_runtime()?,
            FrameRuntime {
                last_success_at: Some(123),
                error: None
            }
        );
        Ok(())
    }
}
