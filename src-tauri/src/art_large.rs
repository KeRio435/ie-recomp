//! The cartridge's illustrations, large and sharp. They are drawn for a console's screen (256 × 192
//! on DS, 320 × 240 on 3DS): stretched over a whole window they were a blur. Each one the launcher
//! shows in large is redrawn once at four times its size and kept beside the original
//! (`art-<stem>/large/`), on the player's computer only.
//!
//! - **Size**: two doublings by directional cubic interpolation. Each new point is taken along the
//!   edge that crosses it, never across it, so slanted lines stay smooth instead of turning into steps.
//! - **Sharpness**: an unsharp mask held between the darkest and the lightest neighbour, so the
//!   drawings' outlines get crisp with no halo.
//! - **Framing** (`focus`): the pages show a band of the picture. The band is placed where the
//!   faces are: skin with dark and light details together (eyes, brows, mouths), rather high.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// In the files' names: raise it when the drawing or the framing changes, they are made again.
const VERSION: u32 = 2;
const MAX_SIDE: usize = 512;

/// A colour picture, three values from 0 to 1 per point.
#[derive(Clone)]
struct Pic {
    w: usize,
    h: usize,
    px: Vec<[f32; 3]>,
}

fn luma(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

/// The cubic value halfway between `b` and `c`, never past the darkest or lightest of the four
/// (a halo would show around the outlines).
fn cubic(a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| {
        let (low, high) = (a[i].min(b[i]).min(c[i]).min(d[i]), a[i].max(b[i]).max(c[i]).max(d[i]));
        ((9.0 * (b[i] + c[i]) - a[i] - d[i]) / 16.0).clamp(low, high)
    })
}

/// The value along the direction that changes the least (`g1`, `g2`: how much each changes).
fn along(g1: f32, g2: f32, c1: [f32; 3], c2: [f32; 3]) -> [f32; 3] {
    const CLEAR: f32 = 1.35;
    let (a, b) = (0.02 + g1, 0.02 + g2);
    let t = if a > b * CLEAR {
        0.0
    } else if b > a * CLEAR {
        1.0
    } else {
        let (a4, b4) = (a.powi(4), b.powi(4));
        b4 / (a4 + b4)
    };
    std::array::from_fn(|i| c1[i] * t + c2[i] * (1.0 - t))
}

impl Pic {
    fn at(&self, x: isize, y: isize) -> [f32; 3] {
        self.px[y.clamp(0, self.h as isize - 1) as usize * self.w + x.clamp(0, self.w as isize - 1) as usize]
    }

    fn doubled(&self) -> Pic {
        let (w, h) = (self.w * 2, self.h * 2);
        let light: Vec<f32> = self.px.iter().map(|&c| luma(c)).collect();
        let l = |x: isize, y: isize| light[y.clamp(0, self.h as isize - 1) as usize * self.w + x.clamp(0, self.w as isize - 1) as usize];
        let mut out = Pic { w, h, px: vec![[0.0; 3]; w * h] };
        // The points in the middle of four: along one diagonal or the other.
        for y in 0..self.h as isize {
            for x in 0..self.w as isize {
                let (mut down, mut up) = (0.0, 0.0);
                for j in y - 1..=y + 1 {
                    for i in x - 1..=x + 1 {
                        down += (l(i, j) - l(i + 1, j + 1)).abs();
                        up += (l(i + 1, j) - l(i, j + 1)).abs();
                    }
                }
                let c1 = cubic(self.at(x - 1, y - 1), self.at(x, y), self.at(x + 1, y + 1), self.at(x + 2, y + 2));
                let c2 = cubic(self.at(x + 2, y - 1), self.at(x + 1, y), self.at(x, y + 1), self.at(x - 1, y + 2));
                let at = y as usize * 2 * w + x as usize * 2;
                out.px[at] = self.at(x, y);
                out.px[at + w + 1] = along(down, up, c1, c2);
            }
        }
        // The others, between two points across or two points down (all known by now).
        let half = out.clone();
        let light: Vec<f32> = half.px.iter().map(|&c| luma(c)).collect();
        // Past an edge, the nearest known point of the same kind (even or odd in both directions).
        let fold = |v: isize, max: usize| {
            let m = max as isize;
            if v < 0 { v.rem_euclid(2) } else if v >= m { m - 2 + v.rem_euclid(2) } else { v }
        };
        let known = |x: isize, y: isize| half.px[fold(y, h) as usize * w + fold(x, w) as usize];
        let l = |x: isize, y: isize| light[fold(y, h) as usize * w + fold(x, w) as usize];
        for y in 0..h as isize {
            for x in ((y + 1) % 2..w as isize).step_by(2) {
                let (mut across, mut down) = (0.0, 0.0);
                for (i, j, k) in [(0, 0, 1.0), (1, 1, 1.0), (1, -1, 1.0), (-1, 1, 1.0), (-1, -1, 1.0), (0, 2, 0.5), (0, -2, 0.5), (2, 0, 0.5), (-2, 0, 0.5)] {
                    across += k * (l(x + i + 1, y + j) - l(x + i - 1, y + j)).abs();
                    down += k * (l(x + i, y + j + 1) - l(x + i, y + j - 1)).abs();
                }
                let c1 = cubic(known(x - 3, y), known(x - 1, y), known(x + 1, y), known(x + 3, y));
                let c2 = cubic(known(x, y - 3), known(x, y - 1), known(x, y + 1), known(x, y + 3));
                out.px[y as usize * w + x as usize] = along(across, down, c1, c2);
            }
        }
        for c in &mut out.px {
            *c = c.map(|v| v.clamp(0.0, 1.0));
        }
        out
    }

    /// Every point replaced by `f` of its neighbours up to `k` away, across then down.
    fn swept(&self, k: isize, f: impl Fn([f32; 3], [f32; 3]) -> [f32; 3]) -> Pic {
        let pass = |p: &Pic, dx: isize, dy: isize| {
            let mut px = Vec::with_capacity(p.px.len());
            for y in 0..p.h as isize {
                for x in 0..p.w as isize {
                    px.push((1 - k..=k).fold(p.at(x - k * dx, y - k * dy), |acc, i| f(acc, p.at(x + i * dx, y + i * dy))));
                }
            }
            Pic { w: p.w, h: p.h, px }
        };
        pass(&pass(self, 1, 0), 0, 1)
    }

    fn blurred(&self, k: isize) -> Pic {
        let n = ((2 * k + 1) * (2 * k + 1)) as f32;
        let mut p = self.swept(k, |a, b| std::array::from_fn(|i| a[i] + b[i]));
        p.px.iter_mut().for_each(|c| *c = c.map(|v| v / n));
        p
    }

    fn sharpened(&self, k: isize, amount: f32) -> Pic {
        let soft = self.blurred(k).blurred(k);
        let low = self.swept(k, |a, b| std::array::from_fn(|i| a[i].min(b[i])));
        let high = self.swept(k, |a, b| std::array::from_fn(|i| a[i].max(b[i])));
        let px = (0..self.px.len())
            .map(|n| std::array::from_fn(|i| (self.px[n][i] + amount * (self.px[n][i] - soft.px[n][i])).clamp(low.px[n][i], high.px[n][i])))
            .collect();
        Pic { w: self.w, h: self.h, px }
    }

    fn large(&self) -> Pic {
        self.doubled().sharpened(1, 0.9).doubled().sharpened(2, 1.1).sharpened(1, 0.5)
    }

    /// Where to place a band as wide as the picture and `band` of its height, as a CSS
    /// `background-position` (0: the top, 1: the bottom). `seen` says how visible each part of the
    /// band is, from its top to its bottom; `right`: what counts is on the right (text covers the left).
    fn focus(&self, band: f32, seen: &[f32], right: bool) -> f32 {
        let (w, h) = (self.w as isize, self.h as isize);
        let count = |x: isize, y: isize, k: isize, is: &dyn Fn([f32; 3]) -> bool| {
            let mut n = 0;
            for j in y - k..=y + k {
                for i in x - k..=x + k {
                    n += is(self.at(i, j)) as u32;
                }
            }
            n as f32 / ((2 * k + 1) * (2 * k + 1)) as f32
        };
        let skin = |c: [f32; 3]| {
            let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
            let d = max - min;
            d > 0.0 && max > 0.42 && c[0] >= c[1] && c[1] >= c[2] * 0.98 && (0.1..0.68).contains(&(d / max)) && (0.05..0.8).contains(&((c[1] - c[2]) / d))
        };
        let rows: Vec<f32> = (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| {
                        let details = count(x, y, 2, &|c| luma(c) < 0.3).min(0.5) * count(x, y, 2, &|c| luma(c) > 0.6);
                        if details == 0.0 {
                            return 0.0;
                        }
                        let s = count(x, y, 6, &skin);
                        let place = if right { (0.1 + 1.5 * (x as f32 / w as f32 - 0.2).max(0.0)).min(1.0) } else { 1.0 };
                        s * s * details * place
                    })
                    .sum()
            })
            .collect();
        let size = ((h as f32 * band).round() as usize).clamp(1, h as usize);
        let free = h as usize - size;
        if free == 0 {
            return 0.5;
        }
        // A picture with no face (a ball, a landscape) is shown from rather high too.
        let nothing = 0.0024 * w as f32;
        let score: Vec<f32> = (0..=free)
            .map(|top| {
                let inside: f32 = (0..size).map(|i| rows[top + i] * seen[i * seen.len() / size]).sum();
                (inside + nothing) * (1.0 - 0.6 * top as f32 / free as f32)
            })
            .collect();
        let best = score.iter().copied().fold(0.0, f32::max) * 0.97;
        let first = score.iter().position(|&s| s >= best).unwrap_or(0);
        let last = score.iter().rposition(|&s| s >= best).unwrap_or(first).min(first + size / 4);
        (first + last) as f32 / 2.0 / free as f32
    }
}

/// A large illustration and how to frame it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Large {
    #[serde(default)]
    pub path: PathBuf,
    /// Its place in the picture of a save's details (a band of 3 to 1), from 0 (top) to 1.
    pub focus: f32,
    /// Its place in the band behind the title and the tabs of the pages (5 to 1).
    pub banner: f32,
}

fn read(path: &Path) -> Option<Pic> {
    let mut d = png::Decoder::new(std::fs::File::open(path).ok()?);
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let n = info.color_type.samples();
    if w < 8 || h < 8 || w > MAX_SIDE || h > MAX_SIDE || n < 3 {
        return None;
    }
    Some(Pic { w, h, px: buf.chunks_exact(n).take(w * h).map(|c| std::array::from_fn(|i| c[i] as f32 / 255.0)).collect() })
}

/// The large version of `dir/<id>.png`, made the first time and when the original is newer.
/// `game` (`ie1`, `ie2`…) has a few framings chosen by eye, where the faces are not found.
pub fn get(dir: &Path, id: &str, game: &str) -> Option<Large> {
    if !(id.len() == 3 && id.starts_with('a') && id[1..].bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let from = dir.join(format!("{id}.png"));
    let folder = dir.join("large");
    let (path, note) = (folder.join(format!("{id}-{VERSION}.png")), folder.join(format!("{id}-{VERSION}.json")));
    let when = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if when(&path).is_some_and(|made| when(&from).is_none_or(|drawn| drawn <= made)) {
        if let Some(l) = std::fs::read_to_string(&note).ok().and_then(|t| serde_json::from_str::<Large>(&t).ok()) {
            return Some(Large { path, ..l });
        }
    }
    let small = read(&from)?;
    let (focus, banner) = match (game, id) {
        ("ie1", "a05") => (0.03, 0.14),
        ("ie1", "a12") => (0.18, 0.2),
        _ => (small.focus(0.43, &[0.5, 1.0, 1.0, 1.0, 0.8, 0.5, 0.2, 0.1], false), small.focus(0.27, &[0.0, 0.3, 1.0, 1.0, 1.0, 1.0, 0.7, 0.3], true)),
    };
    let big = small.large();
    let bytes: Vec<u8> = big.px.iter().flat_map(|c| c.map(|v| (v * 255.0 + 0.5) as u8)).collect();
    let file = crate::art::png(big.w, big.h, &bytes, 3, 1).ok()?;
    std::fs::create_dir_all(&folder).ok()?;
    // Those of an older launcher (`VERSION`) are of no use any more.
    for old in std::fs::read_dir(&folder).ok()?.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{id}-"))) {
        let _ = std::fs::remove_file(old.path());
    }
    // Whole or not there: another call may be reading it.
    let tmp = folder.join(format!("{id}.tmp"));
    std::fs::write(&tmp, file).ok()?;
    std::fs::rename(&tmp, &path).ok()?;
    let large = Large { path, focus, banner };
    std::fs::write(&note, serde_json::json!({ "focus": focus, "banner": banner }).to_string()).ok()?;
    Some(large)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dark line at 45° on a light ground, and a « face » (skin with eyes) at a height.
    fn picture(face_at: usize) -> Pic {
        let (w, h) = (64, 48);
        let mut p = Pic { w, h, px: vec![[0.2, 0.5, 0.9]; w * h] };
        for y in face_at..face_at + 14 {
            for x in 38..54 {
                p.px[y * w + x] = [0.95, 0.75, 0.55];
            }
        }
        for x in [42, 43, 48, 49] {
            p.px[(face_at + 5) * w + x] = [0.05, 0.05, 0.05];
            p.px[(face_at + 6) * w + x] = [1.0, 1.0, 1.0];
        }
        p
    }

    #[test]
    fn four_times_larger_without_halo_and_smooth_on_slants() {
        let (w, h) = (24, 24);
        let px = (0..w * h).map(|n| if n % w > n / w { [0.9; 3] } else { [0.1; 3] }).collect();
        let big = Pic { w, h, px }.large();
        assert_eq!((big.w, big.h, big.px.len()), (96, 96, 96 * 96));
        assert!(big.px.iter().all(|c| c.iter().all(|&v| (0.099..=0.901).contains(&v))), "nothing darker or lighter than the drawing");
        // Along the slant, the edge moves one point a row: no steps of four.
        let edge = |y: usize| (0..96).find(|&x| big.px[y * 96 + x][0] > 0.5).unwrap() as isize;
        for y in 20..70 {
            assert!((0..=2).contains(&(edge(y + 1) - edge(y))), "row {y}");
        }
    }

    #[test]
    fn the_band_follows_the_face() {
        let seen = [1.0];
        let (high, low) = (picture(2).focus(0.43, &seen, false), picture(32).focus(0.43, &seen, false));
        assert!(high < 0.2, "{high}");
        assert!(low > 0.6, "{low}");
        let none = Pic { w: 64, h: 48, px: vec![[0.2, 0.5, 0.9]; 64 * 48] };
        assert!(none.focus(0.43, &seen, false) < 0.3, "no face: rather high");
    }

    #[test]
    fn made_once_and_again_when_the_original_changes() {
        let d = std::env::temp_dir().join(format!("ie-art-large-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = picture(2);
        let bytes: Vec<u8> = p.px.iter().flat_map(|c| c.map(|v| (v * 255.0) as u8)).collect();
        std::fs::write(d.join("a05.png"), crate::art::png(p.w, p.h, &bytes, 3, 1).unwrap()).unwrap();
        let first = get(&d, "a05", "ie2").unwrap();
        assert_eq!(first.path, d.join("large").join(format!("a05-{VERSION}.png")));
        let made = std::fs::metadata(&first.path).unwrap().modified().unwrap();
        assert_eq!(get(&d, "a05", "ie2").unwrap(), first);
        assert_eq!(std::fs::metadata(&first.path).unwrap().modified().unwrap(), made, "read back, not drawn again");
        assert!(get(&d, "a06", "ie2").is_none() && get(&d, "../a05", "ie2").is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
