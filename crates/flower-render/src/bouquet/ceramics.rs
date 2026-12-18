//! Turned ceramic profiles, shaded from the upper left and supersampled.
use super::{FilterType, Rgba, RgbaImage, Vessel};

pub(super) fn render(kind: Vessel, width: f32, height: f32) -> RgbaImage {
    let (w, h, rim, lip, base) = match kind {
        Vessel::Celadon => (0.208, 0.321, 0.38, 0.038, [135., 179., 163.]),
        Vessel::Clay => (0.327, 0.263, 0.67, 0.062, [182., 103., 66.]),
        Vessel::Basin => (0.55, 0.115, 0.99, 0.16, [57., 70., 73.]),
        _ => unreachable!(),
    };
    let unit = height.min(width * 1.36);
    let (w, h) = ((unit * w).round() as u32, (unit * h).round() as u32);
    let img = RgbaImage::from_fn(w * 3, h * 3, |x, y| {
        let u = (x as f32 + 0.5) / (w * 3) as f32 * 2. - 1.;
        let v = (y as f32 + 0.5) / (h * 3) as f32;
        let radius = (u / rim).hypot((v - lip) / lip);
        let lip_color = if radius > 0.94 {
            1.18
        } else if radius > 0.84 {
            0.76
        } else {
            0.29
        };
        let light = if radius <= 1. {
            lip_color
        } else {
            let depth = (1. - u * u).max(0.).sqrt();
            let t = (v - lip - depth * lip * 0.70) / (1. - lip * 1.70);
            if !(0. ..=1.).contains(&t) {
                return Rgba([0; 4]);
            }
            let profile = match kind {
                Vessel::Basin => {
                    if t > 0.87 {
                        0.48
                    } else {
                        1. - 0.50 * t.powf(2.75)
                    }
                }
                Vessel::Clay => {
                    if t < 0.10 {
                        0.67
                    } else if t < 0.94 {
                        0.65 + 0.34 * ((t - 0.10) / 0.84 * std::f32::consts::PI).sin().powf(0.65)
                    } else {
                        0.62
                    }
                }
                _ => {
                    if t < 0.08 {
                        0.37 - 1.5 * t
                    } else if t < 0.30 {
                        0.25 + 0.08 * ((t - 0.08) / 0.22).powi(2)
                    } else if t < 0.94 {
                        0.33 + 0.65 * ((t - 0.30) / 0.75 * std::f32::consts::PI).sin().powi(2)
                    } else {
                        0.45
                    }
                }
            };
            let a = u / profile;
            if a.abs() > 1. {
                return Rgba([0; 4]);
            }
            let normal = (1. - a * a).sqrt();
            let grain = ((x * 1879 ^ y * 769 ^ (x * y * 7)) % 97) as f32 / 97. - 0.5;
            let mut light = 0.53 + 0.55 * normal - 0.24 * a - 0.13 * t;
            match kind {
                Vessel::Celadon => {
                    light +=
                        0.08 * (a.asin() * 30.).cos() + 0.31 * (-((a + 0.38) * 7.).powi(2)).exp();
                    if (0.25..0.27).contains(&t) || t > 0.935 {
                        light *= 0.69;
                    }
                }
                Vessel::Clay => {
                    light += grain * 0.23 + 0.038 * (t * 165.).sin();
                    if (0.20..0.225).contains(&t) || (0.30..0.315).contains(&t) {
                        light *= 0.49;
                    }
                    if (0.24..0.29).contains(&t) {
                        light += 0.52;
                    }
                }
                _ => {
                    light += 0.34 * normal + 0.19 * grain;
                    if t < 0.10 {
                        light += 0.8;
                    }
                    if t > 0.85 {
                        light *= 0.56;
                    }
                }
            }
            light
        };
        let [r, g, b] = base.map(|v: f32| (v * light) as u8);
        Rgba([r, g, b, 255])
    });
    image::imageops::resize(&img, w, h, FilterType::Triangle)
}
