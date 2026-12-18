use crate::{
    AppResult,
    asset_manager::AssetManager,
    flower_store::{PanelOptions, project_database},
    plate,
    service::SceneService,
    settings::FrameSettings,
};
use image::GrayImage;

// Contrast changes the midtone slope while keeping both endpoints fixed.
// Reserve more range for pale petals than for shadows on the white panel.
fn tone_curve(value: u8, options: PanelOptions) -> f32 {
    let x = f32::from(value) / 255.;
    let centered = 2. * x - 1.;
    let contrast = f32::from(options.contrast) / 100.;
    let y = x + 0.5 * contrast * centered * (1. - centered * centered);
    let shadow = 18. * (x * 20.).min(1.);
    let highlight = 21. * ((1. - x) * 20.).min(1.);
    shadow + (255. - shadow - highlight) * y + f32::from(options.brightness)
}

pub fn dither(gray: &mut GrayImage, options: PanelOptions) {
    if gray.width() == 0 || gray.height() == 0 {
        return;
    }
    let curve: [f32; 256] = std::array::from_fn(|i| tone_curve(i as u8, options));
    let soft = image::imageops::blur(gray, 1.25);
    let width = gray.width() as usize;
    // Serpentine Floyd–Steinberg diffusion, with errors in gray units.
    // Padding absorbs errors at the boundaries. Reverse alternate rows to
    // avoid the diagonal bands of a repeating five-pixel threshold screen.
    let mut current = vec![0f32; width + 2];
    let mut next = vec![0f32; width + 2];
    for y in 0..gray.height() {
        let reverse = y % 2 != 0;
        for step in 0..width {
            let x = if reverse { width - step - 1 } else { step };
            let i = x + 1;
            let pixel = gray.get_pixel_mut(x as u32, y);
            let v = pixel[0];
            // Keep blank paper free of grain and stop diffusion across gaps.
            if v == 255 {
                continue;
            }
            let detail = f32::from(v) - f32::from(soft.get_pixel(x as u32, y)[0]);
            let adjusted = (curve[v as usize] + (detail * 0.65).clamp(-23., 16.)).clamp(0., 255.);
            if options.native {
                pixel[0] = (adjusted / 85.).round() as u8 * 85;
                continue;
            }
            let target = (adjusted / 17.).round() * 17. + current[i];
            pixel[0] = (target / 85.).round().clamp(0., 3.) as u8 * 85;
            let error = (target - f32::from(pixel[0])) / 16.;
            let (behind, ahead) = if reverse {
                (i + 1, i - 1)
            } else {
                (i - 1, i + 1)
            };
            current[ahead] += 7. * error;
            next[behind] += 3. * error;
            next[i] += 5. * error;
            next[ahead] += error;
        }
        std::mem::swap(&mut current, &mut next);
        next.fill(0.);
    }
}

pub fn render(options: PanelOptions) -> AppResult<GrayImage> {
    let store = project_database()?;
    let settings = FrameSettings::from_store(&store)?;
    render_settings(store, &settings, options)
}
pub fn render_settings(
    store: crate::flower_store::SqliteFlowerStore,
    settings: &FrameSettings,
    options: PanelOptions,
) -> AppResult<GrayImage> {
    let (mode, scene) = settings.display_plate(&SceneService::new(store))?;
    if scene.specimens.is_empty() {
        return Err("empty selection, keeping previous picture".into());
    }
    println!(
        "{mode:?} {:?}, {} specimens",
        settings.layout,
        scene.specimens.len()
    );
    let page = plate::compose(
        &scene,
        &mut AssetManager::default(),
        image::Rgb([255; 3]),
        settings.layout,
    )?;
    let mut gray = image::DynamicImage::ImageRgb8(page).into_luma8();
    dither(&mut gray, options);
    Ok(gray)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    #[test]
    fn contrast_preserves_shadow_and_petal_separation() {
        for contrast in [-50, 0, 40, 50] {
            let opts = PanelOptions {
                contrast,
                ..Default::default()
            };
            for v in 1..=255 {
                assert!(tone_curve(v, opts) > tone_curve(v - 1, opts));
            }
            assert!(tone_curve(20, opts) > 9.);
            assert!(tone_curve(245, opts) < 246.);
        }
    }

    #[test]
    fn diffusion_keeps_tone_averages_and_panel_palette() {
        for tone in 0..=15 {
            let value = (0..=255)
                .min_by_key(|&v| {
                    (tone_curve(v, Default::default()) - 17. * tone as f32)
                        .abs()
                        .round() as u32
                })
                .unwrap();
            let mut gray = GrayImage::from_pixel(96, 96, Luma([value]));
            dither(&mut gray, Default::default());
            assert!(gray.as_raw().iter().all(|v| v % 85 == 0));
            let mean = gray.as_raw().iter().map(|&v| f32::from(v)).sum::<f32>() / 9216.;
            assert!(
                (mean - tone as f32 * 17.).abs() < 2.0,
                "tone {tone} mean {mean}"
            );
        }
    }

    #[test]
    fn paper_stays_clean_and_native_mode_has_no_diffusion() {
        for native in [false, true] {
            let mut gray =
                GrayImage::from_fn(65, 32, |x, _| Luma([if x < 32 { 145 } else { 255 }]));
            let options = PanelOptions {
                native,
                brightness: -30,
                ..Default::default()
            };
            let mut repeat = gray.clone();
            dither(&mut gray, options);
            dither(&mut repeat, options);
            assert_eq!(gray, repeat);
            assert!(
                gray.enumerate_pixels()
                    .all(|(x, _, v)| x < 32 || v[0] == 255)
            );
            if native {
                assert!(
                    gray.enumerate_pixels()
                        .all(|(x, _, v)| x > 24 || v[0] == 85)
                );
            }
        }
    }
}
