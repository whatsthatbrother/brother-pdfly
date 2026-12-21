# Changelog

## Brother Pdfly 0.23.1 — first release (unreleased)

The first version of **Brother Pdfly**, the PDF app of **Brother Workly Office**. It is built on
PdfCraft 0.23.1 (`storytold/pdfcraft@95ca068`, MIT OR Apache-2.0). Everything PdfCraft does is
here; this list is what Brother Pdfly changed. The full list of modifications is in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

### New

- **Brother Workly Office Setup** (`apps/workly-setup`), the suite's installer: choose the apps,
  for yourself or for everyone, the folder and a Desktop shortcut, in English or Albanian. The
  **offline** setup carries the packages; the **online** one downloads only the chosen apps from the
  release and checks each against the SHA-256 it was built with before running it. Apps that are
  not out yet (Slidely, Docly, Sheetly, Notely) are listed as coming soon and cannot be chosen.
- **Swiss paper layout:** the suite mark in the title bar; the menus with the command search in the
  middle and Save and Print at the end; the modes on their own row; a status bar with the page, the
  zoom and the text-recognition language; the All tools list in groups.
- **Faster menus.** Moving through an open menu no longer rebuilds every menu on each pointer move.
- **Albanian and Macedonian OCR.** Recognize text reads Albanian (ë, ç) and Macedonian through
  Tesseract when it and its language data (`sqi`, `mkd`) are installed.
- **Mode strip:** All tools · Comments · Organize · Edit · Fill & Sign · Protect · Convert. Each
  tab opens its own tools. Organize shows as current whenever the page grid is open. Every mode can
  be the default workspace (Preferences).
- **Recovered documents are marked.** A document brought back after an unexpected close shows a
  clock on its tab and says so in the tooltip until you save or close it.
- **Help ▸ Report a problem** opens Brother Pdfly's issue tracker.

### Changed

- **Brother Pdfly design.** The app has its own colours: "Brother blue" with cool neutrals, in
  light and dark. Every text and control colour pair is checked for contrast (4.5:1 for text, 3:1
  for controls) by a test.
- **Menus and the command palette** (Ctrl+K) mark the active row with a tint, so its path and
  shortcut stay readable.
- **Page box:** a page label such as "Cover" shows whole instead of being cut off.
- **Name and identity.** Window titles, About, the home screen, the CLI, MCP and the files the app
  writes (PDF Producer, signatures, Word/RTF exports, print jobs) say Brother Pdfly. The binaries
  are `brother-pdfly` and `brother-pdfly-cli`. The app ID is
  `io.github.whatsthatbrother.BrotherPdfly`.
- **Own folders.** Settings, recovery, logs and the dictionary are Brother Pdfly's
  (`%APPDATA%\Brother Pdfly`, `~/.config/brother-pdfly`, portable `BrotherPdflyData`). An installed
  PdfCraft is never read or changed. The override variable is `BROTHER_PDFLY_CONFIG_DIR`, and the
  default AI-agents folder is `Documents/Brother Workly Office/Agents/Brother Pdfly`.
- **Windows installer:** its own UpgradeCode (side by side with PdfCraft, never an upgrade of it).
  It installs to `Program Files\Brother Workly Office\Brother Pdfly`, and the context menus say
  "Edit with Brother Pdfly".
- **Translations:** all PdfCraft translations, Albanian included, keep working under the new name.

### Removed

- The ArtCraft logos (trademarks), the community card, the Discord button and command.
- **Automatic updates** are off: the inherited updater would have installed PdfCraft over Brother
  pdfly. Help ▸ Check for updates opens the Releases page.
- PdfCraft's nightly channel, release, signing and notification workflows.

### Fixed

- The headless screenshot tool (`examples/shot.rs`) installs the interface runtime, so it no longer
  stops on its first frame.
- The upstream "PrintCraft" folder migration no longer moves another app's data.

### Checked

- pdf.js corpus sweep (989 damaged and unusual PDFs, release CLI): **0 crashes, 0 regressions**.
- `cargo clippy --workspace --all-targets`: 0 warnings. `cargo deny`: advisories, licences, bans
  and sources OK.
- Tests of every crate pass. The only exceptions are the OCR tests, which need the recognition
  models (`cargo xtask models`), and one test that can't run as root.

### Known limits (backlog)

- The built-in OCR engine reads only unaccented Latin. For Albanian, use Tesseract (above).
- Editing existing text is fragile on some real-world files (tables, columns, rotated text, some
  subset fonts).
- Rendering uses the vendored hayro renderer. Its fidelity is not yet measured against other
  readers; `cargo xtask render-oracle` is the plan.
- Very large files (500+ pages) are loaded in memory whole.
- The app icon is a placeholder until the final logo.
- The Windows build is not code-signed, so Windows SmartScreen will warn on first run.
