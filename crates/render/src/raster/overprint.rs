//! Overprint in PDF/X files (ISO 32000-2 §8.6.7): an ink printed over others leaves them where it says
//! nothing of them, so a red laid over a black picture shows the picture through it. Drawn as ordinary
//! opaque paint it hides the picture (#5323).
//!
//! Only files that say they are PDF/X are drawn so, as other viewers do by default, and only pages that turn
//! overprint on. Each ink's plate is drawn twice, with overprint and without. Where the two agree the page
//! stays as it was drawn, so nothing else on it changes colour; where they differ, the inks are put together.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

use craft_pdf::interpret::InterpreterSettings;
use craft_pdf::interpret::color::{Ink, Plate, cmyk_to_srgb8};
use craft_pdf::syntax::Pdf;
use craft_pdf::syntax::object::{Array, Dict, Name, ObjectIdentifier, Stream};
use craft_pdf::syntax::page::Page;

use super::{RasterOptions, RenderCache, lock, shared_raster};

/// Spot inks a page may use; one with more is drawn without overprint.
const MAX_SPOTS: usize = 24;
/// Pixels put together at a time, so a page of any size takes the same memory.
const BAND: usize = 4_000_000;
/// Resource dictionaries looked through for a graphics state that turns overprint on.
const MAX_LOOKED_AT: usize = 2_000;
/// How deep forms and patterns are followed.
const MAX_DEPTH: u32 = 12;

/// The spot inks a page paints with, and what each looks like at full strength.
pub(super) type Spots = Arc<Mutex<BTreeMap<Ink, [u8; 3]>>>;

/// Settings that also note the spot inks, for the page as it is ordinarily drawn.
pub(super) fn noting_spots(settings: &InterpreterSettings) -> (InterpreterSettings, Spots) {
    let spots = Spots::default();
    let noted = spots.clone();
    let sink = move |ink: &Ink, at: &dyn Fn(f32) -> [u8; 3]| {
        let mut noted = lock(&noted);
        if noted.len() <= MAX_SPOTS && !noted.contains_key(ink) {
            noted.insert(ink.clone(), at(1.0));
        }
    };
    (InterpreterSettings { ink_sink: Some(Arc::new(sink)), ..settings.clone() }, spots)
}

/// Whether the file is PDF/X and `page` has a graphics state that turns overprint on.
pub(super) fn asked_for(pdf: &Pdf, page: &Page<'_>) -> bool {
    let xref = pdf.xref();
    let pdfx = xref
        .get::<Dict<'_>>(xref.root_id())
        .and_then(|catalog| catalog.get::<Array<'_>>("OutputIntents"))
        .is_some_and(|intents| intents.iter::<Dict<'_>>().any(|i| i.get::<Name<'_>>("S").is_some_and(|s| s.as_str() == "GTS_PDFX")));
    if !pdfx {
        return false;
    }
    let resources = page.resources();
    let mut seen = Seen::default();
    turns_on(&resources.ext_g_states) || [&resources.x_objects, &resources.patterns].into_iter().any(|named| drawn_turns_on(named, &mut seen, 0))
}

#[derive(Default)]
struct Seen {
    ids: HashSet<ObjectIdentifier>,
    count: usize,
}

fn turns_on(states: &Dict<'_>) -> bool {
    states
        .keys()
        .filter_map(|name| states.get::<Dict<'_>>(name.as_ref()))
        .any(|state| ["OP", "op"].into_iter().any(|key| state.get::<bool>(key).unwrap_or(false)))
}

/// Whether a form or pattern of `named` turns overprint on in what it draws.
fn drawn_turns_on(named: &Dict<'_>, seen: &mut Seen, depth: u32) -> bool {
    named.keys().any(|name| {
        let Some(stream) = named.get::<Stream<'_>>(name.as_ref()) else { return false };
        let dict = stream.dict();
        seen.count = seen.count.saturating_add(1);
        if depth > MAX_DEPTH || seen.count > MAX_LOOKED_AT || !dict.obj_id().is_none_or(|id| seen.ids.insert(id)) {
            return false;
        }
        let Some(resources) = dict.get::<Dict<'_>>("Resources") else { return false };
        resources.get::<Dict<'_>>("ExtGState").is_some_and(|states| turns_on(&states))
            || ["XObject", "Pattern"]
                .into_iter()
                .filter_map(|key| resources.get::<Dict<'_>>(key))
                .any(|named| drawn_turns_on(&named, seen, depth + 1))
    })
}

/// Put overprint into `pixels`, `page` as `options` draw it: `size` pixels on a white background.
pub(super) fn simulate<'a>(
    page: &'a Page<'a>,
    settings: &InterpreterSettings,
    spots: &Spots,
    options: &RasterOptions,
    [width, height]: [usize; 2],
    pixels: &mut [u8],
) -> Result<(), shared_raster::Error> {
    let spots = std::mem::take(&mut *lock(spots));
    if spots.len() > MAX_SPOTS || width == 0 {
        return Ok(());
    }
    // Plates have colours of their own, so what they cache isn't shared with the page's.
    let cache = RenderCache::new();
    let rows = (BAND / width).clamp(1, height.max(1));
    for (band, pixels) in pixels.chunks_mut(width * 4 * rows).enumerate() {
        let top = band * rows;
        let size = [u32::try_from(width).unwrap_or(u32::MAX), u32::try_from(pixels.len() / (width * 4)).unwrap_or(u32::MAX)];
        let options = RasterOptions {
            size: Some(size),
            offset: [options.offset[0], options.offset[1] + top as f32],
            background: [255; 4],
            color_replacement: None,
            ..*options
        };
        let mut plate = |ink: &Ink, overprint: bool, film: &mut [u8]| {
            let plate = Plate { ink: ink.clone(), overprint, simulation: None, spots_as_process: false };
            let settings = InterpreterSettings { plate: Some(plate), ..settings.clone() };
            shared_raster::render_into(page, &cache, &settings, &options, film).map(|_| ())
        };
        overprint_band(&spots, pixels, &mut plate)?;
    }
    Ok(())
}

fn overprint_band(
    spots: &BTreeMap<Ink, [u8; 3]>,
    pixels: &mut [u8],
    plate: &mut impl FnMut(&Ink, bool, &mut [u8]) -> Result<(), shared_raster::Error>,
) -> Result<(), shared_raster::Error> {
    let (mut over, mut under) = (vec![0u8; pixels.len()], vec![0u8; pixels.len()]);
    let mut process = vec![0u8; pixels.len()];
    // What the spot inks leave of each of red, green and blue.
    let mut through = vec![255u8; pixels.len()];
    let mut differs = vec![false; pixels.len() / 4];
    let inks = Ink::PROCESS.iter().map(|ink| (ink, None)).chain(spots.iter().map(|(ink, look)| (ink, Some(look))));
    for (at, (ink, look)) in inks.enumerate() {
        plate(ink, true, &mut over)?;
        plate(ink, false, &mut under)?;
        let films = over.as_chunks::<4>().0.iter().zip(under.as_chunks::<4>().0);
        for (((over, under), differs), (process, through)) in
            films.zip(&mut differs).zip(process.as_chunks_mut::<4>().0.iter_mut().zip(through.as_chunks_mut::<4>().0))
        {
            // Two renders of the same thing agree to the level; one apart is rounding.
            *differs |= over[0].abs_diff(under[0]) > 1;
            let tint = 255 - over[0];
            match look {
                None => {
                    if let Some(component) = process.get_mut(at) {
                        *component = tint;
                    }
                }
                Some(look) => through.iter_mut().zip(look).for_each(|(left, look)| {
                    let passes = 255 - multiplied(tint, 255 - look);
                    *left = multiplied(*left, passes);
                }),
            }
        }
    }
    let mut rgb = vec![0u8; pixels.len() / 4 * 3];
    if !differs.contains(&true) || cmyk_to_srgb8(&process, &mut rgb).is_none() {
        return Ok(());
    }
    let parts = rgb.as_chunks::<3>().0.iter().zip(through.as_chunks::<4>().0).zip(&differs);
    for (pixel, ((rgb, through), _)) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(parts).filter(|(_, (_, differs))| **differs) {
        for (channel, (colour, left)) in pixel.iter_mut().zip(rgb.iter().zip(through)) {
            *channel = multiplied(*colour, *left);
        }
    }
    Ok(())
}

/// Two fractions of 255 multiplied.
fn multiplied(a: u8, b: u8) -> u8 {
    u8::try_from((u32::from(a) * u32::from(b) + 127) / 255).unwrap_or(u8::MAX)
}
