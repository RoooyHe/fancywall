//! Converts the UI-independent domain scene into a stable view model.
//! This module contains no Makepad types; the Makepad adapter only applies strings.

use crate::domain::DisplayScene;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneViewModel {
    pub eyebrow: String,
    pub title: String,
    pub subtitle: String,
    pub fact_one_label: String,
    pub fact_one_value: String,
    pub fact_two_label: String,
    pub fact_two_value: String,
    pub description: String,
    pub status_text: String,
    pub caption: String,
}

impl From<&DisplayScene> for SceneViewModel {
    fn from(scene: &DisplayScene) -> Self {
        let fact = |index: usize| {
            scene
                .facts
                .get(index)
                .map(|item| (item.label.clone(), item.value.clone()))
                .unwrap_or_else(|| (String::new(), String::new()))
        };
        let (fact_one_label, fact_one_value) = fact(0);
        let (fact_two_label, fact_two_value) = fact(1);

        Self {
            eyebrow: scene.eyebrow.clone(),
            title: scene.title.clone(),
            subtitle: scene.subtitle.clone(),
            fact_one_label,
            fact_one_value,
            fact_two_label,
            fact_two_value,
            description: scene.description.clone(),
            status_text: scene.status_text.clone(),
            caption: scene.image.as_ref().map_or_else(
                || "暂无主视觉".to_owned(),
                |image| {
                    let source = image
                        .attribution
                        .source_name
                        .as_deref()
                        .unwrap_or("图片来源待核验");
                    format!("{} · {source}", scene.title)
                },
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::DisplayMode;
    use flower_content::service::{DemoFlowerRepository, SceneService};

    #[test]
    fn view_model_maps_domain_fields_without_rewriting_them() {
        let scene = SceneService::new(DemoFlowerRepository)
            .build(DisplayMode::MarketYesterday)
            .unwrap();
        let view = SceneViewModel::from(&scene);
        assert_eq!(view.title, scene.title);
        assert_eq!(view.description, scene.description);
        assert_eq!(view.fact_one_label, scene.facts[0].label);
        assert_eq!(view.fact_one_value, scene.facts[0].value);
        assert!(view.status_text.contains("暂无真实成交数据"));
    }

    #[test]
    fn missing_optional_facts_render_as_empty_strings() {
        let mut scene = SceneService::new(DemoFlowerRepository)
            .build(DisplayMode::BotanicalNote)
            .unwrap();
        scene.facts.truncate(1);
        let view = SceneViewModel::from(&scene);
        assert!(view.fact_two_label.is_empty());
        assert!(view.fact_two_value.is_empty());
    }
}
