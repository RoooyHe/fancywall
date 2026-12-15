use crate::domain::DisplayScene;

pub use crate::presentation::SceneViewModel;

pub const BRAND: &str = "云南花事";

pub struct FrameLayout {
    pub inset: u32,
    pub gap: u32,
    pub info_width: u32,
    pub stacked: bool,
}

impl FrameLayout {
    pub fn for_width(width: u32) -> Self {
        let stacked = width < 680;
        let inset = if width >= 1000 { 34 } else { 20 };
        let gap = if width >= 1000 { 28 } else { 20 };
        let info_width = if stacked {
            width.saturating_sub(inset * 2)
        } else {
            (width * 45 / 100).min(360)
        };
        Self {
            inset,
            gap,
            info_width,
            stacked,
        }
    }
}

pub struct Frame<'a> {
    pub layout: FrameLayout,
    pub view: SceneViewModel,
    pub image: Option<&'a crate::flower::FlowerImage>,
}

impl<'a> Frame<'a> {
    pub fn new(scene: &'a DisplayScene, width: u32) -> Self {
        Self {
            layout: FrameLayout::for_width(width),
            view: scene.into(),
            image: scene.image.as_ref(),
        }
    }
}
