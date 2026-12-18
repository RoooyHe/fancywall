//! Application service that turns domain records into display scenes.

use crate::domain::{
    Attribution, ContentStatus, DisplayMode, DisplayScene, FlowerPlate, PlateLayout,
};

use flower_domain::flower::Flower;

pub use flower_data::DemoFlowerRepository;
pub use flower_domain::FlowerRepository;

#[derive(Debug, Clone, Copy)]
pub struct SceneSelection<'a> {
    pub month: u8,
    pub region: Option<&'a str>,
    pub slot: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlateDecision {
    Selected(usize),
    InvalidRecord,
    Unavailable,
    OutsideRegion,
    OutsideBloom,
    NoArtwork,
    NoMarketSales,
    BeyondLayoutLimit,
    NotSelectedForNote,
}

pub struct PlateAssessment {
    pub flower: Flower,
    pub decision: PlateDecision,
}

// Input is sorted by stable flower ID. Rotate the lead and, if we have
// spare flowers, leave yesterday's lead out of today's arrangement.
fn arrange_daily(pool: &mut [usize], day: u32) {
    let n = pool.len();
    if n < 2 {
        return;
    }
    pool.rotate_left(day as usize % n);
    let end = if n > PlateLayout::Bouquet.specimen_limit() {
        n - 1
    } else {
        n
    };
    // Fixed integer arithmetic keeps the same arrangement on desktop and Pi.
    let mut seed = u64::from(day) + 1;
    for i in (2..end).rev() {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let j = 1 + ((seed >> 32) as usize % i);
        pool.swap(i, j);
    }
}

pub struct SceneService<R> {
    flowers: R,
}

impl<R: FlowerRepository> SceneService<R> {
    pub fn new(flowers: R) -> Self {
        Self { flowers }
    }

    pub fn repository(&self) -> &R {
        &self.flowers
    }

    pub fn build(&self, mode: DisplayMode) -> crate::AppResult<DisplayScene> {
        self.build_scene(mode, None)
    }

    pub fn build_for(
        &self,
        mode: DisplayMode,
        selection: SceneSelection<'_>,
    ) -> crate::AppResult<DisplayScene> {
        if !(1..=12).contains(&selection.month) {
            return Err("month must be in 1..=12".into());
        }
        self.build_scene(mode, Some(selection))
    }

    pub fn build_plate(
        &self,
        selection: SceneSelection<'_>,
        sales_region: &str,
        sales: &[(&str, u32)],
    ) -> crate::AppResult<FlowerPlate> {
        self.build_display_plate(DisplayMode::Seasonal, selection, sales_region, sales)
    }

    pub fn build_display_plate(
        &self,
        mode: DisplayMode,
        selection: SceneSelection<'_>,
        sales_region: &str,
        sales: &[(&str, u32)],
    ) -> crate::AppResult<FlowerPlate> {
        self.plan_display(mode, selection, sales_region, sales, PlateLayout::Tiled)
            .map(|(plate, _)| plate)
    }

    pub fn plan_display(
        &self,
        mode: DisplayMode,
        selection: SceneSelection<'_>,
        sales_region: &str,
        sales: &[(&str, u32)],
        layout: PlateLayout,
    ) -> crate::AppResult<(FlowerPlate, Vec<PlateAssessment>)> {
        self.plan(mode, selection, sales_region, sales, layout, None)
    }

    pub fn daily_bouquet(
        &self,
        selection: SceneSelection<'_>,
        day: u32,
    ) -> crate::AppResult<(FlowerPlate, Vec<PlateAssessment>)> {
        self.plan(
            DisplayMode::Seasonal,
            selection,
            "",
            &[],
            PlateLayout::Bouquet,
            Some(day),
        )
    }

    fn plan(
        &self,
        mode: DisplayMode,
        selection: SceneSelection<'_>,
        sales_region: &str,
        sales: &[(&str, u32)],
        layout: PlateLayout,
        day: Option<u32>,
    ) -> crate::AppResult<(FlowerPlate, Vec<PlateAssessment>)> {
        validate_month(selection.month)?;
        let region = selection.region.unwrap_or("昆明");
        let selection = SceneSelection {
            region: Some(region),
            ..selection
        };
        let local_sales = if region == sales_region && mode != DisplayMode::BotanicalNote {
            sales
        } else {
            &[]
        };
        let volume = |id: &str| {
            local_sales
                .iter()
                .find(|(flower_id, _)| *flower_id == id)
                .map_or(0, |(_, quantity)| *quantity)
        };
        let mut eligible = Vec::new();
        let mut assessments = Vec::new();
        for flower in self.flowers.list()? {
            let reason = exclusion(&flower, mode, selection).or_else(|| {
                if flower.image.is_none() {
                    Some(PlateDecision::NoArtwork)
                } else if mode == DisplayMode::MarketYesterday && volume(&flower.id) == 0 {
                    Some(PlateDecision::NoMarketSales)
                } else {
                    None
                }
            });
            if reason.is_none() {
                eligible.push(assessments.len());
            }
            let decision = reason.unwrap_or(if mode == DisplayMode::BotanicalNote {
                PlateDecision::NotSelectedForNote
            } else {
                PlateDecision::BeyondLayoutLimit
            });
            assessments.push(PlateAssessment { flower, decision });
        }
        eligible.sort_by(|&a, &b| {
            let left = &assessments[a].flower.id;
            let right = &assessments[b].flower.id;
            volume(right)
                .cmp(&volume(left))
                .then_with(|| left.cmp(right))
        });
        if mode == DisplayMode::BotanicalNote && !eligible.is_empty() {
            let index = selection.slot % eligible.len();
            eligible = vec![eligible[index]];
        } else {
            if let Some(day) = day {
                arrange_daily(&mut eligible, day);
            }
            eligible.truncate(layout.specimen_limit());
        }

        let mut specimens = Vec::with_capacity(eligible.len());
        let mut mock_sales = false;
        for (rank, index) in eligible.into_iter().enumerate() {
            let entry = &mut assessments[index];
            entry.decision = PlateDecision::Selected(rank + 1);
            mock_sales |= volume(&entry.flower.id) > 0;
            specimens.extend(entry.flower.image.clone());
        }
        Ok((
            FlowerPlate {
                design: Default::default(),
                region: region.into(),
                specimens,
                mock_sales,
            },
            assessments,
        ))
    }

    fn eligible_flowers(
        &self,
        mode: DisplayMode,
        selection: SceneSelection<'_>,
    ) -> crate::AppResult<Vec<Flower>> {
        validate_month(selection.month)?;
        Ok(self
            .flowers
            .list()?
            .into_iter()
            .filter(|flower| exclusion(flower, mode, selection).is_none())
            .collect())
    }

    fn build_scene(
        &self,
        mode: DisplayMode,
        selection: Option<SceneSelection<'_>>,
    ) -> crate::AppResult<DisplayScene> {
        let scene = match mode {
            DisplayMode::Seasonal | DisplayMode::BotanicalNote => {
                let flower = if let Some(selection) = selection {
                    let mut eligible = self.eligible_flowers(mode, selection)?;
                    eligible.sort_by(|left, right| left.id.cmp(&right.id));
                    if eligible.is_empty() {
                        None
                    } else {
                        let index = selection.slot % eligible.len();
                        Some(eligible.swap_remove(index))
                    }
                } else {
                    self.flowers.find_by_id("camellia-reticulata")?
                };
                match flower {
                    Some(flower) if flower.validate().is_ok() => {
                        let eyebrow = if mode == DisplayMode::Seasonal {
                            "SEASONAL FLOWER / 当季花事"
                        } else {
                            "BOTANICAL NOTE / 今日花鉴"
                        };
                        let data_status = match flower.status {
                            ContentStatus::Demo => "演示数据，待植物学核验",
                            ContentStatus::Available if flower.source.verified => "来源已核验",
                            _ => "来源待核验",
                        };
                        let status_text = format!("当前模式：{} · {data_status}", mode.label());
                        let description = flower.description.clone();
                        let facts = flower.facts();
                        DisplayScene {
                            mode, image: flower.image, eyebrow: eyebrow.into(), title: flower.common_name,
                            subtitle: flower.scientific_name, facts, description,
                            status: flower.status, status_text, attribution: flower.source,
                        }
                    }
                    _ => unavailable_flower_scene(mode, selection),
                }
            }
            DisplayMode::MarketYesterday => DisplayScene {
                mode,
                image: None,
                eyebrow: "FLOWER MARKET / 市场观察".into(),
                title: "市场数据待接入".into(),
                subtitle: "暂无可核验的昨日成交数据".into(),
                facts: vec![
                    crate::domain::SceneFact { label: "数据口径".into(), value: "成交量 / 成交额尚未接入".into() },
                    crate::domain::SceneFact { label: "数据来源".into(), value: "来源与更新时间待确认".into() },
                ],
                description: "此模式预留给昨日花卉交易数据。当前没有真实成交记录，不以市场报价、挂牌数量或搜索热度代替销量排行。".into(),
                status: ContentStatus::Unavailable,
                status_text: "当前模式：昨日花市 · 暂无真实成交数据".into(),
                attribution: Attribution { source_name: None, source_url: None, license: None, verified: false },
            },
        };
        scene.validate()?;
        Ok(scene)
    }
}

fn validate_month(month: u8) -> crate::AppResult<()> {
    if !(1..=12).contains(&month) {
        return Err("month must be in 1..=12".into());
    }
    Ok(())
}

fn exclusion(
    flower: &Flower,
    mode: DisplayMode,
    selection: SceneSelection<'_>,
) -> Option<PlateDecision> {
    if flower.validate().is_err() {
        Some(PlateDecision::InvalidRecord)
    } else if !matches!(
        flower.status,
        ContentStatus::Demo | ContentStatus::Available
    ) {
        Some(PlateDecision::Unavailable)
    } else if selection
        .region
        .is_some_and(|region| !flower.distribution.iter().any(|value| value == region))
    {
        Some(PlateDecision::OutsideRegion)
    } else if mode == DisplayMode::Seasonal && !flower.bloom_period.contains_month(selection.month)
    {
        Some(PlateDecision::OutsideBloom)
    } else {
        None
    }
}

fn unavailable_flower_scene(
    mode: DisplayMode,
    selection: Option<SceneSelection<'_>>,
) -> DisplayScene {
    let subtitle = match selection {
        Some(selection) if mode == DisplayMode::Seasonal => format!(
            "{}月 · {}",
            selection.month,
            selection.region.unwrap_or("云南")
        ),
        Some(selection) => selection.region.unwrap_or("云南").to_owned(),
        None => "等待已核验的植物记录".to_owned(),
    };
    DisplayScene {
        mode,
        image: None,
        eyebrow: "BOTANICAL RECORD / 花卉资料".into(),
        title: "暂无可用花卉资料".into(),
        subtitle,
        facts: vec![],
        description: "本地资料中暂无符合条件的花卉记录。".into(),
        status: ContentStatus::Unavailable,
        status_text: "内容不可用 · 未展示未经校验的数据".into(),
        attribution: Attribution {
            source_name: None,
            source_url: None,
            license: None,
            verified: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seasonal_scene_is_built_from_flower_repository() {
        let service = SceneService::new(DemoFlowerRepository);
        let scene = service.build(DisplayMode::Seasonal).unwrap();
        assert_eq!(scene.title, "滇山茶");
        assert_eq!(scene.facts[0].value, "11月 — 次年3月");
        assert_eq!(scene.status, ContentStatus::Demo);
    }
    #[test]
    fn market_mode_does_not_fabricate_sales() {
        let scene = SceneService::new(DemoFlowerRepository)
            .build(DisplayMode::MarketYesterday)
            .unwrap();
        assert_eq!(scene.status, ContentStatus::Unavailable);
        assert!(scene.description.contains("不以市场报价"));
    }

    #[test]
    fn seasonal_selection_handles_cross_year_region_and_rotation_slots() -> crate::AppResult<()> {
        let service = SceneService::new(DemoFlowerRepository);
        let scene = |month, region, slot| {
            service.build_for(
                DisplayMode::Seasonal,
                SceneSelection {
                    month,
                    region,
                    slot,
                },
            )
        };

        assert_eq!(scene(12, Some("昆明"), 0)?.title, "滇山茶");
        assert_eq!(scene(1, Some("昆明"), 0)?.title, "滇山茶");
        assert_eq!(scene(3, Some("昆明"), 1)?.title, "杜鹃花（示例）");
        assert_eq!(scene(3, Some("昆明"), 2)?.title, "滇山茶");
        assert_eq!(scene(3, Some("大理"), 1)?.title, "滇山茶");
        assert_eq!(scene(6, Some("昆明"), 0)?.title, "杜鹃花（示例）");
        assert_eq!(
            scene(7, Some("昆明"), 0)?.status,
            ContentStatus::Unavailable
        );
        assert_eq!(
            scene(1, Some("丽江"), 0)?.status,
            ContentStatus::Unavailable
        );
        assert!(scene(13, None, 0).is_err());
        Ok(())
    }

    #[test]
    fn botanical_mode_can_display_an_out_of_season_record() -> crate::AppResult<()> {
        let scene = SceneService::new(DemoFlowerRepository).build_for(
            DisplayMode::BotanicalNote,
            SceneSelection {
                month: 7,
                region: Some("昆明"),
                slot: 1,
            },
        )?;
        assert_eq!(scene.title, "杜鹃花（示例）");
        assert!(scene.image.is_some());
        Ok(())
    }

    #[test]
    fn local_sales_change_rank_without_admitting_out_of_season_flowers() -> crate::AppResult<()> {
        let service = SceneService::new(DemoFlowerRepository);
        let selection = SceneSelection {
            month: 3,
            region: Some("昆明"),
            slot: 0,
        };
        let hot = service.build_plate(
            selection,
            "昆明",
            &[("rhododendron-demo", 500), ("winter-cymbidium-demo", 900)],
        )?;
        assert!(hot.mock_sales);
        assert_eq!(hot.specimens.len(), 2);
        assert_eq!(hot.specimens[0].asset_id, "plate-rhododendron-demo");
        assert_eq!(hot.specimens[1].asset_id, "plate-camellia-reticulata");

        let other_region = service.build_plate(selection, "大理", &[("rhododendron-demo", 500)])?;
        assert!(!other_region.mock_sales);
        assert_eq!(
            other_region.specimens[0].asset_id,
            "plate-camellia-reticulata"
        );
        assert_ne!(other_region, hot);
        let empty = service.build_plate(
            SceneSelection {
                month: 7,
                ..selection
            },
            "昆明",
            &[("winter-cymbidium-demo", 900)],
        )?;
        assert!(empty.specimens.is_empty());
        assert!(!empty.mock_sales);
        Ok(())
    }

    #[test]
    fn plan_explains_the_same_selection_it_sends_to_the_renderer() -> crate::AppResult<()> {
        let service = SceneService::new(DemoFlowerRepository);
        let selection = SceneSelection {
            month: 12,
            region: Some("昆明"),
            slot: 0,
        };
        let sales = [("camellia-reticulata", 100), ("rhododendron-demo", 500)];
        let (plate, decisions) = service.plan_display(
            DisplayMode::Seasonal,
            selection,
            "昆明",
            &sales,
            PlateLayout::Bouquet,
        )?;
        let decision = |id: &str| {
            decisions
                .iter()
                .find(|entry| entry.flower.id == id)
                .unwrap()
                .decision
        };
        assert_eq!(decision("camellia-reticulata"), PlateDecision::Selected(1));
        assert_eq!(decision("rhododendron-demo"), PlateDecision::OutsideBloom);
        assert!(plate.specimens.len() <= PlateLayout::Bouquet.specimen_limit());
        for entry in decisions {
            if let PlateDecision::Selected(rank) = entry.decision {
                assert_eq!(entry.flower.image.as_ref(), plate.specimens.get(rank - 1));
            }
        }
        Ok(())
    }

    #[test]
    fn display_modes_use_distinct_plated_content() -> crate::AppResult<()> {
        let service = SceneService::new(DemoFlowerRepository);
        let settings = SceneSelection {
            month: 12,
            region: Some("昆明"),
            slot: 0,
        };
        let sales = [("camellia-reticulata", 100), ("rhododendron-demo", 500)];
        let seasonal =
            service.build_display_plate(DisplayMode::Seasonal, settings, "昆明", &sales)?;
        let market =
            service.build_display_plate(DisplayMode::MarketYesterday, settings, "昆明", &sales)?;
        let botanical =
            service.build_display_plate(DisplayMode::BotanicalNote, settings, "昆明", &sales)?;
        assert_eq!(seasonal.specimens[0].asset_id, "plate-camellia-reticulata");
        assert_eq!(market.specimens[0].asset_id, "plate-rhododendron-demo");
        assert_eq!(botanical.specimens.len(), 1);
        assert!(!botanical.mock_sales);
        assert!(
            service
                .build_display_plate(DisplayMode::MarketYesterday, settings, "大理", &sales)?
                .specimens
                .is_empty()
        );
        Ok(())
    }
}

#[test]
fn daily_rotation_is_repeatable_and_excludes_yesterdays_lead_when_possible() {
    for n in 0..=20 {
        let plan = |day| {
            let mut pool: Vec<_> = (0..n).collect();
            arrange_daily(&mut pool, day);
            pool.truncate(PlateLayout::Bouquet.specimen_limit());
            pool
        };
        for day in 1..=366 {
            let today = plan(day);
            assert_eq!(today, plan(day));
            if n > 1 {
                assert_ne!(today[0], plan(day - 1)[0]);
            }
            if n > today.len() {
                assert!(!today.contains(&plan(day - 1)[0]));
            }
        }
    }
}
