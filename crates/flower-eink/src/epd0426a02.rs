use image::{GrayImage, Luma};

use crate::{
    AppResult,
    eink_renderer::{HEIGHT, WIDTH},
};

/// The formats accepted by the vendor's show_image_bw and show_image_4g functions.
/// Rows are in native landscape order, with the leftmost pixel in the high bits.
#[derive(Debug, Clone, Copy)]
pub enum BitmapFormat {
    BlackWhite,
    Gray4,
}

pub fn pack(image: &GrayImage, format: BitmapFormat) -> AppResult<Vec<u8>> {
    if image.dimensions() != (WIDTH, HEIGHT) {
        return Err(format!("EPD0426A02 requires a {WIDTH} × {HEIGHT} landscape image").into());
    }

    let bits_per_pixel = match format {
        BitmapFormat::BlackWhite => 1,
        BitmapFormat::Gray4 => 2,
    };
    let pixels_per_byte = 8 / bits_per_pixel;
    let mut bitmap = Vec::with_capacity(image.as_raw().len() / pixels_per_byte);
    for (index, pixels) in image.as_raw().chunks_exact(pixels_per_byte).enumerate() {
        let mut byte = 0;
        for (offset, &gray) in pixels.iter().enumerate() {
            let value = match format {
                BitmapFormat::BlackWhite => {
                    let pixel = index * pixels_per_byte + offset;
                    u8::from(
                        gray > dither_threshold(pixel % WIDTH as usize, pixel / WIDTH as usize),
                    )
                }
                BitmapFormat::Gray4 => ((u16::from(gray) + 42) / 85) as u8,
            };
            byte = (byte << bits_per_pixel) | value;
        }
        bitmap.push(byte);
    }
    Ok(bitmap)
}

fn dither_threshold(x: usize, y: usize) -> u8 {
    const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    8 + 16 * BAYER[y % 4][x % 4]
}

/// Mark corners with one through four dots, clockwise from the top left,
/// and include four gray bars plus a high-frequency black-and-white grid.
pub fn calibration_image() -> GrayImage {
    GrayImage::from_fn(WIDTH, HEIGHT, |x, y| {
        let right = x >= WIDTH / 2;
        let bottom = y >= HEIGHT / 2;
        let from_x = if right { WIDTH - 1 - x } else { x };
        let from_y = if bottom { HEIGHT - 1 - y } else { y };
        let dots = match (right, bottom) {
            (false, false) => 1,
            (true, false) => 2,
            (true, true) => 3,
            (false, true) => 4,
        };
        let corner_mark = (16..28).contains(&from_y)
            && (16..16 + dots * 20).contains(&from_x)
            && (from_x - 16) % 20 < 12;
        let border = x < 2 || x >= WIDTH - 2 || y < 2 || y >= HEIGHT - 2;
        Luma([if border || corner_mark {
            0
        } else if (80..720).contains(&x) && (80..240).contains(&y) {
            (((x - 80) / 160) * 85) as u8
        } else if (80..720).contains(&x) && (272..400).contains(&y) {
            if (x / 8 + y / 8) % 2 == 0 { 0 } else { 255 }
        } else {
            255
        }])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_white_packs_left_pixel_in_msb_and_keeps_row_order() -> AppResult<()> {
        let mut image = GrayImage::from_pixel(WIDTH, HEIGHT, Luma([255]));
        image.put_pixel(0, 0, Luma([0]));
        image.put_pixel(799, 0, Luma([0]));
        image.put_pixel(1, 1, Luma([0]));
        let bitmap = pack(&image, BitmapFormat::BlackWhite)?;
        assert_eq!(bitmap.len(), 48_000);
        assert_eq!((bitmap[0], bitmap[99], bitmap[100]), (0x7f, 0xfe, 0xbf));
        Ok(())
    }

    #[test]
    fn four_gray_packs_gray_codes_from_black_to_white() -> AppResult<()> {
        let mut image = GrayImage::from_pixel(WIDTH, HEIGHT, Luma([255]));
        for (x, shade) in [0, 85, 170, 255].into_iter().enumerate() {
            image.put_pixel(x as u32, 0, Luma([shade]));
        }
        let bitmap = pack(&image, BitmapFormat::Gray4)?;
        assert_eq!(bitmap.len(), 96_000);
        assert_eq!(bitmap[0], 0b00_01_10_11);
        assert_eq!(bitmap[200], 0xff);
        assert!(pack(&GrayImage::new(HEIGHT, WIDTH), BitmapFormat::Gray4).is_err());
        Ok(())
    }
}
