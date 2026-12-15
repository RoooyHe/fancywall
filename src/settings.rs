use chrono::{Datelike, FixedOffset, Utc};

use crate::{
    AppResult,
    domain::{DisplayMode, FlowerPlate, PlateLayout},
    flower_store::{FramePreferences, SqliteFlowerStore},
    service::{PlateAssessment, SceneSelection, SceneService},
};

pub struct FrameSettings {
    mode: DisplayMode,
    pub layout: PlateLayout,
    month: Option<u8>,
    region: Option<String>,
    slot: usize,
    mock_snapshot: Option<u8>,
}

impl FrameSettings {
    pub fn from_store(store: &SqliteFlowerStore) -> AppResult<Self> {
        let preferences = store.frame_preferences()?;
        let mut settings = Self::from_preferences(preferences);
        let overrides = Self::from_env()?;
        settings.region = overrides.region.or(settings.region);
        settings.month = overrides.month.or(settings.month);
        settings.mock_snapshot = overrides.mock_snapshot.or(settings.mock_snapshot);
        settings.slot = overrides.slot;
        Ok(settings)
    }

    pub fn from_preferences(prefs: FramePreferences) -> Self {
        Self {
            mode: prefs.mode,
            layout: prefs.layout,
            month: prefs.month,
            region: prefs.region,
            mock_snapshot: prefs.mock_snapshot,
            slot: 0,
        }
    }

    fn from_env() -> AppResult<Self> {
        let month = optional_value("FLOWER_MONTH")?
            .map(|month| month.parse::<u8>())
            .transpose()?;
        if month.is_some_and(|month| !(1..=12).contains(&month)) {
            return Err("FLOWER_MONTH must be in 1..=12".into());
        }
        let mock_snapshot = optional_value("FLOWER_MOCK_SNAPSHOT")?
            .map(|value| value.parse::<u8>())
            .transpose()?;
        if mock_snapshot.is_some_and(|value| value > 2) {
            return Err("FLOWER_MOCK_SNAPSHOT must be 0, 1 or 2".into());
        }
        Ok(Self {
            mode: DisplayMode::default(),
            layout: PlateLayout::default(),
            month,
            mock_snapshot,
            region: optional_value("FLOWER_REGION")?,
            slot: optional_value("FLOWER_SLOT")?
                .map(|slot| slot.parse())
                .transpose()?
                .unwrap_or_default(),
        })
    }

    pub fn mode(&self) -> DisplayMode {
        self.mode
    }

    pub fn display_plate(
        &self,
        service: &SceneService<SqliteFlowerStore>,
    ) -> AppResult<(DisplayMode, FlowerPlate)> {
        let (plate, _) = self.display_plan(service)?;
        Ok((self.mode, plate))
    }

    pub fn display_plan(
        &self,
        service: &SceneService<SqliteFlowerStore>,
    ) -> AppResult<(FlowerPlate, Vec<PlateAssessment>)> {
        service.plan_display(
            self.mode,
            self.selection(),
            "昆明",
            self.mock_sales(),
            self.layout,
        )
    }

    pub fn mock_sales(&self) -> &'static [(&'static str, u32)] {
        let snapshot = self.mock_snapshot.unwrap_or_else(|| {
            let china = FixedOffset::east_opt(8 * 3600).expect("valid China Standard Time offset");
            1 + (Utc::now()
                .with_timezone(&china)
                .num_days_from_ce()
                .rem_euclid(2) as u8)
        });
        match snapshot {
            0 => &[],
            1 => &[
                ("camellia-reticulata", 320),
                ("rhododendron-demo", 180),
                ("winter-cymbidium-demo", 210),
            ],
            _ => &[
                ("camellia-reticulata", 170),
                ("rhododendron-demo", 450),
                ("winter-cymbidium-demo", 390),
            ],
        }
    }

    pub fn selection(&self) -> SceneSelection<'_> {
        let month = self.month.unwrap_or_else(|| {
            let china = FixedOffset::east_opt(8 * 3600).expect("valid China Standard Time offset");
            Utc::now().with_timezone(&china).month() as u8
        });
        SceneSelection {
            month,
            region: self.region.as_deref(),
            slot: self.slot,
        }
    }
}

fn optional_value(key: &str) -> AppResult<Option<String>> {
    match std::env::var(key) {
        Ok(value) => {
            let value = value.trim();
            Ok((!value.is_empty()).then(|| value.to_owned()))
        }
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(format!("{key}: {error}").into()),
    }
}
