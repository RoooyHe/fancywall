#[cfg(any(test, target_os = "linux"))]
use image::GrayImage;
use yunnan_flower_frame_poc::{AppResult, flower_store::project_database, panel_image};

#[cfg(any(target_os = "linux", test))]
mod button;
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
        [flag] if flag == "--refresh" || flag == "--auto" => run(flag == "--refresh", None, false),
        #[cfg(target_os = "linux")]
        [flag, id] if flag == "--replay" => {
            run(true, Some(id.to_str().ok_or("invalid id")?.parse()?), false)
        }
        #[cfg(target_os = "linux")]
        [flag] if flag == "--button" => panel::watch_button(),
        _ => Err(
            "usage: fancywall-pi --button | --auto | --refresh | --replay ID | --preview FILE.png"
                .into(),
        ),
    }
}

#[cfg(target_os = "linux")]
fn run(force: bool, replay: Option<i64>, button: bool) -> AppResult<()> {
    use chrono::{Timelike, Utc};
    use std::fs;
    use yunnan_flower_frame_poc::settings::bouquet_day;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(".panel.lock")?;
    lock.try_lock()?;
    if button && !panel::advance()? {
        return Ok(());
    }
    let store = project_database()?;
    let mut state = store.frame_runtime()?;
    let result = (|| -> AppResult<()> {
        let options = store.panel_options()?;
        let now = Utc::now();
        let scheduled = match options.hour {
            None => true,
            Some(-1) => false,
            Some(hour) => {
                hour == ((now.hour() + 8) % 24) as i8
                    || (store.frame_preferences()?.daily
                        && state
                            .last_success_at
                            .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                            .is_none_or(|last| bouquet_day(last, hour) < bouquet_day(now, hour)))
            }
        };
        if !force && !scheduled {
            println!("outside refresh schedule");
            return Ok(());
        }
        let gray = if let Some(id) = replay {
            let bytes = store.gallery_image(id)?.ok_or("missing gallery image")?;
            let mut image =
                image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?.into_luma8();
            if image.as_raw().iter().any(|v| v % 85 != 0) {
                panel_image::dither(&mut image, options);
            }
            image
        } else {
            panel_image::render(options)?
        };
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
        let now = Utc::now().timestamp();
        state.last_success_at = Some(now);
        if let Err(error) = fs::read("last.png")
            .map_err(Into::into)
            .and_then(|png| store.archive(&png, now, true))
        {
            eprintln!("gallery archive failed: {error}");
        }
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
