//! What the app and the helper that draws pages say to each other, over the helper's standard
//! input and output. Both are the same program, so there is no version to agree on. Numbers are
//! little-endian; a list is its length and its items.
//!
//! The app reads what a program that met a hostile file wrote, so it takes no length on trust: a
//! buffer grows as its bytes arrive, and a raster is no larger than the renderer makes them.

use std::io::{Error, ErrorKind, Read, Result, Write};
use std::sync::Arc;

use crate::raster::{MAX_PIXELS, MAX_SIDE, Pixels, RenderConfig, RenderRequest, RenderWarning, RenderedPage, RequestKind, Tile};
use crate::{PageText, ReadingColors, ReadingParams, TextGlyph};

/// The first thing a helper says. What comes before it is skipped, up to [`PREAMBLE`]: a library may greet.
const BEGUN: [u8; 8] = *b"PAGES 1\n";
const PREAMBLE: usize = 4096;
const PAGE: u8 = 1;
const NO_DOCUMENT: u8 = 2;
const OPEN: u8 = 3;
const DRAW: u8 = 4;

pub(super) enum Request {
    /// The document the pages asked for next are of. Not answered.
    Open {
        config: RenderConfig,
        bytes: Arc<Vec<u8>>,
    },
    Draw(RenderRequest),
}

pub(super) enum Answer {
    Page(Box<RenderedPage>),
    /// The helper has none, or let it go.
    NoDocument,
}

fn wrong(what: &str) -> Error {
    Error::new(ErrorKind::InvalidData, what.to_owned())
}

/// A value that is written and read back the same.
trait Wire: Sized {
    fn put(&self, to: &mut impl Write) -> Result<()>;
    fn get(from: &mut impl Read) -> Result<Self>;
}

macro_rules! number {
    ($($t:ty),*) => {$(
        impl Wire for $t {
            fn put(&self, to: &mut impl Write) -> Result<()> {
                to.write_all(&self.to_le_bytes())
            }
            fn get(from: &mut impl Read) -> Result<Self> {
                let mut bytes = [0; size_of::<$t>()];
                from.read_exact(&mut bytes)?;
                Ok(<$t>::from_le_bytes(bytes))
            }
        }
    )*};
}
number!(u8, u32, i32, u64, f32);

impl Wire for bool {
    fn put(&self, to: &mut impl Write) -> Result<()> {
        u8::from(*self).put(to)
    }
    fn get(from: &mut impl Read) -> Result<Self> {
        Ok(u8::get(from)? != 0)
    }
}

impl Wire for usize {
    fn put(&self, to: &mut impl Write) -> Result<()> {
        (*self as u64).put(to)
    }
    fn get(from: &mut impl Read) -> Result<Self> {
        Self::try_from(u64::get(from)?).map_err(|_| wrong("a number too large for this computer"))
    }
}

impl<T: Wire> Wire for Option<T> {
    fn put(&self, to: &mut impl Write) -> Result<()> {
        self.is_some().put(to)?;
        self.as_ref().map_or(Ok(()), |value| value.put(to))
    }
    fn get(from: &mut impl Read) -> Result<Self> {
        bool::get(from)?.then(|| T::get(from)).transpose()
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn put(&self, to: &mut impl Write) -> Result<()> {
        self.len().put(to)?;
        self.iter().try_for_each(|item| item.put(to))
    }
    fn get(from: &mut impl Read) -> Result<Self> {
        (0..usize::get(from)?).map(|_| T::get(from)).collect()
    }
}

impl<T: Wire> Wire for Arc<T> {
    fn put(&self, to: &mut impl Write) -> Result<()> {
        (**self).put(to)
    }
    fn get(from: &mut impl Read) -> Result<Self> {
        T::get(from).map(Self::new)
    }
}

impl<T: Wire, const N: usize> Wire for [T; N] {
    fn put(&self, to: &mut impl Write) -> Result<()> {
        self.iter().try_for_each(|item| item.put(to))
    }
    fn get(from: &mut impl Read) -> Result<Self> {
        let items = (0..N).map(|_| T::get(from)).collect::<Result<Vec<T>>>()?;
        items.try_into().map_err(|_| wrong("a list of another length"))
    }
}

macro_rules! tuple {
    ($($name:ident $at:tt),*) => {
        impl<$($name: Wire),*> Wire for ($($name,)*) {
            fn put(&self, to: &mut impl Write) -> Result<()> {
                $(self.$at.put(to)?;)*
                Ok(())
            }
            fn get(from: &mut impl Read) -> Result<Self> {
                Ok(($($name::get(from)?,)*))
            }
        }
    };
}
tuple!(A 0, B 1, C 2);
tuple!(A 0, B 1, C 2, D 3);

/// Bytes in one piece rather than item by item.
fn put_bytes(bytes: &[u8], to: &mut impl Write) -> Result<()> {
    bytes.len().put(to)?;
    to.write_all(bytes)
}

fn get_bytes(from: &mut impl Read) -> Result<Vec<u8>> {
    let length = u64::get(from)?;
    let mut bytes = Vec::new();
    from.take(length).read_to_end(&mut bytes)?;
    if bytes.len() as u64 == length { Ok(bytes) } else { Err(ErrorKind::UnexpectedEof.into()) }
}

impl Wire for String {
    fn put(&self, to: &mut impl Write) -> Result<()> {
        put_bytes(self.as_bytes(), to)
    }
    fn get(from: &mut impl Read) -> Result<Self> {
        Self::from_utf8(get_bytes(from)?).map_err(|_| wrong("text that isn't UTF-8"))
    }
}

/// A struct field by field, all of them: one added later doesn't compile until it is sent too.
macro_rules! fields {
    ($t:ident { $($field:ident),* $(,)? }) => {
        impl Wire for $t {
            fn put(&self, to: &mut impl Write) -> Result<()> {
                let Self { $($field),* } = self;
                $($field.put(to)?;)*
                Ok(())
            }
            fn get(from: &mut impl Read) -> Result<Self> {
                Ok(Self { $($field: Wire::get(from)?),* })
            }
        }
    };
}
fields!(Tile { x, y, w, h });
fields!(RenderRequest { page, kind, tile, scale, tag, preview });
fields!(ReadingParams { text, background, only_black, line_art });
fields!(ReadingColors { params });
fields!(TextGlyph { text, rect, quad, direction });
fields!(PageText { glyphs, line_of, space_before, truncated });

impl Wire for RequestKind {
    fn put(&self, to: &mut impl Write) -> Result<()> {
        matches!(self, Self::Text).put(to)
    }
    fn get(from: &mut impl Read) -> Result<Self> {
        Ok(if bool::get(from)? { Self::Text } else { Self::Pixels })
    }
}

impl Wire for RenderWarning {
    fn put(&self, to: &mut impl Write) -> Result<()> {
        match self {
            Self::ContentTruncated => 0u8,
            Self::ColourFallback => 1,
            Self::MalformedIndexedImage => 2,
            Self::Type3WidthsMissing => 3,
        }
        .put(to)
    }
    fn get(from: &mut impl Read) -> Result<Self> {
        Ok(match u8::get(from)? {
            0 => Self::ContentTruncated,
            1 => Self::ColourFallback,
            2 => Self::MalformedIndexedImage,
            3 => Self::Type3WidthsMissing,
            _ => return Err(wrong("an unknown warning")),
        })
    }
}

/// The password, which isn't a `String` in [`RenderConfig`].
impl Wire for Arc<str> {
    fn put(&self, to: &mut impl Write) -> Result<()> {
        put_bytes(self.as_bytes(), to)
    }
    fn get(from: &mut impl Read) -> Result<Self> {
        String::get(from).map(Self::from)
    }
}

fields!(RenderConfig {
    password,
    layers,
    hide_comments,
    annotations,
    appearances,
    reject_oversize,
    reading_colors,
    transparent,
    system_fonts,
    screen_text,
    for_print,
    jbig2_work,
    print_layers,
});

fn put_page(page: &RenderedPage, to: &mut impl Write) -> Result<()> {
    let RenderedPage { request, width, height, rgba, error, text, warnings, millis } = page;
    request.put(to)?;
    (*width, *height, *millis).put(to)?;
    error.put(to)?;
    text.put(to)?;
    warnings.put(to)?;
    (!rgba.is_empty()).put(to)?;
    put_pixels(bytemuck::cast_slice(rgba), to)
}

/// This many pixels of one colour are sent as one. Most of a page is paper, and a pipe is far slower than memory.
const RUN: usize = 16;

/// Pixels as steps: how many stand as they are, those, then how many repeat one colour, and it.
fn put_pixels(mut pixels: &[u32], to: &mut impl Write) -> Result<()> {
    while !pixels.is_empty() {
        let mut plain = 0;
        let mut run = 0;
        while plain < pixels.len() {
            let colour = pixels[plain];
            run = pixels[plain..].iter().take_while(|p| **p == colour).count();
            if run >= RUN {
                break;
            }
            plain += run;
            run = 0;
        }
        let (now, rest) = pixels.split_at(plain);
        plain.put(to)?;
        to.write_all(bytemuck::cast_slice(now))?;
        run.put(to)?;
        if let Some(colour) = rest.first().filter(|_| run > 0) {
            to.write_all(bytemuck::bytes_of(colour))?;
        }
        pixels = &rest[run..];
    }
    Ok(())
}

/// Fills `pixels` with the steps of [`put_pixels`].
fn get_pixels(mut pixels: &mut [u32], from: &mut impl Read) -> Result<()> {
    let too_many = || wrong("more pixels than the page has");
    while !pixels.is_empty() {
        let (now, rest) = std::mem::take(&mut pixels).split_at_mut_checked(usize::get(from)?).ok_or_else(too_many)?;
        from.read_exact(bytemuck::cast_slice_mut(now))?;
        let run = usize::get(from)?;
        if now.is_empty() && run == 0 {
            return Err(wrong("a step without a pixel"));
        }
        let (same, rest) = rest.split_at_mut_checked(run).ok_or_else(too_many)?;
        if !same.is_empty() {
            let mut colour = 0u32;
            from.read_exact(bytemuck::bytes_of_mut(&mut colour))?;
            same.fill(colour);
        }
        pixels = rest;
    }
    Ok(())
}

fn get_page(from: &mut impl Read) -> Result<RenderedPage> {
    let request = Wire::get(from)?;
    let (width, height, millis) = <(u32, u32, u32)>::get(from)?;
    let (error, text, warnings) = (Wire::get(from)?, Wire::get(from)?, Wire::get(from)?);
    let mut rgba = Pixels::default();
    if bool::get(from)? {
        // One more than the cap: a side is rounded up.
        let (w, h) = (width as usize, height as usize);
        let within = w.max(h) <= MAX_SIDE as usize + 1 && w.saturating_mul(h) <= MAX_PIXELS as usize + w + h;
        rgba = within.then(|| Pixels::zeroed(w, h)).flatten().ok_or_else(|| wrong("a page larger than any drawn"))?;
        get_pixels(bytemuck::cast_slice_mut(rgba.bytes_mut()), from)?;
    }
    Ok(RenderedPage { request, width, height, rgba, error, text, warnings, millis })
}

pub(super) fn write_request(to: &mut impl Write, request: &Request) -> Result<()> {
    match request {
        Request::Open { config, bytes } => {
            OPEN.put(to)?;
            config.put(to)?;
            put_bytes(bytes, to)?;
        }
        Request::Draw(request) => {
            DRAW.put(to)?;
            request.put(to)?;
        }
    }
    to.flush()
}

pub(super) fn read_request(from: &mut impl Read) -> Result<Request> {
    match u8::get(from)? {
        OPEN => Ok(Request::Open { config: Wire::get(from)?, bytes: Arc::new(get_bytes(from)?) }),
        DRAW => Wire::get(from).map(Request::Draw),
        _ => Err(wrong("an unknown request")),
    }
}

pub(super) fn write_begun(to: &mut impl Write) -> Result<()> {
    to.write_all(&BEGUN)?;
    to.flush()
}

/// Waits for the helper's first words. A program that says something else isn't one.
pub(super) fn read_begun(from: &mut impl Read) -> Result<()> {
    let mut last = [0; BEGUN.len()];
    for _ in 0..PREAMBLE {
        last.rotate_left(1);
        last[BEGUN.len() - 1] = u8::get(from)?;
        if last == BEGUN {
            return Ok(());
        }
    }
    Err(wrong("no answer of a helper"))
}

pub(super) fn write_answer(to: &mut impl Write, answer: &Answer) -> Result<()> {
    match answer {
        Answer::Page(page) => {
            PAGE.put(to)?;
            put_page(page, to)?;
        }
        Answer::NoDocument => NO_DOCUMENT.put(to)?,
    }
    to.flush()
}

pub(super) fn read_answer(from: &mut impl Read) -> Result<Answer> {
    match u8::get(from)? {
        PAGE => Ok(Answer::Page(Box::new(get_page(from)?))),
        NO_DOCUMENT => Ok(Answer::NoDocument),
        _ => Err(wrong("an unknown answer")),
    }
}
