use std::{
    collections::HashMap,
    path::{Component, Path, PathBuf},
};

use image::{DynamicImage, ImageFormat};

use crate::{AppResult, flower::FlowerImage};

pub struct AssetManager {
    root: PathBuf,
    cache: HashMap<PathBuf, CachedImage>,
}

pub struct CachedImage {
    pub bytes: Vec<u8>,
    pub pixels: DynamicImage,
}

impl AssetManager {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            cache: HashMap::new(),
        }
    }

    pub fn load(&mut self, image: &FlowerImage) -> AppResult<&CachedImage> {
        let relative = Path::new(&image.relative_path);
        if !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err("image path must stay inside the asset root".into());
        }
        let root = self.root.canonicalize()?;
        let path = root.join(relative).canonicalize()?;
        if !path.starts_with(root) {
            return Err("image path points outside the asset root".into());
        }

        match self.cache.entry(path) {
            std::collections::hash_map::Entry::Occupied(entry) => Ok(entry.into_mut()),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let bytes = std::fs::read(entry.key())?;
                let pixels = image::load_from_memory_with_format(&bytes, ImageFormat::Png)?;
                Ok(entry.insert(CachedImage { bytes, pixels }))
            }
        }
    }

    pub fn load_commercial(&mut self, image: &FlowerImage) -> AppResult<&CachedImage> {
        if image.commercial_use_allowed != Some(true) {
            return Err("image has no explicit commercial permission".into());
        }
        self.load(image)
    }
}

impl Default for AssetManager {
    fn default() -> Self {
        Self::new(std::env::var_os("FLOWER_ASSET_ROOT").map_or_else(
            || PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")),
            PathBuf::from,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flower_content::service::{DemoFlowerRepository, FlowerRepository};

    #[test]
    fn preview_keeps_unknown_licensing_separate_from_commercial_use() -> AppResult<()> {
        let mut image = DemoFlowerRepository
            .find_by_id("camellia-reticulata")?
            .unwrap()
            .image
            .unwrap();
        let mut assets = AssetManager::default();
        assert!(assets.load_commercial(&image).is_err());
        image.commercial_use_allowed = Some(false);
        assert!(assets.load_commercial(&image).is_err());
        let first = assets.load(&image)? as *const CachedImage;
        image.commercial_use_allowed = Some(true);
        assert!(std::ptr::eq(first, assets.load_commercial(&image)?));
        image.relative_path = "../outside.png".into();
        assert!(assets.load(&image).is_err());
        Ok(())
    }
}
