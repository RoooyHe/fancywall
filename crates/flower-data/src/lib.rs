//! Local demonstration data source.

use flower_domain::{
    AppResult, FlowerRepository,
    domain::{Attribution, ContentStatus},
    flower::{BloomPeriod, Flower, FlowerImage},
};

#[derive(Debug, Default, Clone, Copy)]
pub struct DemoFlowerRepository;

pub const DEMO_FLOWER_IDS: [&str; 3] = [
    "camellia-reticulata",
    "rhododendron-demo",
    "winter-cymbidium-demo",
];

impl FlowerRepository for DemoFlowerRepository {
    fn list(&self) -> AppResult<Vec<Flower>> {
        Ok(DEMO_FLOWER_IDS
            .into_iter()
            .map(demo_flower)
            .chain(ILLUSTRATED_FLOWERS.into_iter().map(illustrated_flower))
            .collect())
    }

    fn find_by_id(&self, id: &str) -> AppResult<Option<Flower>> {
        if DEMO_FLOWER_IDS.contains(&id) {
            return Ok(Some(demo_flower(id)));
        }
        Ok(ILLUSTRATED_FLOWERS
            .into_iter()
            .find(|specimen| specimen.0 == id)
            .map(illustrated_flower))
    }
}

fn demo_flower(id: &str) -> Flower {
    let mut flower = Flower {
        id: "camellia-reticulata".into(),
        common_name: "滇山茶".into(),
        scientific_name: "Camellia reticulata".into(),
        // Inherited from the earlier UI fixture; deliberately not marked verified.
        bloom_period: BloomPeriod {
            start_month: 11,
            end_month: 3,
        },
        distribution: vec!["大理".into(), "昆明".into(), "楚雄".into()],
        description:
            "花期资料演示内容。实际花况会因海拔、微气候与年份变化，正式发布前需要逐地区核验。"
                .into(),
        status: ContentStatus::Demo,
        source: Attribution {
            source_name: None,
            source_url: None,
            license: None,
            verified: false,
        },
        image: None,
    };
    if id == "rhododendron-demo" {
        flower.id = id.into();
        flower.common_name = "杜鹃花（示例）".into();
        flower.scientific_name = "Rhododendron spp.".into();
        flower.bloom_period = BloomPeriod {
            start_month: 3,
            end_month: 6,
        };
        flower.distribution = vec!["昆明".into()];
        flower.description = "花期与地区为筛选演示。具体花期和分布需按物种核验。".into();
    } else if id == "winter-cymbidium-demo" {
        flower.id = id.into();
        flower.common_name = "兰花（示例）".into();
        flower.scientific_name = "Cymbidium sp.".into();
        flower.bloom_period = BloomPeriod {
            start_month: 11,
            end_month: 2,
        };
        flower.distribution = vec!["昆明".into()];
        flower.description = "兰花花期与地区仅供图版编排演示。".into();
    }
    flower.image = Some(FlowerImage {
        asset_id: format!("plate-{id}"),
        relative_path: format!("assets/flowers/plate-{id}.png"),
        attribution: Attribution {
            source_name: Some("项目生成演示插画".into()),
            source_url: None,
            license: None,
            verified: false,
        },
        commercial_use_allowed: None,
    });
    flower
}

const ILLUSTRATED_FLOWERS: [(&str, &str, &str); 16] = [
    ("sample-calla-demo", "马蹄莲", "Zantedeschia sp."),
    ("sample-carnation-demo", "康乃馨", "Dianthus caryophyllus"),
    ("sample-chrysanthemum-demo", "菊花", "Chrysanthemum sp."),
    ("sample-delphinium-demo", "飞燕草", "Delphinium sp."),
    ("sample-freesia-demo", "小苍兰", "Freesia sp."),
    ("sample-gerbera-demo", "非洲菊", "Gerbera sp."),
    ("sample-hydrangea-demo", "绣球", "Hydrangea sp."),
    ("sample-iris-demo", "鸢尾", "Iris sp."),
    ("sample-lily-demo", "百合", "Lilium sp."),
    ("sample-lotus-demo", "荷花", "Nelumbo nucifera"),
    ("sample-magnolia-demo", "玉兰", "Magnolia sp."),
    ("sample-peony-demo", "牡丹", "Paeonia sp."),
    ("sample-poppy-demo", "罂粟花", "Papaver sp."),
    ("sample-rose-demo", "玫瑰", "Rosa sp."),
    ("sample-sweet-pea-demo", "香豌豆", "Lathyrus odoratus"),
    ("sample-tulip-demo", "郁金香", "Tulipa sp."),
];

fn illustrated_flower((id, name, scientific_name): (&str, &str, &str)) -> Flower {
    let filename_id = id.strip_prefix("sample-").unwrap_or(id);
    let mut flower = demo_flower(filename_id);
    flower.id = id.into();
    flower.common_name = name.into();
    flower.scientific_name = scientific_name.into();
    flower.bloom_period = BloomPeriod {
        start_month: 12,
        end_month: 12,
    };
    flower.distribution = vec!["昆明".into()];
    flower.description = "生成插画与十二月花期仅用于昆明图版演示，花期未经核验。".into();
    // Keep the existing compositor's generated-matte handling for these assets.
    if let Some(image) = &mut flower.image {
        image.asset_id = format!("illustration-{filename_id}");
    }
    flower
}
