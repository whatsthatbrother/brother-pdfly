//! A date field's calendar under the field, as the framework's `CalendarPopover`.

use craft::ui::contract::overlay::{Anchor, Dismiss};
use craft::ui::contract::{Bind, ShowContainer as _};
// PLAN: assumed `craft::ui::pickers` re-exports `CalendarPopover`, `DatePrecision` and `PickedDate`.
use craft::ui::pickers::{CalendarPopover, DatePrecision, PickedDate};
use craft::ui::runtime::focus::{FocusPolicy, Initial};
use egui::Rect;
use pdfcraft_engine::form_scripts::{DateTime, format_date, parse_date};

/// `text`'s date, as the calendar shows it: in `year` when the format has none (#6902).
fn picked_date(text: &str, fmt: &str, year: i32) -> Option<PickedDate> {
    let mut d = parse_date(text, fmt)?;
    // 29 February stays in the leap year it was read in.
    if !fmt.contains('y') && (d.m, d.d) != (2, 29) {
        d.y = year;
    }
    Some(PickedDate::day(d.y, u8::try_from(d.m).ok()?, u8::try_from(d.d).ok()?))
}

/// The calendar of a date field with format `fmt`, hung from `rect` and open while `open` is true. A day picked comes
/// back written in the field's own format, so the caller commits it. Today comes from the session clock; the
/// words follow the interface language.
pub(super) fn calendar(ui: &mut egui::Ui, rect: Rect, text: &str, fmt: &str, today: (i64, u32, u32), open: &mut bool) -> Option<String> {
    let year = i32::try_from(today.0).unwrap_or(1970);
    let before = picked_date(text, fmt, year);
    let mut picked = before;
    let today = PickedDate::day(year, u8::try_from(today.1).unwrap_or(1), u8::try_from(today.2).unwrap_or(1));
    CalendarPopover::new("Calendar", Bind::bound(&mut *open), Bind::bound(&mut picked))
        .precisions(&[DatePrecision::Day])
        .first_weekday(craft::i18n::Weekday::Sunday)
        .today(today)
        .overlay(|overlay| {
            overlay
                .anchor(Anchor::Rect(rect))
                .focus(FocusPolicy::POPUP.trap(false).restore(false).initial(Initial::KeepAnchor))
                .dismiss(Dismiss::new().focus_left(false))
        })
        .show(ui, |_, _| {});
    if picked == before {
        return None;
    }
    let Some(PickedDate { year, month: Some(m), day: Some(d), .. }) = picked else { return None };
    Some(format_date(DateTime { y: year, m: u32::from(m), d: u32::from(d), hh: 0, mm: 0, ss: 0 }, fmt))
}

#[cfg(test)]
mod tests {
    use super::picked_date;

    /// #6902: a date without a year opens its calendar on this year, not on 2000.
    #[test]
    fn a_date_without_a_year_is_of_this_year() {
        let year = |text: &str, fmt: &str| picked_date(text, fmt, 2026).map(|d| (d.year, d.month, d.day));
        assert_eq!(year("5/14", "m/d"), Some((2026, Some(5), Some(14))));
        assert_eq!(year("5/14/2019", "m/d/yyyy"), Some((2019, Some(5), Some(14))));
        assert_eq!(year("2/29", "m/d").map(|d| (d.1, d.2)), Some((Some(2), Some(29))));
    }
}
