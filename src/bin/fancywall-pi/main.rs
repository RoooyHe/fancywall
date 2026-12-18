#[cfg(any(test, target_os = "linux"))]
use image::GrayImage;
use yunnan_flower_frame_poc::{AppResult, flower_store::project_database, panel_image};

#[cfg(target_os = "linux")]
mod lut;
#[cfg(target_os = "linux")]
mod panel;

#[cfg(any(test, target_os = "linux"))]
fn planes(image: &GrayImage) -> AppResult<[Vec<u8>; 2]> {
    if image.dimensions() != (800, 480) {
        return Err("expected 800x480".into());
    }
    // SSD1677 RAM 0x26 takes inverted high bits, 0x24 inverted low bits.
    Ok([1, 0].map(|bit| {
        image
            .as_raw()
            .chunks_exact(8)
            .map(|group| {
                !group
                    .iter()
                    .fold(0u8, |acc, v| (acc << 1) | (((v / 85) >> bit) & 1))
            })
            .collect()
    }))
}

fn main() -> AppResult<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [flag, path] if flag == "--preview" => {
            let gray = panel_image::render(project_database()?.panel_options()?)?;
            gray.save(path)?;
            Ok(())
        }
        #[cfg(target_os = "linux")]
        [flag] if flag == "--refresh" || flag == "--auto" => run(flag == "--refresh"),
        _ => Err("usage: fancywall-pi --auto | --refresh | --preview FILE.png".into()),
    }
}

#[cfg(target_os = "linux")]
fn run(force: bool) -> AppResult<()> {
    use chrono::{Timelike, Utc};
    use std::fs;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(".panel.lock")?;
    lock.try_lock()?;
    let store = project_database()?;
    let mut state = store.frame_runtime()?;
    let result = (|| -> AppResult<()> {
        let options = store.panel_options()?;
        if !force
            && options
                .hour
                .is_some_and(|hour| hour != ((Utc::now().hour() + 8) % 24) as i8)
        {
            println!("outside refresh schedule");
            return Ok(());
        }
        let gray = panel_image::render(options)?;
        if !force
            && state.error.is_none()
            && state.last_success_at.is_some()
            && image::open("last.png").is_ok_and(|img| img.into_luma8() == gray)
        {
            println!("unchanged: skipping SPI");
            return Ok(());
        }
        gray.save("pending.png")?;
        panel::refresh(&planes(&gray)?)?;
        fs::rename("pending.png", "last.png")?;
        state.last_success_at = Some(Utc::now().timestamp());
        state.error = None;
        Ok(())
    })();
    if let Err(e) = &result {
        state.error = Some(e.to_string());
    }
    store.save_frame_runtime(&state)?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controller_bit_order_and_polarity() {
        let mut gray = GrayImage::new(800, 480);
        gray.as_mut()[..8].copy_from_slice(&[0, 85, 170, 255, 255, 255, 255, 255]);
        let [hi, lo] = planes(&gray).unwrap();
        assert_eq!((hi.len(), lo.len()), (48000, 48000));
        assert_eq!((hi[0], lo[0]), (0xc0, 0xa0));
        assert!(planes(&GrayImage::new(480, 800)).is_err());
    }
}
