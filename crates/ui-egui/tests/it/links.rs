//! Web links: the About dialog shows the credits, and no upstream community branding is shown.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::PdfCraftApp;

fn harness(setup: impl FnOnce(&mut PdfCraftApp) + 'static) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            setup(&mut app);
            app
        }
    });
    h.run_steps(4);
    h
}

/// Brother Pdfly carries none of the upstream community's branding: no ArtCraft card on the home
/// screen and no Discord button in the title bar.
#[test]
fn home_and_title_bar_carry_no_upstream_community_branding() {
    let h = harness(|_| {});
    for label in ["Join the ArtCraft community", "Join our Discord", "Join the ArtCraft Discord", "Discord", "ArtCraft website"] {
        assert!(h.query_by_label(label).is_none(), "{label} is gone");
    }
    assert!(h.query_by_label(&format!("Welcome to {}", pdfcraft_brand::NAME)).is_some(), "the home screen greets with the new name");
}

/// Runs frames until the node labelled `label` exists and has stopped moving, then returns it. A table row is named by
/// its first cell, so a name may be the row's and its cell's: the first (outer) node is the one returned.
///
/// The About dialog is a modal centred on its own size, and switching tabs changes that size, so
/// for a few frames afterwards the modal grows and recentres and every control in it moves. A
/// fixed number of frames is a guess at how long that takes: it was too few after the 0.5.0
/// contributors refresh (78 names instead of 5) on some machines, the click on Table landed where
/// the button had been, and the table never opened (#671).
fn settled<'a>(h: &'a mut Harness<'static, PdfCraftApp>, label: &'a str) -> egui_kittest::Node<'a> {
    let mut last = None;
    for _ in 0..60 {
        h.run_steps(1);
        let now = h.query_all_by_label(label).next().map(|n| n.rect());
        if now.is_some() && now == last {
            return h.query_all_by_label(label).next().expect("the node was just found");
        }
        last = now;
    }
    panic!("{label:?} never appeared or never stopped moving");
}

/// The About window names the app, its maker and version, and leads to every page of it and to the licences of its
/// open-source parts; it has no lists of contributors or AI models.
#[test]
fn about_dialog_says_who_made_the_app_and_links_to_its_pages() {
    let mut h = harness(|app| app.set_option(&egui::Context::default(), "dialog", "about").unwrap());
    settled(&mut h, "Copy version info");
    for link in pdfcraft_engine::links::LINKS {
        assert!(h.query_all_by_label(link.label).next().is_some(), "{} is missing", link.label);
    }
    assert!(h.query_all_by_label("Open-source licences").next().is_some());
    assert!(h.query_all_by_label_contains("Diar Fazliu").next().is_some());
    assert!(h.query_all_by_label("Contributors").next().is_none() && h.query_all_by_label("Models").next().is_none());
}

#[test]
fn embedded_mode_hides_web_links() {
    let h = harness(|app| {
        app.embedded = true;
    });
    for link in pdfcraft_engine::links::LINKS {
        assert!(h.query_by_label(link.label).is_none(), "{} is hidden", link.label);
    }
}

#[test]
fn set_option_embedded_configures_flag() {
    let mut app = crate::control::new_app();
    let ctx = egui::Context::default();
    assert!(!app.embedded);
    app.set_option(&ctx, "embedded", "true").unwrap();
    assert!(app.embedded);
    app.set_option(&ctx, "embedded", "off").unwrap();
    assert!(!app.embedded);
    app.set_option(&ctx, "embedded", "1").unwrap();
    assert!(app.embedded);
    app.set_option(&ctx, "embedded", "0").unwrap();
    assert!(!app.embedded);
    app.set_option(&ctx, "embedded", "on").unwrap();
    assert!(app.embedded);
    app.set_option(&ctx, "embedded", "false").unwrap();
    assert!(!app.embedded);
    for value in ["yes", ""] {
        assert!(app.set_option(&ctx, "embedded", value).is_err());
        assert!(!app.embedded, "a refused value leaves the flag unchanged");
    }
}

/// The About window's Copy button puts the version, machine and renderer on the clipboard.
#[test]
fn about_copy_button_puts_the_version_info_on_the_clipboard() {
    let clipboard = crate::support::RecordingClipboard::default();
    let keep = clipboard.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::app_with_clipboard(clipboard);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.set_option(&egui::Context::default(), "dialog", "about").unwrap();
        app.build_commit = Some("c8cf30aa1b2c3d4e5f60".to_owned());
        app.build_date = Some("2026-12-02".to_owned());
        app.build_version = Some(NIGHTLY.to_owned());
        app.renderer = Some("GPU, Test Adapter (Metal, IntegratedGpu)".to_owned());
        app
    });
    assert_eq!(keep.copied(), None);
    settled(&mut h, "Copy version info").click();
    h.run_steps(4);
    let text = keep.copied().expect("Copy wrote to the clipboard");
    let machine = format!("OS: {} {}", std::env::consts::OS, std::env::consts::ARCH);
    let mut from = 0;
    for part in ["Brother Pdfly ", NIGHTLY, "c8cf30aa", "built 2026-12-02", machine.as_str(), "GPU, Test Adapter (Metal, IntegratedGpu)"] {
        let at = text[from..].find(part).unwrap_or_else(|| panic!("{part:?} missing or out of order in {text}"));
        from += at + part.len();
    }
    assert!(text.contains(&format!("\n{machine}\n")), "{text}");
    assert!(text.ends_with("Renderer: GPU, Test Adapter (Metal, IntegratedGpu)"), "{text}");
    assert!(!text.contains("c8cf30aa1"), "only 8 characters of the commit: {text}");
    assert!(text.starts_with(&format!("Brother Pdfly {NIGHTLY} ")), "the app's own version, not the release's: {text}");
}

/// A nightly's version string, which differs from the release version in `Cargo.toml`.
const NIGHTLY: &str = "0.22.0-nightly.20261129.17.1.gabcdef012345";
