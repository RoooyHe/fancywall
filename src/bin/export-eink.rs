use std::path::{Path, PathBuf};

use yunnan_flower_frame_poc::{
    AppResult,
    asset_manager::AssetManager,
    domain::DisplayMode,
    eink_renderer,
    epd0426a02::{self, BitmapFormat},
    flower_store::project_database,
    plate::{self, CanvasSize},
    service::SceneService,
    settings::FrameSettings,
};

fn main() -> AppResult<()> {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    let command = command.as_deref().and_then(|arg| arg.to_str());
    let mode = match command {
        Some("seasonal" | "seasonal-detail") => Some(DisplayMode::Seasonal),
        Some("market") => Some(DisplayMode::MarketYesterday),
        Some("botanical") => Some(DisplayMode::BotanicalNote),
        Some("calibration" | "preview" | "preview-portrait") => None,
        _ => return Err(USAGE.into()),
    };
    let output = PathBuf::from(args.next().ok_or(USAGE)?);
    let font = args.next();
    if args.next().is_some() || (mode.is_none() && font.is_some()) {
        return Err(USAGE.into());
    }

    if matches!(command, Some("preview" | "preview-portrait")) {
        let store = project_database()?;
        let settings = FrameSettings::from_store(&store)?;
        let (_, scene) = settings.display_plate(&SceneService::new(store))?;
        let size = if command == Some("preview-portrait") {
            CanvasSize::PORTRAIT
        } else {
            CanvasSize::LANDSCAPE
        };
        let page = plate::compose_at(
            &scene,
            &mut AssetManager::default(),
            plate::PAPER,
            size,
            settings.layout,
        )?;
        page.save_with_format(&output, image::ImageFormat::Png)?;
        return Ok(());
    }

    let image = if command == Some("seasonal") {
        let store = project_database()?;
        let settings = FrameSettings::from_store(&store)?;
        let service = SceneService::new(store);
        let mut plate = if settings.daily {
            settings.display_plate(&service)?.1
        } else {
            service.build_plate(settings.selection(), "昆明", settings.mock_sales())?
        };
        plate.design = settings.design;
        let font = if plate.specimens.is_empty() {
            match font {
                Some(path) => Some(std::fs::read(path)?),
                None if cfg!(windows) => std::env::var_os("WINDIR")
                    .map(|root| std::fs::read(PathBuf::from(root).join("Fonts/msyh.ttc")))
                    .transpose()?,
                None => None,
            }
        } else {
            None
        };
        println!(
            "{} · {}",
            plate.region,
            if plate.specimens.is_empty() {
                "暂无当季花卉素材"
            } else if plate.mock_sales {
                "模拟销量"
            } else {
                "按花期展示"
            }
        );
        eink_renderer::render_plate(
            &plate,
            &mut AssetManager::default(),
            font.as_deref(),
            settings.layout,
        )?
    } else if let Some(mode) = mode {
        let font = match font {
            Some(path) => PathBuf::from(path),
            None if cfg!(windows) => PathBuf::from(
                std::env::var_os("WINDIR").ok_or("WINDIR is missing. Pass a font path.")?,
            )
            .join("Fonts/msyh.ttc"),
            None => return Err(USAGE.into()),
        };
        let store = project_database()?;
        let settings = FrameSettings::from_store(&store)?;
        let scene = SceneService::new(store).build_for(mode, settings.selection())?;
        eink_renderer::render(&scene, &mut AssetManager::default(), &std::fs::read(font)?)?
    } else {
        epd0426a02::calibration_image()
    };

    save(&image, &output)?;
    println!(
        "{} × {} · {}",
        image.width(),
        image.height(),
        output.display()
    );
    Ok(())
}

fn save(image: &image::GrayImage, path: &Path) -> AppResult<()> {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("bw") => std::fs::write(path, epd0426a02::pack(image, BitmapFormat::BlackWhite)?)?,
        Some("4g") => std::fs::write(path, epd0426a02::pack(image, BitmapFormat::Gray4)?)?,
        _ => image.save_with_format(path, image::ImageFormat::Png)?,
    }
    Ok(())
}

const USAGE: &str = "usage: export-eink <seasonal|seasonal-detail|market|botanical|calibration|preview|preview-portrait> <output.png|output.bw|output.4g> [CJK TTF/TTC path for scene modes]";
