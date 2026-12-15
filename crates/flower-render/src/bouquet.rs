use image::{
    Rgb, RgbImage, Rgba, RgbaImage,
    imageops::{FilterType, sample_bilinear},
};

use crate::AppResult;

// Each recipe is ordered by flower rank: lateral reach, height, and silhouette width.
fn arrangement(count: usize) -> &'static [(f32, f32, f32)] {
    match count {
        0 => &[],
        1 => &[(-0.08, 0.17, 0.92)],
        2 => &[(-0.13, 0.22, 0.86), (0.18, 0.16, 0.66)],
        3 => &[(-0.09, 0.24, 0.86), (0.16, 0.12, 0.62), (-0.28, 0.32, 0.63)],
        4 => &[
            (-0.08, 0.27, 0.80),
            (0.17, 0.12, 0.65),
            (-0.28, 0.34, 0.58),
            (0.27, 0.37, 0.62),
        ],
        5 => &[
            (-0.06, 0.28, 0.79),
            (0.20, 0.17, 0.62),
            (-0.26, 0.34, 0.65),
            (0.28, 0.39, 0.59),
            (-0.16, 0.15, 0.53),
        ],
        _ => &[
            (-0.07, 0.29, 0.80),
            (0.20, 0.24, 0.64),
            (-0.28, 0.34, 0.65),
            (0.29, 0.39, 0.57),
            (-0.16, 0.16, 0.56),
            (0.045, 0.10, 0.48),
        ],
    }
}

pub(super) fn paint(canvas: &mut RgbImage, artwork: &[RgbaImage]) -> AppResult<()> {
    if artwork.is_empty() {
        return Ok(());
    }
    let (width, height) = (canvas.width() as f32, canvas.height() as f32);
    let center = width * 0.50;
    let base = (height * 0.928).round() as u32;

    let vase = image::load_from_memory_with_format(
        include_bytes!("../../../assets/flowers/blue-white-vase.png"),
        image::ImageFormat::Png,
    )?;
    let vase = vase
        .resize(
            (width * 0.44) as u32,
            (height * 0.315) as u32,
            FilterType::Lanczos3,
        )
        .to_rgba8();
    let vase_left = (canvas.width() - vase.width()) / 2;
    let vase_top = base - vase.height();
    let rim_y = (vase.height() as f32 * 0.026).round() as u32;
    let mouth = vase.width() as f32 * 0.20;
    let root_y = (vase_top + rim_y) as f32 + vase.height() as f32 * 0.012;

    ellipse(
        canvas,
        center,
        base as f32,
        vase.width() as f32 * 0.60,
        height * 0.015,
        [81, 85, 81, 46],
    );
    paint_vase_rows(canvas, &vase, vase_left, vase_top, 0..rim_y);

    let spread = width.min(height * if artwork.len() <= 3 { 1.33 } else { 1.52 });
    for (flower, &(out, y, thickness)) in artwork.iter().zip(arrangement(artwork.len())).rev() {
        let root_x = center + out * mouth * 1.75;
        place_stem(
            canvas,
            flower,
            (root_x, root_y),
            (center + out * spread, height * y),
            thickness,
        );
    }

    paint_vase_rows(canvas, &vase, vase_left, vase_top, rim_y..vase.height());
    Ok(())
}

fn paint_vase_rows(
    canvas: &mut RgbImage,
    vase: &RgbaImage,
    left: u32,
    top: u32,
    rows: std::ops::Range<u32>,
) {
    for y in rows {
        for x in 0..vase.width() {
            blend(
                canvas.get_pixel_mut(left + x, top + y),
                *vase.get_pixel(x, y),
            );
        }
    }
}

fn place_stem(
    canvas: &mut RgbImage,
    image: &RgbaImage,
    root: (f32, f32),
    tip: (f32, f32),
    thickness: f32,
) {
    let iw = image.width() as f32;
    let ih = image.height() as f32;
    let foot = stem_foot(image);
    let up = (tip.0 - root.0, tip.1 - root.1);
    let length = up.0.hypot(up.1);
    let side = (-up.1 / length, up.0 / length);
    let sx = length / ih * thickness;
    let half_step = 0.5 / length;
    let corners = [0.0, iw].into_iter().flat_map(|x| {
        [0.0, 1.0].map(move |t| {
            (
                root.0 + up.0 * t + side.0 * (x - foot) * sx,
                root.1 + up.1 * t + side.1 * (x - foot) * sx,
            )
        })
    });
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (root.0, root.1, root.0, root.1);
    for (x, y) in corners {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    for y in min_y.floor().max(0.0) as u32..max_y.ceil().min(canvas.height() as f32) as u32 {
        for x in min_x.floor().max(0.0) as u32..max_x.ceil().min(canvas.width() as f32) as u32 {
            let dx = x as f32 + 0.5 - root.0;
            let dy = y as f32 + 0.5 - root.1;
            let v = 1.0 - (dx * up.0 + dy * up.1) / (length * length);
            let taper = 0.50 + 0.50 * ((1.0 - v) * 5.0).clamp(0.0, 1.0);
            let u = ((dx * side.0 + dy * side.1) / (sx * taper) + foot) / iw;
            if v <= 1.0 - half_step {
                if let Some(pixel) = sample_bilinear(image, u, v) {
                    blend(canvas.get_pixel_mut(x, y), pixel);
                }
            }
        }
    }
}

fn stem_foot(image: &RgbaImage) -> f32 {
    let probe_start = image.height().saturating_sub((image.height() / 17).max(1));
    let mut weight = 0.0;
    let mut sum = 0.0;
    for y in probe_start..image.height() {
        for x in 0..image.width() {
            let alpha = f32::from(image.get_pixel(x, y)[3]);
            sum += alpha * x as f32;
            weight += alpha;
        }
    }
    if weight == 0.0 {
        image.width() as f32 * 0.5
    } else {
        sum / weight
    }
}

fn ellipse(canvas: &mut RgbImage, cx: f32, cy: f32, rx: f32, ry: f32, color: [u8; 4]) {
    for y in (cy - ry).floor().max(0.0) as u32..(cy + ry).ceil().min(canvas.height() as f32) as u32
    {
        for x in
            (cx - rx).floor().max(0.0) as u32..(cx + rx).ceil().min(canvas.width() as f32) as u32
        {
            let radius = ((x as f32 + 0.5 - cx) / rx).hypot((y as f32 + 0.5 - cy) / ry);
            if radius < 1.0 {
                let alpha = f32::from(color[3]) * ((1.0 - radius) * ry).clamp(0.0, 1.0);
                blend(
                    canvas.get_pixel_mut(x, y),
                    Rgba([color[0], color[1], color[2], alpha as u8]),
                );
            }
        }
    }
}

fn blend(dst: &mut Rgb<u8>, src: Rgba<u8>) {
    let alpha = u16::from(src[3]);
    for channel in 0..3 {
        dst[channel] =
            ((u16::from(src[channel]) * alpha + u16::from(dst[channel]) * (255 - alpha) + 127)
                / 255) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::PlateLayout;

    #[test]
    fn bouquet_recipes_keep_every_selected_stem_and_leave_room_at_the_edges() {
        for count in 1..=PlateLayout::Bouquet.specimen_limit() {
            let recipe = arrangement(count);
            assert_eq!(recipe.len(), count);
            for &(reach, top, thickness) in recipe {
                assert!(reach.abs() < 0.33);
                assert!((0.09..=0.45).contains(&top));
                assert!((0.45..=0.95).contains(&thickness));
            }
            if count > 2 {
                assert!(recipe.iter().any(|&(reach, _, _)| reach < -0.20));
                assert!(recipe.iter().any(|&(reach, _, _)| reach > 0.12));
            }
        }
    }
}
