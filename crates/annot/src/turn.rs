//! Turning a signature, a drawing or a picture stamp by any angle (#6030).

use pdfcraft_cos::{Dict, Document, ObjRef, Object, Stream};

use crate::AnnotError;
use crate::create::{bounds, finite, normalize, num_array};
use crate::draw::redraw_or_restore;
use crate::lookup::{annot_dict, annot_ref};
use crate::modify::{ink_strokes, touch, unlocked};
use crate::types::Meta;

/// Whether [`turn_annotation`] turns `d`: ink (a drawn signature, a drawing), a typed signature, and a picture
/// (an image signature, a custom stamp) without a line of text under it.
pub fn turnable(d: &Dict) -> bool {
    match d.name(b"Subtype") {
        Some(b"Ink") => true,
        Some(b"Stamp") => d.contains(b"PCOutline") || (d.contains(b"PCPicture") && !d.contains(b"PCByLine")),
        _ => false,
    }
}

/// [`turnable`] for the annotation at `(page, index)`.
pub fn can_turn(doc: &Document, page: usize, index: usize) -> bool {
    let pages = pdfcraft_model::pages(doc);
    let list = pages.get(page).and_then(|p| p.dict.get(b"Annots")).map(|a| doc.resolve(a));
    list.as_deref()
        .and_then(Object::as_array)
        .and_then(|a| a.get(index))
        .map(|a| doc.resolve(a))
        .as_deref()
        .and_then(Object::as_dict)
        .is_some_and(turnable)
}

/// Turns the annotation about its middle by `degrees` counterclockwise in user space, which is how it turns on
/// screen too, however the page is turned. Its rectangle becomes the one around the turned drawing.
pub fn turn_annotation(doc: &mut Document, page: usize, index: usize, degrees: f64, meta: &Meta) -> Result<(), AnnotError> {
    if !degrees.is_finite() {
        return Err(AnnotError::Invalid("the angle must be a finite number".into()));
    }
    let (_, r) = annot_ref(doc, page, index)?;
    unlocked(doc, r)?;
    let before = annot_dict(doc, r);
    if !turnable(&before) {
        return Err(AnnotError::Invalid("only signatures, drawings and picture stamps can be turned".into()));
    }
    let rect = numbers::<4>(doc, &before, b"Rect").map(normalize).filter(|r| r[2] > r[0] && r[3] > r[1]);
    let Some(rect) = rect else { return Err(AnnotError::Invalid("its rectangle can't be read".into())) };
    let mut d = before.clone();
    if before.name(b"Subtype") == Some(b"Ink") {
        turn_ink(doc, &mut d, rect, degrees)?;
    } else if d.contains(b"PCOutline") {
        turn_outline(doc, &mut d, rect, degrees)?;
    } else {
        turn_picture(doc, &mut d, rect, degrees)?;
    }
    touch(&mut d, meta);
    doc.set(r, Object::Dict(d));
    redraw_or_restore(doc, r, before)
}

fn numbers<const N: usize>(doc: &Document, d: &Dict, key: &[u8]) -> Option<[f64; N]> {
    let list = doc.resolve(d.get(key)?);
    let v: Vec<f64> = list.as_array()?.iter().map(|o| doc.resolve(o).as_f64()).collect::<Option<_>>()?;
    v.try_into().ok().filter(|v: &[f64; N]| finite(v))
}

fn middle(r: [f64; 4]) -> [f64; 2] {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

/// The middle of `points` as drawn: turning leaves it where it is, so turning on and on comes back.
fn weight(points: impl Iterator<Item = [f64; 2]>) -> [f64; 2] {
    let (sum, count) = points.fold(([0.0; 2], 0.0), |(s, n), p| ([s[0] + p[0], s[1] + p[1]], n + 1.0));
    [sum[0] / f64::max(count, 1.0), sum[1] / f64::max(count, 1.0)]
}

/// `p` turned about `c`.
fn turned(p: [f64; 2], c: [f64; 2], degrees: f64) -> [f64; 2] {
    let (s, k) = degrees.to_radians().sin_cos();
    let (x, y) = (p[0] - c[0], p[1] - c[1]);
    [c[0] + x * k - y * s, c[1] + x * s + y * k]
}

fn turn_ink(doc: &Document, d: &mut Dict, rect: [f64; 4], degrees: f64) -> Result<(), AnnotError> {
    let strokes = ink_strokes(doc, d)?;
    let none = || AnnotError::Invalid("the drawing has no strokes".into());
    let old = bounds(strokes.iter().flatten().copied()).ok_or_else(none)?;
    let pivot = weight(strokes.iter().flatten().copied());
    let around: Vec<Vec<[f64; 2]>> = strokes.iter().map(|s| s.iter().map(|p| turned(*p, pivot, degrees)).collect()).collect();
    let new = bounds(around.iter().flatten().copied()).ok_or_else(none)?;
    // The room the rectangle leaves around the points for the line's width stays the most it was.
    let room = [old[0] - rect[0], old[1] - rect[1], rect[2] - old[2], rect[3] - old[3]].into_iter().fold(0.0, f64::max);
    d.set(b"InkList".to_vec(), Object::Array(around.iter().map(|s| num_array(&s.concat())).collect()));
    d.set(b"Rect".to_vec(), num_array(&[new[0] - room, new[1] - room, new[2] + room, new[3] + room]));
    Ok(())
}

/// A typed signature's outlines, kept as parts of its rectangle, 0 to 1.
fn turn_outline(doc: &Document, d: &mut Dict, rect: [f64; 4], degrees: f64) -> Result<(), AnnotError> {
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    let list = d.get(b"PCOutline").map(|o| doc.resolve(o)).and_then(|o| o.as_array().cloned()).unwrap_or_default();
    let contours: Vec<Vec<[f64; 2]>> = list
        .iter()
        .map(|c| {
            let v: Vec<f64> = doc.resolve(c).as_array().map(|a| a.iter().filter_map(Object::as_f64).collect()).unwrap_or_default();
            v.as_chunks::<2>().0.iter().map(|p| [rect[0] + p[0] * w, rect[1] + p[1] * h]).collect()
        })
        .collect();
    let pivot = weight(contours.iter().flatten().copied());
    let contours: Vec<Vec<[f64; 2]>> = contours.iter().map(|c| c.iter().map(|p| turned(*p, pivot, degrees)).collect()).collect();
    let new = bounds(contours.iter().flatten().copied()).filter(|b| b[2] > b[0] && b[3] > b[1]);
    let Some(new) = new else { return Err(AnnotError::Invalid("the signature has no outlines".into())) };
    let (nw, nh) = (new[2] - new[0], new[3] - new[1]);
    let parts = contours.iter().map(|c| num_array(&c.iter().flat_map(|p| [(p[0] - new[0]) / nw, (p[1] - new[1]) / nh]).collect::<Vec<_>>()));
    d.set(b"PCOutline".to_vec(), Object::Array(parts.collect()));
    d.set(b"Rect".to_vec(), num_array(&new));
    Ok(())
}

/// What a turned picture's form remembers: the picture it shows and how, so that turning it again starts from
/// the picture and not from the last form.
struct Upright {
    picture: ObjRef,
    image: bool,
    /// The picture's own size: a form's in its points.
    size: [f64; 2],
    /// Its size on the page before turning, and the angle it stands at now.
    sides: [f64; 2],
    degrees: f64,
}

impl Upright {
    fn read(doc: &Document, d: &Dict, rect: [f64; 4]) -> Option<Upright> {
        let picture = d.reference(b"PCPicture")?;
        let shown = [rect[2] - rect[0], rect[3] - rect[1]];
        let size = numbers::<2>(doc, d, b"PCPictureSize").filter(|s| s[0] > 0.0 && s[1] > 0.0);
        if let Object::Stream(form) = &*doc.get(picture)
            && let Some(of) = form.dict.reference(b"PCTurnOf")
        {
            let (own, sides) = (numbers::<2>(doc, &form.dict, b"PCTurnSize")?, numbers::<2>(doc, &form.dict, b"PCTurnSides")?);
            // Resized since: as much larger as its area is.
            let k = size.map_or(1.0, |s| (shown[0] / s[0] * (shown[1] / s[1])).sqrt());
            let image = matches!(form.dict.get(b"PCTurnImage"), Some(Object::Bool(true)));
            let degrees = form.dict.get(b"PCTurnDegrees").and_then(Object::as_f64)?;
            return Some(Upright { picture: of, image, size: own, sides: sides.map(|s| s * k), degrees });
        }
        let image = matches!(d.get(b"PCPictureImage"), Some(Object::Bool(true)));
        // On a turned page a picture stands upright as the page is shown, by its appearance's `/Matrix`.
        let drawn = d.get(b"AP").map(|ap| doc.resolve(ap)).and_then(|ap| ap.as_dict().and_then(|ap| ap.reference(b"N")));
        let matrix = drawn.and_then(|n| match &*doc.get(n) {
            Object::Stream(n) => numbers::<6>(doc, &n.dict, b"Matrix"),
            _ => None,
        });
        let quarters = matrix.map_or(0.0, |m| (m[1].atan2(m[0]).to_degrees() / 90.0).round());
        let sides = if quarters.abs() == 1.0 { [shown[1], shown[0]] } else { shown };
        Some(Upright { picture, image, size: size.unwrap_or(sides), sides, degrees: quarters * 90.0 })
    }
}

fn turn_picture(doc: &mut Document, d: &mut Dict, rect: [f64; 4], degrees: f64) -> Result<(), AnnotError> {
    let Some(up) = Upright::read(doc, d, rect) else { return Err(AnnotError::Invalid("its picture can't be read".into())) };
    let degrees = (up.degrees + degrees).rem_euclid(360.0);
    let (s, k) = degrees.to_radians().sin_cos();
    let [w, h] = up.sides;
    let around = [(w * k).abs() + (h * s).abs(), (w * s).abs() + (h * k).abs()];
    let unit = if up.image { [w, h] } else { [w / up.size[0], h / up.size[1]] };
    let content = format!(
        "q {k:.6} {s:.6} {:.6} {k:.6} {:.4} {:.4} cm {:.6} 0 0 {:.6} {:.4} {:.4} cm /Pic Do Q\n",
        -s,
        around[0] / 2.0,
        around[1] / 2.0,
        unit[0],
        unit[1],
        -w / 2.0,
        -h / 2.0
    );
    let mut named = Dict::new();
    named.set(b"Pic".to_vec(), Object::Ref(up.picture));
    let mut resources = Dict::new();
    resources.set(b"XObject".to_vec(), Object::Dict(named));
    let mut form = Dict::new();
    form.set(b"Type".to_vec(), Object::name("XObject"));
    form.set(b"Subtype".to_vec(), Object::name("Form"));
    form.set(b"BBox".to_vec(), num_array(&[0.0, 0.0, around[0], around[1]]));
    form.set(b"Resources".to_vec(), Object::Dict(resources));
    form.set(b"PCTurnOf".to_vec(), Object::Ref(up.picture));
    form.set(b"PCTurnImage".to_vec(), Object::Bool(up.image));
    form.set(b"PCTurnSize".to_vec(), num_array(&up.size));
    form.set(b"PCTurnSides".to_vec(), num_array(&up.sides));
    form.set(b"PCTurnDegrees".to_vec(), Object::Real(degrees));
    let form = doc.add(Object::Stream(Stream::flate(form, content.as_bytes())));
    let c = middle(rect);
    d.set(b"PCPicture".to_vec(), Object::Ref(form));
    d.set(b"PCPictureImage".to_vec(), Object::Bool(false));
    d.set(b"PCPictureSize".to_vec(), num_array(&around));
    d.remove(b"PCPictureRotate");
    // Drawn anew: the old appearance's `/Matrix` would turn it once more.
    d.remove(b"AP");
    let half = around.map(|a| a / 2.0);
    d.set(b"Rect".to_vec(), num_array(&[c[0] - half[0], c[1] - half[1], c[0] + half[0], c[1] + half[1]]));
    Ok(())
}
