//! A scan split into layers, so it stores smaller and its text stays sharp (Scan & OCR ▸ Enhance ▸
//! Scanned document ▸ Compress): the letters become a black and white mask at the scan's full
//! resolution, coded as JBIG2 or CCITT Group 4 (whichever is smaller), painted in the letters' own
//! colour, over the rest of the page (paper, pictures, stamps) as a JPEG at a third of the size each
//! way, with the letters' pixels filled in from the paper around them.
//!
//! What counts as a letter: a group of dark, touching pixels no taller than a twentieth and no wider
//! than a quarter of the scan, darker than the paper around it. A picture's dark parts are larger
//! groups, so they stay in the picture layer. A scan whose letters are in several colours (red
//! stamps among black text, say) is refused: one ink colour would print them all alike.

use crate::Samples;
use crate::images::jpeg;

/// The scan's layers, ready to be stored.
pub struct Layers {
    /// The picture layer: `width` × `height` samples of `components`, as a JPEG.
    pub background: Vec<u8>,
    pub background_size: (u32, u32),
    pub components: usize,
    /// The letters, at the scan's size, one bit a pixel (0 paints, as an image mask), coded.
    pub mask: Vec<u8>,
    /// How [`Layers::mask`] is coded.
    pub mask_jbig2: bool,
    /// The letters' colour, 0 to 1 a component (grey, or red, green and blue).
    pub ink: Vec<f64>,
    /// How many pixels are letters.
    pub letter_pixels: usize,
}

/// The JPEG quality of the picture layer: the letters are not in it, so it can be low.
const QUALITY: u8 = 60;
/// How much smaller the picture layer is, each way.
const SHRINK: usize = 3;
/// How far a letter pixel's colour may be from the ink's, as a share of full scale, and still be that ink.
const ONE_INK: f64 = 0.16;

/// Why a scan is not split into layers (completes "not split because").
pub type Why = &'static str;

/// Split `s` (8-bit grey or RGB) into its layers.
pub fn layers(s: &Samples) -> Result<Layers, Why> {
    if s.bilevel {
        return Err("it is black and white already");
    }
    let (w, h, n) = (s.width as usize, s.height as usize, s.components);
    if w < 64 || h < 64 {
        return Err("it is too small to gain from it");
    }
    let grey: Vec<u8> = if n == 1 {
        s.data.clone()
    } else {
        s.data.as_chunks::<3>().0.iter().map(|p| ((u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000) as u8).collect()
    };
    let paper = paper_levels(&grey, w, h);
    // Dark against the paper around it: below 60 % of the paper and below mid-grey.
    let dark: Vec<bool> = grey.iter().zip(&paper).map(|(&g, &p)| u32::from(g) * 10 < u32::from(p) * 6 && g < 140).collect();
    let letters = small_groups(&dark, w, h);
    let letter_pixels = letters.iter().filter(|&&l| l).count();
    if letter_pixels == 0 {
        return Err("no text was found on it");
    }
    // The letters' colour, and whether one colour does for them all.
    let mut sum = vec![0f64; n];
    for (i, _) in letters.iter().enumerate().filter(|(_, l)| **l) {
        for (c, total) in sum.iter_mut().enumerate() {
            *total += f64::from(s.data[i * n + c]);
        }
    }
    let ink: Vec<f64> = sum.iter().map(|t| t / letter_pixels as f64 / 255.0).collect();
    if n == 3 {
        let mut other = 0usize;
        for (i, _) in letters.iter().enumerate().filter(|(_, l)| **l) {
            let p = &s.data[i * 3..i * 3 + 3];
            // Hue apart from lightness: the difference of each component from the pixel's own mean,
            // against the ink's.
            let mean = (f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])) / 3.0 / 255.0;
            let ink_mean = (ink[0] + ink[1] + ink[2]) / 3.0;
            let d = (0..3).map(|c| ((f64::from(p[c]) / 255.0 - mean) - (ink[c] - ink_mean)).powi(2)).sum::<f64>().sqrt();
            other += usize::from(d > ONE_INK);
        }
        // More than one letter pixel in fifty of another colour.
        if other * 50 > letter_pixels {
            return Err("its text is in several colours");
        }
    }
    // The picture layer: each block the mean of its pixels that are not letters (or near one); a
    // block of letters only takes its neighbours'.
    let near = grow(&letters, w, h);
    let (bw, bh) = (w.div_ceil(SHRINK), h.div_ceil(SHRINK));
    let mut bg = vec![0u8; bw * bh * n];
    let mut known = vec![false; bw * bh];
    for by in 0..bh {
        for bx in 0..bw {
            let mut acc = vec![0u32; n];
            let mut count = 0u32;
            for y in by * SHRINK..((by + 1) * SHRINK).min(h) {
                for x in bx * SHRINK..((bx + 1) * SHRINK).min(w) {
                    let i = y * w + x;
                    if !near[i] {
                        for (total, &v) in acc.iter_mut().zip(&s.data[i * n..i * n + n]) {
                            *total += u32::from(v);
                        }
                        count += 1;
                    }
                }
            }
            if count > 0 {
                let at = (by * bw + bx) * n;
                for (out, total) in bg[at..at + n].iter_mut().zip(&acc) {
                    *out = total.checked_div(count).unwrap_or(255) as u8;
                }
                known[by * bw + bx] = true;
            }
        }
    }
    fill_unknown(&mut bg, &mut known, bw, bh, n);
    let background = jpeg(&bg, n, bw as u32, bh as u32, QUALITY).ok_or("its picture layer could not be coded")?;
    // The mask, 0 where a letter paints.
    let stride = w.div_ceil(8);
    let mut bits = vec![0xFFu8; stride * h];
    for (i, _) in letters.iter().enumerate().filter(|(_, l)| **l) {
        let (x, y) = (i % w, i / w);
        bits[y * stride + x / 8] &= !(0x80 >> (x % 8));
    }
    let g4 = pdfcraft_filters::encode_g4(&bits, s.width, s.height).ok();
    let jbig2 = pdfcraft_filters::encode_jbig2(&bits, s.width, s.height).ok();
    let (mask, mask_jbig2) = match (g4, jbig2) {
        (Some(g), Some(j)) if j.len() < g.len() => (j, true),
        (Some(g), _) => (g, false),
        (None, Some(j)) => (j, true),
        (None, None) => return Err("its text layer could not be coded"),
    };
    Ok(Layers { background, background_size: (bw as u32, bh as u32), components: n, mask, mask_jbig2, ink, letter_pixels })
}

/// The paper's lightness around each pixel: the lightest of each 32-pixel block, smoothed over its
/// neighbours, so shading and a grey sheet are paper too.
fn paper_levels(grey: &[u8], w: usize, h: usize) -> Vec<u8> {
    const B: usize = 32;
    let (bw, bh) = (w.div_ceil(B), h.div_ceil(B));
    let mut block = vec![0u8; bw * bh];
    for y in 0..h {
        for x in 0..w {
            let b = &mut block[(y / B) * bw + x / B];
            *b = (*b).max(grey[y * w + x]);
        }
    }
    // The block's level: the darkest of the lightest around it, so a dark picture block doesn't
    // count its own darkness as paper, nor a block of letters only its ink.
    let mut level = vec![0u8; bw * bh];
    for by in 0..bh {
        for bx in 0..bw {
            let mut best = 0u8;
            for dy in by.saturating_sub(1)..(by + 2).min(bh) {
                for dx in bx.saturating_sub(1)..(bx + 2).min(bw) {
                    best = best.max(block[dy * bw + dx]);
                }
            }
            level[by * bw + bx] = best;
        }
    }
    (0..w * h).map(|i| level[(i / w / B) * bw + (i % w) / B]).collect()
}

/// The dark pixels in groups (touching, 8 ways) small enough to be letters.
fn small_groups(dark: &[bool], w: usize, h: usize) -> Vec<bool> {
    let (tall, wide) = ((h / 20).max(8), (w / 4).max(8));
    let mut out = vec![false; dark.len()];
    let mut seen = vec![false; dark.len()];
    let mut stack = Vec::new();
    let mut group = Vec::new();
    for start in 0..dark.len() {
        if !dark[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        group.clear();
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        while let Some(i) = stack.pop() {
            group.push(i);
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    let j = ny * w + nx;
                    if dark[j] && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        // A single pixel is a speck, not a letter.
        if group.len() > 1 && y1 - y0 < tall && x1 - x0 < wide {
            for &i in &group {
                out[i] = true;
            }
        }
    }
    out
}

/// `mask` grown by one pixel, so a letter's soft edge doesn't stay in the picture layer as a halo.
fn grow(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut out = mask.to_vec();
    for (i, _) in mask.iter().enumerate().filter(|(_, m)| **m) {
        let (x, y) = (i % w, i / w);
        for ny in y.saturating_sub(1)..(y + 2).min(h) {
            for nx in x.saturating_sub(1)..(x + 2).min(w) {
                out[ny * w + nx] = true;
            }
        }
    }
    out
}

/// Give each unknown block the mean of its known neighbours, spreading until all are known.
fn fill_unknown(px: &mut [u8], known: &mut [bool], w: usize, h: usize, n: usize) {
    if !known.iter().any(|k| *k) {
        px.fill(255);
        return;
    }
    loop {
        let mut changed = Vec::new();
        for y in 0..h {
            for x in 0..w {
                if known[y * w + x] {
                    continue;
                }
                let mut acc = vec![0u32; n];
                let mut count = 0;
                for ny in y.saturating_sub(1)..(y + 2).min(h) {
                    for nx in x.saturating_sub(1)..(x + 2).min(w) {
                        if known[ny * w + nx] {
                            for c in 0..n {
                                acc[c] += u32::from(px[(ny * w + nx) * n + c]);
                            }
                            count += 1;
                        }
                    }
                }
                if count > 0 {
                    changed.push((y * w + x, acc.iter().map(|a| (a / count) as u8).collect::<Vec<u8>>()));
                }
            }
        }
        if changed.is_empty() {
            return;
        }
        for (i, v) in changed {
            px[i * n..i * n + n].copy_from_slice(&v);
            known[i] = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grey page: shaded paper, eight lines of letters and a dark photo block.
    fn page(colour: bool) -> Samples {
        let (w, h) = (600usize, 800usize);
        let n = if colour { 3 } else { 1 };
        let mut data = vec![0u8; w * h * n];
        for y in 0..h {
            for x in 0..w {
                let paper = 235 - (x * 20 / w) as u8;
                let letter = (60..540).contains(&x) && (y % 40) < 12 && (80..400).contains(&y) && x % 11 < 7;
                let photo = (100..400).contains(&x) && (500..700).contains(&y);
                let v = if letter {
                    25
                } else if photo {
                    (40 + (x + y) % 60) as u8
                } else {
                    paper
                };
                for c in 0..n {
                    // A red heading in colour: its own line.
                    let red = colour && letter && y < 120 && c == 0;
                    data[(y * w + x) * n + c] = if red { 200 } else { v };
                }
            }
        }
        Samples { width: w as u32, height: h as u32, components: n, data, jpeg: false, bilevel: false, inverted: false, mono: None }
    }

    #[test]
    fn letters_go_to_the_mask_and_the_photo_stays_a_picture() {
        let p = page(false);
        let l = layers(&p).unwrap();
        // Eight lines × 44 letters × 7 × 12 pixels.
        let expected = 8 * 44 * 7 * 12;
        assert!(l.letter_pixels >= expected * 9 / 10 && l.letter_pixels <= expected * 11 / 10, "{} letter pixels", l.letter_pixels);
        assert!(l.ink[0] < 0.2, "dark ink: {:?}", l.ink);
        assert_eq!(l.background_size, (200, 267));
        let stored = l.background.len() + l.mask.len();
        let flat = crate::images::jpeg(&p.data, 1, 600, 800, 90).unwrap().len();
        assert!(stored * 2 < flat, "layers {stored} bytes, the scan as a JPEG {flat}");
    }

    #[test]
    fn several_ink_colours_and_pages_without_text_are_refused() {
        assert_eq!(layers(&page(true)).err(), Some("its text is in several colours"));
        let blank = Samples { data: vec![230; 600 * 800], ..page(false) };
        assert_eq!(layers(&blank).err(), Some("no text was found on it"));
        let one_bit = Samples { bilevel: true, ..page(false) };
        assert!(layers(&one_bit).is_err());
    }
}
