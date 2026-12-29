# Third-party notices

Brother Pdfly is part of **Brother Workly Office**. It is a modified version of
**PdfCraft** (<https://github.com/storytold/pdfcraft>).

| | |
|---|---|
| Upstream | PdfCraft 0.23.1, taken up to commit `8778116e1c3861c8e5f0a4448ae739941ef7b6c8` (2026-12-27) |
| Upstream copyright | Copyright (c) 2026 ArtCraft Team and the PdfCraft contributors |
| Upstream licence | MIT OR Apache-2.0, at your option ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)) |
| Brother Pdfly licence | the same: MIT OR Apache-2.0, at your option |

Both licence texts and PdfCraft's [NOTICE](NOTICE) are kept unchanged in meaning. The per-file list of
bundled third-party material (fonts, icons, models; author, source, licence, SHA-256) is in
[ATTRIBUTION.md](ATTRIBUTION.md), generated from [ATTRIBUTION.toml](ATTRIBUTION.toml).

Beside what the per-file list names: the QR codes are made with `qrcodegen` (MIT) and the Data Matrix codes with `datamatrix`
(MIT OR Apache-2.0), both unmodified; the PDF417 patterns are data from the `pdf417` crate (MIT,
[licenses/pdf417-LICENSE.txt](licenses/pdf417-LICENSE.txt)).

Brother Pdfly is not made, endorsed or supported by the ArtCraft Team. It ships none of the ArtCraft
trademarks: the ArtCraft name, wordmark and logos (PdfCraft's `docs/brand/`) were removed, as their
licence requires of modified versions.

## Modifications

Apache-2.0 §4(b) asks that modified files carry a notice that they were changed. Brother Pdfly's
changes against the upstream commit above are:

**Product identity (Phase 2: rebrand)**

- New crate `crates/brand` (`pdfcraft-brand`): the single place for the product name, IDs, folder
  names, web links and update policy.
- Product name, window titles, About dialog, home screen, Help menu, CLI help and `--version`, MCP
  server info, written-file metadata (PDF `/Producer`, signature `/Prop_Build`, DOCX/RTF generator,
  print job name) now say Brother Pdfly.
- Binaries renamed: `brother-pdfly` (desktop) and `brother-pdfly-cli`. Internal crate names
  (`pdfcraft-*`) are kept so upstream fixes merge cleanly.
- App ID `io.github.whatsthatbrother.BrotherPdfly`; settings, recovery, dictionary and clipboard
  folders are Brother Pdfly's own (`Brother Pdfly` / `brother-pdfly` / `BrotherPdflyData`). PdfCraft's
  and PrintCraft's folders are never read, moved or written.
- Translations: the craft-i18n catalogs are rebranded when they load (`crates/ui-egui/src/i18n.rs`,
  `branded_catalog`), so every existing translation, Albanian included, keeps working.
- Removed: the ArtCraft community card, the Discord button and `help.discord` command, the ArtCraft
  logos and the screenshot that showed them. Added `help.report_problem`.
- Self-update reads Brother Pdfly's own releases on GitHub (`pdfcraft_ui_egui::UPDATE_APP`), never PdfCraft's.
- New app icon (original artwork, MIT OR Apache-2.0) in `assets/app-icon/`; `packaging/icons.sh`
  also works with `rsvg-convert` and writes the `.icns` without macOS.
- Packaging: Windows MSI (new UpgradeCode, manufacturer, registry keys, install folder
  `Brother Workly Office\Brother Pdfly`), Linux desktop entry, AppStream and deb/rpm metadata, macOS
  bundle name, FreeBSD archive names.

**Interface (Phase 3: redesign)**

- Own design theme `assets/theme/brother-pdfly.json` ("Brother blue" accent, cool neutrals) in
  place of the framework's Graphite, contrast-checked in light and dark by a test.
- Mode strip: All tools · Comments · Organize pages · Edit · Fill & Sign · Security · Convert
  (new `Mode::Comment`, `Mode::Organize`, `Mode::Protect`; each opens its tool panel). The strip
  shows Organize pages while the page grid is open.
- The showcase document (`assets/demo/showcase.html`, `xtask/src/demo_pdf`) names Brother Pdfly.
- `crates/ui-egui/examples/shot.rs` installs the interface runtime, so headless screenshots run.

**Phase 4: fixes and hardening**

- Messages from the engine crates that people see (signatures, OCR, optimizer, accessibility,
  measurements, redaction, XFA, comments, image crops) name Brother Pdfly.
- The default AI-agents folder is `Documents/Brother Workly Office/Agents/Brother Pdfly`, not
  the shared library's `Documents/ArtCraft/Agents/...`.
- Recovered documents are marked on their tabs (clock icon and tooltip) until saved or closed.
- Menus and the command palette mark the active row with the hover tint and the row's own ink
  (`CommandHighlight::Hover`), so a row's path and shortcut stay readable; the light hover tint is
  a step darker so the active row shows.
- The side panels have three tabs (Comments, Pages, Layers) and a More menu in place of the icon column; the
  view controls are in the status bar, where the page box fits the longest page label.
- OCR through Tesseract offers Albanian (`sq` → `sqi`) and Macedonian (`mk` → `mkd`).
- The Swiss paper layout: paper colours in the light theme, the Brother Workly Office mark in the
  title bar, the menus and the modes on two rows, a status bar, the All tools list in groups.
- `vendor/craft-update` takes updates from Brother Pdfly's own releases by their checksum, and `vendor/egui-wgpu-0.37`
  draws faster on Windows' software renderer (vendor/README.md lists the changes in both).
- The window's buttons: `vendor/winit-fork` and `vendor/craft-ui-shell` (vendor/README.md lists the changes in both). The About
  window names the app, its author and its licences; the list of the original project's contributors and AI models is left out
  of it, and stays in `contributors/`.
- Fixes for bugs reported to the original project (redaction, saving, forms, comments, printing in a process of its
  own on Windows; `docs/gaps.md` gap 6 lists them) and a limit on the lines of one curve in `vendor/vello_common`.
- `vendor/hayro-interpret`, `vendor/hayro-syntax` and `vendor/craft-pdf` repair files and fonts the shared copies lost, and
  share one memory allowance between images (vendor/README.md); PDF/X pages are drawn with overprint
  (`crates/render/src/raster/overprint.rs`).
- `vendor/zbus` ignores what it doesn't know in a D-Bus message, a security fix (vendor/README.md).
- On screen, small upright text is fitted to the rows of pixels (`vendor/hayro/src/screen_text.rs`).
- The menus no longer rebuild their model on frames whose only input is pointer movement, and
  command lookups use an index (`pdfcraft_engine::commands::command`).
- New app `apps/workly-setup` (Brother Workly Office Setup), written for Brother Pdfly; not part of
  PdfCraft.

**Not rebranded on purpose**

- The upstream nightly channel (`ai.storyteller.pdfcraft.nightly`, `pdfcraft-nightly*` icons): it is tied to the upstream `craft-nightly` service and Brother Pdfly does not ship it; its
  packaging scripts are removed.
- Test fixtures and some identifiers (`PdfCraftApp`, the `pdfcraft-*` crates) keep the PdfCraft name.
- Content-stream markers such as `%PdfCraft` that the engine uses to recognise its own edits.
