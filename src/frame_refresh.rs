use chrono::Utc;

use crate::{
    AppResult,
    domain::{DisplayMode, FlowerPlate, PlateLayout},
    flower_store::FrameRuntime,
    plate::CanvasSize,
};

pub struct FrameRequest {
    pub mode: DisplayMode,
    pub plate: FlowerPlate,
    pub layout: PlateLayout,
    pub size: CanvasSize,
}

impl FrameRequest {
    fn same_picture(&self, other: &Self) -> bool {
        self.layout == other.layout
            && self.plate.design == other.plate.design
            && self.size == other.size
            && self
                .plate
                .specimens
                .iter()
                .take(self.layout.specimen_limit())
                .map(|image| (&image.asset_id, &image.relative_path))
                .eq(other
                    .plate
                    .specimens
                    .iter()
                    .take(other.layout.specimen_limit())
                    .map(|image| (&image.asset_id, &image.relative_path)))
    }

    pub fn note(&self) -> String {
        let plate = &self.plate;
        if plate.specimens.is_empty() {
            let state = match self.mode {
                DisplayMode::MarketYesterday => "暂无销量数据",
                _ => "暂无花卉素材",
            };
            format!("{}·{state}", plate.region)
        } else if plate.mock_sales {
            format!("{}·模拟销量", plate.region)
        } else {
            plate.region.clone()
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RefreshOutcome {
    Updated,
    Unchanged,
    Failed,
}

#[derive(Default)]
pub struct FrameRefresh {
    current: Option<FrameRequest>,
    runtime: FrameRuntime,
}

impl FrameRefresh {
    pub fn update(
        &mut self,
        candidate: AppResult<FrameRequest>,
        present: impl FnOnce(&FrameRequest) -> AppResult<()>,
    ) -> RefreshOutcome {
        let next = match candidate {
            Ok(frame) => frame,
            Err(error) => return self.fail(error.to_string()),
        };
        let changed = self
            .current
            .as_ref()
            .is_none_or(|old| !old.same_picture(&next));
        // Commit the new picture only after the renderer and output accept it.
        if changed {
            if let Err(error) = present(&next) {
                return self.fail(error.to_string());
            }
            self.runtime.last_success_at = Some(Utc::now().timestamp());
        }
        self.runtime.error = None;
        self.current = Some(next);
        if changed {
            RefreshOutcome::Updated
        } else {
            RefreshOutcome::Unchanged
        }
    }

    fn fail(&mut self, error: String) -> RefreshOutcome {
        self.runtime.error = Some(error);
        RefreshOutcome::Failed
    }

    pub fn note(&self) -> Option<String> {
        self.current.as_ref().map(FrameRequest::note)
    }

    pub fn runtime(&self) -> &FrameRuntime {
        &self.runtime
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        asset_manager::AssetManager,
        plate,
        service::{DemoFlowerRepository, SceneSelection, SceneService},
    };

    #[test]
    fn mock_sales_and_failed_updates_keep_the_last_successful_picture() -> AppResult<()> {
        let service = SceneService::new(DemoFlowerRepository);
        let candidate = |sales: &[(&str, u32)]| -> AppResult<FrameRequest> {
            Ok(FrameRequest {
                mode: DisplayMode::Seasonal,
                plate: service.build_plate(
                    SceneSelection {
                        month: 12,
                        region: Some("昆明"),
                        slot: 0,
                    },
                    "昆明",
                    sales,
                )?,
                layout: PlateLayout::Bouquet,
                size: CanvasSize::LANDSCAPE,
            })
        };
        let first = [("camellia-reticulata", 320), ("winter-cymbidium-demo", 210)];
        let same_rank = [("camellia-reticulata", 321), ("winter-cymbidium-demo", 212)];
        let different_lead = [("camellia-reticulata", 170), ("winter-cymbidium-demo", 390)];
        let mut refresh = FrameRefresh::default();
        let mut assets = AssetManager::default();
        let mut presented = None;
        assert_eq!(
            refresh.update(candidate(&first), |frame| {
                presented = Some(plate::compose_at(
                    &frame.plate,
                    &mut assets,
                    plate::PAPER,
                    frame.size,
                    frame.layout,
                )?);
                Ok(())
            }),
            RefreshOutcome::Updated
        );
        let before = presented.unwrap();
        assert_eq!(
            refresh.update(candidate(&same_rank), |_| panic!(
                "same ranking rewrote frame"
            )),
            RefreshOutcome::Unchanged
        );

        let last_success = refresh.runtime().last_success_at;
        assert_eq!(
            refresh.update(candidate(&different_lead), |_| Err(
                "image write failed".into()
            )),
            RefreshOutcome::Failed
        );
        assert_eq!(refresh.runtime().last_success_at, last_success);
        assert_eq!(refresh.note().as_deref(), Some("昆明·模拟销量"));
        assert_eq!(
            refresh.update(Err("database unavailable".into()), |_| panic!(
                "failed read rewrote frame"
            )),
            RefreshOutcome::Failed
        );
        assert_eq!(
            refresh.update(candidate(&different_lead), |frame| {
                let after = plate::compose_at(
                    &frame.plate,
                    &mut assets,
                    plate::PAPER,
                    frame.size,
                    frame.layout,
                )?;
                assert_ne!(after, before);
                Ok(())
            }),
            RefreshOutcome::Updated
        );
        assert!(refresh.runtime().error.is_none());

        assert_eq!(
            refresh.update(Err("database unavailable".into()), |_| unreachable!()),
            RefreshOutcome::Failed
        );
        assert_eq!(
            refresh.update(candidate(&different_lead), |_| panic!(
                "restored data rewrote identical frame"
            )),
            RefreshOutcome::Unchanged
        );
        assert!(refresh.runtime().error.is_none());
        Ok(())
    }

    #[test]
    fn bouquet_ignores_rank_changes_below_the_last_displayed_flower() -> AppResult<()> {
        use crate::service::FlowerRepository;
        let images: Vec<_> = DemoFlowerRepository
            .list()?
            .into_iter()
            .filter_map(|record| record.image)
            .take(PlateLayout::Bouquet.specimen_limit() + 1)
            .collect();
        let candidate = |mut specimens: Vec<crate::flower::FlowerImage>,
                         shuffle: bool|
         -> AppResult<FrameRequest> {
            if shuffle {
                specimens.pop();
            }
            Ok(FrameRequest {
                mode: DisplayMode::Seasonal,
                plate: FlowerPlate {
                    design: Default::default(),
                    region: "昆明".into(),
                    specimens,
                    mock_sales: false,
                },
                layout: PlateLayout::Bouquet,
                size: CanvasSize::LANDSCAPE,
            })
        };
        let mut refresh = FrameRefresh::default();
        assert_eq!(
            refresh.update(candidate(images.clone(), false), |_| Ok(())),
            RefreshOutcome::Updated
        );
        assert_eq!(
            refresh.update(candidate(images, true), |_| unreachable!(
                "hidden flower cannot change the image"
            )),
            RefreshOutcome::Unchanged
        );
        Ok(())
    }
}
