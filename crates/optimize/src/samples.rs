//! An image's samples read out and written back at the same size, for tools that change the
//! pixels of an image in place (Scan & OCR ▸ Enhance ▸ Scanned document). The image dictionary
//! stays as it was apart from the encoding: its size, colour space, masks, `/Interpolate`,
//! `/Intent`, `/Metadata` and every other entry are kept.

use pdfcraft_cos::{Document, ImageBudget, Object, Stream};

use crate::images::{MAX_PIXELS, allowance, components, fax_code_allowance, is_dct, is_identity_decode, jpeg, pixels, with_direct_size, ycc_encoded};

/// An image's samples, one byte each, row-major.
#[derive(Clone, Debug, PartialEq)]
pub struct Samples {
    pub width: u32,
    pub height: u32,
    /// 1 (grey) or 3 (RGB).
    pub components: usize,
    /// The samples. A bi-level image's are 0 (black) or 255 (white) as drawn, whatever its
    /// decode array.
    pub data: Vec<u8>,
    /// Stored as a JPEG (written back as one); otherwise written back losslessly (Flate).
    pub jpeg: bool,
    /// One bit per pixel (written back as one).
    pub bilevel: bool,
    /// A bi-level image whose 1 bits are black (decode array `[1 0]`): written back the same way,
    /// so its decode array stays true.
    pub inverted: bool,
    /// A bi-level image stored as CCITT fax or JBIG2: written back in the same kind of coding
    /// (Group 4 for any fax), so a cleaned scan doesn't grow to Flate's size.
    pub mono: Option<MonoCoding>,
}

/// How a black and white image is coded ([`Samples::mono`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonoCoding {
    Fax,
    Jbig2,
}

/// Why an image's samples were not read. Each says what the image is, so a report can name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NotDecoded {
    #[error("it is a stencil mask, not a picture")]
    StencilMask,
    #[error("its colour space is not grey or RGB (CMYK, indexed and special colours are not supported yet)")]
    ColourSpace,
    #[error("it has {0} bits per sample (8, and 1 for black and white, are supported)")]
    BitDepth(i64),
    #[error("its decode array remaps the samples")]
    Decode,
    #[error("it is compressed in a format Brother Pdfly cannot read back yet (JPEG 2000, or JBIG2 or CCITT fax in colour)")]
    Filter,
    #[error("its JPEG colour transform is ambiguous, so readers may disagree about its colours")]
    Ambiguous,
    #[error("it is larger than 80 million pixels")]
    TooLarge,
    #[error("its data could not be decoded, or is shorter than its size says")]
    Corrupt,
}

/// Read the samples of image stream `s` (a dictionary with `/Subtype /Image`), decoding it within
/// `budget` (an operation over many images shares one).
pub fn decode_samples(doc: &Document, s: &Stream, budget: &mut ImageBudget) -> Result<Samples, NotDecoded> {
    let d = &s.dict;
    if matches!(d.get(b"ImageMask").map(|v| doc.resolve(v)).as_deref(), Some(Object::Bool(true))) {
        return Err(NotDecoded::StencilMask);
    }
    // The filter first: a JPEG 2000 image may leave its colour space and bit depth to the data,
    // and the report should name the format, not the missing entries.
    let mono = match s.filters().last() {
        Some((pdfcraft_filters::Filter::CcittFax, _)) => Some(MonoCoding::Fax),
        Some((pdfcraft_filters::Filter::Jbig2, _)) => Some(MonoCoding::Jbig2),
        _ => None,
    };
    let jpeg = if mono.is_some() { false } else { is_dct(s).ok_or(NotDecoded::Filter)? };
    let n = d.get(b"ColorSpace").and_then(|cs| components(doc, cs)).ok_or(NotDecoded::ColourSpace)?;
    let bpc = d.get(b"BitsPerComponent").map(|v| doc.resolve(v)).and_then(|v| v.as_int()).unwrap_or(0);
    let bilevel = match bpc {
        // Fax and JBIG2 code black and white only.
        _ if mono.is_some() && !(bpc == 1 && n == 1) => return Err(NotDecoded::Filter),
        8 => false,
        1 if n == 1 => true,
        other => return Err(NotDecoded::BitDepth(other)),
    };
    let width = d.get(b"Width").map(|v| doc.resolve(v)).and_then(|v| v.as_int()).and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
    let height = d.get(b"Height").map(|v| doc.resolve(v)).and_then(|v| v.as_int()).and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
    if width == 0 || height == 0 {
        return Err(NotDecoded::Corrupt);
    }
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(NotDecoded::TooLarge);
    }
    if bilevel {
        if jpeg {
            // A JPEG has 8 bits per sample: the dictionary contradicts the data.
            return Err(NotDecoded::Corrupt);
        }
        let inverted = match d.get(b"Decode") {
            None => false,
            Some(a) if is_identity_decode(doc, a, 1) => false,
            Some(a) if is_inverted_decode(doc, a) => true,
            Some(_) => return Err(NotDecoded::Decode),
        };
        let data = unpack_bits(doc, s, width, height, inverted, mono, budget).ok_or(NotDecoded::Corrupt)?;
        return Ok(Samples { width, height, components: 1, data, jpeg: false, bilevel: true, inverted, mono });
    }
    if d.get(b"Decode").is_some_and(|a| !is_identity_decode(doc, a, n)) {
        return Err(NotDecoded::Decode);
    }
    if jpeg && n == 3 && ycc_encoded(doc, s).is_none() {
        return Err(NotDecoded::Ambiguous);
    }
    let data = pixels(doc, s, n, budget).ok_or(NotDecoded::Corrupt)?;
    Ok(Samples { width, height, components: n, data, jpeg, bilevel: false, inverted: false, mono: None })
}

/// Whether the stencil mask `s` (`/ImageMask true`) paints every one of its pixels, as a mask used to
/// fill a box does. `false` when it can't be read.
pub fn stencil_paints_all(doc: &Document, s: &Stream, budget: &mut ImageBudget) -> bool {
    let size = |key: &[u8]| s.dict.get(key).map(|v| doc.resolve(v)).and_then(|v| v.as_int()).and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
    let (width, height) = (size(b"Width"), size(b"Height"));
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return false;
    }
    // A 0 bit paints, unless the decode array turns them around.
    let inverted = match s.dict.get(b"Decode") {
        None => false,
        Some(a) if is_identity_decode(doc, a, 1) => false,
        Some(a) if is_inverted_decode(doc, a) => true,
        Some(_) => return false,
    };
    let Some(bits) = raw_samples(doc, s, 1, budget) else { return false };
    let (mut all, paints) = (true, u8::from(inverted));
    each_sample(&bits, 1, 1, usize::try_from(width).unwrap_or(0), |_, v| all &= v == paints);
    all
}

/// The darkest and the lightest colour the picture `s` can hold, as red, green and blue from 0 to 1: the
/// two corners of the box around all its colours, so every pixel is between them. It reads fax, JBIG2,
/// CMYK and indexed pictures, any bit depth, JPEG and JPEG 2000; `None` for other colour spaces.
pub fn colour_range(doc: &Document, s: &Stream, budget: &mut ImageBudget) -> Option<[[f64; 3]; 2]> {
    let d = &s.dict;
    let inks = d.get(b"ColorSpace").is_some_and(|space| paint_components(doc, &doc.resolve(space)) == Some(4));
    if is_dct(s) == Some(true) && !inks {
        let px = decode_samples(doc, s, budget).ok()?;
        let (lo, hi) = component_range(&px.data, px.components, 8, usize::try_from(px.width).ok()?)?;
        return Some([rgb(&lo)?, rgb(&hi)?]);
    }
    if s.filters().iter().any(|(f, _)| *f == pdfcraft_filters::Filter::Jpx) {
        return jpx_range(doc, s, budget);
    }
    let space = doc.resolve(d.get(b"ColorSpace")?);
    let indexed = space.as_array().filter(|a| a.first().and_then(Object::as_name).is_some_and(|n| matches!(n, b"Indexed" | b"I")));
    let n = if indexed.is_some() { 1 } else { paint_components(doc, &space)? };
    let bits = usize::try_from(doc.resolve(d.get(b"BitsPerComponent")?).as_int()?).ok().filter(|b| matches!(b, 1 | 2 | 4 | 8))?;
    let width = usize::try_from(doc.resolve(d.get(b"Width")?).as_int()?).ok()?;
    let data = if is_dct(s) == Some(true) { ink_jpeg(doc, s, budget)? } else { raw_samples(doc, s, n.checked_mul(bits)?, budget)? };
    let top = f64::from((1u32 << bits) - 1);
    // Each component runs from 0 to 1, or the other way round.
    let turned = match d.get(b"Decode").map(|v| doc.resolve(v)) {
        None => vec![false; n],
        Some(v) => {
            let ends = v.as_array()?.iter().map(|e| doc.resolve(e).as_f64()).collect::<Option<Vec<f64>>>()?;
            let one = if indexed.is_some() { top } else { 1.0 };
            let turned = |p: &[f64; 2]| if *p == [0.0, one] { Some(false) } else { (*p == [one, 0.0]).then_some(true) };
            ends.as_chunks::<2>().0.iter().map(turned).collect::<Option<Vec<bool>>>().filter(|t| t.len() == n)?
        }
    };
    if let Some(space) = indexed {
        return palette_range(doc, space, &data, bits, width, turned.first().copied().unwrap_or(false));
    }
    let (lo, hi) = component_range(&data, n, bits, width)?;
    let ends = lo.iter().zip(&hi).zip(turned).map(|((lo, hi), turned)| if turned { (1.0 - hi, 1.0 - lo) } else { (*lo, *hi) });
    let (lo, hi): (Vec<f64>, Vec<f64>) = ends.unzip();
    let (one, other) = (rgb(&lo)?, rgb(&hi)?);
    // More ink is darker.
    Some(if n == 4 { [other, one] } else { [one, other] })
}

/// The components of the colour space `space` when its values are grey, RGB or CMYK.
fn paint_components(doc: &Document, space: &Object) -> Option<usize> {
    let ink = |n: &[u8]| matches!(n, b"DeviceCMYK" | b"CMYK");
    match space {
        Object::Name(n) if ink(n) => Some(4),
        Object::Array(a) => match a.first()?.as_name()? {
            n if ink(n) => Some(4),
            b"ICCBased" => match &*doc.resolve(a.get(1)?) {
                Object::Stream(icc) => icc.dict.int(b"N").and_then(|n| usize::try_from(n).ok()).filter(|n| matches!(n, 1 | 3 | 4)),
                _ => None,
            },
            _ => components(doc, space),
        },
        _ => components(doc, space),
    }
}

/// The samples of a CMYK JPEG as its file stores them, before `/Decode`.
fn ink_jpeg(doc: &Document, s: &Stream, budget: &mut ImageBudget) -> Option<Vec<u8>> {
    let size = |key: &[u8]| u32::try_from(doc.resolve(s.dict.get(key)?).as_int()?).ok().filter(|v| *v > 0);
    let (w, h) = (size(b"Width")?, size(b"Height")?);
    let pixels = u64::from(w) * u64::from(h);
    if pixels > MAX_PIXELS || !budget.pay_jpeg(pixels * 4, &s.raw) {
        return None;
    }
    let mut limits = craft_jpeg::Limits::default();
    limits.max_pixels = MAX_PIXELS;
    let decoded = craft_jpeg::decode(&s.raw, &limits, craft_jpeg::adobe_transform(&s.raw)).ok()?;
    let craft_jpeg::Samples::U8(mut inks) = decoded.samples else { return None };
    if (decoded.width, decoded.height, decoded.components) != (w, h, 4) || decoded.damaged {
        return None;
    }
    // The decoder takes them as Adobe stores them, turned around, and gives the ink; what the file has
    // is what `/Decode` applies to.
    inks.iter_mut().for_each(|v| *v = 255 - *v);
    Some(inks)
}

/// How many pixels' work one JPEG 2000 pixel takes: its wavelets and arithmetic coding.
const JPX_WORK: u64 = 64;

/// [`colour_range`] of a JPEG 2000 picture, whose data gives its size and mostly its colours.
fn jpx_range(doc: &Document, s: &Stream, budget: &mut ImageBudget) -> Option<[[f64; 3]; 2]> {
    if s.filters().len() != 1 {
        return None;
    }
    let image = hayro_jpeg2000::Image::new(&s.raw, &hayro_jpeg2000::DecodeSettings::default()).ok()?;
    let n = usize::from(image.color_space().num_channels());
    let named = s.dict.get(b"ColorSpace").map(|space| paint_components(doc, &doc.resolve(space)));
    let pixels = u64::from(image.width()) * u64::from(image.height());
    if image.has_alpha() || named.is_some_and(|named| named != Some(n)) || pixels > MAX_PIXELS || !budget.pay_pixels(pixels.saturating_mul(JPX_WORK))
    {
        return None;
    }
    let (lo, hi) = component_range(&image.decode().ok()?, n, 8, usize::try_from(image.width()).ok()?)?;
    let (one, other) = (rgb(&lo)?, rgb(&hi)?);
    Some(if n == 4 { [other, one] } else { [one, other] })
}

/// Grey, RGB or CMYK values as red, green and blue; CMYK plainly, which tells dark from light.
fn rgb(v: &[f64]) -> Option<[f64; 3]> {
    match v {
        [g] => Some([*g; 3]),
        [r, g, b] => Some([*r, *g, *b]),
        [c, m, y, k] => Some([(1.0 - c) * (1.0 - k), (1.0 - m) * (1.0 - k), (1.0 - y) * (1.0 - k)]),
        _ => None,
    }
}

/// The decoded rows of `s`, whose pixels take `pixel` bits, whatever lossless filter it has.
fn raw_samples(doc: &Document, s: &Stream, pixel: usize, budget: &mut ImageBudget) -> Option<Vec<u8>> {
    let size = |key: &[u8]| u32::try_from(doc.resolve(s.dict.get(key)?).as_int()?).ok().filter(|v| *v > 0);
    let (w, h) = (size(b"Width")?, size(b"Height")?);
    if u64::from(w) * u64::from(h) > MAX_PIXELS || is_jpx(doc, s) {
        return None;
    }
    let (wide, high) = (usize::try_from(w).ok()?, usize::try_from(h).ok()?);
    let need = wide.checked_mul(pixel)?.div_ceil(8).checked_mul(high)?;
    // A fax row's code may be longer than the row itself.
    let most = allowance(need, h)?.max(wide.checked_mul(high)?.checked_add(high.checked_mul(4)?)?.checked_add(4096)?);
    let mut data = budget.decode(doc, s, most).ok()?;
    // Bytes too few for the picture say nothing about the rest of it.
    (data.len() >= need).then(|| {
        data.truncate(need);
        data
    })
}

fn is_jpx(doc: &Document, s: &Stream) -> bool {
    let jpx = |o: &Object| doc.resolve(o).as_name().is_some_and(|n| matches!(n, b"JPXDecode" | b"DCTDecode" | b"DCT"));
    s.dict.get(b"Filter").is_some_and(|f| jpx(f) || doc.resolve(f).as_array().is_some_and(|a| a.iter().any(jpx)))
}

/// Calls `each` with the component and value of every sample of rows of `width` pixels.
fn each_sample(data: &[u8], n: usize, bits: usize, width: usize, mut each: impl FnMut(usize, u8)) {
    let across = width.saturating_mul(n);
    let row = across.saturating_mul(bits).div_ceil(8).max(1);
    if bits == 8 {
        data.iter().enumerate().for_each(|(i, v)| each(i % n.max(1), *v));
        return;
    }
    let top = u8::MAX >> 8usize.saturating_sub(bits);
    for line in data.chunks(row) {
        for i in 0..across {
            let at = i.saturating_mul(bits);
            let shift = 8usize.saturating_sub(bits).saturating_sub(at % 8);
            let v = line.get(at / 8).copied().unwrap_or(0) >> shift;
            each(i % n.max(1), v & top);
        }
    }
}

/// The least and the most of each component, from 0 to 1.
fn component_range(data: &[u8], n: usize, bits: usize, width: usize) -> Option<(Vec<f64>, Vec<f64>)> {
    let mut ends = vec![(u8::MAX, 0u8); n];
    each_sample(data, n, bits, width, |i, v| {
        if let Some((lo, hi)) = ends.get_mut(i) {
            (*lo, *hi) = ((*lo).min(v), (*hi).max(v));
        }
    });
    if data.is_empty() {
        return None;
    }
    let top = f64::from(u8::MAX >> 8usize.saturating_sub(bits));
    Some(ends.iter().map(|(lo, hi)| (f64::from(*lo) / top, f64::from(*hi) / top)).unzip())
}

/// The most bytes a palette takes: 256 entries of four components.
const MAX_PALETTE: usize = 1024;

/// [`colour_range`] of a picture whose samples name entries of a palette: of the entries it uses.
fn palette_range(doc: &Document, space: &[Object], data: &[u8], bits: usize, width: usize, turned: bool) -> Option<[[f64; 3]; 2]> {
    let n = paint_components(doc, &doc.resolve(space.get(1)?))?;
    let last = usize::try_from(doc.resolve(space.get(2)?).as_int()?).ok()?.min(255);
    let table = match &*doc.resolve(space.get(3)?) {
        Object::String(s) => s.bytes.get(..s.bytes.len().min(MAX_PALETTE))?.to_vec(),
        Object::Stream(s) if s.raw.len() <= 16 * MAX_PALETTE => doc.with_direct_parms(s).decoded_within(16 * MAX_PALETTE).ok()?,
        _ => return None,
    };
    let mut used = [false; 256];
    each_sample(data, 1, bits, width, |_, v| {
        if let Some(u) = used.get_mut(usize::from(v)) {
            *u = true;
        }
    });
    let top = usize::from(u8::MAX >> 8usize.saturating_sub(bits));
    let mut range: Option<[[f64; 3]; 2]> = None;
    for (i, _) in used.iter().enumerate().filter(|(_, u)| **u) {
        let entry = if turned { top.saturating_sub(i) } else { i }.min(last);
        let from = entry.checked_mul(n)?;
        let colour = rgb(&table.get(from..from.checked_add(n)?)?.iter().map(|v| f64::from(*v) / 255.0).collect::<Vec<_>>())?;
        let [lo, hi] = range.get_or_insert([colour, colour]);
        for ((lo, hi), v) in lo.iter_mut().zip(hi.iter_mut()).zip(colour) {
            (*lo, *hi) = (lo.min(v), hi.max(v));
        }
    }
    range
}

/// `[1 0]`: a bi-level image whose 1 bits are black.
fn is_inverted_decode(doc: &Document, decode: &Object) -> bool {
    let decode = doc.resolve(decode);
    matches!(decode.as_array().map(Vec::as_slice), Some([a, b]) if doc.resolve(a).as_f64() == Some(1.0) && doc.resolve(b).as_f64() == Some(0.0))
}

/// The bytes a `w` × `h` bi-level image takes: each row padded to whole bytes.
fn packed_len(w: u32, h: u32) -> Option<usize> {
    usize::try_from(w).ok()?.div_ceil(8).checked_mul(usize::try_from(h).ok()?)
}

/// A bi-level image's pixels, 0 (black) or 255 (white) as drawn, decoded within `budget` with
/// its `/DecodeParms` resolved, as the 8-bit images are.
fn unpack_bits(doc: &Document, s: &Stream, w: u32, h: u32, inverted: bool, mono: Option<MonoCoding>, budget: &mut ImageBudget) -> Option<Vec<u8>> {
    let stride = usize::try_from(w).ok()?.div_ceil(8);
    let need = packed_len(w, h)?;
    let bits = match mono {
        // The image decoders run too, as the monochrome step reads such images; a fax image's code
        // may be longer than its rows.
        Some(coding) => {
            let max =
                if coding == MonoCoding::Fax { fax_code_allowance(usize::try_from(w).ok()?, usize::try_from(h).ok()?)? } else { allowance(need, h)? };
            budget.decode(doc, &with_direct_size(doc, s), max).ok()?
        }
        None => budget.decode_filters(doc, &with_direct_size(doc, s), allowance(need, h)?).ok()?,
    };
    let bits = bits.get(..need)?;
    let (w, h) = (usize::try_from(w).ok()?, usize::try_from(h).ok()?);
    let mut out = Vec::with_capacity(w.checked_mul(h)?);
    for row in bits.chunks(stride).take(h) {
        for x in 0..w {
            let byte = row.get(x / 8).copied().unwrap_or(0);
            let one = byte & (0x80 >> (x % 8)) != 0;
            // Without a decode array 0 is black and 1 white; [1 0] swaps them.
            out.push(if one != inverted { 255 } else { 0 });
        }
    }
    Some(out)
}

/// The pixels (0 black … 255 white, threshold at half) packed back to bits.
fn pack_bits(px: &[u8], w: u32, h: u32, inverted: bool) -> Option<Vec<u8>> {
    let stride = usize::try_from(w).ok()?.div_ceil(8);
    let mut out = vec![0u8; packed_len(w, h)?];
    let (w, h) = (usize::try_from(w).ok()?, usize::try_from(h).ok()?);
    if px.len() != w.checked_mul(h)? {
        return None;
    }
    for (y, row) in px.chunks(w.max(1)).enumerate() {
        for (x, &v) in row.iter().enumerate() {
            let white = v >= 128;
            if white != inverted
                && let Some(b) = out.get_mut(y * stride + x / 8)
            {
                *b |= 0x80 >> (x % 8);
            }
        }
    }
    Some(out)
}

/// Image stream `old` with its samples replaced by `samples` (same size and components): a JPEG
/// stays a JPEG (at `quality`, 1–100), anything else becomes Flate, and a bi-level image stays
/// one bit per pixel with its decode array. Filter parameters go (the new data needs none); every
/// other entry stays. `None` if the samples don't fit the image.
pub fn encode_samples(old: &Stream, samples: &Samples, quality: u8) -> Option<Stream> {
    let Samples { width, height, components: n, data, jpeg: as_jpeg, bilevel, inverted, mono } = samples;
    let (w, h, n) = (*width, *height, *n);
    if !(n == 1 || n == 3) || data.len() != usize::try_from(w).ok()?.checked_mul(usize::try_from(h).ok()?)?.checked_mul(n)? {
        return None;
    }
    let mut d = old.dict.clone();
    for k in [&b"Filter"[..], b"DecodeParms", b"Length", b"DL"] {
        d.remove(k);
    }
    if *bilevel {
        if n != 1 {
            return None;
        }
        d.set(b"BitsPerComponent".to_vec(), Object::Int(1));
        let bits = pack_bits(data, w, h, *inverted)?;
        // In its own kind of coding when that codes it and is smaller (a small image can lose by
        // JBIG2's headers); Flate otherwise (a fax row wider than Group 4 takes, say).
        let coded = match mono {
            Some(MonoCoding::Fax) => pdfcraft_filters::encode_g4(&bits, w, h).ok().map(|coded| {
                let mut d = d.clone();
                let mut parms = pdfcraft_cos::Dict::new();
                parms.set(b"K".to_vec(), Object::Int(-1));
                parms.set(b"Columns".to_vec(), Object::Int(i64::from(w)));
                parms.set(b"Rows".to_vec(), Object::Int(i64::from(h)));
                d.set(b"Filter".to_vec(), Object::name("CCITTFaxDecode"));
                d.set(b"DecodeParms".to_vec(), Object::Dict(parms));
                Stream::from_raw(d, coded)
            }),
            Some(MonoCoding::Jbig2) => pdfcraft_filters::encode_jbig2(&bits, w, h).ok().map(|coded| {
                let mut d = d.clone();
                d.set(b"Filter".to_vec(), Object::name("JBIG2Decode"));
                Stream::from_raw(d, coded)
            }),
            None => None,
        };
        let flate = Stream::flate(d, &bits);
        return Some(coded.filter(|c| c.raw.len() <= flate.raw.len()).unwrap_or(flate));
    }
    d.set(b"BitsPerComponent".to_vec(), Object::Int(8));
    if *as_jpeg {
        let bytes = jpeg(data, n, w, h, quality)?;
        d.set(b"Filter".to_vec(), Object::name("DCTDecode"));
        Some(Stream::from_raw(d, bytes))
    } else {
        Some(Stream::flate(d, data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfcraft_cos::Dict;

    fn image(dict: &[(&str, Object)], raw: Vec<u8>) -> Stream {
        let mut d = Dict::new();
        d.set(b"Type".to_vec(), Object::name("XObject"));
        d.set(b"Subtype".to_vec(), Object::name("Image"));
        for (k, v) in dict {
            d.set(k.as_bytes().to_vec(), v.clone());
        }
        Stream::from_raw(d, raw)
    }

    fn doc() -> Document {
        let pdf = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n";
        Document::open(std::sync::Arc::new(pdf.to_vec())).unwrap()
    }

    #[test]
    fn grey_samples_round_trip_losslessly_and_keep_the_other_entries() {
        let px: Vec<u8> = (0..12 * 5).map(|i| (i * 4) as u8).collect();
        let s = image(
            &[
                ("Width", Object::Int(12)),
                ("Height", Object::Int(5)),
                ("ColorSpace", Object::name("DeviceGray")),
                ("BitsPerComponent", Object::Int(8)),
                ("Interpolate", Object::Bool(true)),
            ],
            px.clone(),
        );
        let got = decode_samples(&doc(), &s, &mut ImageBudget::with_work(u64::MAX)).unwrap();
        assert_eq!((got.width, got.height, got.components, got.jpeg, got.bilevel), (12, 5, 1, false, false));
        assert_eq!(got.data, px);
        let back = encode_samples(&s, &got, 90).unwrap();
        assert_eq!(back.dict.name(b"Filter"), Some(&b"FlateDecode"[..]));
        assert_eq!(back.dict.get(b"Interpolate"), Some(&Object::Bool(true)));
        assert_eq!(decode_samples(&doc(), &back, &mut ImageBudget::with_work(u64::MAX)).unwrap().data, px);
    }

    #[test]
    fn bilevel_samples_keep_their_decode_array_and_bits() {
        // 10 × 2: first row black on the left half, second row all white; [1 0] makes 1 black.
        let raw = vec![0b1111_1000, 0b0000_0000, 0, 0];
        let s = image(
            &[
                ("Width", Object::Int(10)),
                ("Height", Object::Int(2)),
                ("ColorSpace", Object::name("DeviceGray")),
                ("BitsPerComponent", Object::Int(1)),
                ("Decode", Object::Array(vec![Object::Int(1), Object::Int(0)])),
            ],
            raw.clone(),
        );
        let got = decode_samples(&doc(), &s, &mut ImageBudget::with_work(u64::MAX)).unwrap();
        assert!(got.bilevel);
        assert_eq!(&got.data[..10], &[0, 0, 0, 0, 0, 255, 255, 255, 255, 255]);
        assert!(got.data[10..].iter().all(|&v| v == 255));
        assert!(got.inverted);
        let back = encode_samples(&s, &got, 90).unwrap();
        assert_eq!(back.dict.int(b"BitsPerComponent"), Some(1));
        assert!(back.dict.get(b"Decode").is_some());
        assert_eq!(back.decoded().unwrap(), raw);
    }

    #[test]
    fn bilevel_decode_parms_by_reference_decode_like_direct_ones() {
        // 10 × 2 with a TIFF predictor: each 1 bit flips the pixel from the one to its left.
        let packed = vec![0b1000_0000, 0b0000_0000, 0b0100_0000, 0b0000_0000];
        let parms = || {
            let mut p = pdfcraft_cos::Dict::new();
            for (k, v) in [("Predictor", 2), ("Colors", 1), ("BitsPerComponent", 1), ("Columns", 10)] {
                p.set(k.as_bytes().to_vec(), Object::Int(v));
            }
            Object::Dict(p)
        };
        let dict = [
            ("Width", Object::Int(10)),
            ("Height", Object::Int(2)),
            ("ColorSpace", Object::name("DeviceGray")),
            ("BitsPerComponent", Object::Int(1)),
        ];
        let mut d = doc();
        let mut direct = Stream::flate(image(&dict, vec![]).dict, &packed);
        direct.dict.set(b"DecodeParms".to_vec(), parms());
        let mut indirect = direct.clone();
        let r = d.add(parms());
        indirect.dict.set(b"DecodeParms".to_vec(), Object::Ref(r));
        let a = decode_samples(&d, &direct, &mut ImageBudget::with_work(u64::MAX)).unwrap();
        let b = decode_samples(&d, &indirect, &mut ImageBudget::with_work(u64::MAX)).unwrap();
        // Row 1: white from x = 0 on; row 2: black at x = 0, white from x = 1 on.
        assert_eq!(&a.data[..10], &[255; 10]);
        assert_eq!(&a.data[10..], &[0, 255, 255, 255, 255, 255, 255, 255, 255, 255]);
        assert_eq!(b, a);
    }

    #[test]
    fn what_is_not_supported_says_why_and_never_panics() {
        let base = |extra: &[(&str, Object)], raw: Vec<u8>| {
            let mut d: Vec<(&str, Object)> = vec![
                ("Width", Object::Int(4)),
                ("Height", Object::Int(4)),
                ("ColorSpace", Object::name("DeviceGray")),
                ("BitsPerComponent", Object::Int(8)),
            ];
            d.extend(extra.iter().cloned());
            decode_samples(&doc(), &image(&d, raw), &mut ImageBudget::with_work(u64::MAX))
        };
        assert_eq!(base(&[("ColorSpace", Object::name("DeviceCMYK"))], vec![0; 64]), Err(NotDecoded::ColourSpace));
        assert_eq!(base(&[("BitsPerComponent", Object::Int(4))], vec![0; 8]), Err(NotDecoded::BitDepth(4)));
        assert_eq!(base(&[("Filter", Object::name("JBIG2Decode"))], vec![0; 8]), Err(NotDecoded::Filter));
        // JPEG 2000 may leave the colour space and bit depth to its data: the format is the reason.
        let jpx = |dict: &[(&str, Object)]| decode_samples(&doc(), &image(dict, vec![0; 8]), &mut ImageBudget::with_work(u64::MAX));
        let size = [("Width", Object::Int(4)), ("Height", Object::Int(4)), ("Filter", Object::name("JPXDecode"))];
        assert_eq!(jpx(&size), Err(NotDecoded::Filter));
        assert_eq!(jpx(&[size[0].clone(), size[1].clone(), size[2].clone(), ("ColorSpace", Object::name("DeviceRGB"))]), Err(NotDecoded::Filter));
        assert_eq!(base(&[("ImageMask", Object::Bool(true))], vec![0; 8]), Err(NotDecoded::StencilMask));
        assert_eq!(base(&[("Decode", Object::Array(vec![Object::Int(1), Object::Int(0)]))], vec![0; 16]), Err(NotDecoded::Decode));
        // Too short, a huge size, a broken JPEG, no size at all.
        assert_eq!(base(&[], vec![0; 5]), Err(NotDecoded::Corrupt));
        assert_eq!(base(&[("Width", Object::Int(1 << 30)), ("Height", Object::Int(1 << 30))], vec![0; 16]), Err(NotDecoded::TooLarge));
        assert_eq!(base(&[("Filter", Object::name("DCTDecode"))], vec![0xFF, 0xD8, 1, 2, 3]), Err(NotDecoded::Corrupt));
        assert_eq!(base(&[("Width", Object::Int(-3))], vec![0; 16]), Err(NotDecoded::Corrupt));
        // Samples that don't fit the image are refused when written back.
        let s = image(&[("Width", Object::Int(4)), ("Height", Object::Int(4))], vec![0; 16]);
        let wrong = Samples { width: 4, height: 4, components: 1, data: vec![0; 15], jpeg: false, bilevel: false, inverted: false, mono: None };
        assert!(encode_samples(&s, &wrong, 90).is_none());
    }
}
