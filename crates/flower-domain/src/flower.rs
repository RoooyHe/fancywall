//! Flower-domain records. Values in the bundled fixture are explicitly demo-only.

use crate::domain::{Attribution, ContentStatus, SceneFact};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BloomPeriod {
    /// Calendar months, 1 through 12. Cross-year ranges are represented by start_month > end_month.
    pub start_month: u8,
    pub end_month: u8,
}

impl BloomPeriod {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=12).contains(&self.start_month) || !(1..=12).contains(&self.end_month) {
            return Err("bloom months must be in 1..=12");
        }
        Ok(())
    }

    pub fn contains_month(&self, month: u8) -> bool {
        self.validate().is_ok() && (1..=12).contains(&month) && {
            if self.start_month <= self.end_month {
                (self.start_month..=self.end_month).contains(&month)
            } else {
                month >= self.start_month || month <= self.end_month
            }
        }
    }

    pub fn display_zh(&self) -> String {
        if self.start_month <= self.end_month {
            format!("{}月 — {}月", self.start_month, self.end_month)
        } else {
            format!("{}月 — 次年{}月", self.start_month, self.end_month)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FlowerImage {
    pub asset_id: String,
    pub relative_path: String,
    pub attribution: Attribution,
    pub commercial_use_allowed: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Flower {
    pub id: String,
    pub common_name: String,
    pub scientific_name: String,
    pub bloom_period: BloomPeriod,
    pub distribution: Vec<String>,
    pub description: String,
    pub status: ContentStatus,
    pub source: Attribution,
    pub image: Option<FlowerImage>,
}

impl Flower {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.id.trim().is_empty()
            || self.common_name.trim().is_empty()
            || self.scientific_name.trim().is_empty()
        {
            return Err("flower identity fields must not be empty");
        }
        self.bloom_period.validate()?;
        if self.distribution.is_empty() || self.distribution.iter().any(|v| v.trim().is_empty()) {
            return Err("flower distribution must contain non-empty regions");
        }
        if self.description.trim().is_empty()
            || self.image.as_ref().is_some_and(|image| {
                image.asset_id.trim().is_empty() || image.relative_path.trim().is_empty()
            })
        {
            return Err("flower description and image reference must not be empty");
        }
        Ok(())
    }

    pub fn facts(&self) -> Vec<SceneFact> {
        vec![
            SceneFact {
                label: "典型花期".into(),
                value: self.bloom_period.display_zh(),
            },
            SceneFact {
                label: "云南分布".into(),
                value: self.distribution.join(" · "),
            },
        ]
    }
}
