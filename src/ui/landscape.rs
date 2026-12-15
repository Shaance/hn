use ratatui::{buffer::Buffer, layout::Rect, style::Color};
type C = u32;
const BG: C = 0x151425;
pub(crate) fn rgb(c: C) -> Color {
    Color::Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
pub(super) fn mix(a: C, b: C, t: f64) -> C {
    let u = t.clamp(0., 1.);
    let ch =
        |i: u32| (((a >> i) & 255) as f64 * (1. - u) + ((b >> i) & 255) as f64 * u).round() as u32;
    ch(16) << 16 | ch(8) << 8 | ch(0)
}

fn hash(x: usize, y: usize) -> usize {
    let mut n = x * 1259 + y * 3481 + 48;
    n = (n ^ (n >> 7)) * 5171;
    (n ^ (n >> 5)) % 1009
}
fn horizon(x: f64, knots: &[f64]) -> f64 {
    let u = x * (knots.len() - 1) as f64;
    let i = u as usize;
    knots[i] + (knots[(i + 1).min(knots.len() - 1)] - knots[i]) * u.fract()
}
// Two cloud banks drift through the pixel grid. Fractional coverage at their
// edges keeps the shape intact between cells, including across the wrap.
fn clouds(x: f64, y: usize, h: usize, time: f64) -> f64 {
    let mut light: f64 = 0.;
    for (base, speed, phase, period) in [(h / 6, 1.1, 38., 71.), (h / 3, 1.7, 58., 87.)] {
        let d = (x - phase - speed * time + period / 2.).rem_euclid(period) - period / 2.;
        let span =
            |left: f64, right: f64| (d - left + 1.).clamp(0., 1.) * (right - d + 1.).clamp(0., 1.);
        let coverage = if y == base {
            0.26 * span(-9., 5.) + 0.18 * span(8., 11.)
        } else if y + 1 == base {
            0.19 * span(-3., 3.) + 0.12 * span(-6., -5.)
        } else if y == base + 1 {
            0.36 * span(-4., 9.)
        } else {
            0.
        };
        light = light.max(coverage)
    }
    light
}
pub(crate) fn alpine(buf: &mut Buffer, area: Rect, tick: usize, app: &crate::app::App) {
    let light = app.theme().fg == crate::theme::Theme::TRUE_LIGHT.fg;
    let elapsed_ms = if app.theme().motion && app.display.prefs.sky == 0 {
        tick as u64 * 80
    } else {
        0
    };
    let rows = area.height as usize;
    if rows == 0 || area.width < 32 {
        return;
    }

    let time = elapsed_ms as f64 / 1000.;
    let w = area.width as usize;
    let h = rows * 2;
    let sh = h as f64;
    let sun = (w as f64 * 0.727) as usize;
    let mut px = vec![0; w * h];
    for x in 0..w {
        let u = x as f64 / w as f64;
        let dx = x as f64 - sun as f64;
        let n = hash(x, 0) as f64 / 1009.;
        let far = horizon(
            u,
            &[
                0.39, 0.55, 0.47, 0.58, 0.41, 0.54, 0.32, 0.48, 0.28, 0.46, 0.39, 0.53, 0.58, 0.49,
                0.30, 0.45, 0.26, 0.44,
            ],
        ) + 0.057 * n;
        let mid = horizon(
            u,
            &[
                0.59, 0.39, 0.58, 0.5, 0.67, 0.6, 0.42, 0.57, 0.49, 0.59, 0.67, 0.63, 0.55, 0.46,
                0.26,
            ],
        ) + 0.044 * n;
        let near = horizon(
            u,
            &[
                0.42, 0.62, 0.63, 0.52, 0.68, 0.78, 0.70, 0.64, 0.78, 0.89, 0.73, 0.71, 0.48,
            ],
        ) + 0.038 * n;
        for y in 0..h {
            let z = y as f64 / sh;
            let glow = (1. - (dx.abs() / (w as f64 * 0.46))).max(0.);
            let mut col = mix(0x17183e, 0x975494, z * 1.45);
            col = mix(col, 0xff896c, glow.powf(1.5) * (0.20 + z * 1.8));
            if z < far && h >= 10 {
                col = mix(col, 0xffb29b, clouds(x as f64, y, h, time));
            }
            if z < 0.41 && hash(x, y).is_multiple_of(37) && !(x > 4 && x < 27 && y < 12) {
                col = mix(
                    col,
                    0xfff6dd,
                    0.45 + 0.32 * ((time * (0.83 + n)) + x as f64).sin(),
                )
            }
            if (dx * dx + (y as f64 - sh * 0.41).powi(2)).sqrt() < sh * 0.25 {
                col = mix(0xfff5c5, 0xff9c58, z * 1.45)
            }
            if z >= far {
                col = if z - far < 0.068 && hash(x, 5) % 5 != 1 {
                    mix(0x8b659c, 0xffac90, glow)
                } else {
                    mix(0x48397e, 0xac547f, glow * 0.85)
                }
            }
            if z >= mid {
                col = mix(0x2b2863, 0x633f84, glow)
            }
            if z >= 0.70 {
                // Longer waves slide under short ripples, bending the reflection
                // without replacing the water texture all at once.
                let phase = y as f64 * 2.37;
                let wave = (dx * 0.65 + phase - time * 1.6).sin();
                let ripple = (dx * 1.17 - phase + time * 2.1).sin();
                let glint = 0.52 + 0.32 * wave + 0.16 * ripple;
                let drift = 1.4 * (time * 0.89 + phase).sin();
                let width = sh * 0.17 + (z - 0.7) * 12.;
                let edge = (width + 1. - (dx - drift).abs()).clamp(0., 1.);
                let reflection = mix(0xff8b7c, 0xffe7a1, glint);
                col = mix(0x312957, 0xaa638e, glow * glint * 0.68);
                col = mix(col, reflection, edge * (glint * 1.8 - 0.25).clamp(0.06, 1.));
            }
            if z >= near && !(0.63..=0.83).contains(&u) {
                col = 0x212048
            }
            if z > horizon(u, &[0.69, 0.72, 0.89, 1.02, 0.96, 1.14, 1.25, 0.93, 0.69]) + n * 0.05 {
                col = BG
            }
            px[y * w + x] = col;
        }
    }
    for x in 1..w - 1 {
        let edge = (x.min(w - 1 - x)) as f64 / w as f64;
        if edge > 0.31 || !hash(x, 42).is_multiple_of(3) {
            continue;
        }
        let size = ((1. - edge * 3.) * sh * (0.2 + hash(x, 32) as f64 / 1900.)) as usize;
        for i in 0..size {
            let branch = if i < 3 { 0 } else { (i % 4 + i / 2) / 3 };
            for a in x.saturating_sub(branch)..=(x + branch).min(w - 1) {
                px[(h - size + i) * w + a] = BG
            }
        }
    }
    // A custom HN ligature, cut into the left side of the sky.
    if rows >= 7 {
        let g = [
            "##   ##  ##    ##",
            "##   ##  ###   ##",
            "##   ##  ####  ##",
            "#######  ## ## ##",
            "##   ##  ##  ####",
            "##   ##  ##   ###",
            "##   ##  ##    ##",
        ];
        for (y, line) in g.iter().enumerate() {
            for (x, b) in line.bytes().enumerate() {
                if b == b'#' {
                    px[(y + 3) * w + x + 7] = 0xffefd8;
                }
            }
        }
    }
    for x in 0..w {
        for y in 0..rows {
            let tone = |c| {
                if !light {
                    c
                } else if c == BG {
                    0xf7f5ef
                } else if c == 0xffefd8 {
                    0x453451
                } else {
                    mix(c, 0xffeddd, 0.51)
                }
            };
            buf[(area.x + x as u16, area.y + y as u16)]
                .set_symbol("▀")
                .set_fg(rgb(tone(px[2 * y * w + x])))
                .set_bg(rgb(tone(px[(2 * y + 1) * w + x])));
        }
    }
}
