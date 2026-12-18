//! Render consecutive dates against a private copy of the catalog.
use yunnan_flower_frame_poc::{
    AppResult,
    asset_manager::AssetManager,
    domain::{DisplayMode, PlateLayout},
    flower_store::project_database,
    panel_image, plate,
    service::SceneService,
    settings::FrameSettings,
};
fn main() -> AppResult<()> {
    let store = project_database()?;
    let mut prefs = store.frame_preferences()?;
    prefs.daily = true;
    prefs.mode = DisplayMode::Seasonal;
    prefs.layout = PlateLayout::Bouquet;
    let mut settings = FrameSettings::from_preferences(prefs);
    let options = store.panel_options()?;
    let service = SceneService::new(store);
    let first: chrono::NaiveDate = std::env::args()
        .nth(1)
        .ok_or("expected YYYY-MM-DD")?
        .parse()?;
    for day in first.iter_days().take(2) {
        settings.day = day;
        let (_, scene) = settings.display_plate(&service)?;
        let page = plate::compose(
            &scene,
            &mut AssetManager::default(),
            image::Rgb([255; 3]),
            settings.layout,
        )?;
        let mut gray = image::DynamicImage::ImageRgb8(page).into_luma8();
        panel_image::dither(&mut gray, options);
        gray.save(format!("target/daily-{day}.png"))?;
        println!(
            "{day}: {:?}",
            scene
                .specimens
                .iter()
                .map(|s| &s.asset_id)
                .collect::<Vec<_>>()
        );
    }
    Ok(())
}
