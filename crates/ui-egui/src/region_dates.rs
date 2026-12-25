//! The short date of the system's region, as a Fill & Sign date format (upstream #2664).

use craft_i18n::{CalendarDate, DateFormat, DateLength, DateStyle, DateTime, Digits, Region};

/// The system region's short date with a four-digit year (`dd/mm/yyyy`); `None` where it isn't made of
/// numbers alone or has no Gregorian day.
pub(crate) fn system_short_date() -> Option<String> {
    short_date(&Region::system())
}

/// How `region` writes two known days tells the order, the marks between and whether it pads with zeros.
fn short_date(region: &Region) -> Option<String> {
    let dates = DateFormat::new(region).with_digits(Digits::Latin);
    let written = |month, day| {
        let at = DateTime { date: CalendarDate::new(2033, month, day)?, hour: 0, minute: 0, second: 0 };
        Some(dates.format(at, DateStyle { date: Some(DateLength::Short), time: None }))
    };
    let (long, short) = (written(11, 22)?, written(4, 5)?);
    let pad = |code: &str, padded: &str| if short.contains(padded) { code.repeat(2) } else { code.to_string() };
    let format = long.replace("2033", "33").replace("33", "yyyy").replace("22", &pad("d", "05")).replace("11", &pad("m", "04"));
    let whole = ["yyyy", "m", "d"].iter().all(|code| format.contains(code));
    let plain = format.chars().all(|c| matches!(c, 'y' | 'm' | 'd' | '.' | '/' | '-' | ' '));
    (whole && plain).then_some(format)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_write_the_day_in_their_own_order() {
        let of = |tag: &str| short_date(&Region::from_tag(tag));
        assert_eq!(of("en-US").as_deref(), Some("m/d/yyyy"));
        assert_eq!(of("en-GB").as_deref(), Some("dd/mm/yyyy"));
        assert_eq!(of("pt-BR").as_deref(), Some("dd/mm/yyyy"));
        assert_eq!(of("de-DE").as_deref(), Some("dd.mm.yyyy"));
        assert_eq!(of("sq-XK").as_deref(), Some("d.m.yyyy"));
        assert_eq!(of("sv-SE").as_deref(), Some("yyyy-mm-dd"));
        for tag in ["ar-EG", "th-TH", "ja-JP", "fa-IR", "C", "hr-HR"] {
            assert!(of(tag).is_none_or(|f| pdfcraft_engine::dates::check_date_format(&f).is_ok()), "{tag}");
        }
    }

    /// The system's format counts until one is picked, also over the US one an earlier version saved unasked.
    #[test]
    fn a_picked_format_wins_over_the_systems() {
        let mut app = crate::PdfCraftApp::for_unit_tests();
        app.session.set_default_date_format("dd.mm.yyyy");
        let saved = |format: &str, picked: Option<bool>| {
            let mut s = crate::app::settings::PdfCraftSettings::default();
            s.view.date_format = Some(format.into());
            s.view.date_format_picked = picked;
            s
        };
        app.apply_settings(&saved("m/d/yyyy", None));
        assert_eq!((app.session.date_format(), app.session.picked_date_format()), ("dd.mm.yyyy", None));
        app.apply_settings(&saved("m/d/yyyy", Some(true)));
        assert_eq!(app.session.picked_date_format(), Some("m/d/yyyy"));
        app.apply_settings(&saved("d mmm yyyy", None));
        assert_eq!(app.session.date_format(), "d mmm yyyy");
    }
}
