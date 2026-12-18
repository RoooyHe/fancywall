use image::{Pixel, Rgb, RgbImage, RgbaImage, imageops::FilterType};

use crate::{
    AppResult,
    asset_manager::AssetManager,
    domain::{FlowerPlate, MAX_PLATE_SPECIMENS, PlateLayout},
};

pub const PLATE_WIDTH: u32 = 800;
pub const PLATE_HEIGHT: u32 = 480;
pub const PAPER: Rgb<u8> = Rgb([248, 243, 228]);
const CELL: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasSize(u32, u32);

impl CanvasSize {
    pub const LANDSCAPE: Self = Self(PLATE_WIDTH, PLATE_HEIGHT);
    pub const PORTRAIT: Self = Self(600, 800);

    pub fn for_viewport(width: f64, height: f64) -> Self {
        if !width.is_finite() || !height.is_finite() || width < 32.0 || height < 32.0 {
            return Self::LANDSCAPE;
        }
        let aspect = (width / height).clamp(0.5, 2.5);
        let quantize = |short: f64| (short / 20.0).round() as u32 * 20;
        if aspect < 1.0 {
            Self(quantize(800.0 * aspect), 800)
        } else {
            Self(800, quantize(800.0 / aspect))
        }
    }
}

pub fn compose(
    plate: &FlowerPlate,
    assets: &mut AssetManager,
    paper: Rgb<u8>,
    layout: PlateLayout,
) -> AppResult<RgbImage> {
    compose_at(plate, assets, paper, CanvasSize::LANDSCAPE, layout)
}

pub fn compose_at(
    plate: &FlowerPlate,
    assets: &mut AssetManager,
    paper: Rgb<u8>,
    size: CanvasSize,
    layout: PlateLayout,
) -> AppResult<RgbImage> {
    if plate.specimens.len() > MAX_PLATE_SPECIMENS {
        return Err("too many specimens for the plate".into());
    }
    let CanvasSize(width, height) = size;
    let mut canvas = RgbImage::from_pixel(width, height, paper);
    if paper == PAPER {
        for (x, y, pixel) in canvas.enumerate_pixels_mut() {
            let grain = ((x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)) % 7) as i16 - 3;
            let dx = (2.0 * x as f32 / width as f32 - 1.0).abs();
            let dy = (2.0 * y as f32 / height as f32 - 1.0).abs();
            let shade = (3.0 * (dx * dx + dy * dy)) as i16;
            *pixel = paper.map(|channel| (i16::from(channel) + grain - shade) as u8);
        }
    }

    let count = plate
        .specimens
        .len()
        .min(if layout == PlateLayout::Bouquet {
            plate.design.limit()
        } else {
            layout.specimen_limit()
        });
    let mut artwork = Vec::with_capacity(count);
    for specimen in &plate.specimens[..count] {
        let mut pixels = assets.load(specimen)?.pixels.to_rgba8();
        if specimen.asset_id.starts_with("illustration-") {
            // Remove the translucent matte from the illustration sheet.
            for pixel in pixels.pixels_mut() {
                pixel[3] = (u16::from(pixel[3].saturating_sub(205).min(37)) * 255 / 37) as u8;
            }
        }
        artwork.push(pixels);
    }
    if layout == PlateLayout::Bouquet {
        crate::bouquet::paint(&mut canvas, &artwork, plate.design)?;
        return Ok(canvas);
    }
    let placements = pack(&artwork, size);
    for sprite in placements.iter().rev() {
        for (x, y, pixel) in sprite.pixels.enumerate_pixels() {
            let dst = canvas.get_pixel_mut(sprite.x + x, sprite.y + y);
            let alpha = u16::from(pixel[3]);
            for channel in 0..3 {
                dst[channel] = ((u16::from(pixel[channel]) * alpha
                    + u16::from(dst[channel]) * (255 - alpha)
                    + 127)
                    / 255) as u8;
            }
        }
    }
    Ok(canvas)
}

// Preferred centers, expressed as a fraction of the page, in display rank order.
fn anchors(count: usize, portrait: bool) -> Vec<(f32, f32)> {
    let positions: &[(f32, f32)] = match (count, portrait) {
        (0, _) => &[],
        (1, _) => &[(0.5, 0.51)],
        (2, true) => &[(0.58, 0.37), (0.38, 0.68)],
        (2, false) => &[(0.61, 0.43), (0.35, 0.60)],
        (3, true) => &[(0.61, 0.49), (0.35, 0.73), (0.34, 0.24)],
        (3, false) => &[(0.50, 0.46), (0.27, 0.60), (0.72, 0.41)],
        (4..=6, true) => &[
            (0.57, 0.44),
            (0.34, 0.68),
            (0.35, 0.23),
            (0.70, 0.74),
            (0.25, 0.47),
            (0.65, 0.20),
        ],
        (4..=6, false) => &[
            (0.49, 0.49),
            (0.30, 0.63),
            (0.69, 0.35),
            (0.67, 0.72),
            (0.23, 0.29),
            (0.78, 0.57),
        ],
        (_, true) => &[
            (0.51, 0.51),
            (0.27, 0.26),
            (0.74, 0.31),
            (0.32, 0.73),
            (0.72, 0.72),
            (0.48, 0.14),
            (0.29, 0.88),
            (0.83, 0.49),
            (0.19, 0.52),
            (0.62, 0.86),
            (0.77, 0.13),
            (0.22, 0.13),
            (0.42, 0.36),
            (0.13, 0.71),
            (0.90, 0.65),
            (0.49, 0.92),
            (0.86, 0.85),
            (0.12, 0.35),
        ],
        (_, false) => &[
            (0.53, 0.51),
            (0.31, 0.62),
            (0.72, 0.45),
            (0.39, 0.25),
            (0.67, 0.76),
            (0.23, 0.31),
            (0.81, 0.72),
            (0.63, 0.20),
            (0.14, 0.61),
            (0.46, 0.80),
            (0.86, 0.30),
            (0.17, 0.81),
            (0.33, 0.84),
            (0.49, 0.20),
            (0.91, 0.63),
            (0.77, 0.16),
            (0.58, 0.89),
            (0.11, 0.29),
        ],
    };
    positions[..count].to_vec()
}

struct Sprite {
    pixels: RgbaImage,
    x: u32,
    y: u32,
}

fn pack(artwork: &[RgbaImage], size: CanvasSize) -> Vec<Sprite> {
    let preferred = anchors(artwork.len(), size.0 < size.1);
    try_pack(artwork, &preferred, size).unwrap_or_else(|| pack_in_cells(artwork, size))
}

fn try_pack(
    artwork: &[RgbaImage],
    anchors: &[(f32, f32)],
    size: CanvasSize,
) -> Option<Vec<Sprite>> {
    let CanvasSize(width, height) = size;
    let columns = width as usize / CELL;
    let rows = height as usize / CELL;
    let short = width.min(height) as f32;
    let count = artwork.len();
    let margin = if count > 3 { 4 } else { 7 };

    for scale in [1.0, 0.92, 0.83, 0.73, 0.62, 0.54, 0.46] {
        let mut occupied = vec![false; columns * rows];
        let mut placements = Vec::with_capacity(count);
        for (index, (source, &(cx, cy))) in artwork.iter().zip(anchors).enumerate() {
            let index = index as f32;
            let proportion = match count {
                1 => 0.83,
                2 => 0.68 - index * 0.13,
                3 => 0.72 - index * 0.095,
                4..=6 => [0.74, 0.60, 0.55, 0.50, 0.45, 0.40][index as usize],
                7..=8 => 0.62 - index * 0.04,
                _ => {
                    let cadence = [1.0, 0.93, 0.99, 0.88][index as usize % 4];
                    (0.55 - index.sqrt() * 0.062) * cadence
                }
            };
            let edge = (short * proportion * scale).round() as u32;
            let pixels = fit_image(source, edge, edge);
            let sw = (pixels.width() as usize).div_ceil(CELL);
            let sh = (pixels.height() as usize).div_ceil(CELL);
            let mask = silhouette(&pixels, sw);
            let goal_x = (cx * columns as f32).round() as i32 - sw as i32 / 2;
            let goal_y = (cy * rows as f32).round() as i32 - sh as i32 / 2;
            let mut best = None;
            let mut best_score = i32::MAX;
            for y in margin..=rows.saturating_sub(margin + sh) {
                let dy = y as i32 - goal_y;
                for x in margin..=columns.saturating_sub(margin + sw) {
                    let dx = x as i32 - goal_x;
                    let score = dx * dx + dy * dy;
                    if score < best_score
                        && mask
                            .iter()
                            .all(|&(sx, sy)| !occupied[(y + sy) * columns + x + sx])
                    {
                        best = Some((x, y));
                        best_score = score;
                    }
                }
            }
            let Some((x, y)) = best else { break };
            for &(sx, sy) in &mask {
                for yy in y + sy - 1..=y + sy + 1 {
                    occupied[yy * columns + x + sx - 1..=yy * columns + x + sx + 1].fill(true);
                }
            }
            placements.push(Sprite {
                pixels,
                x: (x * CELL) as u32,
                y: (y * CELL) as u32,
            });
        }
        if placements.len() == count {
            return Some(placements);
        }
    }
    None
}

// A bounded fallback for unusually dense combinations. Each cell has its own
// padding, and the last row is centered even when only partially populated.
fn pack_in_cells(artwork: &[RgbaImage], size: CanvasSize) -> Vec<Sprite> {
    if artwork.is_empty() {
        return Vec::new();
    }
    let CanvasSize(width, height) = size;
    let count = artwork.len() as u32;
    let aspect = width as f32 / height as f32;
    let columns = ((count as f32 * aspect).sqrt().ceil() as u32).clamp(1, count);
    let rows = count.div_ceil(columns);
    let margin = width.min(height) / 24;
    let inner_width = width - 2 * margin;
    let inner_height = height - 2 * margin;
    let cell_width = inner_width / columns;
    let cell_height = inner_height / rows;
    let gutter = cell_width.min(cell_height) / 8;
    artwork
        .iter()
        .enumerate()
        .map(|(index, source)| {
            let index = index as u32;
            let row = index / columns;
            let column = index % columns;
            let row_count = (count - row * columns).min(columns);
            let pixels = fit_image(source, cell_width - gutter, cell_height - gutter);
            Sprite {
                x: margin
                    + (inner_width - row_count * cell_width) / 2
                    + column * cell_width
                    + (cell_width - pixels.width()) / 2,
                y: margin + row * cell_height + (cell_height - pixels.height()) / 2,
                pixels,
            }
        })
        .collect()
}

fn fit_image(source: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let scale = (width as f32 / source.width() as f32)
        .min(height as f32 / source.height() as f32)
        .min(1.0);
    image::imageops::resize(
        source,
        (source.width() as f32 * scale).round().max(1.0) as u32,
        (source.height() as f32 * scale).round().max(1.0) as u32,
        FilterType::Lanczos3,
    )
}

fn silhouette(image: &RgbaImage, columns: usize) -> Vec<(usize, usize)> {
    let mut mask = vec![false; columns * (image.height() as usize).div_ceil(CELL)];
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel[3] >= 84 {
            mask[y as usize / CELL * columns + x as usize / CELL] = true;
        }
    }
    mask.into_iter()
        .enumerate()
        .filter_map(|(i, filled)| filled.then_some((i % columns, i / columns)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn dense_plates_fit_eighteen_specimens_in_both_orientations() {
        let specimens = (0..MAX_PLATE_SPECIMENS)
            .map(|i| RgbaImage::from_pixel(65 + i as u32 % 5 * 8, 110, Rgba([0, 0, 0, 255])))
            .collect::<Vec<_>>();
        for size in [
            CanvasSize::PORTRAIT,
            CanvasSize::LANDSCAPE,
            CanvasSize::for_viewport(900.0, 370.0),
        ] {
            let placements = pack(&specimens, size);
            assert_eq!(placements.len(), MAX_PLATE_SPECIMENS);
            for sprite in placements {
                assert!(sprite.x + sprite.pixels.width() < size.0);
                assert!(sprite.y + sprite.pixels.height() < size.1);
            }
        }
    }

    #[test]
    fn window_canvas_follows_orientation_and_keeps_resize_buckets() {
        assert_eq!(CanvasSize::for_viewport(640.0, 850.0), CanvasSize::PORTRAIT);
        assert_eq!(CanvasSize::for_viewport(642.0, 852.0), CanvasSize::PORTRAIT);
        assert_eq!(
            CanvasSize::for_viewport(800.0, 480.0),
            CanvasSize::LANDSCAPE
        );
    }

    #[test]
    fn bouquet_uses_only_the_first_ranked_specimens() -> AppResult<()> {
        use flower_content::service::{DemoFlowerRepository, FlowerRepository};

        let image = DemoFlowerRepository
            .find_by_id("camellia-reticulata")?
            .unwrap()
            .image
            .unwrap();
        let mut specimens = vec![image.clone(); PlateLayout::Bouquet.specimen_limit()];
        let mut surplus = image;
        surplus.relative_path = "assets/flowers/missing-surplus-image.png".into();
        specimens.push(surplus);
        let scene = FlowerPlate {
            design: Default::default(),
            region: "昆明".into(),
            specimens,
            mock_sales: false,
        };
        let mut assets = AssetManager::default();
        let bouquet = compose(&scene, &mut assets, PAPER, PlateLayout::Bouquet)?;
        assert_eq!(bouquet.dimensions(), (PLATE_WIDTH, PLATE_HEIGHT));
        assert!(compose(&scene, &mut assets, PAPER, PlateLayout::Tiled).is_err());
        Ok(())
    }

    #[test]
    fn dense_tiled_plates_fit_square_source_images() {
        let square = RgbaImage::from_pixel(310, 310, Rgba([45, 65, 38, 255]));
        let artwork = vec![square; MAX_PLATE_SPECIMENS];
        for size in [
            CanvasSize(800, 800),
            CanvasSize(780, 800),
            CanvasSize(800, 760),
        ] {
            let sprites = pack(&artwork, size);
            assert_eq!(sprites.len(), MAX_PLATE_SPECIMENS);
        }
    }

    #[test]
    fn fallback_cells_keep_every_image_visible_without_overlap() {
        let artwork: Vec<_> = (0..MAX_PLATE_SPECIMENS)
            .map(|i| RgbaImage::from_pixel(260, 80 + i as u32 * 15, Rgba([45, 65, 38, 255])))
            .collect();
        for size in [
            CanvasSize(400, 800),
            CanvasSize(800, 800),
            CanvasSize(800, 320),
        ] {
            let placements = pack_in_cells(&artwork, size);
            assert_eq!(placements.len(), artwork.len());
            for (index, sprite) in placements.iter().enumerate() {
                assert!(sprite.x + sprite.pixels.width() <= size.0);
                assert!(sprite.y + sprite.pixels.height() <= size.1);
                for other in &placements[index + 1..] {
                    assert!(
                        sprite.x + sprite.pixels.width() <= other.x
                            || other.x + other.pixels.width() <= sprite.x
                            || sprite.y + sprite.pixels.height() <= other.y
                            || other.y + other.pixels.height() <= sprite.y
                    );
                }
            }
        }
    }
}
