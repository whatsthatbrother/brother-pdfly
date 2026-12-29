//! The document's properties (`this.author`, `this.title`, …, `this.creationDate`), its words
//! (`getPageNumWords`, `getPageNthWord`), and fields added or removed by a script
//! (`addField`, `removeField`), as the JavaScript for Acrobat API Reference describes them.

use boa_engine::property::PropertyDescriptor;
use boa_engine::{Context, JsResult, JsString, JsValue, NativeFunction};

use super::JsDate;
use crate::host::{arg, error, function, host, s, text};
use crate::model::{NewFieldKind, Request};

/// The longest text a script may write into the document's information.
const MAX_INFO: usize = 4096;
/// Fields one script may add or remove.
pub(crate) const MAX_FIELD_EDITS: usize = 100;

/// The value of `/Info` key `key` (lower case, as [`crate::DocInfo::info`] keeps it).
fn info(ctx: &Context, key: &str) -> JsResult<String> {
    Ok(host(ctx)?.borrow().doc.info.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default())
}

macro_rules! info_accessors {
    ($($get:ident, $set:ident, $key:literal, $pdf:literal;)*) => {$(
        fn $get(_: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
            Ok(s(&info(ctx, $key)?))
        }
        fn $set(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
            set_info(ctx, $key, $pdf, &arg(args, 0))
        }
    )*};
}

info_accessors! {
    author_get, author_set, "author", "Author";
    title_get, title_set, "title", "Title";
    subject_get, subject_set, "subject", "Subject";
    keywords_get, keywords_set, "keywords", "Keywords";
}

fn creator_get(_: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(s(&info(ctx, "creator")?))
}

fn producer_get(_: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(s(&info(ctx, "producer")?))
}

/// Writes `/Info` `pdf` and what later reads of `key` see, as one undoable change after the script.
fn set_info(ctx: &mut Context, key: &str, pdf: &str, value: &JsValue) -> JsResult<JsValue> {
    let value = text(value, ctx)?;
    if value.len() > MAX_INFO {
        return Err(error(format!("the document's {key} may be at most {MAX_INFO} bytes")));
    }
    let shared = host(ctx)?;
    let mut h = shared.borrow_mut();
    if h.request(Request::SetInfo { key: pdf.to_string(), value: value.clone() }) {
        match h.doc.info.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => *v = value,
            None => h.doc.info.push((key.to_string(), value)),
        }
    }
    Ok(JsValue::undefined())
}

/// `D:YYYYMMDDHHmmSSOHH'mm'` (§7.9.4), every part after the year optional, as milliseconds since 1970 (UTC).
pub(crate) fn pdf_date_millis(text: &str) -> Option<f64> {
    let t = text.trim().strip_prefix("D:").unwrap_or(text.trim());
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    if digits.len() < 4 {
        return None;
    }
    let part = |from: usize, len: usize, default: u32| digits.get(from..from + len).map_or(Some(default), |p| p.parse().ok());
    let year: i32 = digits.get(0..4)?.parse().ok()?;
    let (month, day, hour, minute, second) = (part(4, 2, 1)?, part(6, 2, 1)?, part(8, 2, 0)?, part(10, 2, 0)?, part(12, 2, 0)?);
    let rest = &t[digits.len()..];
    let offset = match rest.chars().next() {
        Some(sign @ ('+' | '-')) => {
            let numbers: Vec<i64> =
                rest[1..].split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).take(2).filter_map(|p| p.parse().ok()).collect();
            let minutes = numbers.first().copied().unwrap_or(0) * 60 + numbers.get(1).copied().unwrap_or(0);
            if sign == '-' { -minutes } else { minutes }
        }
        _ => 0,
    };
    let date = chrono::NaiveDate::from_ymd_opt(year, month, day)?.and_hms_opt(hour, minute, second.min(59))?;
    let utc = date.and_utc().timestamp_millis() - offset * 60_000;
    Some(utc as f64)
}

/// The `Date` the document's `/Info` `key` gives, or `undefined` when it has none that reads.
fn date(ctx: &mut Context, key: &str) -> JsResult<JsValue> {
    let Some(ms) = pdf_date_millis(&info(ctx, key)?) else { return Ok(JsValue::undefined()) };
    let date = JsDate::new(ctx);
    date.set_time(JsValue::from(ms), ctx)?;
    Ok(date.into())
}

fn creation_date_get(_: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    date(ctx, "creationdate")
}

fn mod_date_get(_: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    date(ctx, "moddate")
}

/// `this.path`: the file's name under `/`. Where the file is kept is not told to scripts.
fn path_get(_: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(s(&format!("/{}", host(ctx)?.borrow().doc.file_name)))
}

/// A page number argument: a whole number of a page of the document.
fn page_arg(ctx: &mut Context, v: &JsValue, what: &str) -> JsResult<usize> {
    let pages = host(ctx)?.borrow().doc.num_pages;
    let n = if v.is_undefined() { 0.0 } else { v.to_number(ctx)? };
    if !n.is_finite() || n < 0.0 || n.fract() != 0.0 || n >= pages as f64 {
        return Err(error(format!("{what}: page {n} is not a page of the document")));
    }
    Ok(n as usize)
}

/// The words of `page`, read once a run; a page that can't be read has none.
fn words(ctx: &mut Context, page: usize) -> JsResult<std::sync::Arc<Vec<String>>> {
    let words = host(ctx)?.borrow().doc.words.clone();
    Ok(words.page(page))
}

/// `this.getPageNumWords(nPage)`.
fn get_page_num_words(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let page = page_arg(ctx, &arg(args, 0), "getPageNumWords")?;
    Ok(JsValue::from(words(ctx, page)?.len() as f64))
}

/// Takes the punctuation off both ends of `word`, as `bStrip` asks.
fn stripped(word: &str) -> &str {
    word.trim_matches(|c: char| !c.is_alphanumeric())
}

/// `this.getPageNthWord(nPage, nWord, bStrip)`: the word, without punctuation at its ends unless `bStrip` is false.
fn get_page_nth_word(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let page = page_arg(ctx, &arg(args, 0), "getPageNthWord")?;
    let n = if arg(args, 1).is_undefined() { 0.0 } else { arg(args, 1).to_number(ctx)? };
    let strip = arg(args, 2).is_undefined() || arg(args, 2).to_boolean();
    let words = words(ctx, page)?;
    if !n.is_finite() || n < 0.0 || n.fract() != 0.0 || n >= words.len() as f64 {
        return Err(error(format!("getPageNthWord: page {page} has no word {n}")));
    }
    let word = words.get(n as usize).map(String::as_str).unwrap_or_default();
    Ok(s(if strip { stripped(word) } else { word }))
}

/// The kind of field `addField`'s `cFieldType` names.
fn field_kind(t: &str) -> Option<NewFieldKind> {
    Some(match t {
        "text" => NewFieldKind::Text,
        "button" => NewFieldKind::Button,
        "checkbox" => NewFieldKind::CheckBox,
        "radiobutton" => NewFieldKind::Radio,
        "combobox" => NewFieldKind::Combo,
        "listbox" => NewFieldKind::List,
        "signature" => NewFieldKind::Signature,
        _ => return None,
    })
}

/// `this.addField(cName, cFieldType, nPageNum, oCoords)`. The field is made when the script has
/// ended, so this returns `null`; a later script finds it with `getField`.
fn add_field(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    // `({ cName, cFieldType, nPageNum, oCoords })` names its arguments.
    let named = arg(args, 0).as_object().filter(|o| !o.is_array());
    let get = |ctx: &mut Context, i: usize, key: &str| -> JsResult<JsValue> {
        match &named {
            Some(o) => o.get(JsString::from(key), ctx),
            None => Ok(arg(args, i)),
        }
    };
    let name = text(&get(ctx, 0, "cName")?, ctx)?;
    let kind_name = text(&get(ctx, 1, "cFieldType")?, ctx)?;
    let page_value = get(ctx, 2, "nPageNum")?;
    let page = page_arg(ctx, &page_value, "addField")?;
    let coords = get(ctx, 3, "oCoords")?;
    if name.is_empty() || name.len() > 1024 || name.starts_with('.') || name.ends_with('.') || name.contains("..") {
        return Err(error(format!("addField: {name:?} is not a field name")));
    }
    let kind = field_kind(&kind_name).ok_or_else(|| error(format!("addField: {kind_name:?} is not a field type")))?;
    let coords = crate::host::strings(&coords, ctx)?;
    let numbers: Vec<f64> = coords.iter().filter_map(|c| c.trim().parse().ok()).collect();
    let [x0, y0, x1, y1] = <[f64; 4]>::try_from(numbers).map_err(|_| error("addField: oCoords must be four numbers"))?;
    if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) || (x1 - x0).abs() < 1.0 || (y1 - y0).abs() < 1.0 {
        return Err(error("addField: oCoords must be a rectangle of at least one point each way"));
    }
    let shared = host(ctx)?;
    let mut h = shared.borrow_mut();
    if h.requests.iter().filter(|r| matches!(r, Request::AddField { .. } | Request::RemoveField(_))).count() >= MAX_FIELD_EDITS {
        return Err(error(format!("a script may add or remove at most {MAX_FIELD_EDITS} fields")));
    }
    if h.fields.iter().any(|f| f.name == name) || h.requests.iter().any(|r| matches!(r, Request::AddField { name: n, .. } if *n == name)) {
        return Err(error(format!("addField: there is already a field named {name}")));
    }
    // oCoords are in the page's user space as Acrobat shows it, rotated (as getPageBox gives them):
    // upper left corner, then lower right.
    let crop = h.doc.page_boxes.get(page).map_or([0.0; 4], |b| b[1]);
    let rotation = h.doc.page_rotations.get(page).copied().unwrap_or(0);
    let rect = crate::unrotate_rect([x0.min(x1), y0.max(y1), x0.max(x1), y0.min(y1)], crop, rotation);
    h.request(Request::AddField { name: name.clone(), kind, page, rect });
    h.print(format!("addField: {name} is added when the script ends; this script can't change it yet"));
    Ok(JsValue::null())
}

/// `this.removeField(cName)`: the field and every widget of it, when the script has ended.
fn remove_field(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let name = text(&arg(args, 0), ctx)?;
    let shared = host(ctx)?;
    let mut h = shared.borrow_mut();
    if !h.fields.iter().any(|f| f.name == name) {
        return Err(error(format!("removeField: there is no field named {name}")));
    }
    if h.requests.iter().filter(|r| matches!(r, Request::AddField { .. } | Request::RemoveField(_))).count() >= MAX_FIELD_EDITS {
        return Err(error(format!("a script may add or remove at most {MAX_FIELD_EDITS} fields")));
    }
    h.request(Request::RemoveField(name));
    Ok(JsValue::undefined())
}

/// Installs the properties and methods on the document (the global object).
pub(crate) fn install(ctx: &mut Context) -> JsResult<()> {
    type Getter = fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>;
    let rw: [(&str, Getter, Getter); 4] = [
        ("author", author_get, author_set),
        ("title", title_get, title_set),
        ("subject", subject_get, subject_set),
        ("keywords", keywords_get, keywords_set),
    ];
    let global = ctx.global_object();
    for (name, get, set) in rw {
        let (get, set) = (function(ctx, NativeFunction::from_fn_ptr(get)), function(ctx, NativeFunction::from_fn_ptr(set)));
        global.define_property_or_throw(JsString::from(name), PropertyDescriptor::builder().get(get).set(set).configurable(true), ctx)?;
    }
    let ro: [(&str, Getter); 5] =
        [("creator", creator_get), ("producer", producer_get), ("creationDate", creation_date_get), ("modDate", mod_date_get), ("path", path_get)];
    for (name, get) in ro {
        let get = function(ctx, NativeFunction::from_fn_ptr(get));
        global.define_property_or_throw(JsString::from(name), PropertyDescriptor::builder().get(get).configurable(true), ctx)?;
    }
    let methods: [(&str, usize, Getter); 4] = [
        ("getPageNumWords", 1, get_page_num_words),
        ("getPageNthWord", 3, get_page_nth_word),
        ("addField", 4, add_field),
        ("removeField", 1, remove_field),
    ];
    for (name, len, f) in methods {
        ctx.register_global_callable(JsString::from(name), len, NativeFunction::from_fn_ptr(f))?;
    }
    Ok(())
}
