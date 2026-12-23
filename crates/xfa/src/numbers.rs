//! Number pictures (`num{$z,zz9.99}`, `num.currency{}`; XFA 3.3, "Picture Clause Specification")
//! as the number format an Acrobat form field has, so a numeric field shows `$1,234.50` rather than
//! the `1234.50000000` its data holds (upstream report #5820).

use std::collections::HashMap;

use crate::picture::alternatives;
use crate::xml::Node as XmlNode;

/// The arguments of Acrobat's `AFNumber_Format`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NumberFormat {
    pub decimals: u8,
    /// 0: `1,234.56`; 1: `1234.56`; 2: `1.234,56`; 3: `1234,56`.
    pub separators: u8,
    /// Negative numbers in parentheses rather than with a minus sign.
    pub parentheses: bool,
    /// The currency sign, with the space beside it if it has one.
    pub currency: String,
    pub currency_first: bool,
}

/// What a form's `localeSet` packet says of one locale's numbers.
#[derive(Clone, Debug, Default)]
struct Locale {
    /// `numeric`, `currency` and `percent` pictures by name.
    patterns: HashMap<String, String>,
    decimal: Option<String>,
    grouping: Option<String>,
    currency: Option<String>,
}

/// The locales a form defines, by name.
#[derive(Clone, Debug, Default)]
pub(crate) struct Locales(HashMap<String, Locale>);

/// Most locales read.
const MAX_LOCALES: usize = 500;

impl Locales {
    /// The locales in the `localeSet` packet below `root`, the form's XDP.
    pub(crate) fn read(root: XmlNode) -> Self {
        let is = |n: &XmlNode, name: &str| n.is_element() && n.tag_name().name() == name;
        let Some(set) = root.children().find(|n| is(n, "localeSet")) else { return Self::default() };
        let mut out = HashMap::new();
        for l in set.children().filter(|n| is(n, "locale")).take(MAX_LOCALES) {
            let Some(name) = l.attribute("name") else { continue };
            let named = |list: &str, item: &str| -> HashMap<String, String> {
                let list = l.children().find(|n| is(n, list));
                let items = list.iter().flat_map(|n| n.children()).filter(|n| is(n, item));
                items.filter_map(|n| Some((n.attribute("name")?.to_string(), n.text()?.to_string()))).collect()
            };
            let symbols = named("numberSymbols", "numberSymbol");
            out.insert(
                name.to_ascii_lowercase(),
                Locale {
                    patterns: named("numberPatterns", "numberPattern"),
                    decimal: symbols.get("decimal").cloned(),
                    grouping: symbols.get("grouping").cloned(),
                    currency: named("currencySymbols", "currencySymbol").remove("symbol"),
                },
            );
        }
        Self(out)
    }

    /// The format the display picture `picture` asks for in a field of the locale `name` (none: the
    /// reader's own, taken as US English). `None` for one Acrobat's format can't show faithfully,
    /// and for a locale other than English that the form doesn't define: the value then shows as
    /// it is stored.
    pub(crate) fn format(&self, picture: &str, name: Option<&str>) -> Option<NumberFormat> {
        let clauses = alternatives(picture);
        let first = clauses.first()?.trim();
        let (category, body) = match first.split_once('{') {
            Some((category, rest)) => (category.trim(), rest.strip_suffix('}')?),
            None => ("num", first),
        };
        // `num(de_DE){…}` and `num.currency(de_DE){}` name their own locale.
        let (category, name) = match category.split_once('(') {
            Some((category, own)) => (category, Some(own.strip_suffix(')')?)),
            None => (category, name),
        };
        let name = name.unwrap_or("en_US").to_ascii_lowercase();
        let locale = self.0.get(&name);
        if locale.is_none() && !(name == "en" || name.starts_with("en_us")) {
            return None;
        }
        let pattern = |key: &str, usual: &str| locale.and_then(|l| l.patterns.get(key).cloned()).unwrap_or_else(|| usual.to_string());
        let resolved = match category {
            "num" if !body.trim().is_empty() => body.to_string(),
            "num.currency" => pattern("currency", "$z,zz9.99|($z,zz9.99)"),
            "num.integer" => pattern("integer", "z,zz9"),
            _ => return None,
        };
        let mut parts = alternatives(&resolved);
        if category == "num" {
            parts.extend(clauses.get(1).and_then(|c| c.trim().strip_prefix("num{")).and_then(|c| c.strip_suffix('}')));
        }
        let shown = parts.first()?.trim();
        // A second picture is for negative numbers: only the first one in parentheses is known.
        let parentheses = match parts.as_slice() {
            [_] => false,
            [_, negative] => inside_parentheses(negative.trim()) == Some(shown),
            _ => return None,
        };
        if parts.len() == 2 && !parentheses {
            return None;
        }
        let (shown, parentheses) = match inside_parentheses(shown) {
            Some(inner) => (inner, true),
            None => (shown, parentheses),
        };
        let mut format = digits(shown)?;
        format.parentheses = parentheses;
        if let Some(l) = locale {
            let grouped = format.separators == 0;
            format.separators = match (l.decimal.as_deref().unwrap_or("."), l.grouping.as_deref().unwrap_or(",")) {
                (".", ",") if grouped => 0,
                (",", ".") if grouped => 2,
                (".", _) if !grouped => 1,
                (",", _) if !grouped => 3,
                _ => return None,
            };
            if !format.currency.is_empty()
                && let Some(sign) = &l.currency
            {
                format.currency = format.currency.replace('$', sign);
            }
        }
        Some(format)
    }
}

fn inside_parentheses(s: &str) -> Option<&str> {
    s.strip_prefix('(')?.strip_suffix(')')
}

/// The format of a picture of digits, a radix point, grouping commas, a currency sign and a minus
/// sign. Anything else (words, exponents, digits that show only when they aren't zero after the
/// point, leading zeros) is not one.
fn digits(picture: &str) -> Option<NumberFormat> {
    let mut rest = picture;
    let mut out = NumberFormat { currency_first: true, ..NumberFormat::default() };
    rest = rest.strip_prefix(['s', '-']).unwrap_or(rest);
    if let Some(after) = rest.strip_prefix('$') {
        let digits = after.trim_start();
        out.currency = format!("${}", " ".repeat((after.len() - digits.len()).min(1)));
        rest = digits;
    } else if let Some(before) = rest.strip_suffix('$') {
        let digits = before.trim_end();
        out.currency = format!("{}$", " ".repeat((before.len() - digits.len()).min(1)));
        out.currency_first = false;
        rest = digits;
    }
    let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    if whole.is_empty() || !fraction.chars().all(|c| c == '9') {
        return None;
    }
    out.decimals = u8::try_from(fraction.len()).ok().filter(|d| *d <= 10)?;
    let groups: Vec<&str> = whole.split(',').collect();
    let is_digits = |g: &&str| g.chars().all(|c| matches!(c, 'z' | 'Z' | '9'));
    let even = groups.iter().skip(1).all(|g| g.len() == 3);
    if !groups.iter().all(is_digits) || !even || whole.matches('9').count() > 1 {
        return None;
    }
    out.separators = u8::from(groups.len() == 1);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locales() -> Locales {
        let xml = r#"<xdp><localeSet>
            <locale name="en_US"><numberPatterns><numberPattern name="currency">$z,zz9.99|($z,zz9.99)</numberPattern></numberPatterns></locale>
            <locale name="de_DE"><numberPatterns><numberPattern name="currency">z,zz9.99 $</numberPattern></numberPatterns>
              <numberSymbols><numberSymbol name="decimal">,</numberSymbol><numberSymbol name="grouping">.</numberSymbol></numberSymbols>
              <currencySymbols><currencySymbol name="symbol">€</currencySymbol></currencySymbols></locale>
        </localeSet></xdp>"#;
        Locales::read(crate::xml::Document::parse(xml).unwrap().root_element())
    }

    #[test]
    fn number_pictures_become_acrobat_number_formats() {
        let l = locales();
        let show = |picture: &str, name: Option<&str>| {
            l.format(picture, name).map(|f| {
                let money = if f.currency_first { format!("{}#", f.currency) } else { format!("#{}", f.currency) };
                format!("{money} {} {}{}", f.decimals, f.separators, if f.parentheses { " ()" } else { "" })
            })
        };
        assert_eq!(show("num{z,zz9}", None).as_deref(), Some("# 0 0"));
        assert_eq!(show("num{zzz9.99}", None).as_deref(), Some("# 2 1"));
        assert_eq!(show("num{$z,zzz,zz9.99}", Some("en_US")).as_deref(), Some("$# 2 0"));
        assert_eq!(show("num{($z,zz9.99)}", None).as_deref(), Some("$# 2 0 ()"));
        assert_eq!(show("num.currency{}", Some("en_US")).as_deref(), Some("$# 2 0 ()"));
        assert_eq!(show("num.currency{}", Some("de_DE")).as_deref(), Some("# € 2 2"));
        assert_eq!(show("num{zzz9.9}", Some("de_DE")).as_deref(), Some("# 1 3"));
        // What the format can't say is left as stored: optional decimals, leading zeros, words, a
        // locale nothing is known of, another category.
        for picture in ["num{z,zz9.zz}", "num{0009}", "num{99999}", "num{z,zz9 'pcs'}", "num{z,zz9.99E}", "text{999}", "num{}", "num.percent{}"] {
            assert_eq!(show(picture, None), None, "{picture}");
        }
        assert_eq!(show("num{z,zz9}", Some("fr_FR")), None);
    }

    /// The field's picture is read in the locale of the container around it.
    #[test]
    fn a_numeric_field_takes_the_format_of_its_picture() {
        let xml = r#"<xdp><template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform name="f" locale="de_DE">
              <field name="a"><ui><numericEdit/></ui><format><picture>num{z,zz9.99}</picture></format></field>
              <field name="b"><ui><textEdit/></ui><format><picture>num{z,zz9.99}</picture></format></field></subform></template>
            <localeSet><locale name="de_DE"><numberSymbols><numberSymbol name="decimal">,</numberSymbol>
              <numberSymbol name="grouping">.</numberSymbol></numberSymbols></locale></localeSet></xdp>"#;
        let (tpl, _) = crate::parse::parse(xml).unwrap();
        let formats: Vec<_> = crate::data::fields_with_som(&tpl).into_iter().map(|(_, f)| f.number_format.as_ref().map(|n| n.separators)).collect();
        assert_eq!(formats, [Some(2), None]);
    }
}
