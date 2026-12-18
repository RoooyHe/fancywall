//! UI-independent display domain for the Yunnan flower frame.
//! Keep Makepad types, network clients and storage handles out of this module.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DisplayMode {
    #[default]
    Seasonal,
    MarketYesterday,
    BotanicalNote,
}

impl DisplayMode {
    pub const ALL: [Self; 3] = [Self::Seasonal, Self::MarketYesterday, Self::BotanicalNote];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Seasonal => "seasonal",
            Self::MarketYesterday => "market",
            Self::BotanicalNote => "botanical",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.key() == key)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Seasonal => "四季花历",
            Self::MarketYesterday => "昨日花市",
            Self::BotanicalNote => "今日花鉴",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PlateLayout {
    #[default]
    Tiled,
    Bouquet,
}

impl PlateLayout {
    pub const fn specimen_limit(self) -> usize {
        match self {
            Self::Tiled => MAX_PLATE_SPECIMENS,
            Self::Bouquet => 9,
        }
    }

    pub const ALL: [Self; 2] = [Self::Tiled, Self::Bouquet];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Tiled => "tiled",
            Self::Bouquet => "bouquet",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Tiled => "平铺",
            Self::Bouquet => "插花",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|layout| layout.key() == key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ContentStatus {
    Demo,
    Available,
    Unavailable,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneFact {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Attribution {
    /// Human-readable source name; empty means no source has been verified.
    pub source_name: Option<String>,
    pub source_url: Option<String>,
    pub license: Option<String>,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayScene {
    pub mode: DisplayMode,
    pub image: Option<crate::flower::FlowerImage>,
    pub eyebrow: String,
    pub title: String,
    pub subtitle: String,
    pub facts: Vec<SceneFact>,
    pub description: String,
    pub status: ContentStatus,
    pub status_text: String,
    pub attribution: Attribution,
}

impl DisplayScene {
    /// Temporary fixture used by the UI PoC. It is not botanical or market data.
    #[cfg(test)]
    pub fn demo(mode: DisplayMode) -> Self {
        let attribution = Attribution {
            source_name: None,
            source_url: None,
            license: None,
            verified: false,
        };

        match mode {
            DisplayMode::Seasonal => Self {
                mode,
                image: None,
                eyebrow: "SEASONAL FLOWER / 当季花事".into(),
                title: "滇山茶".into(),
                subtitle: "Camellia reticulata".into(),
                facts: vec![
                    fact("典型花期", "11月 — 次年3月"),
                    fact("云南分布", "大理 · 昆明 · 楚雄"),
                ],
                description: "花期资料演示内容。实际花况会因海拔、微气候与年份变化，正式发布前需要逐地区核验。".into(),
                status: ContentStatus::Demo,
                status_text: "当前模式：四季花历 · 演示数据，待植物学核验".into(),
                attribution,
            },
            DisplayMode::MarketYesterday => Self {
                mode,
                image: None,
                eyebrow: "FLOWER MARKET / 市场观察".into(),
                title: "市场数据待接入".into(),
                subtitle: "暂无可核验的昨日成交数据".into(),
                facts: vec![
                    fact("数据口径", "成交量 / 成交额尚未接入"),
                    fact("数据来源", "来源与更新时间待确认"),
                ],
                description: "此模式预留给昨日花卉交易数据。当前没有真实成交记录，不以市场报价、挂牌数量或搜索热度代替销量排行。".into(),
                status: ContentStatus::Unavailable,
                status_text: "当前模式：昨日花市 · 暂无真实成交数据".into(),
                attribution,
            },
            DisplayMode::BotanicalNote => Self {
                mode,
                image: None,
                eyebrow: "BOTANICAL NOTE / 今日花鉴".into(),
                title: "滇山茶".into(),
                subtitle: "Camellia reticulata".into(),
                facts: vec![
                    fact("记录类型", "植物图鉴 · 演示条目"),
                    fact("资料状态", "植物志来源待补充"),
                ],
                description: "一页一花，记录植物名称、形态特征、花期与地域线索。当前内容仅用于界面验证，正式上线前需补充可靠植物志来源与图片授权信息。".into(),
                status: ContentStatus::Demo,
                status_text: "当前模式：今日花鉴 · 图鉴内容为演示数据".into(),
                attribution,
            },
        }
    }

    /// Basic contract validation before a renderer consumes a scene.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.title.trim().is_empty() {
            return Err("scene title must not be empty");
        }
        if self.description.trim().is_empty() {
            return Err("scene description must not be empty");
        }
        if self
            .facts
            .iter()
            .any(|f| f.label.trim().is_empty() || f.value.trim().is_empty())
        {
            return Err("fact labels and values must not be empty");
        }
        if self.attribution.verified
            && self
                .attribution
                .source_name
                .as_deref()
                .unwrap_or("")
                .trim()
                .is_empty()
        {
            return Err("verified attribution requires a source name");
        }
        Ok(())
    }
}

#[cfg(test)]
fn fact(label: &str, value: &str) -> SceneFact {
    SceneFact {
        label: label.into(),
        value: value.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_demo_mode_produces_a_valid_scene() {
        for mode in [
            DisplayMode::Seasonal,
            DisplayMode::MarketYesterday,
            DisplayMode::BotanicalNote,
        ] {
            let scene = DisplayScene::demo(mode);
            assert_eq!(scene.mode, mode);
            assert!(scene.validate().is_ok());
            assert!(!scene.facts.is_empty());
        }
    }

    #[test]
    fn market_scene_never_claims_sales_without_data() {
        let scene = DisplayScene::demo(DisplayMode::MarketYesterday);
        assert_eq!(scene.status, ContentStatus::Unavailable);
        assert!(scene.subtitle.contains("暂无"));
        assert!(!scene.attribution.verified);
    }

    #[test]
    fn verified_attribution_requires_a_source_name() {
        let mut scene = DisplayScene::demo(DisplayMode::Seasonal);
        scene.attribution.verified = true;
        assert_eq!(
            scene.validate(),
            Err("verified attribution requires a source name")
        );
    }
}

pub const MAX_PLATE_SPECIMENS: usize = 18;

/// Ordered illustrated specimens and context for the display surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowerPlate {
    pub design: BouquetDesign,
    pub region: String,
    pub specimens: Vec<crate::flower::FlowerImage>,
    pub mock_sales: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BouquetStyle {
    #[default]
    Round,
    Chinese,
    Ikebana,
    Meadow,
    Single,
}
impl BouquetStyle {
    pub const OPTIONS: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Round, "round", "欧式圆形"),
        (Self::Chinese, "chinese", "中式瓶花"),
        (Self::Ikebana, "ikebana", "日式花道"),
        (Self::Meadow, "meadow", "自然野花"),
        (Self::Single, "single", "单品花束"),
    ];
    pub fn key(self) -> &'static str {
        Self::OPTIONS.iter().find(|v| v.0 == self).unwrap().1
    }
    pub fn from_key(key: &str) -> Option<Self> {
        Self::OPTIONS.iter().find(|v| v.1 == key).map(|v| v.0)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Vessel {
    #[default]
    Auto,
    Porcelain,
    Celadon,
    Basin,
    Clay,
}
impl Vessel {
    pub const OPTIONS: &'static [(Self, &'static str, &'static str)] = &[
        (Self::Auto, "auto", "随风格搭配"),
        (Self::Porcelain, "porcelain", "青花瓷瓶"),
        (Self::Celadon, "celadon", "青瓷长颈瓶"),
        (Self::Basin, "basin", "墨釉浅水盘"),
        (Self::Clay, "clay", "赤陶罐"),
    ];
    pub fn key(self) -> &'static str {
        Self::OPTIONS.iter().find(|v| v.0 == self).unwrap().1
    }
    pub fn from_key(key: &str) -> Option<Self> {
        Self::OPTIONS.iter().find(|v| v.1 == key).map(|v| v.0)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BouquetDesign {
    pub style: BouquetStyle,
    pub vessel: Vessel,
}
impl BouquetDesign {
    pub fn limit(self) -> usize {
        match self.style {
            BouquetStyle::Round => 9,
            BouquetStyle::Chinese => 5,
            BouquetStyle::Ikebana => 3,
            BouquetStyle::Meadow => 7,
            BouquetStyle::Single => 1,
        }
    }
    pub fn vessel(self) -> Vessel {
        if self.vessel != Vessel::Auto {
            return self.vessel;
        }
        match self.style {
            BouquetStyle::Round => Vessel::Porcelain,
            BouquetStyle::Chinese | BouquetStyle::Single => Vessel::Celadon,
            BouquetStyle::Ikebana => Vessel::Basin,
            BouquetStyle::Meadow => Vessel::Clay,
        }
    }
}
