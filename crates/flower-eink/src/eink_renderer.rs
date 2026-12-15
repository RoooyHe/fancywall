use fontdue::{Font, FontSettings};
use image::{GrayImage, Luma, imageops};

use crate::{
    AppResult,
    asset_manager::AssetManager,
    domain::DisplayScene,
    eink::render_four_level_hero,
    flower_render::{BRAND, Frame},
};

pub const WIDTH: u32 = 800;
pub const HEIGHT: u32 = 480;

pub fn render(
    scene: &DisplayScene,
    assets: &mut AssetManager,
    font_bytes: &[u8],
) -> AppResult<GrayImage> {
    scene.validate()?;
    let font = Font::from_bytes(font_bytes, FontSettings::default())?;
    let frame = Frame::new(scene, WIDTH);
    let view = frame.view;
    let left = frame.layout.inset;
    let right = WIDTH - left;
    let info_x = right - frame.layout.info_width;
    let art_width = info_x - frame.layout.gap - left;
    let mut page = GrayImage::from_pixel(WIDTH, HEIGHT, Luma([255]));

    let mut header = TextColumn::new(&mut page, &font, left, right, 16);
    header.write(BRAND, 24.0)?;
    rule(&mut page, left, right, 56);

    if let Some(image) = frame.image {
        let image = assets.load(image)?;
        let hero = render_four_level_hero(&image.pixels, art_width, 302);
        imageops::replace(&mut page, &hero, left.into(), 72);
    }
    rule(&mut page, left, left + art_width, 383);
    TextColumn::new(&mut page, &font, left, left + art_width, 390).write(&view.caption, 13.0)?;

    let mut info = TextColumn::new(&mut page, &font, info_x, right, 72);
    info.write(&view.eyebrow, 13.0)?;
    info.write(&view.title, 32.0)?;
    info.write(&view.subtitle, 17.0)?;
    info.top += 9;
    for (label, value) in [
        (&view.fact_one_label, &view.fact_one_value),
        (&view.fact_two_label, &view.fact_two_value),
    ] {
        if !label.is_empty() {
            info.write(label, 13.0)?;
            info.write(value, 16.0)?;
            info.top += 5;
        }
    }
    info.write(&view.description, 16.0)?;
    if info.top > 432 {
        return Err("scene details exceed the 800 × 480 layout".into());
    }

    rule(&mut page, left, right, 432);
    TextColumn::new(&mut page, &font, left, right, 440).write(&view.status_text, 15.0)?;
    Ok(page)
}

fn rule(page: &mut GrayImage, left: u32, right: u32, y: u32) {
    for x in left..right {
        page.put_pixel(x, y, Luma([170]));
    }
}

struct TextColumn<'a> {
    page: &'a mut GrayImage,
    font: &'a Font,
    left: u32,
    right: u32,
    top: i32,
}

impl<'a> TextColumn<'a> {
    fn new(page: &'a mut GrayImage, font: &'a Font, left: u32, right: u32, top: i32) -> Self {
        Self {
            page,
            font,
            left,
            right,
            top,
        }
    }

    fn write(&mut self, text: &str, size: f32) -> AppResult<()> {
        let line_height = (size * 1.38).ceil() as i32;
        let mut pen = self.left as f32;
        for character in text.chars() {
            if character == '\n' {
                pen = self.left as f32;
                self.top += line_height;
                continue;
            }
            if self.font.lookup_glyph_index(character) == 0 {
                return Err(format!(
                    "font does not contain U+{:04X} ({character})",
                    character as u32
                )
                .into());
            }
            let (metrics, coverage) = self.font.rasterize(character, size);
            if pen + metrics.advance_width > self.right as f32 {
                pen = self.left as f32;
                self.top += line_height;
                if character.is_whitespace() {
                    continue;
                }
            }
            let x = pen.round() as i32 + metrics.xmin;
            let baseline = self.top + (size * 0.9).ceil() as i32;
            let y = baseline - metrics.ymin - metrics.height as i32;
            for (index, alpha) in coverage.into_iter().enumerate() {
                let px = x + (index % metrics.width) as i32;
                let py = y + (index / metrics.width) as i32;
                if alpha > 0
                    && px >= self.left as i32
                    && px < self.right as i32
                    && py >= 0
                    && py < HEIGHT as i32
                {
                    let gray = ((255 - u16::from(alpha) + 42) / 85 * 85) as u8;
                    let pixel = self.page.get_pixel_mut(px as u32, py as u32);
                    pixel[0] = pixel[0].min(gray);
                }
            }
            pen += metrics.advance_width;
        }
        self.top += line_height;
        Ok(())
    }
}

pub fn render_plate(
    plate: &crate::domain::FlowerPlate,
    assets: &mut AssetManager,
    font_bytes: Option<&[u8]>,
    layout: crate::domain::PlateLayout,
) -> AppResult<GrayImage> {
    let color = ::flower_render::plate::compose(plate, assets, image::Rgb([255; 3]), layout)?;
    let mut page = render_four_level_hero(&image::DynamicImage::ImageRgb8(color), WIDTH, HEIGHT);
    if plate.specimens.is_empty() {
        if let Some(bytes) = font_bytes {
            let font = Font::from_bytes(bytes, FontSettings::default())?;
            TextColumn::new(&mut page, &font, 32, WIDTH - 32, 224)
                .write("暂无当季花卉图版", 16.0)?;
        }
    }
    Ok(page)
}
