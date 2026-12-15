//! CPU-only E-Ink image preparation. Typography/layout is intentionally a later layer.
use image::{DynamicImage, GrayImage, Luma, imageops::FilterType};

/// Fit the source image inside a fixed canvas, center it, convert to grayscale,
/// then apply Floyd–Steinberg dithering to a four-level grayscale palette.
pub fn render_four_level_hero(source: &DynamicImage, width: u32, height: u32) -> GrayImage {
    let mut canvas = GrayImage::from_pixel(width, height, Luma([255]));
    if width == 0 || height == 0 || source.width() == 0 || source.height() == 0 {
        return canvas;
    }

    let scale = (width as f32 / source.width() as f32).min(height as f32 / source.height() as f32);
    let target_w = ((source.width() as f32 * scale).round() as u32)
        .max(1)
        .min(width);
    let target_h = ((source.height() as f32 * scale).round() as u32)
        .max(1)
        .min(height);
    let resized = source
        .resize_exact(target_w, target_h, FilterType::Lanczos3)
        .to_luma8();
    let offset_x = (width - target_w) / 2;
    let offset_y = (height - target_h) / 2;
    for y in 0..target_h {
        for x in 0..target_w {
            canvas.put_pixel(offset_x + x, offset_y + y, *resized.get_pixel(x, y));
        }
    }

    let mut work: Vec<f32> = canvas.pixels().map(|p| p[0] as f32).collect();
    let levels = [0.0_f32, 85.0, 170.0, 255.0];
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let idx = (y as u32 * width + x as u32) as usize;
            let old = work[idx].clamp(0.0, 255.0);
            let new = *levels
                .iter()
                .min_by(|a, b| (old - **a).abs().total_cmp(&(old - **b).abs()))
                .unwrap();
            let err = old - new;
            work[idx] = new;
            for (dx, dy, weight) in [
                (1, 0, 7.0 / 16.0),
                (-1, 1, 3.0 / 16.0),
                (0, 1, 5.0 / 16.0),
                (1, 1, 1.0 / 16.0),
            ] {
                let nx = x + dx;
                let ny = y + dy;
                if nx >= 0 && nx < width as i32 && ny >= 0 && ny < height as i32 {
                    let ni = (ny as u32 * width + nx as u32) as usize;
                    work[ni] += err * weight;
                }
            }
        }
    }
    for (pixel, value) in canvas.pixels_mut().zip(work) {
        let quantized = *levels
            .iter()
            .min_by(|a, b| {
                (value.clamp(0.0, 255.0) - **a)
                    .abs()
                    .total_cmp(&(value.clamp(0.0, 255.0) - **b).abs())
            })
            .unwrap();
        *pixel = Luma([quantized as u8]);
    }
    canvas
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    #[test]
    fn output_has_requested_dimensions_and_four_gray_levels() {
        let src = DynamicImage::ImageRgb8(RgbImage::from_pixel(20, 10, Rgb([120, 80, 40])));
        let out = render_four_level_hero(&src, 32, 24);
        assert_eq!(out.dimensions(), (32, 24));
        assert!(out.pixels().all(|p| [0, 85, 170, 255].contains(&p[0])));
    }
    #[test]
    fn zero_sized_canvas_is_safe() {
        let src = DynamicImage::new_rgb8(1, 1);
        assert_eq!(render_four_level_hero(&src, 0, 12).dimensions(), (0, 12));
    }
}
