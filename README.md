<p align="center">
  <img src="assets/app-icon/hicolor/256x256/apps/io.github.whatsthatbrother.BrotherPdfly.png" width="128" height="128" alt="Brother pdfly icon: a white page with a blue letter b on a blue tile">
</p>

<h1 align="center">Brother pdfly</h1>

<p align="center">
  <b>The PDF app of Brother Workly Office.</b><br>
  Read, comment, fill and sign, organize, combine, split and secure PDFs in a fast native app.<br>
  Offline, private, no account and no telemetry. Windows · Linux · macOS · FreeBSD · the web
</p>

<p align="center">
  <a href="https://whatsthatbrother.github.io/workly/">Brother Workly Office</a> ·
  <a href="https://github.com/whatsthatbrother/brother-pdfly/releases">Downloads</a> ·
  <a href="https://github.com/whatsthatbrother/brother-pdfly/issues">Report a problem</a>
</p>

<p align="center">
  <img src="docs/images/pdfcraft-viewer.png" alt="Brother pdfly with the showcase PDF open, the Comments mode selected and threaded comments on the right" width="100%">
</p>

<table>
<tr>
<td width="50%"><img src="docs/images/pdfcraft-dark.png" alt="The dark theme with a code listing page and the comments panel"></td>
<td width="50%"><img src="docs/images/pdfcraft-organize.png" alt="Organize pages: a grid of page thumbnails with three pages selected"></td>
</tr>
<tr>
<td align="center"><sub>Dark theme</sub></td>
<td align="center"><sub>Organize pages</sub></td>
</tr>
</table>

---

## What it does

- **Read:** sharp rendering at any zoom, continuous, single and two-up layouts, full screen and a Read mode, light and dark themes.
- **Find and copy:** search as you type, text that copies in reading order (columns, right-to-left, CJK).
- **Organize:** rotate, delete, move, insert, extract and split pages; combine files.
- **Comment, fill and sign:** annotations, interactive forms (AcroForm, XFA), digital signatures (PAdES).
- **Secure:** open password-protected files, set passwords and permissions, redact for real.
- **Convert:** export to Word (.docx), RTF and HTML; create PDFs from images and text; OCR scanned pages; PDF/A.
- **OCR in Albanian and Macedonian:** with [Tesseract](https://github.com/tesseract-ocr/tesseract) installed (and its `sqi` / `mkd` language data), Recognize text reads ë, ç and Cyrillic correctly. Choose the Tesseract engine and the language in the dialog; Brother pdfly finds `tesseract` on the PATH, or at the path in the `PDFCRAFT_TESSERACT` environment variable (on Windows, the full path to `tesseract.exe`).
- **Automate:** `brother-pdfly-cli` runs every feature headless, and an opt-in MCP server lets AI agents use it inside folders you choose.
- **Languages:** English and many more, Albanian (`sq`) included, when built with the translation catalogs.

## Build

Rust 1.95 or newer.

```sh
cargo build --release -p pdfcraft -p pdfcraft-cli
# binaries: target/release/brother-pdfly and target/release/brother-pdfly-cli
```

For the interface translations (Albanian and the others), check out
[storytold/craft-i18n](https://github.com/storytold/craft-i18n) at the commit in `craft-i18n.rev` and point
`CRAFT_I18N_DIR` at it before building. Without it the interface is English only.

On Windows the signature crate builds aws-lc, which needs CMake and NASM (or its prebuilt option).
Installers: `packaging/windows/package.ps1` (MSI and portable zip), `packaging/linux/package.sh`,
`packaging/macos/package.sh`. More in [docs/development.md](docs/development.md).

## Where things are

- `crates/brand`: the product's name, IDs, folders, links and update policy. Change the identity here only.
- `crates/ui-egui`: the interface (theme tokens in `src/theme.rs`).
- `crates/engine`, `crates/automation`: the commands shared by the app, the CLI and MCP.
- The other `crates/*`: the PDF engine (object layer, rendering, forms, signatures, redaction, export...).

## Credits and licence

Brother pdfly is built on **[PdfCraft](https://github.com/storytold/pdfcraft)** by the ArtCraft Team and
the PdfCraft contributors. It is not made, endorsed or supported by them. What was changed is listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option, like PdfCraft.
Bundled fonts, icons and models keep their own licences: see [NOTICE](NOTICE) and [ATTRIBUTION.md](ATTRIBUTION.md).
