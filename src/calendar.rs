//! Beijing civil dates from Hong Kong Observatory conversion tables.
//! https://www.hko.gov.hk/tc/gts/time/calendar/pdf/files/2026.pdf
//! https://www.hko.gov.hk/en/gts/time/calendar/pdf/files/2027e.pdf
//! https://www.hko.gov.hk/en/gts/time/calendar/pdf/files/2028e.pdf
use crate::domain::{BouquetDesign, BouquetStyle::*, Vessel::*};
use chrono::{Datelike, NaiveDate};

const TERMS: [&str; 24] = [
    "小寒", "大寒", "立春", "雨水", "惊蛰", "春分", "清明", "谷雨", "立夏", "小满", "芒种", "夏至",
    "小暑", "大暑", "立秋", "处暑", "白露", "秋分", "寒露", "霜降", "立冬", "小雪", "大雪", "冬至",
];
const DATES: [[u8; 24]; 3] = [
    [
        5, 20, 4, 18, 5, 20, 5, 20, 5, 21, 5, 21, 7, 23, 7, 23, 7, 23, 8, 23, 7, 22, 7, 22,
    ],
    [
        5, 20, 4, 19, 6, 21, 5, 20, 6, 21, 6, 21, 7, 23, 8, 23, 8, 23, 8, 23, 7, 22, 7, 22,
    ],
    [
        6, 20, 4, 19, 5, 20, 4, 19, 5, 20, 5, 21, 6, 22, 7, 22, 7, 22, 8, 23, 7, 22, 6, 21,
    ],
];

pub fn theme(date: NaiveDate) -> Option<(&'static str, BouquetDesign)> {
    let (title, style, vessel) = match (date.year(), date.month(), date.day()) {
        (_, 1, 1) => ("元旦", Round, Porcelain),
        (2026, 2, 17) | (2027, 2, 6) | (2028, 1, 26) => ("春节", Chinese, Porcelain),
        (_, 2, 14) => ("情人节", Single, Celadon),
        (_, 3, 8) => ("妇女节", Meadow, Celadon),
        (_, 9, 10) => ("教师节", Chinese, Celadon),
        (_, 10, 1) => ("国庆节", Round, Clay),
        (_, 12, 25) => ("圣诞节", Round, Celadon),
        _ => {
            let dates = DATES.get((date.year() - 2026) as usize)?;
            let start = date.month0() as usize * 2;
            let i = (start..start + 2).find(|&i| dates[i] == date.day() as u8)?;
            let (s, v) = match i {
                2..=7 => {
                    if i % 2 == 0 {
                        (Chinese, Celadon)
                    } else {
                        (Meadow, Porcelain)
                    }
                }
                8..=13 => {
                    if i % 2 == 0 {
                        (Ikebana, Basin)
                    } else {
                        (Meadow, Clay)
                    }
                }
                14..=19 => {
                    if i % 2 == 0 {
                        (Round, Clay)
                    } else {
                        (Chinese, Porcelain)
                    }
                }
                _ => {
                    if i % 2 == 0 {
                        (Ikebana, Celadon)
                    } else {
                        (Single, Porcelain)
                    }
                }
            };
            (TERMS[i], s, v)
        }
    };
    Some((title, BouquetDesign { style, vessel }))
}

#[test]
fn themes_are_date_specific() {
    let label = |date: &str| theme(date.parse().unwrap()).map(|t| t.0);
    assert_eq!(label("2026-12-22"), Some("冬至"));
    assert_eq!(label("2027-02-06"), Some("春节"));
    assert_eq!(label("2028-12-21"), Some("冬至"));
    assert_eq!(label("2027-06-20"), None);
    assert_eq!(label("2030-12-22"), None);
    for (y, days) in DATES.iter().enumerate() {
        for (i, d) in days.iter().enumerate() {
            let date =
                NaiveDate::from_ymd_opt(2026 + y as i32, 1 + i as u32 / 2, *d as u32).unwrap();
            assert_eq!(theme(date).unwrap().0, TERMS[i]);
        }
    }
}
