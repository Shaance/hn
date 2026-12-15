//! First browser placement only. These are terminal cells, never a timer on the page.
use super::landscape::{mix, rgb};
use ratatui::buffer::Buffer;
const PEACH: u32 = 0xffb38d;
const MINT: u32 = 0x8ce6c8;
const BG: u32 = 0x151425;
use std::time::Duration;

const ENVELOPE: [&str; 20] = [
    "     ppppp     ",
    "   ppwwappll   ",
    "  pawwwaappll  ",
    " paawwwaaappll ",
    " paawwwaaappll ",
    "paaawwwaaappllv",
    "paaawwwaaappllv",
    "paaawwwaaappllv",
    " paaawwaaapllv ",
    "  paaawaaaplv  ",
    "  vppawwppplv  ",
    "   vppaaaplv   ",
    "    vpppplv    ",
    "     vvvvv     ",
    "     s   s     ",
    "     s f s     ",
    "     s f s     ",
    "     wpppa     ",
    "     aaall     ",
    "      lll      ",
];
fn ease(t: f64) -> f64 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

pub fn paint(buf: &mut Buffer, left: usize, site: &str, age: Duration, still: bool) {
    let w = buf.area.width as usize;
    let h = buf.area.height as usize;

    let cx = left + (w - left) / 2;
    let cy = 2 + (h - 5) / 2;
    let t = if still { 0.5 } else { age.as_secs_f64() };
    let fade = ease((t - 0.055) / 0.32);
    let lift = (4. * (1. - fade) + 1.2 * (t * 2.1).sin()).round() as i32;
    let flame = mix(PEACH, 0xfff1aa, 0.5 + 0.5 * (t * 12.).sin());
    let pixel = |x: i32, y: i32| {
        let distance = (x * x + y * y) as f64;
        let mut color = mix(BG, 0x563058, (1. - distance / 260.).max(0.).powi(2) * 0.54);
        // Two banks of clouds pass the basket at slightly different speeds.
        for (start, base, speed) in [(-13., 5, 1.6), (14., 1, 1.1)] {
            let u = (x as f64 - start + speed * t + 22.).rem_euclid(44.) - 22.;
            let width = match y - base {
                0 => 5.,
                -1 => 3.,
                -2 => 1.,
                _ => 0.,
            };
            if width > 0. {
                let coverage = (width - u.abs() + 0.5).clamp(0., 1.)
                    * (1. - ((x.abs() - 16) as f64 / 6.).clamp(0., 1.));
                color = mix(
                    color,
                    if y == base { 0x584777 } else { 0x8665a0 },
                    coverage * 0.78,
                )
            }
        }
        for (i, (sx, sy)) in [(-13, -6), (11, -9), (17, -4), (-18, -2), (10, 7), (-9, 9)]
            .iter()
            .enumerate()
        {
            let d = (x - sx).abs() + (y - sy).abs();
            if d < 2 {
                let shine = 0.5 + 0.5 * (t * 3. + i as f64 * 2.37).sin();
                let strength = if d == 0 {
                    0.32 + shine * 0.65
                } else {
                    shine.powi(6) * 0.7
                };
                color = mix(color, if i % 2 == 0 { MINT } else { PEACH }, strength)
            }
        }
        let row = y + 10 - lift;
        if let Some(mark) = ENVELOPE
            .get(row as usize)
            .and_then(|s| s.as_bytes().get((x + 7) as usize))
        {
            color = match mark {
                b'w' => 0xffedc2,
                b'p' => PEACH,
                b'a' => 0xf77c79,
                b'l' => 0xc871ad,
                b'v' => 0x805593,
                b's' => 0xb19fc6,
                b'f' => flame,
                _ => color,
            }
        }
        mix(BG, color, fade)
    };
    for x in -22..=22 {
        for y in -7..=6 {
            let u = (cx as i32 + x) as u16;
            let v = (cy as i32 + y - 2) as u16;
            buf[(u, v)]
                .set_symbol("▀")
                .set_fg(rgb(pixel(x, y * 2)))
                .set_bg(rgb(pixel(x, y * 2 + 1)));
        }
    }
    let domain: String = site.chars().take((w - left).saturating_sub(15)).collect();
    let start = cx - (8 + domain.chars().count()) / 2;
    let label = ease((t - 0.13) / 0.24);
    buf.set_string(
        start as u16,
        (cy + 6) as u16,
        "Opening",
        rgb(mix(BG, 0xaaa6c4, label)),
    );
    buf.set_string(
        (start + 8) as u16,
        (cy + 6) as u16,
        domain,
        rgb(mix(BG, 0x8ce6c8, label)),
    );
}
