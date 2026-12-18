use chrono::{Datelike, FixedOffset, Utc};

use crate::{
    AppResult,
    domain::{BouquetDesign, DisplayMode, FlowerPlate, PlateLayout},
    flower_store::{BouquetChoice, FramePreferences, SqliteFlowerStore},
    service::{PlateAssessment, PlateDecision, SceneSelection, SceneService},
};

pub struct FrameSettings {
    pub design: BouquetDesign,
    pub daily: bool,
    pub choice: BouquetChoice,
    pub day: chrono::NaiveDate,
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
        Self::draft(store, preferences, store.panel_options()?.hour)
    }

    pub fn draft(
        store: &SqliteFlowerStore,
        preferences: FramePreferences,
        hour: Option<i8>,
    ) -> AppResult<Self> {
        let old = store.frame_preferences()?;
        let keep = old.daily
            && preferences.daily
            && old.month == preferences.month
            && old.region == preferences.region
            && old.mode == preferences.mode
            && old.layout == preferences.layout;
        let calendar = preferences.calendar;
        let mut settings = Self::from_preferences(preferences);
        if settings.daily {
            if keep {
                settings.choice = store.bouquet_choice()?;
            }
            settings.day = settings
                .choice
                .locked_day
                .and_then(chrono::NaiveDate::from_num_days_from_ce_opt)
                .unwrap_or_else(|| bouquet_day(Utc::now(), hour.filter(|&h| h >= 0).unwrap_or(8)));
            if calendar && let Some((_, design)) = crate::calendar::theme(settings.day) {
                settings.design = design;
            }
        }
        let overrides = Self::from_env()?;
        settings.region = overrides.region.or(settings.region);
        settings.month = overrides.month.or(settings.month);
        settings.mock_snapshot = overrides.mock_snapshot.or(settings.mock_snapshot);
        settings.slot = overrides.slot;
        Ok(settings)
    }

    pub fn from_preferences(prefs: FramePreferences) -> Self {
        Self {
            design: prefs.design,
            daily: prefs.daily
                && prefs.mode == DisplayMode::Seasonal
                && prefs.layout == PlateLayout::Bouquet,
            day: bouquet_day(Utc::now(), 8),
            choice: Default::default(),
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
            design: Default::default(),
            daily: false,
            day: bouquet_day(Utc::now(), 8),
            choice: Default::default(),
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
        let (mut plate, mut entries) = if self.daily {
            service.daily_bouquet(
                self.selection(),
                (self.day.num_days_from_ce() as u32).wrapping_add(self.choice.offset),
            )
        } else {
            service.plan_display(
                self.mode,
                self.selection(),
                "昆明",
                self.mock_sales(),
                self.layout,
            )
        }?;
        if self.layout == PlateLayout::Bouquet {
            plate.design = self.design;
            let limit = self.design.limit();
            plate.specimens.truncate(limit);
            for entry in &mut entries {
                if matches!(entry.decision,PlateDecision::Selected(rank) if rank>limit) {
                    entry.decision = PlateDecision::BeyondLayoutLimit;
                }
            }
        }
        Ok((plate, entries))
    }

    pub fn next_choice(
        &self,
        service: &SceneService<SqliteFlowerStore>,
        random: bool,
    ) -> AppResult<Option<BouquetChoice>> {
        if !self.daily || self.choice.locked_day.is_some() {
            return Ok(None);
        }
        let (_, entries) = self.display_plan(service)?;
        let count = entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.decision,
                    PlateDecision::Selected(_) | PlateDecision::BeyondLayoutLimit
                )
            })
            .count() as u32;
        if count < 2 {
            return Ok(None);
        }
        let step = if random {
            1 + Utc::now().timestamp_subsec_nanos() % (count - 1)
        } else {
            1
        };
        Ok(Some(BouquetChoice {
            offset: self.choice.offset.wrapping_add(step),
            locked_day: None,
        }))
    }

    pub fn mock_sales(&self) -> &'static [(&'static str, u32)] {
        if self.daily {
            return &[];
        }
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
            if self.daily {
                self.day.month() as u8
            } else {
                Utc::now().with_timezone(&china).month() as u8
            }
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

pub fn bouquet_day(now: chrono::DateTime<Utc>, hour: i8) -> chrono::NaiveDate {
    // The day changes at the selected Beijing hour, including across month boundaries.
    (now + chrono::TimeDelta::hours(8 - i64::from(hour))).date_naive()
}

#[test]
fn bouquet_changes_at_beijing_eight() {
    let at = |s: &str, h| bouquet_day(s.parse().unwrap(), h).to_string();
    assert_eq!(at("2026-12-31T23:59:59Z", 8), "2026-12-31");
    assert_eq!(at("2027-01-01T00:00:00Z", 8), "2027-01-01");
    assert_eq!(at("2027-01-01T00:00:00Z", 10), "2026-12-31");
}

#[test]
fn bouquet_choice_survives_settings_changes_and_resets_on_new_selection() -> AppResult<()> {
    let store = SqliteFlowerStore::open(":memory:")?;
    let mut prefs = FramePreferences {
        daily: true,
        layout: PlateLayout::Bouquet,
        mode: DisplayMode::Seasonal,
        ..Default::default()
    };
    store.save_frame_preferences(&prefs)?;
    let original = store.bouquet_choice()?;
    let locked = BouquetChoice {
        offset: 2,
        locked_day: Some(
            chrono::NaiveDate::from_ymd_opt(2026, 12, 31)
                .unwrap()
                .num_days_from_ce(),
        ),
    };
    assert!(store.change_bouquet(original, locked)?);
    assert!(!store.change_bouquet(original, original)?);
    store.save_panel(
        &prefs,
        crate::flower_store::PanelOptions {
            contrast: 40,
            ..Default::default()
        },
    )?;
    let settings = FrameSettings::from_store(&store)?;
    assert_eq!(settings.choice, locked);
    assert_eq!(settings.day.to_string(), "2026-12-31");
    prefs.region = Some("昆明".to_owned());
    store.save_frame_preferences(&prefs)?;
    assert_eq!(store.bouquet_choice()?, original);
    Ok(())
}

#[test]
fn styles_keep_the_selected_flower_count_and_saved_vessel() -> AppResult<()> {
    use crate::domain::{BouquetStyle, Vessel};
    let service = SceneService::new(SqliteFlowerStore::open(":memory:")?);
    for &(style, _, _) in BouquetStyle::OPTIONS {
        for &(vessel, _, _) in Vessel::OPTIONS {
            let design = BouquetDesign { style, vessel };
            let prefs = FramePreferences {
                daily: true,
                month: Some(12),
                layout: PlateLayout::Bouquet,
                design,
                ..Default::default()
            };
            service.repository().save_frame_preferences(&prefs)?;
            let saved = service.repository().frame_preferences()?;
            assert_eq!(saved, prefs);
            let (scene, entries) = FrameSettings::from_preferences(saved).display_plan(&service)?;
            assert_eq!(scene.design, design);
            assert_eq!(scene.specimens.len(), design.limit());
            assert_eq!(
                entries
                    .iter()
                    .filter(|e| matches!(e.decision, PlateDecision::Selected(_)))
                    .count(),
                scene.specimens.len()
            );
        }
    }
    Ok(())
}
