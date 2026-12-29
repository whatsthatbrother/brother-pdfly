//! Barcode fields (Adobe Supplement to ISO 32000, ExtensionLevel 3, "Barcode Fields"): a text field whose widget has a
//! `/PMD` dictionary and whose value is drawn as a barcode. The value is a text, or what the field's own calculation
//! script makes of other fields.

use pdfcraft_barcode::{Symbol, Symbology, encode};
use pdfcraft_cos::{Dict, Document, Object, PdfString, Stream};

use crate::af::Calculate;
use crate::appearance::{Placement, frame, mk_rotation, placement, set_form_box};
use crate::{Field, FieldKind, FieldProps, FormError, Widget, flags};

/// What a field's `/PMD` asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Barcode {
    pub symbology: Symbology,
    /// Error correction, as [`encode`] takes it; `None` for what suits the data.
    pub level: Option<u8>,
}

/// What a barcode holds.
#[derive(Clone, Debug, PartialEq)]
pub enum BarcodeData {
    /// The values of these fields with tabs between them, under a line with their names when `headings`.
    Fields { names: Vec<String>, headings: bool },
    /// This text, such as a web address.
    Text(String),
    /// What this calculation script gives, of the form author's own.
    Script(String),
}

/// A barcode's properties to change; `None` leaves one as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BarcodeProps {
    pub symbology: Option<Symbology>,
    pub data: Option<BarcodeData>,
}

/// The smallest module that is drawn, in points: 0.17 mm (6.7 mil), about the least that readers and printers take.
const MIN_MODULE: f64 = 0.48;
/// Dots per inch a `/PMD` counts its modules in, and a module's width in them.
const RESOLUTION: i64 = 300;
const MODULE_DOTS: i64 = 4;

fn pdf_name(symbology: Symbology) -> &'static str {
    match symbology {
        Symbology::QrCode => "QRCode",
        Symbology::Pdf417 => "PDF417",
        Symbology::DataMatrix => "DataMatrix",
    }
}

impl Barcode {
    /// The barcode that `widget`, or `field` above it, asks for.
    pub(crate) fn read(doc: &Document, widget: &Dict, field: Option<&Dict>) -> Option<Self> {
        let pmd = widget.get(b"PMD").or_else(|| field?.get(b"PMD")).map(|o| doc.resolve(o))?;
        let pmd = pmd.as_dict()?;
        let name = pmd.get(b"Symbology").map(|o| doc.resolve(o))?;
        let symbology = Symbology::ALL.into_iter().find(|s| name.as_name() == Some(pdf_name(*s).as_bytes()))?;
        let level = pmd.get(b"ECC").and_then(|o| doc.resolve(o).as_f64()).filter(|l| (0.0..=8.0).contains(l)).map(|l| l as u8);
        Some(Self { symbology, level })
    }
}

/// The `/PMD` for `symbology` in a widget of `rect`. It names no error correction, so what suits the data is used here;
/// the values it must have are those for a barcode that is printed and scanned by hand.
fn parameters(symbology: Symbology, rect: [f64; 4]) -> Dict {
    let mut d = Dict::new();
    d.set(b"Type".to_vec(), Object::name("PaperMetaData"));
    d.set(b"Version".to_vec(), Object::Int(1));
    d.set(b"Resolution".to_vec(), Object::Int(RESOLUTION));
    d.set(b"Symbology".to_vec(), Object::name(pdf_name(symbology)));
    d.set(b"Width".to_vec(), Object::Real((rect[2] - rect[0]) / 72.0));
    d.set(b"Height".to_vec(), Object::Real((rect[3] - rect[1]) / 72.0));
    d.set(b"XSymWidth".to_vec(), Object::Int(MODULE_DOTS));
    let high = if symbology == Symbology::Pdf417 { 3 } else { 1 };
    d.set(b"XSymHeight".to_vec(), Object::Int(MODULE_DOTS * high));
    match symbology {
        Symbology::Pdf417 => d.set(b"ECC".to_vec(), Object::Int(5)),
        Symbology::QrCode => d.set(b"ECC".to_vec(), Object::Int(1)),
        Symbology::DataMatrix => {}
    }
    d
}

/// Turns the new text widget dictionary `w` into a barcode's.
pub(crate) fn make(w: &mut Dict, symbology: Symbology, rect: [f64; 4]) {
    w.set(b"FT".to_vec(), Object::name("Tx"));
    w.set(b"DA".to_vec(), PdfString::literal(b"/Helv 0 Tf 0 g".to_vec()));
    // Its value comes from elsewhere, and has a line for the names.
    w.set(b"Ff".to_vec(), Object::Int(i64::from(flags::READ_ONLY | flags::MULTILINE | flags::DO_NOT_SPELL_CHECK)));
    w.set(b"PMD".to_vec(), Object::Dict(parameters(symbology, rect)));
}

/// The first line of the script that gathers fields, which tells the reader of it where to change it.
const HEADER: &str = "// Barcode data. Change it in the field's properties.\n";
const NAMES: &str = "var data = [";
const GATHER: &str = "];\nvar names = [], values = [];\nfor (var i = 0; i < data.length; i++) {\n  if (data[i][1]) {\n    names.push(data[i][0]);\n    values.push(String(data[i][1].value).replace(/[\\t\\r\\n]+/g, \" \"));\n  }\n}\n";

/// The calculation script that gives the values of `names`.
fn script(names: &[String], headings: bool) -> String {
    let rows: Vec<String> = names.iter().map(|n| format!("[{0}, this.getField({0})]", quoted(n))).collect();
    let last = if headings { "event.value = names.join(\"\\t\") + \"\\n\" + values.join(\"\\t\");" } else { "event.value = values.join(\"\\t\");" };
    format!("{HEADER}{NAMES}{}{GATHER}{last}", rows.join(", "))
}

/// `text` as a JavaScript string.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The names in a script that [`script`] wrote; `None` for any other.
fn gathered(js: &str) -> Option<BarcodeData> {
    let list = js.strip_prefix(HEADER)?.strip_prefix(NAMES)?;
    let mut names = Vec::new();
    let mut rest = list;
    while let Some(row) = rest.strip_prefix("[\"").or_else(|| rest.strip_prefix(", [\"")) {
        let mut name = String::new();
        let mut chars = row.char_indices();
        let end = loop {
            match chars.next()? {
                (at, '"') => break at,
                (_, '\\') => match chars.next()?.1 {
                    'u' => {
                        let code: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
                        name.push(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32)?);
                    }
                    c => name.push(c),
                },
                (_, c) => name.push(c),
            }
        };
        // The same name again, in `getField`.
        rest = row.get(end..)?.strip_prefix(&format!("\", this.getField({})]", quoted(&name)))?;
        names.push(name);
    }
    [true, false].into_iter().find(|h| script(&names, *h) == js).map(|headings| BarcodeData::Fields { names, headings })
}

impl Field {
    /// What a barcode field holds; `None` for another field.
    pub fn barcode_data(&self) -> Option<BarcodeData> {
        self.barcode?;
        let js = match &self.actions.calculate {
            Calculate::None => self.actions.scripts.calculate.clone(),
            other => crate::af::calculate_js(other),
        };
        Some(match js {
            Some(js) => gathered(&js).unwrap_or(BarcodeData::Script(js)),
            None => BarcodeData::Text(self.value.first().cloned().unwrap_or_default()),
        })
    }

    /// Whether a barcode can hold this field's value for the reader of the form: not a button, a signature, another barcode
    /// or a password.
    pub fn fits_barcode(&self) -> bool {
        !matches!(self.kind, FieldKind::PushButton | FieldKind::Signature)
            && self.barcode.is_none()
            && !(self.kind == FieldKind::Text && self.has(flags::PASSWORD))
    }
}

/// Changes barcode field `f`, and gives the other properties that go with it.
pub(crate) fn set(doc: &mut Document, f: &Field, props: &BarcodeProps) -> Result<FieldProps, FormError> {
    let Some(barcode) = f.barcode else {
        return Err(FormError::Invalid(format!("{} is not a barcode field", f.name)));
    };
    if let Some(symbology) = props.symbology.filter(|s| *s != barcode.symbology) {
        for w in &f.widgets {
            doc.update_dict(w.obj, |d| d.set(b"PMD".to_vec(), Object::Dict(parameters(symbology, w.rect))))?;
        }
    }
    let calculate = match &props.data {
        None => None,
        Some(BarcodeData::Fields { names, headings }) => Some(Calculate::Custom(script(names, *headings))),
        Some(BarcodeData::Script(js)) => Some(Calculate::Custom(js.clone())),
        Some(BarcodeData::Text(text)) => {
            // The default too, or Reset form would empty it.
            doc.update_dict(f.obj, |d| {
                d.set(b"V".to_vec(), PdfString::text(text));
                d.set(b"DV".to_vec(), PdfString::text(text));
            })?;
            Some(Calculate::None)
        }
    };
    let gathers = calculate.as_ref().is_some_and(|c| *c != Calculate::None);
    Ok(FieldProps { calculate, default_value: gathers.then_some(None), ..FieldProps::default() })
}

/// Tells a barcode's `/PMD` the size of its widget, which has become `rect`.
pub(crate) fn resized(doc: &mut Document, w: &Widget, rect: [f64; 4]) -> Result<(), FormError> {
    let pmd = doc.get(w.obj).as_dict().and_then(|d| d.get(b"PMD").cloned()).map(|o| doc.resolve(&o));
    if let Some(mut pmd) = pmd.and_then(|o| o.as_dict().cloned()) {
        pmd.set(b"Width".to_vec(), Object::Real((rect[2] - rect[0]) / 72.0));
        pmd.set(b"Height".to_vec(), Object::Real((rect[3] - rect[1]) / 72.0));
        doc.update_dict(w.obj, |d| d.set(b"PMD".to_vec(), Object::Dict(pmd)))?;
    }
    Ok(())
}

/// The appearance of `text` as `barcode` in the widget `wd` of `rect`, and whether it is too much for the box, which is
/// then left grey: a barcode that can't be read is worse than none.
pub(crate) fn appearance(doc: &Document, wd: &Dict, rect: [f64; 4], barcode: Barcode, text: &str) -> (Stream, bool) {
    let (page_w, page_h) = ((rect[2] - rect[0]).max(1.0), (rect[3] - rect[1]).max(1.0));
    let place = placement(mk_rotation(doc, wd), page_w, page_h);
    let (mut ops, border) = frame(doc, wd, place.layout_w, place.layout_h);
    let room = (place.layout_w - 2.0 * border, place.layout_h - 2.0 * border);
    let symbol = if room.0 > 0.0 && room.1 > 0.0 { encode(barcode.symbology, text, barcode.level, room.0 / room.1) } else { None };
    let fitted = symbol.and_then(|symbol| {
        let (w, h) = symbol.size();
        let module = (room.0 / w as f64).min(room.1 / h as f64);
        (module >= MIN_MODULE).then_some((symbol, module))
    });
    let cut = fitted.is_none() && !text.is_empty();
    match fitted {
        Some((symbol, module)) => draw(&mut ops, &symbol, module, &place),
        None if cut => ops.push_str(&format!("0.85 g {border:.2} {border:.2} {:.2} {:.2} re f\n", room.0.max(0.0), room.1.max(0.0))),
        None => {}
    }
    let mut d = Dict::new();
    d.set(b"Type".to_vec(), Object::name("XObject"));
    d.set(b"Subtype".to_vec(), Object::name("Form"));
    set_form_box(&mut d, place);
    d.set(b"Resources".to_vec(), Object::Dict(Dict::new()));
    (Stream::flate(d, format!("/Tx BMC\nq\n{ops}Q\nEMC\n").as_bytes()), cut)
}

/// Draws `symbol` in the middle of the box, black on white. All of it is one path, so no light line shows between modules.
fn draw(ops: &mut String, symbol: &Symbol, module: f64, place: &Placement) {
    use std::fmt::Write as _;
    let (w, h) = symbol.size();
    let (left, bottom) = ((place.layout_w - w as f64 * module) / 2.0, (place.layout_h - h as f64 * module) / 2.0);
    // One unit is one module from here, and the first row is at the top.
    let _ = writeln!(ops, "q {module:.5} 0 0 {module:.5} {left:.3} {bottom:.3} cm 1 g 0 0 {w} {h} re f 0 g");
    for (at, row) in symbol.rows.iter().enumerate() {
        let y = h - symbol.quiet - (at + 1) * symbol.row_height;
        let mut x = symbol.quiet;
        for run in row.chunk_by(|a, b| a == b) {
            if run.first() == Some(&true) {
                let _ = writeln!(ops, "{x} {y} {} {} re", run.len(), symbol.row_height);
            }
            x += run.len();
        }
    }
    ops.push_str("f Q\n");
}
