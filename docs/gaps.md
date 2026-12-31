# Where Brother Pdfly falls short of Acrobat Pro

> **Last reviewed:** 2026-11-27 | **Last updated:** 2026-11-27 | **Change:** minor (gap 3: #1756 a heading over smaller body lines is its own paragraph; estimates unchanged)
> **Last reviewed:** 2026-11-11 | **Last updated:** 2026-11-11 | **Change:** minor (gap 8: known residual risk for the LibreOffice sidecar, sandbox tracked in #6953; estimates unchanged)
> **Last reviewed:** 2026-10-28 | **Last updated:** 2026-10-28 | **Change:** minor (M10, #4119 partial: Enhance scanned file cleans scanned pages in place: background removal, edge shadow removal, despeckle; estimates unchanged)
> **Last reviewed:** 2026-10-25 · **Last updated:** 2026-10-25 · **Change:** minor (gaps 5 and 14 current state: native release Hans face via LXGW WenKai Lite; Arabic logical catalog, explicit RTL direction and mirrored stock chrome, with native/browser/IME workflows unqualified; no readiness re-estimate)
> **Last reviewed:** 2026-10-15 · **Last updated:** 2026-10-15 · **Change:** minor (gap 3: #2517 a blank line stays a paragraph break; estimates unchanged) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)

> **Last reviewed:** 2026-10-15 · **Last updated:** 2026-10-19 · **Change:** minor (gap 2: composite fonts with `/ToUnicode /Identity-H` read as Unicode, hayro-interpret patch 44; estimates unchanged) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-17 · **Last updated:** 2026-10-17 · **Change:** minor (gap 6: #2662 redaction audit counts a cover over one word of a long line; estimates unchanged) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-22 · **Last updated:** 2026-10-22 · **Change:** minor (gap 3: #2517 a partial rewrite inside one text object keeps the next paragraph; estimates unchanged) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-18 · **Last updated:** 2026-10-18 · **Change:** minor (gap 3: #2517 a partial rewrite keeps a kept row inside the paragraph and leaves the next marked region closed; estimates unchanged) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-15 · **Last updated:** 2026-10-15 · **Change:** minor (gap 12: reading order is scored, not just word F1) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-14 · **Last updated:** 2026-10-14 · **Change:** minor (M1: raw-deflate fallback preserves decoding-limit errors; estimates unchanged) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-13 · **Last updated:** 2026-10-15 · **Change:** minor (gap 3: find and replace in Edit text mode, partial; estimates unchanged) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-12 · **Last updated:** 2026-10-13 · **Change:** minor (gap 14: Vietnamese catalog shipped; Hindi/Indonesian/Korean and Arabic RTL remain) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-13 · **Last updated:** 2026-10-13 · **Change:** minor (gap 6: #1910 Organize Pages opens on the current page; estimates unchanged) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-12 · **Last updated:** 2026-10-12 · **Change:** minor (gap 6: #1398 stamps read upright on rotated pages; estimates unchanged) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-12 · **Last updated:** 2026-10-12 · **Change:** minor (gap 6: #1317, #1327, #1302, #1315 and #1340; estimates unchanged) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-10 · **Last updated:** 2026-10-12 · **Change:** minor (#1316: replacing a line keeps a neighbouring line whose glyph box overlaps; gap 3 remains) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-10 · **Last updated:** 2026-10-12 · **Change:** gap 4 closed: the web build prints through the browser's print dialog; exclusive image-crop resize follow-up; minor (Word invoice regression coverage, #773; Office fidelity still partial; gap 2: hayro patch counts after the native-gradient backport) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-10 · **Last updated:** 2026-10-12 · **Change:** minor (gap 13: large-file memory measured, edits keep two copies instead of three, file-backed input blocked on gap 2) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-10 · **Last updated:** 2026-10-11 · **Change:** minor (gap 1 closed by #836; fixed issues removed from gaps 3, 6 and 16) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)
> **Last reviewed:** 2026-10-10 · **Last updated:** 2026-10-11 · **Change:** minor (document-font subset completion and curved/shared image clips in the contributor fork; gap 2: hayro patch counts after the native-gradient backport) · **Target:** Adobe Acrobat Pro (Acrobat DC, continuous track 26.002.21931, macOS)

Every known shortfall, one entry each, ranked by what it costs users. This is the work list: agents
choose from the top unless the owner says otherwise, and prefer these over new P2/P3 checklist
features. The numbers behind it are in [target-app-parity.md](target-app-parity.md); the per-feature
detail is in `parity/acrobat-features.toml` (`cargo xtask parity --partial` lists what each partial
feature lacks).

No gap blocks the [alpha gate](roadmap.md#alpha-gate); gap 8 holds the convert-and-share
workflow's partial sub-cases and is the first beta item. Gap numbers are kept when a gap closes, so
references elsewhere stay valid (gap 1, encrypted output Acrobat rejected, closed with #836; gap 4,
no printing on the web, closed by printing through the browser's print dialog).

Hours are Opus 5.5 agent wall-clock hours. "Doc" names the parity document the gap belongs to.
When a gap closes, delete its entry, note it in CHANGELOG.md and
update the numbers.

## Summary

| # | Gap | Kind | Hours | Doc |
|---|---|---|---|---|
| 2 | Rendering is borrowed and its fidelity unmeasured | feature, spec | 110–190 | [pdf-spec-parity.md](pdf-spec-parity.md) |
| 3 | Editing existing text is fragile on real files | feature | 100–180 | [target-app-parity.md](target-app-parity.md) |
| 5 | Chinese UI lacks a web glyph face | localization | 6–12 | [localization-parity.md](localization-parity.md) |
| 6 | Open-issue backlog of wrong results in shipped features | stability | 45–80 | this file |
| 7 | OCR reads only unaccented Latin | feature | 40–75 | [file-format-parity.md](file-format-parity.md) |
| 8 | Office export weak, Office import basic | file format | 55–100 | [file-format-parity.md](file-format-parity.md) |
| 9 | No Preflight; PDF/A partial; PDF/X and PDF/UA absent | standards | 65–115 | [pdf-spec-parity.md](pdf-spec-parity.md) |
| 10 | Signatures: no PKCS #11, timestamp servers or online revocation | feature, hardware | 40–70 | [pdf-spec-parity.md](pdf-spec-parity.md) |
| 11 | Accessibility: checker only, no tagging tools | feature | 40–70 | [target-app-parity.md](target-app-parity.md) |
| 12 | No measured fidelity harness against Acrobat | quality | (in 2) | [target-app-parity.md](target-app-parity.md) |
| 13 | Performance budgets and lazy loading of very large files | performance | 25–45 | this file |
| 14 | Arabic RTL unqualified end to end; no Hindi, Indonesian, Korean | localization | 25–45 | [localization-parity.md](localization-parity.md) |
| 15 | Forms: JavaScript object model, actions, submit, XFA depth | feature | 40–75 | [pdf-spec-parity.md](pdf-spec-parity.md) |
| 16 | UI precision gaps (multi-select move, rulers, accelerators, windows) | UI/UX | 30–60 | [ui-parity.md](ui-parity.md) |
| 17 | Certificate security and other protect gaps | feature, spec | 15–30 | [pdf-spec-parity.md](pdf-spec-parity.md) |
| 18 | Print production tools absent | feature | 25–45 | [target-app-parity.md](target-app-parity.md) |
| 19 | Preferences mostly missing | UI/UX | 15–25 | [ui-parity.md](ui-parity.md) |
| 20 | Scanners, GPU page rendering, pen pressure, Read Out Loud | hardware | 25–50 | [hardware-parity.md](hardware-parity.md) |
| 21 | Compare: filters by Acrobat's finer kinds of change, page ranges, scanned documents | feature | 8–16 | [target-app-parity.md](target-app-parity.md) |
| 22 | PDF 2.0 extras, linearization, Arlington validation | spec | 20–35 | [pdf-spec-parity.md](pdf-spec-parity.md) |
| 23 | Local AI provider (summarize, ask, alt text, redaction suggestions) | AI | 20–40 | [target-app-parity.md](target-app-parity.md) |
| 24 | Checklist not diffed against Acrobat's own menus | measurement | 4–8 | [target-app-parity.md](target-app-parity.md) |

## The gaps

### 2. Rendering is borrowed and its fidelity unmeasured

- **Missing:** our own renderer (M2: `model` crate, font engine, DisplayList devices, ADR-0004), or
  an owner decision to adopt another engine; and any measurement of rendering against Acrobat.
- **Evidence:** pages are drawn by vendored `hayro` 0.7 with 26 local patches to `hayro-interpret`,
  15 to `hayro`, 3 to `hayro-jbig2` and 17 to `hayro-syntax` (`vendor/README.md`); `lopdf` still
  backs document inspection. All 7 rendering P0 features are `partial`. User reports: TikZ pattern
  fills drawn wrong (#794), blurry text at
  1080p/1440p (#730), fixed zoom sizes differ
  from Acrobat (#739). An outside author
  proposes his MIT/Apache renderer as the bridge
  (#841).
- **Impact:** every page a user sees. Wrong glyphs, shadings or blend modes erode trust faster than
  any missing feature.
- **Fix:** first a fidelity harness (gap 12), then the renderer: own devices (150–250 h in the old
  plan) or an adopted engine plus our own font and text layers.
- **Estimate:** 110–190 h (includes the harness). **Owner decision needed** on #841 vs M2.
  **Doc:** [pdf-spec-parity.md](pdf-spec-parity.md).

### 3. Editing existing text is fragile on real files

- **Fork progress (2026-10-11):** compatible words and subset-font spaces form lines;
  source fonts lacking a space glyph remain reusable; inline editing previews remove source
  glyphs on a clone. Aligned visual rows now form mixed-style regions (including matrix-scaled headings),
  with source-run styles preserved during editing and delete/save/reopen regressions. A private
  real-file acceptance check and opt-in UI regression supplement synthetic coverage.
  Embedded sfnt faces now render in the editor, including Mac format-6 subsets adapted in memory
  through the PDF Unicode map. Source baselines remain stable; draft frames expand/shrink with
  visible text, and `text_edit_layout` measures saved draft bounds without applying them.
  Page/path-clipped artwork bounds and text-first hit testing prevent large cropped images from
  blocking text. A separate private four-page regression opens all 73 detected text regions;
  curve/hole hit testing now evaluates clipping paths and fill rules. A clip the image owns
  moves with it across nested states and content streams; shared path clips stay where they are.
  Full matching document fonts complete absent subset glyphs; explicit installed/file font
  selection, TrueType/OpenType-CFF embedding, disjoint style ranges, marked paragraph boundaries
  and single-face OpenType shaping/bidi have regression coverage. Actual Chinese keyboard
  insertion/deletion and save/reopen renders are checked on all four private pages.
  Legacy non-SFNT previews, mixed-font/style contextual runs, structure-tree fidelity and reliable
  semantic grouping on every untagged PDF remain open. Replacing one line or paragraph no longer
  removes a distinct neighbour whose glyph box overlaps (#1316); a second drawing on the same
  baseline is still replaced. A blank line stays a paragraph break. An explicit `TL` is the
  measured baseline gap, and growing a paragraph so its new row is one leading above the next
  one does not absorb that paragraph (#2517). A partial rewrite of the last paragraph keeps a
  source row inside that paragraph, and does not close a following marked region early. Two
  paragraphs that share one text object keep that boundary when the first is rewritten. A heading
  over smaller body lines at their own leading is its own paragraph, so editing it leaves the body
  in place (#1756); a title block at one even step stays one region. Cells in different columns
  (#1680, #2478) are still grouped by the same geometry. A row that a list item wraps onto stays
  with that item. Estimates are unchanged.

- **Missing:** robust in-place editing of text Brother Pdfly didn't write: subset fonts without the
  needed glyphs, CJK and right-to-left text, rotated text, lists, superscript/subscript, keeping
  structure tags, find and replace beyond plain paragraphs (form fields, comments, matches across
  paragraphs); vector and object editing; arrange and align.
- **Evidence:** `edit.text-edit` is partial (font reused or Helvetica substituted);
  `edit.rtl-cjk-editing`, `edit.rotated-text-editing`, `edit.keep-tags-on-edit`,
  `edit.vector-edit`, `edit.edit-object-tool` are planned. Users:
  #766 (editing Arabic text),
  #844 (several elements now move together on
  one page, not across pages),
  #787 (move images between pages),
  #791.
- **Impact:** "Edit PDF" is one of Acrobat Pro's top reasons to buy. Substituting Helvetica changes
  how a document looks.
- **Estimate:** 100–180 h (the longest feature pole, M7). **Doc:** [target-app-parity.md](target-app-parity.md).

### 5. Chinese UI lacks a web glyph face

- **Missing:** a Simplified Chinese (`Hans`) UI face in the web build and a working fallback. Native release builds embed LXGW WenKai Lite from the pinned craft-fonts native Simplified Chinese manifest.
- **Evidence:** #826,
  #688,
  #728,
  #758,
  #689 (Flatpak) predate the native face; the
  web build still embeds only BIZ UDPGothic Regular plus the small Arabic, Hebrew, Thai and Devanagari faces.
  craft-fonts has Noto Sans CJK SC, but at 16.4 MB it is too large to embed whole; a web face needs
  a cut of it (storytold/craft-libs#213).
- **Impact:** the second-largest language group sees a broken interface in the web build although
  the catalog is 97% translated.
- **Estimate:** 6–12 h (cut CJK faces through craft-fonts-build plus the fallback chain). **Doc:**
  [localization-parity.md](localization-parity.md).

### 6. Open-issue backlog of wrong results in shipped features

- **Missing:** fixes for the ≈ 13 of ≈ 25 filed reports of features marked `shipped` that give wrong results still open,
  plus triage of ≈ 220 other open issues.
- **Evidence:** 245 open issues on 2026-10-10. The first batch of `fix(...)` reports was fixed by
  2026-10-10 (#799, #800, #807, #809, #810, #811, #815, #816, #817, #818, #819, #821). A later
  batch keeps a cloudy comment flatten cannot draw (#1317), leaves a refused text-box restyle or
  resize unchanged (#1327), keeps arrow defaults off plain lines (#1302), stops a custom text
  match on the separator instead of the next glyph (#1315), and states the vertical-text
  redaction refusal without claiming an overlap (#1340). Organize Pages opens on the page being
  read, selected and scrolled into view (#1910). Stamps placed on a rotated page read upright
  (#1398). Another batch keeps a spaced XFA radio value in the datasets (#1319), replaces only the
  selected pages when they are not adjacent (#1305), and leaves unrelated page streams in place
  when a figure is marked decorative (#1324). A black box over one word of a long line, and an
  unapplied redaction mark over it, audit as a cover instead of a clean bill (#2662). The rest of
  the backlog is untriaged.
- **Brother Pdfly, 2026-12-23:** upstream has 2,863 open issues, 656 of them labelled as bugs. Read so far: the
  95 critical ones and 190 high-priority ones about wrong results; most were already fixed or name no file to
  test. Fixed here, each with a test unless said otherwise: text in a soft mask or on a hidden layer that
  redaction missed (#7884, #3646), removed fields, comments and images kept by a form action, a Hide action or a
  tag (#7885), clip text taken for hidden (#3644), a typed password saved after its field was flattened or
  deleted (#7891), a save after undoing a saved change of protection (#3276), comments being typed that closing
  lost (#3918), appearances without a type that other viewers skip once flattened (#7612), one huge curve that
  ended the app (#7381), links lost on duplicated pages (#7276), a combo box's Validate script (#7383), and on
  Windows a printer driver that crashes ending the app (#3966, #4939, #5067, #5661; the Windows check prints a
  page through the helper, the crash itself has no test).
- **Round 2, day 1 (2026-12-23), each with a test:** Replace Image drawing over another image's name (#7763), form
  data that is not UTF-8 (#5242), a far paragraph taken into an exported table (#7304), coloured text under a dark
  cover (#4770), flattening fields the viewer draws (#7863), Split replacing files (#7997), named destinations lost
  by extract, split and combine (#7983), fonts written directly in resources missed by the PDF/A check (#6843).
- **Still open, read and not fixed:** a signing certificate's own Windows provider can crash the app when the
  certificates are listed (#7118, #9906); redacting a line set solid takes glyphs of the line below (#5255);
  scans over 2^28 pixels are blank (#6846) and small hostile image data can ask for gigabytes (#7282), both in
  the shared libraries; a comment typed in an open pop-up note is not counted as unsaved; text editing keeps no
  kerning (#6157) and can write letters its font lacks (#6149), which belong to gap 3.
- **Round 2, day 2 (2026-12-23), each with a test unless said otherwise:** Extract and Split dropping images that
  appearances, patterns, soft masks and Type 3 glyphs draw, also with an indirect `/Subtype` (#5011, #5031); 128 or
  more overlapping rectangles around a page failing it (#5035, `vendor/vello_common`); a mark on one part of a path
  taking the whole path (#7300, #5691: parts a mark does not touch stay, a line or fill under it still goes whole,
  F-008); Latin, Greek and Cyrillic letters outside WinAnsi drawn as `?` in text boxes and Fill & Sign, and refused in
  headers, footers and watermarks (#5174, #4014 and like reports); an MSI run as the system account installing only
  for it (#5879, a launch condition, not yet built or tried on Windows).
- **Round 2, day 3 (2026-12-23), each with a test:** Office export writing out text and images of layers that are off
  (#3211; a layer the person switched on by hand is judged as the file opens); letters outside WinAnsi in stamp
  by-lines, line captions, measurement labels and dynamic XFA forms (#4938, #2571 for β and γ); data under XFA
  subforms bound with `match="none"` (#5483; a field of the same name standing after such a subform, directly in the
  scope, still shares its node); `resolveNode('Table1._Row1')` returning the row manager (#7019).
- **Read on day 3 and left:** private `/PieceInfo` data slowing the opening of large InDesign files (#5873) and very
  large scans drawn blank (#4071, done on day 28), both in the shared libraries; no scrolling inside a long multi-line field (#4792);
  Arabic field values drawn as `?` (#4713); sections shown by a script not kept for other viewers (#4520); Canadian
  IMM forms' certification judged altered (#2759) and pages laid out on the first page area (#5117), which need the
  forms themselves.
- **Round 2, day 4 (2026-12-23), each with a test:** Combine Files dropping structure tags (#7025: one tree, roles, IDs
  and languages told apart; checked with Poppler's structure reader too; the PDF/UA identification is not kept, and a file whose tree passes 1,000,000 elements or 200 levels counts as
  untagged); Greek and Cyrillic in fonts the file doesn't embed drawn as blank space (#2908, #3604: from Inter Regular,
  whatever the weight and slant of the missing font); numeric XFA fields showing raw values instead of their number
  picture (#5820: optional decimals, leading zeros, words and undefined locales stay raw, and so does data drawn as
  text in a read-only field).
- **Round 2, day 9 (2026-12-24), each with a test:** Chinese, Japanese, Korean, Arabic and Hebrew drawn as `?` or
  refused in added page text, text boxes, Fill & Sign, form fields, stamps, captions, headers, footers, watermarks and XFA forms (#4713:
  `crates/fonts/src/shaped_text.rs` draws them from the craft-fonts faces release builds carry, Arabic and Hebrew joined
  and right to left; a build without them still says so); the same letters in a visible signature's labels and details
  and in redaction overlay text; Chinese and Japanese lines broken between characters, not before closing marks;
  upright characters stacked in columns read as rows (#3712: `crates/render/src/text/stacked.rs`, two columns of four or
  more characters side by side, or one of eight).
- **Day 88 (2026-12-31), timestamp servers, with tests:** Preferences ▸ Fill & Sign ▸ Timestamp server for digital signatures:
  with an address there, every digital signature gets the server's RFC 3161 timestamp (PAdES B-T), and Sign ▸ Add document
  timestamp stamps the whole file and saves it. For agents, `sign_document` takes `timestamp_server` and `doc_timestamp` adds a
  document timestamp. The request goes over HTTP once, with a hash only, no cookies and no redirect followed, and the answer is
  read up to 256 KiB (`crates/tsa`). Found and fixed on the way: a document timestamp was an object nothing referred to, so a
  document saved in full (a repaired file, say) lost it and the stamping failed; it is now the value of an invisible signature
  field, as ISO 32000-2 §12.8.5 asks.
- **Limits of day 88:** tested only against a timestamp server running on this machine, not a public one. One server, no
  list to fall back on, and no user name or password for servers that ask for one. A server's time is shown as trusted only
  once its certificate is trusted (Signatures ▸ trust). The web app has no timestamps. Long-term validation (days 89–90)
  is not done yet. The Sign dialog doesn't say a timestamp will be added; the Preferences row does.
- **Day 87 (2026-12-31), part 3 checked:** the OCR part (days 80–86) was tested in GitHub: all 11,902 tests passed there, the
  ones that read whole pages with the models included, which can't run here. Two newer lints, found only by GitHub's newer
  clippy, were fixed (`as_chunks` in place of `chunks_exact` with a constant size, days 83, 84 and 86); CI then passed (run
  52937265504). The Windows build (run 52922795962) and the installer check (run 52929296989) passed; they were made before the
  two lint fixes, which don't change the program.
- **Day 86 (2026-12-31), smaller scans, with tests:** Enhance scanned file ▸ Compress (`compress` for agents) splits a grey or
  colour scan into its letters, a sharp black and white layer at full resolution (JBIG2 or Group 4, whichever is smaller), painted
  in the letters' colour, and the rest of the page as a JPEG at a third of the size each way, with the letters filled in from the
  paper around them (`crates/optimize/src/mrc.rs`). It is kept only when it stores at least a fifth smaller, and is one Undo step
  with the rest of the clean-up. Measured on the pdf.js corpus: 13 scans were tried, 5 were compressed, from 8.2 MB to 1.7 MB;
  rendered again, those pages differ from before by 0.1 to 10 levels of 255 on average, and 0 to 3.3 % of their pixels by more
  than 64 (a scanned Russian form, looked at side by side: the same text, a little bolder).
- **Limits of day 86:** Compress is off by default. The letters take one colour: a scan whose text is in several colours, one
  with a transparency mask, or one where no text is found is left as it was, and said so (5 of the 13 had a mask). A letter is a
  small dark group, so a large heading, a thick rule or a signature stays in the picture layer, at its lower resolution. The
  image becomes artwork (a form XObject) drawing both layers: Enhance scanned file, Recognize text's scan detection and other
  tools that look for scan images now treat that page as a scan inside artwork, which Enhance reports and doesn't clean again.
  Black and white scans are not compressed further. The size counts the scans' streams; the open file keeps the old scan for
  Undo until it is saved again in full.
- **Day 85 (2026-12-31), doubtful words, with tests:** the corrections Correct recognized text offers for a doubtful word
  know how recognition errs: letters that look alike cost half an edit, one for another (0 and o, l and 1, e and c, ë and e,
  Cyrillic and Latin look-alikes) or two for one (rn and m, cl and d, vv and w), so "rnodern" suggests "modern" before "modem".
  The word's punctuation and capitals are kept ("(Rnodern," gives "(Modern,"), and at equal distance the word the pages use
  most comes first (`crates/engine/src/ocr/suggest.rs`). Agents get the same: `ocr_words` gives each suspect its suggestions,
  from the pages read and from an optional `dictionary` file, which must be an ocr-dictionary-<language>.txt file.
- **Limits of day 85:** suggestions come only from the user's dictionary and the words recognized; there is no built-in
  word list for any language, so a word misread everywhere it appears gets no right suggestion. Nothing is corrected by
  itself: a person or an agent picks. The look-alike list was written by hand and not measured against real recognition
  errors; the test of `ocr_words` that reads a page needs the models and runs only in GitHub, and it doesn't check
  suggestions, as its page may have no suspect.
- **Day 84 (2026-12-31), cleaning up scans, with tests:** Recognize text has "Clean up the paper" (`clean_background` for
  agents and the command line): before reading, a grey, yellowed or unevenly lit background turns white and edge shadows lighten,
  as Enhance scanned file does at level 60; only the picture read changes, never the page (`crates/engine/src/ocr.rs`). Enhance
  scanned file now despeckles black and white scans stored as CCITT fax or JBIG2, which it reported as unreadable before, and
  writes them back in the same coding (any fax as Group 4), or as Flate when that is smaller (`crates/optimize/src/samples.rs`).
- **Limits of day 84:** "Clean up the paper" is off by default and was tested on drawn pages, not real scans; how much it helps
  reading was not measured, as the full reading models can't be fetched here. It has one strength (level 60); a photo on the
  page is evened out too. Enhance scanned file still reports colour fax and JBIG2 (none seen), CMYK, indexed and JPEG 2000 scans,
  and scans inside grouped artwork. A JBIG2 scan that shared a symbol dictionary with others is coded again on its own. On a
  test page Group 4 lost to Flate by a few bytes, so that page was stored as Flate. Found on the way: a Recognize text dialog test
  took Albanian as a language no built-in model reads, which is untrue since day 81; it now uses Japanese.
- **Day 83 (2026-12-31), turned and skewed scans, with tests:** Recognize text's "turn pages upright" now tells up from down by the
  letters: lines of Latin, Cyrillic or Greek letters reach above their middle (ascenders, capitals) more often than below it. Its
  "straighten" finds skews up to 10° (5° before), to a tenth of a degree (`crates/ocr/src/preprocess.rs`). Measured on 40 text pages of
  the pdf.js corpus, turned four ways and skewed seven: the right turn in 129 of 160 (42 before), the skew within 0.35° in 256 of 280 (185
  before).
- **Limits of day 83:** both stay off until chosen in Recognize text. 26 of the 160 were left as they were, upside down among them, which
  is how the step says it isn't sure. 5 were turned wrong: two upright pages, a table of symbols and a page of formulas, were turned
  sideways. A page of a script whose letters don't lean that way (Arabic, Hebrew, Chinese) isn't told up from down. Skews over 10° and pages
  turned by other than quarter turns aren't straightened, nor a page whose lines curve; nothing was measured on real scans.
- **Day 82 (2026-12-31), OCR in Cyrillic and Greek, with tests:** Recognize text reads Russian, Macedonian, Serbian, Bulgarian,
  Ukrainian and eight more Cyrillic languages, and Greek, with PaddleOCR's PP-OCRv5 Cyrillic and Greek models, the same way as the Latin
  one (`crates/ocr/src/scripts.rs`); `cargo xtask models` fetches them (about 8 MB each). English may go with any of them.
- **Limits of day 82:** a page is read in one alphabet: a set such as Albanian with Macedonian is refused, and says so. Tried here on
  drawn lines, where the Cyrillic model missed ѓ once; the page tests run only where the ocrs models are (GitHub). Same limits as day 81
  otherwise.
- **Day 81 (2026-12-30), OCR in accented Latin, with tests:** Recognize text reads 40 more languages written in Latin letters, Albanian
  (ë, ç), French, German, Polish and Turkish among them: the lines ocrs finds are read by PaddleOCR's PP-OCRv5 Latin model
  (`crates/ocr/src/scripts.rs`), in RTen, with a confidence for each word. `cargo xtask models` fetches it (8 MB) with its licence, so the
  packages carry it. English alone still uses the ocrs model.
- **Limits of day 81:** tried on drawn lines and on a page made from text here, not on real scans; the ocrs models can't be fetched from
  where this was done, so the test that reads a whole Albanian page runs only where they are (GitHub). The model is fetched from the
  oar-ocr project's GitHub release, a copy of PaddlePaddle's own, pinned by SHA-256, because Hugging Face can't be reached from here. A
  word's box is placed from the model's steps along the line, so it may be a letter off at its ends. A slanted line is read in its
  upright box. The web build doesn't have the Latin model. A page with two languages reads both with the Latin model.
- **Day 80 (2026-12-30), models for more OCR languages:** openly licensed models were found and tried, but nothing in the app changes
  yet: PP-OCRv5 by PaddlePaddle (Apache-2.0) read Albanian, French, Polish, Russian, Macedonian and Greek lines, ë and ç among them, in
  RTen, the runtime already in use. What was tried, and the plan for days 81 to 87: [ocr-models.md](ocr-models.md).
- **Day 79 (2026-12-29), checks of days 72 to 79:** CI (run 52602630935), the Windows build (run 52582236171) and the installer check
  (run 52598483689) passed on `part-2`. The first two CI runs failed only on lints of the newer clippy that GitHub has (an XFDF test of day 73,
  the HTML reader of day 73), fixed; the Windows build was made before those two fixes, which change no code the app runs.
- **Day 78 (2026-12-29), XFA forms, with tests:** barcode fields of XFA forms are drawn as QR Code, PDF417 or Data Matrix bars, which read
  back with a reader that shares no code with ours; other kinds still show their value, with a notice that names the kind. An XFA button's
  `<submit>` is a submit button: it sends web form data or the PDF after the question of day 73, and one that sends XML or XDP is no submit
  button, which the form's notices say. The once-seen crash of `no_tool_hangs_on_a_cyclic_xfa_form` (run 52119764550): its stack ran out
  locally at 512 KB in `tools()`, the agents' tool table, whose stack frame was 678 KB in a debug build. It is now built in pieces of 40
  tools; a test builds it on 256 KB.
- **Limits of day 78:** that the crash on GitHub was this is likely, not proven: it happened once and wasn't seen again. One-dimensional
  barcodes (Code 128, Code 39, EAN and the like) aren't drawn. A barcode's module size, its rows and columns and its caption aren't followed:
  the bars fill the field, square, in the middle. The values a submit sends carry the PDF fields' names, not the XFA data's, and XML and XDP
  aren't sent; a script's `submit` isn't either.
- **Day 77 (2026-12-29), all scripts in one editor and suggestions in fields, with tests:** All scripts… shows every script of the document
  as one text, each under a line that says where it is kept: the document's scripts, its actions before and after closing, saving and printing,
  and each field's keystroke, format, validate, calculate and Mouse Up scripts (`crates/engine/src/all_scripts.rs`). OK writes back what changed
  as one undoable step; an emptied script is removed, a new heading adds one, and a wrong heading or field changes nothing and is said in the
  dialog. Agents have `js_all_scripts` and `js_set_all_scripts`. Preferences ▸ Appearance ▸ Suggest what I typed before in form fields keeps
  what is typed into text fields on this computer and offers it again: typing the start of an earlier entry puts its rest after it, selected,
  so typing on replaces it and leaving the field keeps it (`crates/ui-egui/src/form_entries.rs`).
- **Limits of day 77:** a field's scripts for Mouse Down, Enter, Exit, Focus and Blur, a Mouse Up that runs several actions, page actions,
  links and bookmarks aren't in All scripts, which names those it leaves out; the open action isn't either. A heading taken out of the text
  leaves its script as it was. Suggestions: off by default; kept in the settings file in plain text, at most 300 entries; nothing from password
  fields, fields of several lines, combs and dates, and no entry with nine digits or more (card and account numbers). Only the newest entry
  that goes on is offered, not a list to pick from, and entries aren't kept by field name. Turning it off forgets them all; there is no way
  to remove one alone.
- **Day 76 (2026-12-29), more of Acrobat's JavaScript, with tests:** scripts read the document's author, title, subject, keywords, creator,
  producer, creation and change dates and `path`, and may set the first four; they read a page's words (`getPageNumWords`,
  `getPageNthWord`), and add and remove fields (`addField`, `removeField`). What a script changes is one undoable step after it, and only a
  button's or the console's script may change it: a field's own script is told so on the console (`crates/js/src/docprops.rs`).
- **Limits of day 76:** a field `addField` makes is there once the script has ended: the call returns null, as it would in Adobe Reader, and
  that script can't set its value or look; a later script can. Its type is one of text, button, check box, radio button, combo box, list box
  and signature, without items or caption. `path` is the file's name under `/`: where the file is kept isn't told to scripts. The words are
  read from the page as the file was last saved or opened, not with the script's own changes, and split as Brother Pdfly splits them, which
  may differ from Acrobat's on some pages. Still missing: annotations (`getAnnots`, `addAnnot`), dialogs (`app.execDialog`), bookmarks,
  page insertion and deletion, `mailDoc`.
- **Day 75 (2026-12-29), finding form fields, with tests:** Detect form fields reads the cells of ruled forms and puts a field in the free part
  of each, under or beside its label (`crates/forms/src/detect/cells.rs`), also where a page draws its form in pieces (form XObjects). Circles
  that stand together become one group of radio buttons, a line for a signature a signature field, and rounded boxes and printed ☐ and ○ are
  known. Headings, grey, struck-out and filled cells, numbered squares, white lines and watermarks no longer make or hide fields. Measured on 88
  real forms (US and state tax forms above all) whose own fields were taken out first: 7651 of 9719 fields found (3460 before), 1099 proposed
  that the form doesn't have (1354 before).
- **Limits of day 75:** the forms measured on were also looked at while this was written, so other forms will do less well. About a fifth of the
  fields is still missed: some have nothing printed where they are, and some stand on lines that end in ticks, one for each character. Circles
  that may each be ticked become one choice all the same, and only one of them can be on: check them after. Names come from the nearest words
  and are often clumsy. A document that isn't a form gets fields in the empty cells of its tables and drawings. No date fields, dropdowns or
  dotted leaders; circles and signatures aren't looked for on scans.
- **Day 74 (2026-12-29), barcode fields, with tests:** Prepare form ▸ Barcode draws a QR Code, PDF417 or Data Matrix that holds what other fields
  say, a fixed text or web address, or what a script makes, and is drawn again when they change (`crates/barcode`,
  `crates/forms/src/barcode.rs`). The tests read the codes off the drawn page with a reader (rxing) that shares no code with what draws them. A
  field with another program's `/PMD` is known as a barcode: it takes no typing, and isn't sent with the form.
- **Limits of day 74:** not tried with a real scanner, on paper, or in Acrobat. A `/PMD`'s kind and error correction are followed; its size of
  module, its rows and columns and its caption aren't, and the code fills the field instead, so another program's barcode changes its look when
  its data does. Data that other programs compress first is not known as such. The code is redrawn by a calculation script, so not with
  JavaScript turned off. Dates and numbers go in as they are kept, not as they are shown. A field added later isn't in a barcode until its
  properties say so. XFA forms still show barcodes as text (day 78), and one-dimensional codes (Code 128, EAN) aren't fields.
- **Day 73 (2026-12-29), sending a form, with tests:** a button's submit action and a script's `submitForm` send the form, each time after a
  question that shows the address, the format and the entries; what was shown is what is sent (`crates/engine/src/submit.rs`,
  `crates/ui-egui/src/workflows/submit_ui.rs`). Web form data, FDF, XFDF or the whole PDF, with the fields the action names; a field marked not
  to be exported stays out, and a required one without a value stops it. What a button or script does afterwards, a reset above all, waits until
  the server took the form. The data can be saved as a file instead, and is for a form sent by email. Field Properties ▸ Actions chooses the
  format; `form_submission` shows an agent what would go, and an agent in the open window can't answer the question.
- **Limits of day 73:** tried with a server in the tests only, over plain HTTP, and with no real form service. No redirect is followed: the app
  says where it points, and that the form may not have arrived. No sign-in, cookies or client certificates. The answer is shown as text; FDF or
  PDF that a server returns isn't used. An email can't carry the data: it is saved for the reader to attach. Not sent: a form whose link (not
  button) submits it, an XFA form's own submit (day 78), XML and XDP, a script's `mailDoc` and `mailForm`, from a timer, or from the web build.
  Of the action's options, incremental changes, click coordinates, canonical dates and embedding the form are kept but not followed. What a
  script changes after `submitForm`, other than by `resetForm`, is already in the data.
- **Day 72 (2026-12-29), document and button actions, with tests:** Document actions… sets the JavaScript a document runs before it closes, is
  saved or printed, and after (it could only run them); a push button runs every action chained on it, not only the first, and one after a
  script waits for it to end; Field Properties ▸ Actions lists all of a trigger's actions and edits, orders and deletes them. A button whose
  action isn't of a type the app runs now says which, where it said it had none (`crates/forms/src/actions.rs`, `run_button_chain`).
- **Limits of day 72:** on Mouse Enter, Exit, Down, Focus and Blur only JavaScript runs. Actions that open another file, start a program or play
  media are named, not run. The action a document runs when it opens, and those of a page, can't be edited.
  Several scripts on one document trigger are shown as one, and become one when it is changed.
- **Day 71 (2026-12-29), the exports tried on the public collection:** 974 PDFs to Word, Excel, PowerPoint, HTML and Markdown: 949 exported in
  every format without a failure, the same letters in each, and the other 25 refused as damaged or locked. Its scans were read with Tesseract.
  Fixed on the way: a contents page with dotted leaders became a table in Word, PowerPoint and HTML; a page with a few recognized letters lost
  its picture (it needs 40 to stand for it); a picture without text was reported as recognized.
- **Limits of day 71:** the files were opened in LibreOffice and in the Python libraries, not in Microsoft Office; the 109 scans of the
  collection are nearly all test pictures without text, so recognition is little tried on real paper.
- **Day 70 (2026-12-29), export options, HTML and Markdown, with tests:** File ▸ Export ▸ Export with options chooses the format, the pages,
  pictures, and whether scans are read and in which language; all but the pages are remembered, and the menu's own exports follow them. HTML
  and Markdown (now in the menu) have the tables of the Excel export, lists, also one inside another, and links to web and mail addresses;
  columns are read one after the other (`crates/export/src/as_web.rs`). HTML has cells over several rows, their colours and right-aligned amounts.
- **Limits of day 70:** Markdown has no pictures or colours, and shows a cell over several rows once with empty cells under it; links inside
  the document are left out; a paragraph cut by a page or column end stays in two; headers and page numbers stay in the text; a page laid out
  with lines everywhere can still come out as one large table.
- **Day 69 (2026-12-28), Office files where pages are put together, with tests:** Word, Excel, PowerPoint, OpenDocument and RTF files can be
  picked and dropped in Insert pages, Combine files and Create ▸ Multiple files, not only opened (`create.from-office`). The installed
  LibreOffice converts them in the background, with a progress card and Cancel (`crates/ui-egui/src/workflows/office_import.rs`); the files
  keep their order, one that can't be converted is named with why, and pages go in only if the document was not edited meanwhile.
- **Limits of day 69:** it needs LibreOffice, which Brother Pdfly does not bring along; without it the app says so. How a file looks is up to
  LibreOffice and the fonts there are. A folder added to Combine gives its Office files only where LibreOffice is found. Not on the web, and
  not in the right-click menu of the file manager.
- **Day 68 (2026-12-28), scans are read on their way out, with tests:** an export to Word, Excel, PowerPoint, HTML, RTF or Markdown first
  recognizes the text of pages that are only a picture of one, on a copy of the document (`crates/engine/src/office_export.rs`). In the window it
  runs in the background with a progress card and Cancel. The words of a line get one size, one baseline and written spaces, and bullets read
  as letters are bullets again (`crates/engine/src/ocr/even.rs`), so paragraphs, columns and tables are found as on a typed page. Without the
  built-in models an installed Tesseract reads; without either, the export goes on and names the pages whose text is missing.
- **Limits of day 68:** a picture inside a scanned page is left out with the scan, which the app says; so are a table's lines and colours, and
  the font is Arial whatever the paper shows; a page scanned sideways or upside down is only turned when that is on in Recognize text; a
  page that mixes typed text with a scanned part is not read; wrong letters stay wrong. Tried with Tesseract on a page set printed and
  scanned by program, not on paper scans.
- **Day 67 (2026-12-28), PowerPoint export that looks like the pages, with tests:** each paragraph is a text box where it stands, those under
  each other in one box, with fonts, alignment, line spacing, bullets and raised text; tables with their cells' colours and lines, pictures
  where they are, the page's background, and the plain boxes and lines it paints (`crates/export/src/pptx/placed.rs`). 949 public files were
  exported without a failure, hold the text the Word export does, and open in python-pptx.
- **Limits of day 67:** all slides have the first page's size, others are fitted into it; curved and slanted shapes are left out, and so are
  shadings; the largest text of the upper half is only named the title, it is no title placeholder; numbers of a list are text; every slide is
  built on a blank layout. Checked in LibreOffice, not in PowerPoint itself.
- **Days 64 to 66 (2026-12-28), Word export that keeps the page, with tests:** a page that flows is laid out from where its text stands
  (`crates/export/src/as_word/placed.rs`, which gets the rows, fonts and colours as `Details`): margins, two to four text columns as a
  section, things side by side as a table without lines, alignment, indents, line spacing and the lines a page ends early; pictures beside
  text with the text running around them; bullets and numbers as Word lists (`lists.rs`); running heads with page number fields and notes as
  footnotes (`heads.rs`); tables from the finder of day 62 with merged cells, line and cell colours, alignment and repeated headings. Fonts of
  TeX, PostScript and Linux are named as their twins in Office. 949 public files were exported without a failure, and hold the letters the
  Excel export does.
- **Limits of days 64 to 66:** drawings made of lines (charts, diagrams) are still left out, only their words come; a page with text over
  pictures, turned text or eight pictures or more is text boxes, as before; Roman numerals don't make a list; a list's inner items are lists of
  their own; heads need two pages; a table is judged on one page only; text of a font without a Unicode map is missing, as it is for every
  reader; a dense page can run a few lines longer than its original. Checked in LibreOffice, not in Word itself.
- **Day 63 (2026-12-28), values in Excel, with tests:** amounts, percentages, currencies and days are values with the format that shows them
  as the page does (`crates/export/src/cell_value.rs`); where `1.234` or `03/04/2026` could be two things, the document's other tables decide,
  or it stays text. A table that goes on over the next page stays one, its repeated heading left out. A letter a subset font gave the code of
  the space had no box of its own, for reading and for redaction's list of what a line covers.
- **Limits of day 63:** times, two-digit years and month names other than English are text; formulas are never guessed; a column with a code
  that starts with a zero stays text; a table goes on only from the foot of a page to the head of the next.
- **Day 62 (2026-12-28), Export to Excel, with tests:** `export.xlsx` and `doc_export_office` with an `.xlsx` path write a sheet for each page
  that has text (`crates/export/src/as_xlsx.rs`). The tables Word export finds share left edges, which numbers set to the right don't, so a
  sheet has a finder of its own (`crates/export/src/sheet_tables.rs`): the grids the ruled lines draw, then rows of text that keep the same
  gaps free. It reads the text as it stands on its rows (`pdfcraft_edit::shown_pieces`), not as paragraphs, which run over columns. 949
  public files were exported without a failure.
- **Limits of day 62:** pictures and the values of form
  fields are left out; a table beside article text that fills its column is read as text, and words inside a figure may come out as a table;
  a scan needs text recognition first. Word, HTML and PowerPoint keep the older finder. The files were read back with LibreOffice and
  openpyxl, not opened in Excel itself.
- **Days 59 to 61 (2026-12-28), the rest of #7191, with tests:** whatever draws or reads a page goes through the helpers now, as `PageRenderer` and
  `RenderPool` ask them: the window, previews, Combine's thumbnails, export, recognition, compare, statistics, folder search and print rasters.
  Every file is tried before the app reads it: opened, loaded again, taken out of another, combined, compared or placed. A helper ends itself
  when it takes more than half of the computer's memory (2 to 6 GiB) besides three times its file (`crates/engine/src/confine.rs`). On Linux it
  can read only fonts and system files, write nothing, start nothing and open no TCP connection (Landlock).
- **Limits of days 59 to 61:** editing, saving and printing a document that passed the trial still work on its structure in the app. Pictures and
  Office files turned into PDFs aren't tried. On Windows and macOS a helper keeps the app's rights: taking them away needs `unsafe`, which the
  workspace forbids; so there the helpers are against crashes, not against an attack. Landlock needs Linux 5.13, and 6.7 for the network; UDP stays
  open. Memory is looked at 20 times a second, so a very fast growth is seen late. Up to as many helpers work at once as there are processors, at
  most 8, and fewer for files above 64 MB, so exporting a very large file is slower than before. The CLI draws in its own process.
- **Day 58 (2026-12-28), the second part of #7191, with tests:** the pages of the window and their text are drawn by helper processes that stay
  (`crates/render/src/raster/apart.rs`, `draw_page`). A page that ends one is tried once more and then named; the window goes on.
- **Limits of day 58:** two helpers stay while nothing is drawn, about 50 MB each on Linux; they let go of the file after 30 s without work.
  Measured on Linux with 190 public files, a page takes 0.4 ms longer for half of them and 4 ms at the 90th percentile; very detailed large pages up
  to 0.1 s.
- **Day 57 (2026-12-28), the first part of #7191, with tests:** a PDF is opened first in a helper process (`crates/engine/src/trial.rs`, called from
  `platform/open_worker.rs`), so one that ends the program ends the helper. The app opens the file itself once the helper is through.
- **Limits of day 57:** a file that takes over 20 s to open isn't waited for and goes on untried. Nothing among 2,860 public test files ended the
  helper; the case is tested with a helper that aborts. Measured on Linux, the trial takes 5 ms for half of them and 133 ms at the 99th
  percentile (with the first page drawn, which it no longer does). On Windows a small file takes about 80 ms, nearly all of it starting the helper.
- **Day 56 (2026-12-27), PdfCraft's own fixes:** everything on its `main` from `edc23bddb` up to `e3bdf0c41` (101 merges), 102 places where both had
  changed the same code. Where both had fixed a report, theirs is kept if it goes further: links with several actions, Combine's tags, tables with a
  band, part of a paragraph in bold. Ours stays in each: a script anywhere in a link's chain, the blank cells of a table and a role two files use
  differently (tags), the reading of damaged files, millimetres and centimetres. Extract, Split and Insert have our own code for tags
  (`import/page_tags.rs`). `docs/development.md`, "Taking PdfCraft's fixes", says how it is done.
- **Limits of day 56:** the fixes for Mac updates came along and are untested here. A combined file is marked as tagged when one of its files is.
- **Day 55 (2026-12-27), medium reports, each with a test:** #6496 (a drawing scale on every page), #5899 (its unit: the part about millimetres turning
  into metres), #4812 (`app.plugIns` is an empty list; the forms it names still want a plug-in this app doesn't have, and may say so).
- **Limits of day 55:** a scale for every page covers whole pages, not a rectangle on each. Snap to drawing (#6496's other half) already holds for the
  whole document. The `measure_scale` tool sets one page a call.
- **Open, seen once:** `hostile_args::no_tool_hangs_on_a_cyclic_xfa_form` ended with SIGSEGV after 4 s in CI run 52119764550. The same commit passed
  when run again, and some 270 runs of it by hand, up to eight at a time, didn't crash. The cause is not known. No code of ours is `unsafe`, so
  look at the libraries first (the script engine starts a thread for each document it opens).
- **zbus 5.19.0 is patched in `vendor/zbus`** (RUSTSEC-2026-0724): 5.x has no fixed release, and accesskit and atspi need 5.x.
- **Day 54 (2026-12-27), medium reports and a missing dialog, each with a test:** the Page Transitions dialog (`dialogs/transitions_ui.rs`), #3390 (text
  fields and lists of one name, `join_field` in `crates/forms/src/author/join.rs`), #4918 (Reverse pages in the Organize panel). Right already, now with
  a test: #2665 (a page beside a very wide one), #4341 (Repeat on other pages takes a signature).
- **Limits of day 54:** the dialog doesn't offer Fly's scale or the slanted direction of Glitter; the `page_transition_set` tool does. Adding a new
  field with a name in use is still refused: name it so afterwards. Signature fields and push buttons can't share a name.
- **Read and left:** #3529 (a font not in the file, coded by its own glyph numbers: the text can't be known, only guessed), #6964 (bold of one-face
  Windows fonts, needs Windows fonts to see), #7167 (vertical punctuation in old Japanese files, needs those fonts too), #6059 (dragging pages out to
  a folder: the window library has no drag out).
- **Day 53 (2026-12-27), a missing feature, with a test:** PDF from an HTML file (`crates/create/src/html.rs`, on the shared tokenizer).
- **Limits of day 53:** an HTML file gives its text and structure only. Style sheets, pictures (their description stands in), forms, frames and
  scripts are left out, so a page scripts fill in has nothing to give and is refused. No address on the web is opened, and `.mhtml` isn't read.
  Letters as for Markdown: Latin, Greek and Cyrillic. Layout tables, tables around tables, are read cell after cell.
- **Day 52 (2026-12-27), a missing feature, with a test:** the magnifier (`crates/ui-egui/src/canvas/loupe.rs`).
- **Limits of day 52:** the magnifier follows the pointer only, so by keyboard the page's own zoom does its work. It shows the page as the file has
  it: selections, the grid and guides, and text still being typed are not in it. Its size can't be changed.
- **Day 51 (2026-12-27), missing features, each with a test:** the grid, guides and snapping (`crates/ui-egui/src/canvas/guides.rs`).
- **Limits of day 51:** guides are kept while the document is open, not in the file or between starts, and don't follow pages that are moved.
  Crop, Redact, Snapshot, Fill & Sign and measuring don't snap, and nothing snaps to other objects. A guide is moved by the pointer only; by
  keyboard one is made with New guide and removed with Clear guides.
- **Day 50 (2026-12-27), missing features, each with a test:** splitting several files at once (`split_with_others`), the pointer's place on the page
  (`view.coordinates`).
- **Limits of day 50:** the other files are read into memory together, and ones that need a password are named and left out. The place is measured on
  the page as shown, turned with it, and isn't snapped to anything.
- **Looked at and left, with the reason:** #4856 (text to outlines) needs the outlines of a file's own fonts in the editor, which only the page renderer
  reads today: a piece of work of its own. #4001 (a memory limit for scripts): `eval` and `Function` are checked already; a limit needs a change
  inside the script engine or a separate process (with #7191). #5628 (aligning some rows of a paragraph): a page can't record it, so the next edit
  would undo it. #4957 (watermarks made by Acrobat): editing one needs its settings, which Acrobat keeps in its own form in the file.
- **Day 49 (2026-12-27), a report and missing features, each with a test:** #3504 (what is read stays limited at 256 MiB a page, and Find, Search &
  Redact and the CLI now say when a page was cut), national ID numbers and network addresses (`crates/redact/src/national_ids.rs`), part of a
  match left readable (`leave_last`).
- **Limits of day 49:** #3504's other half stays: editing reads up to 1 GiB of a page and the page view 256 MiB, so an edit can still see text the view
  doesn't. National numbers of other countries aren't known, nor Kosovo's 10-digit number, which has no published check digit. A version number
  written like 1.2.3.4 is taken for an IP address. Search in a folder doesn't name cut pages yet.
- **Day 48 (2026-12-27), missing features, each with a test:** PDF from Markdown (`crates/create/src/markdown.rs`, read with `pulldown-cmark`, MIT),
  pages from the clipboard (`insert_from_clipboard`). Right already, measured on rendered pages: #5532 (a stroke is at least a pixel wide; a line
  drawn as a filled box is not a stroke and stays as thin as it is).
- **Limits of day 48:** Markdown pages are US Letter; pictures are written as their description, never read from the disk or the web; HTML inside
  is left out; Chinese, Japanese, Arabic and other scripts are refused (as `.txt` they work); emoji are written as their code; footnotes and
  formulas aren't understood. The pages aren't tagged: Automatic tags does that.
- **Day 47 (2026-12-27), missing features, each with a test:** step and repeat, actual size cells, gutters and crop marks (`Cells`,
  `PageOrder::Repeat` in `crates/print`; #6649, whose booklet, creep and cut-and-stack were there), saved header, footer, watermark and
  background settings (`dialogs/marks_saved.rs`).
- **Limits of day 47:** one gap for both directions, no bleed drawn past a cell's edge, no registration marks or colour bars on a grid, and no two-sided
  repeat (front and back of a card on the same sheet). Settings are kept on this computer, a picked file isn't among them.
- **Day 46 (2026-12-27), missing features, each with a test:** #7850 (`crates/ui-egui/src/canvas/caret.rs`), #3992 (`app/policy.rs`,
  [administrators.md](administrators.md)), risky attachments (`crates/engine/src/attachments.rs`).
- **Limits of day 46:** caret browsing works with the Select tool, not in full screen or Edit; text that runs up or down the page is walked in reading
  order, but the caret stands upright; screen readers aren't told the letter it passes. The administrator's file fixes four settings, isn't
  Group Policy and doesn't reach the CLI. Attachments are judged by their name, not by what is in them.
- **Day 45 (2026-12-27), missing features, each with a test:** #4210 safe view (`OpenContext::with_safe_view`, `Session::enable_editing`,
  `zone::from_internet`), sites that open without asking and a switch for all web links (`app/links.rs`).
- **Limits of day 45:** safe view is off unless chosen in Preferences. The file is still read by the same program with the same rights (#7191 is the
  separate process). It isn't remembered that you enabled editing: a downloaded file asks again next time. Whether a file came from the
  internet is what the system recorded: a copy from a USB stick or a FAT disk has no such mark. The Downloads folder itself isn't a rule.
  A document without a file, such as an attachment opened from a trusted one, doesn't open in it.
- **Day 44 (2026-12-27), missing features, each with a test:** searching the PDFs of a folder (`crates/engine/src/folder_search.rs`,
  `folder_find`, `panels/folder_search_ui.rs`), the reader's place among the bookmarks (`here` in `panels/bookmarks.rs`).
- **Limits of day 44:** a folder search starts from the Search panel, so a document has to be open; it reads every file anew each time, there is no
  index; scans without recognized text have nothing to find, and files that need a password are left out and named. Comments, bookmarks and
  properties are not searched. Up to 5,000 files, 200 matches listed of each.
- **Day 43 (2026-12-27), medium reports and missing features, each with a test:** #7116 (`ScaleMode::Keep` in `crates/organize/src/scale.rs`),
  removing white margins (`crates/engine/src/margins.rs`, `page_trim_margins`; part of #2119).
- **Limits of day 43:** Scale pages has no preview, so content larger than the new size is only named in the dialog as hidden. White margins are
  found on a picture of the page: a scan with a grey or dirty edge has none, and a coloured page background neither. Up to 500 pages at a
  time, and the window waits for them.
- **Day 42 (2026-12-27), medium reports and missing features, each with a test:** #3831 (`crates/ui-egui/src/app/user_keys.rs`, the shortcuts
  dialog edits), aligning objects (`crates/engine/src/align.rs`, `Edit::AlignObjects`, `object_align`; part of #7694).
- **Limits of day 42:** changed shortcuts can't be exported or imported, and the keys the page view handles itself (listed under Fixed Keys) stay.
  Objects align to each other, not to the page, and there is no "same size". Form fields and comments don't align.
- **Day 41 (2026-12-27), medium reports, eighth group, each with a test:** #5167 and #7119 (`crates/edit/src/objects/drawings.rs`,
  `ObjectKind::Drawing`, `Edit::DeleteDrawings`), #6288 (`Edit::ReplacePages` with different counts, `src_to` in the dialog). Right already:
  #7866 (signatures of 13 letters and more, from the code), #6941 (Compare ▸ Overlay).
- **Limits of day 41:** a drawing can't be resized or recoloured, and there is no "select similar" or "delete on all pages". A path that also clips,
  one that covers the whole page and what a form XObject draws are not taken apart. A page with over 5,000 paths, a map or a big plan, lists
  none of them. A drawing stays where it is when a clipping path would cut it off at the new place. A pattern inside a moved shape stays
  put.
- **Day 40 (2026-12-27), medium reports, seventh group, each with a test:** #2631 (`crates/annot/src/count.rs`, `Edit::AddCountMark`,
  `measure_count`, `tools/count_ui.rs`), #2903 (`keep_rows` and `outline` in `edit_text_ui.rs`), #7297 (`MultiSelectModel` in `pdfcraft.wxs`),
  #4028 and #4082 (`tests/it/narrow_window.rs`: the old toolbar is gone, but the new bars cut their labels off too).
- **Limits of day 40:** counting is by hand, nothing is recognized; all marks look alike, the name tells them apart, and the measurements' CSV
  leaves them out (the comment summary has them). With the Text tool, text over the words of a paragraph still needs a click beside them
  and a drag. Windows itself hides a menu entry above 100 files, and only a real Explorer can show the new limit: the check reads
  the installer's value. #4843 (an eco preset) has no button: grayscale, two sides, pages per sheet and resolution are there, and the print
  dialog keeps them.
- **Day 39 (2026-12-27), medium reports, sixth group, each with a test:** #3738 (`crates/compare/src/pages.rs`), #3711
  (`crates/render/src/text/across.rs`), #7952 (`on_page` in `print_ui/sheet.rs`; only the preview was wrong).
- **Limits of day 39:** pages are matched by their words only, so scans without text, and a chosen range of pages, are compared by number, and
  so is the middle of two very long documents (over 250,000 pairs of pages). The two pages shown side by side don't scroll by the match.
  Only numbers and Latin letters of up to four characters are read into a vertical column.
- **Day 38 (2026-12-26), medium reports, fifth group, each with a test:** #6030 (`crates/annot/src/turn.rs`, `Edit::TurnAnnotation`), #2543
  (`crates/engine/src/field_clip.rs`, `Edit::PasteFieldsFrom`, `to_doc` of `form_copy_field`).
- **Limits of day 38:** a signature is turned by typing the angle, there is no handle to drag; built-in stamps and stamps with a line of text don't
  turn. A field pasted into another document brings its own scripts, but not the document's scripts they may call, and a
  calculation still names the fields of the document it came from.
- **Day 37 (2026-12-26), medium reports, fourth group, each with a test:** #2879 (`crates/render/src/svg.rs`, over `vendor/hayro-svg`), #3613
  (`apps/pdfcraft-cli/src/watch.rs`).
- **Limits of day 37:** an SVG leaves out overprint and knockout groups, and a very detailed page makes a large file. A watched folder is
  only a command: there is no window for it, and Windows' Task Scheduler or systemd has to start it with the computer. It takes `.pdf`
  files in the folder itself, not in folders in it.
- **Day 36 (2026-12-26), medium reports, third group, each with a test:** #5264 (`onto_page_under` in `crates/ui-egui/src/tools/object_ui.rs`,
  `move_objects_to_page` in the engine, `to_page` of `object_move`), #8007 (`crates/a11y/src/tagged_text.rs`), #7070
  (`crates/a11y/src/tag_boxes.rs`). Right already, tried with the command-line app: #4078, #3685 and #2098 (text in Polish, Greek, Cyrillic,
  Chinese, Arabic, Hebrew and mathematical signs is added and read back), #3586 (a Chinese watermark), #5311.
- **Limits of day 36:** a paragraph or picture moved to a page turned another way keeps its own direction, not the look it had; it goes on top of
  what is there; tags stay on the page it left. The pointer shows only the outline over the other page until it is let go. In the text of the
  tags, `/ActualText` set inside a page's content is not read.
- **Day 35 (2026-12-26), medium reports, second group, each with a test but where said:** #3445 (`crates/sign/src/pdf/clear.rs`,
  `Edit::ClearSignatures`, `sign_clear`), #3634 (`PAGE_TIME_LIMIT` in `crates/render/src/raster.rs`), #4714 (`right_label` in
  `crates/forms/src/detect.rs`), #8002 (`blue_ink`), #2527 (`Watermark::anchor`), #7933 (Did Save, Did Print and Will Close; Did Print
  has no test, as it needs a printer), #6267 (`preset` of `doc_print`; its command-line half), #7925 (memory only, no test of its own).
  Right already by tests we have: #5706, #3798, #4254, #3602, #3895, #2959, #6018, #4978, #2636, #5695.
- **Limits of day 35:** all the signatures go at once, not one of several. The time limit stops a page between two drawing steps, so one
  single step that never ends is not cut, and the web build has none. A row of check boxes in a right-to-left form is still labelled from
  the nearest words. The Print dialog has no named presets yet; it remembers the last settings only. Will Close scripts can show a message,
  but what they change is not saved. Not done, with the reason: #3945 (passwords in exported form data: Acrobat's formats have no way to say a
  value was left out, so an import would empty the field), #3504 (two size limits for one page's content, met only by files made for
  it), #5215 (macOS only), #7229 (needs the reporter's file).
- **Day 34 (2026-12-26), medium reports, first group, each with a test but where said:** #6739 (`cells_reaching_in` in `vendor/hayro`: the
  cells before one that reach into it are drawn too), #7219 (`needs_smooth_turn`, same file), #3510 (`emptied_block` in
  `crates/edit/src/text/lines.rs`), #7279 (`crates/organize/src/import/field_fonts.rs`), #4996 (`in_appearances` in
  `crates/optimize/src/images.rs`), #4112 (`Template::empty_repeats`), #5160, #6074 and #6079 (XFA arcs and fills), #8043 and #7068
  (`crates/a11y/src/autotag.rs`, `autotag_lists.rs`), #7730, #7955 (`links::beside_document`), #7693, #5311 and #7161 (WebP under a JPEG's
  name; the reporters' own files were not seen), #7015, #3257, #4688 (its menu half), #7887 (Windows only, `zone_of`; no test of its
  own: the read and the write it joins have theirs), #7701 (a test's own fault). Right already, tried: #5654 (Auto size fills the
  field), #3572 (a comment on a layer that is off is not drawn). Right already by reading or by tests we have: #6127, #6831, #5331, #7259,
  #4105, #4340, #4062, #4324, #6257 (a copied field gets a name of its own, in our wording), #7113, #7812, #6879, #5350, #5310, #6883, #5542.
- **Limits of day 34:** a link over a part of a text object is tagged beside the text, not around its words, so a reader says the text and
  then the link; auto-tag still refuses comments and form fields, and lists on turned pages, tables without lines (#7066) and markers whose
  numbers skip stay paragraphs. An XFA radial shading stays one colour, a part of an ellipse is drawn without its fill, and an empty repeat
  is still laid out once where a script may add rows. WebP is not written, only read; HEIC and AVIF are not read. Zoom to page level still
  shows the top of the next page under a page in a scrolling view (#4688: the page view is craft-libs'). A paragraph with an underline, or
  tagged for reading aloud, still nests when edited again. A pattern whose artwork reaches over more than ten steps is cut there. Not done, with the reason: #7923 (an attachment
  encrypted without its `/Type`: needs the object layer to know which streams attachments are), #4278 (notes that keep their size at every zoom:
  the page picture would have to be drawn anew for each), #4487, #4797 on XFA forms (their document scripts are not run), #4184, #7604, #5595, #6340 (need the reporters' files).
- **Day 33 (2026-12-26), the last small leftovers, each with a test:** paragraphs that read back as two after an edit (limit of day 23).
  A sweep put a word, and ten words, into 344 paragraphs of three rows or more in the pdf.js files up to 3 MB: 17 and 41 read back split
  before, 4 and 10 after, and no other paragraph changed. The rows an edit wrote now say where the paragraph goes on
  (`continues_wrap` in `crates/edit/src/text_regions/grouping.rs`), whatever their clip or container; touching pieces of a row it wrote
  join. Also #6916 (`is_roomy` in `crates/annot/src/modify.rs`; two old tests of the fit got boxes one row tall, since a tall one keeps
  its height now), #7789 and #6591 (`default_views_changed`), #6696 (`use_tool_from_home`). Right already on Windows Server 2025: #7131
  and #7949 (started again after closing maximized and minimized, the window restores to its size) and #5801 (no Alt key is sent at the
  start). Right already by reading: #7207. Spaces typed in a row stay (#4443).
- **Limits of day 33:** a paragraph still splits where a justified row has gaps over one and a half times the text size between pieces
  drawn apart, or gaps taken for a table's. A file that asks for a page display of its own still gets it on its first opening, unless
  Preferences ▸ Always use my default zoom and page layout is on. The printing reports (#7697, #7085, #7373, #3989 and others) need a
  printer and were not tried.
- **Day 32 (2026-12-26), more small leftovers, each with a test but where said:** #5763 (text at a quarter turn on screen is edited in its
  own direction: `edit_text_ui/frame.rs`, `TextBlock::level`); the actions after a link's script, and scripts after other actions
  (`follow_chain`, limits of day 25); line widths, borders, dates, Fill & Sign marks and signatures in points on a page of any unit (rest of
  #7277); groups whose subordinates are all on other pages (limit of day 27); headings tagged `H`; a hyphen where the style changes at a
  row's end in exports, when the page has the word whole; Fill & Sign's border list set a border it doesn't list to None (no test of its
  own). #7841 did not come back: Alt-drag, then Ctrl+C, copies the column on Windows Server 2025, whichever of Alt and the mouse is let go
  first.
- **Limits of day 32:** text at any other angle is still edited level; a turned paragraph has no width handles; a link's actions around a
  script are more than one step to undo; in a document of more than 100 pages a group is still found only from a page that has a
  subordinate.
- **Day 31 (2026-12-26), small leftovers and the window's buttons, each with a test but where said:** JPEG 2000 pictures in exports
  (`jpeg_2000` in `crates/create/src/extract.rs`, the limit of day 26); #5934 (`crates/edit/src/text_regions/hyphens.rs`: a hyphen at a row's
  end stays in numbers, names and the compounds that the page's other words show); #7729 (`RuleResult::nothing`); the About window without the lists of
  contributors and models; the window's buttons on Windows, seen in pictures from Windows Server 2025: the classic title bar flashed on
  maximize (`vendor/winit-fork`, no test of its own) and Maximize never lit up (`keep_on_maximize` in `crates/ui-egui/src/app/frame.rs`).
- **Limits of day 31:** a compound whose halves stand nowhere else on the page loses it. The other small ones: see day 32.
- **Day 30 (2026-12-26), Microsoft Store package (`docs/microsoft-store.md`):** made from a finished build and tried on Windows Server
  2025 by a workflow: install, start, open, combine, print, remove, and Microsoft's certification kit, which passes. Found there: a
  packaged program's `%LOCALAPPDATA%` is a private view in which a socket can be made but not reached, so a second PDF opened a second
  window; the Store copy now meets in its package's own folder.
- **Limits of day 30:** not tried on Windows 10 or on a Windows 11 computer of a person. The package is x64 only. The kit reports, without
  failing the package, that the programs can start other programs (printing and opening links do). An account name longer than about 20
  letters can make the socket's path too long; a second PDF then opens a window of its own. The name's trademark risk is open.
- **Day 29 (2026-12-25), the rest of #7790 and #4071, each with a test:** a damaged file's structure (bookmarks, comments, fields,
  links, layers, fonts, attachments, named destinations) is read by the light reader that reads whole ones. The two readers were compared
  on the pdf.js files up to 3 MB, as they are and damaged in four ways (end cut off, cut at 80%, bytes put in after the header, wrong
  `startxref`; the comparison is not in the tests): of the 3,229 cases that went to the second reader before, the light one read all,
  966 the second could not open, and it found at least as much in every one it accepts. The second had shown old field values in a file
  whose end was cut off. It stays for what the light one says it can't read: an object that is cut off, or pages other than the drawn
  ones (two of these cases found more there). An object is found by the generation in its own header, and a file cut off
  inside its cross-reference stream keeps its properties and encryption. A JBIG2 scan draws up to 2^29 pixels when its dictionary gives that size.
- **Limits of day 29:** files over 3 MB were not compared. The second reader still loads the whole file in the cases it is kept for.
- **Day 28 (2026-12-25), memory (#7790), each with a test but where said:** pictures count by their bytes, not their pixels, so a
  311-megapixel scan of one bit draws (#4071; 377 MB at its peak where the old way took 1.6 GB and drew nothing); what a decoder gives is
  counted again; a JPEG 2000 picture is refused by its header when its decoder would hold more than the allowance; the sections of a
  file's index share one limit (unit test in the vendored reader, run by hand); the reader for damaged files reads an object once;
  attachments are read with the light reader first (no test of its own: the existing ones give the same bytes).
- **Limits of day 28:** the allowance is 3 GB for the whole program, whatever the
  computer has. The allocations of the JPEG 2000 decoder itself, and of the drawing library, can't report a failure: the allowance is
  what holds them back. Damaged files and JBIG2 scans over 268 megapixels: see day 29. Nothing runs in a process of its own yet, so a crash still closes the window.
- **Day 27 (2026-12-25), what days 21 to 26 left, each with a test but for #5216:** #5516 (moving, colour, opacity, width, line endings and fill act on the
  whole group: `crates/annot/src/group.rs`), #8029 (`put_rtl_marks_on_letters` in `crates/render/src/text/order.rs`), #5641 (`LAID_OVER`
  in the same file), the rest of #5216 (Edit text greyed out) and of #7277 (text boxes and callouts drawn in the window), and new: #7045
  and #7759. Two limits did not come back when tried again: Hindi with bold words from LibreOffice comes out in order in Word (two fonts,
  rows that wrap), and a title in two fonts that wraps reads back as one paragraph. About 15 more reports read.
- **Limits of day 27:** the tooltips of a group's members are not shown, and a member that can't be redrawn keeps its look. Hebrew points that
  start exactly at a letter's edge say nothing about their letter and are left where they are drawn. Read and left: #7729 and #5934 (done on day 31), #5763 and #7841 (day 32), #6916 (day 33).
- **Day 26 (2026-12-25), more medium-priority reports, each with a test:** about 20 more read. Fixed: #2664, #6159, #7683, #7250, #3732,
  #4228, #7406, #6847, #6221, #6121, #6839, and #7277 for Fill & Sign. Right already: #3169 (has tests), #7249 (read, not run), #4950.
  None of the reporters' own files were tried.
- **Limits of day 26:** JPEG 2000 pictures in exports: done on day 31. A saved US date format from an earlier version counts
  as not picked, since those versions saved it unasked. Shift is known to a script only for clicks in the window. Read and left:
  #5516, #8029 and #5641 (done on day 27).
- **Day 25 (2026-12-25), more medium-priority reports, each with a test:** about 35 more read. Fixed: #3885, #5484, the `/Next` chains of
  #4524, #7731, #7741, #3659, #6902, #7277, #7408, #7412, #7457, #5016, #5503, #8014. Right already: #7301 and #7565 (now with a test: a
  font name typed in Format text filters the list), #5531, #3118, #3148, #3503, #7452. None of the reporters' own files were tried.
- **Limits of day 25:** text tagged as a paragraph is still told by its look. Global XFA fields are
  bound when the form is opened, not again when other data is imported. A left-to-right line that starts and ends with Hebrew or Arabic
  words is read from the right.
- **Day 24 (2026-12-25), medium-priority reports, each with a test:** the 665 open ones were listed and about 45 read. Fixed: #8064, #8012,
  #7865, #7679, #7275, #7140, #6677, #5216, #5008, #4997, #4712, #3672, and #4524 but for its `/Next` chains. #6327 is fixed by
  sorting the picked files by name on Windows; the Windows dialog itself was not tried. #3214 was right already. Turned text that grows
  over something says so (a limit of day 22).
- **Day 23 (2026-12-25), the sweep on other pages:** the second, the middle and the last page of the same files, with a word added, twelve
  words added and a word taken out (822 pages); no crash. Fixed, each with a test: word gaps of 0.15 to 0.2 of the size in a row without
  space glyphs were read as no gap, so an edit wrote the words together (`word_gap_in` in `crates/edit/src/text/interp.rs`); a wrapped
  row is told by its own marker, whatever it starts with (`continues_wrap`), and the unchanged row under the last rewritten one gets one.
- **Limits of day 23:** mostly gone on day 33. A paragraph can still read back as two when it was two texts taken for one.
- **Day 22 (2026-12-25), a sweep over real files:** `text_edit` put one word into up to four paragraphs of the first page of about 670
  files of the pdf.js corpus, and the page was read back: no crash, the other paragraphs as they were, no unannounced overlap but in the cases
  under the limits. Export to Word of the same files lost no visible text. What it found is fixed, each with a test: tight paragraphs
  (`rewrite_in_room` in `crates/edit/src/make_room.rs` moves what is below before the edit when the two would read as one after it);
  entries, items and indented rows (`break_gap`); a one-row paragraph's column (`column_end`); rows set to the right
  (`is_right_aligned`); condensed text (`letter_spacing` in `styled.rs`); text covered on the same row (`Room::Beside`); accented Latin
  letters (`type3_faces`); fonts with codes of several lengths (`Metrics::bytes_of`).
- **Limits of day 22:** words with mathematical italic letters or old scripts
  no bundled font has are refused, with the letter named; a gap of a few points between overprinted copies of a text is not told apart.
- **Day 21 (2026-12-25), export to Word, RTF, HTML and PowerPoint, each with a test:** a paragraph that goes on over its rows' ends in
  changed styles (bold words, a coloured name) is one paragraph with its words in order. Its reading blocks cover each other's rows, so
  they are now given as the runs of one paragraph (`ReadingBlocks::paragraphs`, `crates/edit/src/text_regions/reading.rs`;
  `Block::paragraph` in `crates/export`). Tables: an upright rule parts the text on both sides of it, however near (`Walls` in
  `crates/edit/src/text/cells.rs`); a ruled cell of more than five lines stays in its table; a run in another colour stays in the cell it
  follows; text that a rule parts from the table is no header of it.
- **Limits of day 21:** Whether a row that ends in another style than the next begins goes on is told by whether the next word had room,
  and only in rows of some width, so a narrow paragraph can still be split there. The text of a cell is in one style, the first one's.
  Without rules, cells closer than a word and a half are still one, and a line right over or under a table can be taken in as a row.
  Tried on files made by Chrome and LibreOffice, not by Word.
- **Round 3, day 20 (2026-12-25), each with a test:** a table's cell that grows makes its row taller. The page is opened up at the foot
  of the row (`crates/edit/src/make_room/open_up.rs`): text, rules, shading, pictures, links, fields and comments below go down together
  as far as the free space takes it, and what passes the foot (upright rules, frames, shading) gets longer. The same moves a rule, a
  picture or a link between paragraphs, which used to stop them. Next to another column of text only the paragraph's own column moves.
  A one-row text wraps at the end of its cell (`cell_end`: a rule, the edge of shading, or the text beside it) and no longer runs over
  the next cell. While you type, a justified text fills its rows (`justify_row`) and a one-row text wraps in its cell. A paragraph
  whose rows are tagged each on its own (LibreOffice) stays one after an edit that leaves its first row alone.
- **Limits of day 20:** Nothing moves, and the app says so, where the page has no room left, where a slanting or curved line or a picture
  passes the row's foot, where the page has an inline picture, a shading operator or items added with this app, or a measured line or
  drawing to move. A row that gets shorter is not closed up. A cell centred in its row grows downwards. The columns of a table keep their
  widths, so a word wider than its cell runs out of it. The push is seen once the edit is applied. Tried on files made by Chrome and
  LibreOffice, not by Word or Excel.
- **Round 3, day 19 (2026-12-25), each with a test:** existing Hindi, and the like in Devanagari, is edited (part of #7099, whose own
  file was not at hand). The page's words show which glyphs each syllable takes and where they stand
  (`crates/edit/src/text_regions/syllables.rs`), so a word whose syllables are all there keeps the document's font; other words are
  drawn from the bundled Devanagari face. The rows are laid out by what lays out Arabic (`joined.rs`, was `arabic.rs`). Both now keep the
  colours and bold words the paragraph has, let a part of it change colour or weight, and stay justified, Arabic from the right. The
  next edit learns the letters from what this one drew (`name_letters`, `looks_apart`). A sign set back over its letter no longer reads
  as a space after it (LibreOffice: "कै से"). A clip counts the size chosen for the whole paragraph, which it missed when the text had
  mixed styles: the top of enlarged text was cut off.
- **Limits of day 19:** Of the Indian scripts only Devanagari; text in the others is still refused where its font can't show the new
  letters. Part of an Arabic or Hindi text takes a colour or bold, not a size, font, underline or raised baseline. Where the page has
  no bold face the glyphs are thickened by a stroke, and such a word is not listed as bold afterwards. One size and spacing for a row. A
  lone Arabic title near the page's middle grows from its centre. Tried on files made by Chrome and LibreOffice, not by Word or InDesign.
- **Round 3, day 18 (2026-12-24), each with a test:** existing Arabic-script text is edited (#5727, #7243, #6419, #4555, part of #7221:
  `crates/edit/src/text_regions/joined.rs`). A row is laid out whole by the bidirectional algorithm. A subset has no joining tables,
  so which glyph is which form of a letter is learnt from the words the page shows, and a word whose forms are all there keeps
  the document's font; other words are drawn from the bundled Arabic face. Runs of a right-to-left row join into one row
  (`right_to_left_gap`), and one glyph of several letters reads in typing order. In a paragraph, a letter the font lacks sets its
  word in the substitute (#2378), as an edited line's already did, and the app names the letters (`EditNotice::AnotherFont`).
- **Limits of day 18:** The bundled Arabic face has no italic or serif. Words with vowel marks always take it. Hebrew keeps its own, older path. Persian fonts that name no open licence still can't be
  loaded (#7221, on purpose). Tried on files made by Chrome and LibreOffice, not by Word or InDesign.
- **Round 3, day 17 (2026-12-24), each with a test:** a paragraph that grows moves the ones below it down (`crates/edit/src/make_room.rs`),
  or says that it runs over them (`EditNotice::TextRunsOver`); the editor shows words running on into the next row while they are typed
  (`draft_wraps`); each word of a shaped line, or of one in a font without a space, has its own `/ActualText`, and a cluster's
  characters are shared out over its glyphs in `/ToUnicode` (#4919). Already right: #3962 (codes in the Macintosh glyph order, read by
  their glyph's name since an earlier version, with tests; its own file was not at hand) and #3804 (tried on a turned page: ș and ț are
  drawn, and a loaded document font can be chosen).
- **Limits of day 17:** A clip that ends among them, as macOS writes round every line, keeps them too. A paragraph that gets shorter pulls
  nothing up. Paragraphs closer to the longer one than a blank line move
  too, even when it would not touch them: nearer, the two would read as one. The push is seen once the edit is applied. Right-to-left lines keep one `/ActualText` for the whole line. #4919 was not tried
  in Acrobat or Foxit. Choosing a font for part of turned text is still refused.
- **Round 3, day 16 (2026-12-24), text that must not move when it is edited, each fix with a test:** whether a paragraph is justified is
  read off its rows (#2515: `TextBlock::justified`, `crates/edit/src/text_regions/flow.rs`) and kept, mixed styles included; words that
  no longer fit run into the next source row; a first row's indent is kept, and a deeply indented one is in its paragraph
  (`opens_indented`), not a line on the right margin; a space the font lacks is measured on the page, so letters are not squeezed;
  a clip that holds other text too grows with its text, which wraps at the clip's edge (#3877: `row_end`, `roomier_clips`); a line
  of the hidden text layer is edited as its phrase (#2413). #3744's four columns are four paragraphs here; its own file was not at hand.
- **Limits of day 16:** A justified paragraph of which only one row is full is known by gaps clearly wider than its
  last row's; otherwise it becomes left-aligned. A row that ends in a hyphen keeps its break, as the hyphen may be the word's own, so
  words before it can still stand on a short row. Rows that wrap by chance in a list or an address are told from wraps only by width
  (20 letters' sizes or more). Paragraphs with Thai or joined marks can't be justified.
- **Round 2, day 15 (2026-12-24):** the rest of #3432. Scripts fill choice lists (`addItem`, `clearItems`, `deleteItem`, `setItems`),
  word captions and run other events (`execEvent`), all kept with the form when it is saved (`Overrides` in `crates/xfa/src/script.rs`);
  script objects up to 2 MB. A script no longer starts from a copy of the whole form (`Nodes` in `crates/js/src/xfa/host.rs`), only from
  what changed: about six times as many run in the same time. The last title of #4766 (a run's own typeface).
- **Limits of day 15:** `execEvent` runs once the script that asked has ended, so that script can't read what it did, and an event
  already running isn't started again. `execCalculate` and `execValidate` do nothing. A new caption loses the old one's rich text.
  The scripts of one event have 5 s: the form of #3432 needs most of it here on opening, so a slow computer may leave its last
  set-up scripts out, and the app says so. Some of its scripts name objects this form doesn't have, and are reported as errors.
- **Round 2, day 14 (2026-12-24), six reports tried with the files their users attached (the files are not kept here), each fix with
  a test:** an edited line cut off by the clip macOS writes round every line (#5207: `roomier_clips` in
  `crates/edit/src/text/rewrite.rs`); a letter a Type 1 or bare CFF subset lacks written in it and drawn as nothing (#4966:
  `codes_with_named_glyphs` in `crates/fonts/src/pdf.rs`); a saved XFA form opened empty (#4766: a `subformSet` opens no data scope, its
  rows take the table's columns, and a radio button's value is its group's); XFA script objects, bare `resolveNode`, `selectedIndex`
  and `boundItem` (#4766, #3432: `crates/js/src/xfa/objects.rs`). #7526 and #7135 worked already.
  In the second half: redaction reads where a glyph's ink is from its outline (#5298: `crates/fonts/src/pdf/ink.rs`), besides the
  box of the font's metrics; letters a document's font joins are kept apart in the editor (#6377: `keep_letters_apart`). #4949 and
  #2841 worked already: radio buttons join a group by name and take a value each, and single page view draws the pages either side in advance.
- **Limits of day 14:** A script object's variables last for one script, not for as long as the form is open. A FormCalc script object is not read. A form with a `subformSet` filled and saved by an earlier version keeps those values
  where no viewer looks for them. A clip that hid part of a text before the edit stays, so a longer text is still cut there. Lines
  thinner than a pixel are drawn fainter than some viewers draw them. #4952's file was not at hand and #7099's holds a video only.
  Redaction uses the ink only to remove more: a glyph whose box is under a mark goes though its ink is beside it, and ink of which
  less than half is under the mark stays when its box is outside. #6377 was never seen here; typing "ti" in a form field worked
  before, and the joined letters are the likely cause in page text.
- **Round 2, day 13 (2026-12-24), high-priority reports, each with a test:** a file whose last table is wrong about
  thousands of objects read whole again for each (#3414: `header_positions` in `vendor/craft-pdf`); files over 2 GB taken
  for damaged ones, their offsets read in 32 bits (#3976: `vendor/hayro-syntax/src/xref.rs`; a 2.6 GB file tried by hand);
  pasted text refused for characters that show nothing (#7971) and accents typed apart drawn beside their letters
  (#5220: `crates/fonts/src/typed.rs`); check boxes of one name and other states all ticked together (#6262);
  right-to-left text exported in drawing order (#2486: `crates/export/src/layout.rs`).
- **Read on day 13 and closed without a change:** #3988 (the app says why the file window can't open and shows its own),
  #7645 (a selection runs on over pages), #7526 (Romanian letters in a font the file leaves out are drawn), #3914 (the
  frame guard is there), #6640 and #6169 (our own Wayland clipboard). #7956 stays as it is: a section with a border around
  something taller than the page is drawn without it, and the app says so. Hard links (#2658) are broken by every save on
  purpose: the new file replaces the old in one step, so a power cut can't leave half of it.
- **Limits of day 13:** text already in a file that is Arabic can't be edited with letters its font lacks (#5727 and five
  more like it; round 3); a paragraph of several rows with bold words in it went to Word in pieces (fixed on day 21); PowerPoint
  gets right-aligned lines, not a direction; #6377 ("i" after "t") did not happen here; #5298 (redaction measured by glyph
  outlines) is open.
- **Round 2, day 12 (2026-12-24), high-priority reports, each with a test:** an edit redrawing a whole line in its first
  run's text state (#3215: runs in another state are lines of their own, `crates/edit/src/text/lines.rs`); an edited tagged
  run losing its tag (#3219: `text/tagged.rs`, which drops the `/ActualText` the edit makes untrue); part of a vertical
  column formatted as a row, now refused, and a column of several runs edited into a row (#7280); redaction, its proof and the removal of hidden information passing over
  what a reference gives the type or number of (#7791: `crates/redact/src/direct.rs` writes those values out first);
  Chinese and Korean fonts that aren't embedded left blank in exports and prints (#5329, #5113); the page model and the
  renderer sizing a page differently when a number has no value or an own box shows nothing, and a page with `1e400` or
  `+inf` not there at all (#6477: `crates/redact/tests/it/page_size.rs` compares them); content past the nesting limits
  left out without a warning (#3119); only English offered for Tesseract (#7496: `document_languages`); Save writing over
  a file marked read-only (#2658).
- **Limits of day 12:** spacing that differs by less than a fiftieth of the size (words: a tenth) still follows the first
  run, as justified text would otherwise fall apart; invisible text that is edited is shown, as before; a value reached
  through two references in a row is not written out (a form matrix given that way is refused); Traditional Chinese is
  drawn by the Simplified face, in one weight; the languages show as "still all of them" until Tesseract has answered;
  hard links are still broken by a save (#2658).
- **Round 2, day 11 (2026-12-24), what the shared libraries held up, each with a test:** the reader crates are ours to
  change now (`vendor/README.md`). Objects glued to the `endobj` before them lost in repair (#7082); a page or bookmark lost
  by a full save when an update put its object back to an earlier generation (#6401); a Type 3 glyph that shows itself
  taking half a minute (#7385); Type 1 fonts labelled as CFF drawn from a stand-in (#6990); letters without widths piling
  up; spot inks that overprint hiding what is under them in PDF/X files (#5323: `crates/render/src/raster/overprint.rs`, by
  drawing each ink's plate); images of several pages decoded at once asking for memory without a common limit (#7790, the
  first of its stages); the redaction audit passing over a black box in JPEG 2000, in a CMYK JPEG or drawn as a letter of a
  Type 3 font (`crates/audit/src/cover/glyphs.rs`).
- **Limits of day 11:** overprint is drawn only in files that say they are PDF/X, and not while a page is still a preview;
  a page takes ten to fifteen times as long to draw with it, and one with more than 24 spot inks is drawn without; its colours
  come from the usual CMYK conversion, not the file's own output profile. #7790's other stages: see day 28.
- **Round 2, day 10 (2026-12-24), left over from day 9, each with a test:** Hindi, Marathi, Nepali and Georgian drawn as `?`
  or refused; a PDF made from a plain text file, and a comment summary or compare report, refusing or escaping every
  script but Latin, Greek and Cyrillic (`crates/create/src/text_font.rs`: Arabic and Hebrew paragraphs start at the right
  margin; a report escapes only what no face draws); bold and serif text drawn in the regular face where a bold or serif
  one ships (Latin, Greek, Cyrillic and Japanese bold, Japanese serif); an XFA line of Han broken by the widths of another
  face than it is drawn in (`crates/xfa/src/text.rs`, one face per text block). Glyph outlines are written to a tenth of a
  unit, about a fifth smaller.
- **Limits of day 10:** Telugu, Lao and other scripts without a face in craft-fonts still come out as `?`, with a warning
  (a face has to be added to storytold/craft-fonts, or the fork has to point at a font repository of its own); Chinese,
  Korean, Arabic, Hebrew, Thai, Devanagari and Georgian have only a regular sans-serif face there, so bold or serif text in
  them looks regular; italic is upright in every script here; outside text files a line's direction comes from its own
  first letter, and the text keeps its alignment (left unless the field or box says otherwise); Han without kana takes the
  Japanese face when it has all of it, else the Chinese one (LXGW WenKai Lite, a brush-like face, the only Chinese one
  small enough to ship); each distinct Chinese character adds about 4 KB to the file.
- **Round 2, day 8 (2026-12-23), left over from days 1 to 5, each with a test:** table cells drawn as text objects of
  their own a little apart selected and edited as one line (#7086: `crates/edit/src/text/cells.rs`, by cells that line up
  in the rows next to them; a row drawn by one operator with wide jumps is still one line, gap 3); the wheel over a field
  whose text is longer than its box (#4792); Word and HTML export ignoring a tag's replacement text (#3660: one line of
  the page's own content); `event.target.getField` and `resetForm` in XFA scripts (#4761, #4743: the reset shows when
  the script is done, and a signed box reports status 1, "not checked", since scripts don't validate signatures here);
  black or white pictures in indexed colour, CMYK, 1, 2 or 4 bits, fax and JBIG2 over text passed over by the redaction
  audit (#3117); Find text and redact freezing the window on more than a few pages (#3920; Combine Files and label
  printing also no longer read a file or page again when only the order or the range changes).
- **Read on day 8 and left:** a black box in JPEG 2000 or a CMYK JPEG, and one drawn as a Type 3 glyph, over text
  (#3117), done on day 11; the first read of up to 50 label
  pages is still on the UI thread (#3920); a document font for turned text (#3804: done, see day 17; letters the font lacks do
  draw); letters without widths piling up, done on day 11. Already right in this code:
  form scripts that keep state between events (#4154).
- **Round 2, day 7 (2026-12-23), left over from days 1 to 5, each with a test:** the replacement text of a structure
  element ignored in reading, Find and Copy (#3660: only for an element that is one line of the page's own content); two columns of prose read alternately when their paragraphs
  start at the same heights or one has a hole (#3682: `crates/render/src/text/columns.rs`; a page counts as columns by
  its shape, so a table whose cells all hold three lines or more can be taken for one); comments and fields on a layer
  that is off still drawn (#2986: a visibility expression on them is not read; page content was hidden already);
  Insert Pages from File dropping structure tags (#7025: into a tagged document only).
- **Checked on day 7 and already right:** one form data packet however many fields are filled (#5155), data no field is
  bound to kept (#5337), text in Type 1C fonts whose letters have made-up names (#3170, with such a font; the 821-page
  book itself was not at hand). Decided and left: a data reference inside an XFA section with no data of its own is
  looked up under that section, as the specification's empty data group for it has it (#5442).
- **Round 2, day 6 (2026-12-23), left over from days 1 to 5, each with a test:** the redaction audit passing over text
  under a picture that is black or white all over, inline ones and stencils included (#3117: a picture with a mask, of
  mixed colours or in a format listed in `crates/audit/README.md`, are still not judged), and over text a form XObject draws (#3218); one mark written over a radio group whose buttons have marks of
  their own (#6682); a typed password kept in the file when its field, listed by a parent it does not name, is flattened
  or deleted (#7979).
- **Checked on day 6 and already right:** italic and bold words inside a paragraph stay in it in the Word file (#4158;
  tried with a paragraph of three lines). Files vanishing on a network share (#5001): nothing in the save touches a
  folder's attributes; `packaging/windows/check-share-and-system.ps1` saves to a share on a real Windows, and installs
  the MSI as the system account (#5879).
- **Round 2, day 5 (2026-12-23), each with a test:** Extract and Split dropping structure tags (#7025: each part keeps
  the tags of its own pages); Compare Files freezing the window (#3920: files of more
  than a few pages are compared in the background, with progress and Cancel, and an edit or a closed file meanwhile drops
  the result); XFA fields and repeating sections bound by a data reference
  such as `$.ORDER.NUMBER` or `$.ITEMS[*]` showing nothing (#5442: predicates, `..` and data connections are still not
  followed); "Lock document after signing" ignored (#6865: a document an earlier signature locked with `/P 1` is not
  signed again, and later changes are judged by that level).
- **Read on day 5 and left:** overprint of spot colours (#5323) and one memory budget for all decoders (#7790), see day 11; `event.target.getField` in XFA scripts (#4761); the text editing reports #3962, #3877, #3744,
  #2413, #2378 (gap 3); upright vertical Chinese read as rows (#3712); the
  redaction proof and referenced `/Subtype` (#6770: nothing ships that uses it); phone numbers without separators are
  found only after a label such as "tel." (#3205, on purpose). Already right in this code: Reduce File Size on a PDF of
  pictures (#7597), a picture's crop buttons over text (#6420), a reload under an open dialog (#3917), page labels in
  Extract (#2670).
- **Read on day 4 and left:** the mouse wheel over a long multi-line field scrolls the page, not the field, whose text
  follows the caret (#4792: the page view takes the wheel before the field); cells of a printed table selected as one (#7086);
  forms scripts that need state between events (#4154, #4743). A shrunk scan mask is averaged here, not jagged (#4800).
- **Tried on day 2 and not reproduced:** a first signature stays valid after a second (#4817); redacting a word on a
  scan with an OCR layer keeps the rest of the scan (#5745). Already right in this code: a high-bit certificate
  serial (#6861), `/Rows 0` scans (#2352).
- **Read on day 2 and left:** an object header glued to `endobj` in a file whose table needs repair is lost
  (#7082) and Type 1 data declared as CFF is drawn wrong (#6990), both done on day 11;
  signature labels and redaction overlay text still draw only WinAnsi; Chinese,
  Japanese, Korean, Hebrew and Arabic in text boxes still come out as `?` (both done on day 9);
  about 25 printing, startup and display reports name no file or cause to test.
- **Read on day 1 and left:** #7385 and #6401 (both done on day 11).
- **Fix verified (2026-10-14):** raw-deflate fallback returns a decoding-limit error instead of
  accepting an empty partial stream when a misleading zlib header triggers a retry. Synthetic
  filter and COS stream regressions cover refusal at the limit and decoding within it.
- **Fix verified (2026-10-20, #3673):** Character encoding accepts Identity-H/V fonts
  whose Adobe CJK collection supplies the Unicode mapping, independently of predefined
  non-Identity CMaps. Unknown CMaps and foreign registries remain refused. Synthetic checker
  and read-only automation regressions cover the change; per-glyph validation and the
  separate embedded-font extraction gap remain open. No readiness or backlog re-count.
- **Impact:** every one is a user who lost trust. Crash reports outrank feature work
  (app-agents.md rule 13).
- **Estimate:** 45–80 h (≈ 0.2–0.4 h per issue). **Doc:** this file.

### 7. OCR reads only unaccented Latin

- **Missing:** every other script and accented Latin; editable-text output
  (Recognize text has deskew, rotation, despeckle and paper clean-up since day 84; Enhance scanned
  file removes the background and edge shadows on grey and RGB scans and despeckles those and 1-bit
  ones, fax and JBIG2 included since day 84; it reports CMYK, indexed and JPEG 2000 scans and scans
  drawn inside Form XObjects and leaves them as they are); MRC compression of several ink colours (one ink since day 86);
  pluggable engines; OCR in the
  browser; scanner input.
- **Evidence:** `ocr.ocr-languages` partial ("the models read only the Latin alphabet without
  accents"); 19 of 26 OCR features planned; #744
  (Dutch). Acrobat ships on-device recognition for dozens of languages.
- **Impact:** scanned documents are a core Pro workflow outside English.
- **Estimate:** 40–75 h, partly blocked on openly licensed models. **Doc:**
  [file-format-parity.md](file-format-parity.md).

### 8. Office export weak, Office import basic

- **Missing:** Word export of drawings; Excel export with pictures and form values; creating PDFs from HTML,
  web pages and PostScript; SVG/XML/EPS/PS/JPEG 2000 export. Office documents open from File ▸ Open
  through an installed LibreOffice, but Insert pages, Combine files and Create ▸ Multiple files
  don't take them yet.
- **Evidence:** `create.export-docx` partial; the synthetic invoice regression for
  #773 now covers absent inferred borders,
  floating watermark text and per-page section sizes. Exact font matching, vector rules and
  broader layout fidelity remain incomplete;
  `create.from-office` partial (LibreOffice sidecar; Writer and Calc never update linked content,
  but Impress has no such setting and the process's network access isn't sandboxed);
  `create.export-xlsx`, `create.export-pptx` partial;
  `create.from-html` planned.
- **Known residual risk:** conversion runs the user's installed LibreOffice. Brother Pdfly
  opens no connection itself. Macros are disabled, untrusted referer links are blocked,
  and Writer and Calc never update links. Impress has no link-update setting, and the
  `soffice` process isn't network-sandboxed, so linked content in presentations could be
  fetched. Sandboxing the converter is #6953.
- **Impact:** "Export PDF" and "Create PDF" are two of Acrobat's most used tools.
- **Gate:** lossy or missing sub-cases of the convert-and-share workflow (partial, not blocking).
  First beta items: the rest of Create PDF from Office (Insert, Combine and Create ▸ Multiple files
  on a worker, a Create ▸ From Office command; 5–10 h) and a Word export that keeps layout (20–35 h).
- **Estimate:** 55–100 h. **Doc:** [file-format-parity.md](file-format-parity.md).

### 9. No Preflight; PDF/A partial; PDF/X and PDF/UA absent

- **Missing:** Preflight (profiles, single checks and fixups, results tree, reports, droplets);
  PDF/A-1, PDF/A-4 and conformance levels a/u; PDF/X verify and convert; PDF/UA-1/2 verify; PDF/E,
  PDF/VT; output-intent choice; transparency flattening.
- **Evidence:** 12 Preflight features and 9 standards features planned; `optimize.pdfa-validate`,
  `optimize.pdfa-convert` partial (2b/3b structural rules; CMYK documents get no output intent).
  Acrobat ships hundreds of built-in Preflight profiles.
- **Impact:** blocks print shops, archives and accessibility compliance work.
- **Estimate:** 65–115 h. **Doc:** [pdf-spec-parity.md](pdf-spec-parity.md).

### 10. Signatures: no PKCS #11, timestamp servers or online revocation

- **Missing:** PKCS #11 tokens and smart cards on macOS and Linux; timestamp-server preferences;
  fetching OCSP/CRL online for LTV; FieldMDP and locking fields on signing; the OS trust store; EU
  Trusted Lists; signature graphics and saved appearances; compare signed version; signing in the
  browser.
- **Evidence:** `sign.pkcs11`, `sign.timestamp-servers`, `sign.field-mdp`, `sign.os-trust`,
  `sign.eutl` planned; `sign.pades-bt`, `sign.ltv`, `sign.ocsp-crl` partial (caller-supplied
  evidence). Users ask for Acrobat-like validation
  (#824,
  #775,
  #718).
- **Impact:** government and legal users sign with tokens and need B-LT/B-LTA.
- **Estimate:** 40–70 h; tokens need hardware to test. **Doc:** [pdf-spec-parity.md](pdf-spec-parity.md).

### 11. Accessibility: only text-only automatic structure creation

- **Missing:** apply auto-tag proposals to marked content and a valid parent tree, tag fields
  into structure trees with unusual layouts (only a direct Document root with a direct
  ParentTree Nums array is extended),
  visual Tags, Order and Content panels, Reading Order tool, table editor, Make Accessible action,
  Read Out Loud; full keyboard operation of Brother Pdfly itself and a screen-reader audit.
- **Evidence:** all 32 checker rules, figure alt text, tag property and sibling order edits, and
  a bounded auto-tag preview exist. Apply writes valid structure and parent-tree links for
  text-only files, tagging headings by size and weight, typed lists and links, and marking running headers and footers
  as pagination artifacts; it refuses mixed content and existing tags;
  `a11y.keyboard-only` (P0) planned, `a11y.app-screen-reader` partial.
- **Impact:** most untagged files still need another editor to build their structure; Brother Pdfly itself is
  not yet usable without a mouse.
- **Estimate:** 40–70 h. **Doc:** [target-app-parity.md](target-app-parity.md).

### 12. No measured fidelity harness against Acrobat

- **Missing:** side-by-side comparison of rendering, text extraction, form calculation and
  signature validation against Acrobat on synthetic fixtures; an interop suite that opens every
  kind of output we write (encrypted ones above all, after #774) in pdf.js, MuPDF and Poppler as
  oracle processes.
- **Progress (2026-10-14):** rendering now has an oracle too. `cargo xtask render-oracle` compares
  page 1 of every corpus file against Poppler's `pdftoppm` and reports a disagreement rate: the
  share of pixels with no near match in the other renderer's 3×3 neighbourhood, which forgives
  antialiasing and subpixel placement but not missing or wrong content (`crates/oracle`, module
  `pixels`). **First reading, 250 files at 72 dpi, tolerance 8: 229 compared, median 0.89%, mean
  2.16%, p90 5.35%, 25 within 0.1%.** It reports rather than gates — the corpus is not fetched on
  CI, and a first reading of a borrowed renderer is a baseline to improve on, not a bar to clear.
  The worst results cluster on JBIG2 `bitmap-*` files (`hayro-jbig2` carries 3 local patches) and
  on ZapfDingbats, which points the renderer work at something specific for the first time.
- **Read the score as a disagreement, not a verdict (2026-10-14).** The worst file of the 250,
  `bug1552113.pdf` at 84%, turned out to be Poppler's defect: it paints the link's `/Border [0 0
  112]` as a 112-unit band over the two lines of text, and the fixture is named "this text should
  be visible". Ours is the readable rendering. Anything at the top of the list needs a person to
  look at both images before it is treated as a bug of ours.
- **The JBIG2 cluster was Poppler too, and the suite checks itself (2026-10-14).** The next four
  worst files were JBIG2, which looked like a defect in `hayro-jbig2` and its local patches. It is
  the reverse. The 96 `bitmap-*.pdf` fixtures are a conformance suite: one picture encoded through
  every corner of JBIG2, so a correct decoder renders all 96 identically — a real test needing no
  reference image and no oracle. **We render 1 distinct image across all 96; Poppler renders 8**,
  drawing a blank page for the seven halftone-skip and symbol fixtures and mis-decoding TPGRON
  refinement (its output changes when TPGRON is switched on, which a correct decoder's cannot).
  Pinned as `crates/render/tests/it/jbig2_invariants.rs`. **Poppler is not a usable oracle for JBIG2**,
  and roughly a fifth of its fixtures should be read as its bugs rather than ours.
- **Annotations are shown, and that was measured rather than argued.** Poppler synthesises an
  appearance for an annotation that has none, where we draw only what the document carries (link
  borders without `/AP` are recorded as not covered under `view.render-annotation-appearances`), so
  showing them scores us for a known gap. Hiding them is worse, because it then scores Poppler for
  every appearance we *do* draw: over the same 250 files, shown gives mean 2.16% / p90 5.35% / 25
  files within 0.1%, hidden gives 2.18% / 5.55% / 22, with `annotation-tx3.pdf` jumping to 45.64%.
  The biases nearly cancel; `--hide-annotations` tells the two apart for one file at a time.
- **The text score was blind to reading order (2026-10-15).** Word F1 is a bag of words, so a page
  emitted back to front scores a perfect 1.000 — and reading order is most of what text extraction
  has left to get wrong (#2387, #2586). `cargo xtask text-oracle` now reports a second score: the
  longest common subsequence of the two word sequences over the longer one, both cut to 3,000
  words. The hole was not hypothetical. Measuring #2431, a change that moves text and alters
  nothing else, **word F1 called 26 of the 29 files whose output changed identical**, where the
  order score separated 18 improvements from 6 regressions and named their shape: forms, where a
  checkbox's number was parted from its label (`prefilled_f1040.pdf` 0.672 → 0.481). Read it as a
  disagreement, like the pixel score: the same split scored as a win on one file and a loss on
  another purely because `pdftotext` makes it in one place and not the other. The corpus-wide
  first reading has not been taken yet.
- **Evidence:** text extraction (word-F1 0.98 against `pdftotext`) and now rendering (above); qpdf
  checks written output on every CI run since `PDFCRAFT_ORACLES_REQUIRED`. Acrobat captures must
  stay local in `plan/acrobat/` (clean-room, clean-room.md).
- **Still missing:** Acrobat itself as the reference rather than other open renderers; form
  calculation and signature validation; the interop suite that opens every kind of output we write
  (encrypted ones above all, after #774) in pdf.js and MuPDF; and 15 of those 250 files could not
  be compared at all because the two renderers round the page box to different pixel sizes.
- **Impact:** until it is complete, quality numbers outside rendering and text are judgements.
- **Estimate:** counted in gap 2 (≈ 20–30 h of it; roughly a third done).
  **Doc:** [target-app-parity.md](target-app-parity.md).

### 13. Performance budgets and lazy loading of very large files

- **Missing:** `misc.performance-budgets` (P0) and `core.lazy-loading` (P0): open GB files within a
  memory budget, with budgets checked on Tier-1 platforms.
- **Evidence:** #307 brought a 9,156-page file from > 10 GiB to ≈ 500 MiB inspection, but
  file-backed input and global memory budgets remain open; blurry fonts at common resolutions
  (#730). Measured 2026-10-12 on synthetic files (release build, Linux): a 1 GiB file opens at
  1.0 GiB peak in 0.7 s, so viewing holds the whole file once; after edits it held two copies and
  peaked at three (3.1 GiB after five edits), because the previous working file stayed alive while
  the next was written. Edits now let go of it first: five edits peak at 2.1 GiB (8.5 s, was 16 s).
  Saving still peaks at three copies (the saved file is assembled in memory beside the working
  one), and display appearances for comments without one add a copy. A 100,000-page file (28 MB)
  opens at 403 MiB in 5.5 s and each edit re-inspects it for ≈ 5 s.
- **Blocked part:** reading a GB file from disk on demand (`ByteSource`) needs every reader to
  take ranges, but the `hayro` renderer parses one contiguous buffer (`Pdf::new(PdfData)`), so it
  waits on gap 2's renderer decision. Until then the budget is one copy of the file to view and two
  to edit.
- **Windows without a graphics driver** (virtual machines, some Remote Desktop sessions): Windows draws the window
  in software. That was 0.8–1.1 s for a menu row on AMD processors, nearly all of it spent sampling textures, which
  the app now avoids there (`vendor/egui-wgpu-0.37`). Many small shapes still cost more than on a graphics card.
- **Estimate:** 25–45 h. **Doc:** this file.

### 14. Arabic RTL unqualified end to end; no Hindi, Indonesian, Korean

- **Missing:** end-to-end qualification of right-to-left interface workflows on native platforms
  and in the browser (typed RTL text, IME composition, clipboard/selection and complex multi-line
  bidirectional text); catalogs for Hindi, Indonesian and Korean (Acrobat ships Korean; it ships
  Arabic in its Middle East edition; it ships none of Hindi or Indonesian). The logical catalog,
  explicit right-to-left label direction and mirrored stock chrome are implemented and
  unit-tested; complex RTL workflows are not yet accepted.
  Vietnamese ships as a catalog (`vi`, 100% of the current localizable union) but stays `partial`
  like other non-English languages (no translated help; engine/OS details stay English).
- **Evidence:** [localization.md](localization.md) §Arabic; `misc.rtl-ui` planned (end-to-end
  qualification pending).
- **Estimate:** 25–45 h (Arabic RTL 20–35, three catalogs 8–12 plus review). **Doc:**
  [localization-parity.md](localization-parity.md).

### 15. Forms: JavaScript object model, actions, submit, XFA depth

- **Missing:** the wider Acrobat JavaScript object model (annotations, layers, dialogs), the
  debugger, rich-text values; XFA flattening and complete dynamic-form fidelity.
- **Evidence:** `form.js-host` partial, `form.document-actions`, `form.submit-form`,
  `edit.action-javascript`, `form.js-debugger`, `form.xfa-flatten` planned; XFA layout, FormCalc
  and data partial.
- **Estimate:** 40–75 h. **Doc:** [pdf-spec-parity.md](pdf-spec-parity.md).

### 16. UI precision gaps

- **Missing:** moving several selected objects across pages (same-page moves shipped, #844), single-key tool accelerators,
  rulers, grids and guides, loupe and dynamic zoom, multiple windows and spreadsheet split (split
  view shipped), comment
  pop-ups that can be moved, connector lines, customisable quick tools; shortcut display and tool-mode bugs (#746, #721), macOS window controls
  (#789).
- **Estimate:** 30–60 h. **Doc:** [ui-parity.md](ui-parity.md).

### 17. Certificate security and other protect gaps

- **Missing:** encrypting for certificate recipients (and opening such files), security policies,
  attachment-only encryption, a choice of country for redaction patterns, folder
  redaction.
- **Estimate:** 15–30 h. **Doc:** [pdf-spec-parity.md](pdf-spec-parity.md).

### 18. Print production tools absent

- **Missing:** Output Preview, separations, total area coverage, overprint preview, ink manager,
  colour conversion, fix hairlines, flattener preview, colour management settings;
  print as image; PostScript output. Printer marks are in (Print production ▸ Add printer marks…).
  colour conversion, printer marks, flattener preview, colour management settings;
  print as image; PostScript output. Fix hairlines is in (Print production ▸ Fix hairlines…).
- **Evidence:** 17 print-production features planned (L area).
- **Estimate:** 25–45 h (part of the L area's 30–55). **Doc:** [target-app-parity.md](target-app-parity.md).

### 19. Preferences mostly missing

- **Missing:** most of Acrobat's twenty or so preference pages (General, Documents, Commenting, Forms, Identity,
  Signatures, Security, Measuring, Units and guides, Convert, …). Today: Interface language,
  Documents and view, Identity, Fill & Sign, JavaScript.
- **Estimate:** 15–25 h. **Doc:** [ui-parity.md](ui-parity.md).

### 20. Scanners, GPU page rendering, pen pressure, Read Out Loud

- **Missing:** TWAIN/WIA/ICA/SANE scanning; GPU-accelerated page rendering (pages are rasterized on
  the CPU and uploaded); pressure-sensitive ink; platform text-to-speech.
- **Estimate:** 25–50 h; scanners need hardware. **Doc:** [hardware-parity.md](hardware-parity.md).

### 21. Compare: filters by Acrobat's finer kinds of change, page ranges, scanned documents

- **Done:** the synchronised side-by-side view; the Compare panel's Show: Text / Visual filter
  (Text hides the text changes from the list and the shading, Visual hides the visual differences
  from the shading; they are counted, not listed).
- **Missing:** telling images, annotations, formatting and background/header-footer changes apart
  (all of them are Visual today), scrolling the two halves by matching content rather than by
  offset, page ranges, scanned documents.
- **Estimate:** 8–16 h. **Doc:** [target-app-parity.md](target-app-parity.md).

### 22. PDF 2.0 extras, linearization, Arlington validation

- **Missing:** UTF-8 text strings, associated files (`/AF`), document parts, structure namespaces;
  linearized save (Fast Web View); deterministic save; structural validation against the Arlington
  model.
- **Estimate:** 20–35 h. **Doc:** [pdf-spec-parity.md](pdf-spec-parity.md).

### 23. Local AI provider

- **Missing:** the opt-in provider interface (local model or the user's own endpoint) and the
  features on it: summarize, ask with page citations, alternate-text and redaction suggestions.
  Acrobat's AI Assistant is a cloud service and out of scope.
- **Estimate:** 20–40 h. **Doc:** [target-app-parity.md](target-app-parity.md).

### 24. Checklist not diffed against Acrobat's own menus

- **Missing:** a menu and tool listing captured from Acrobat (names only, `plan/acrobat/`, never
  committed) diffed against the checklist, so that features the checklist never listed show up.
  `misc.localization` and `misc.installers` are now `partial` (Chinese, Telugu and Arabic are not
  fully usable yet; Linux packages are unsigned).
- **Estimate:** 4–8 h. **Doc:** [target-app-parity.md](target-app-parity.md).

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-12-23 | minor | Gap 6: the critical reports of the upstream project read, twelve groups of wrong results or crashes fixed, and what stays open listed. |
| 2026-11-27 | minor | Gap 3: a row distinctly smaller than the one above, opening rows of its own size at their own leading, starts a new paragraph, so editing a heading no longer rewrites the body under it (#1756). A title block at one even step stays one region. Estimates unchanged. |
| 2026-11-11 | minor | Gap 8: known residual risk for the LibreOffice sidecar (Impress has no link-update setting; the soffice process isn't network-sandboxed). Sandboxing tracked in #6953. Estimates unchanged. |
| 2026-10-26 | minor | Gap 8: the LibreOffice profile never updates Writer or Calc linked content on load; Impress has no such setting and the process's network access isn't sandboxed. Estimates unchanged. |
| 2026-10-25 | minor | Gaps 5 and 14 current state: native release builds embed LXGW WenKai Lite for Simplified Chinese, while the web build has no Hans face; Arabic catalogs stay logical with explicit RTL label direction and mirrored stock chrome, while native/browser RTL input, IME and complex workflows remain unqualified. Estimates unchanged. |
| 2026-10-18 | minor | Gap 3: #2517 a partial rewrite keeps a kept source row in the paragraph and leaves the next marked region closed around its text. Estimates unchanged. |
| 2026-10-15 | minor | Gap 3: #2517 a blank line at ordinary leading stays a paragraph break. Estimates unchanged. |
| 2026-10-19 | minor | Gap 2: a Type 0 font whose `/ToUnicode` is the name `/Identity-H` or `/Identity-V` (WSCAD) reads its codes as Unicode, so such pages have text to select, find and edit (hayro-interpret patch 44, `view.render-cid-fonts`). Estimates unchanged. |
| 2026-10-15 | minor | Gap 21: the side-by-side view had already shipped; the Compare panel filters text changes and visual differences. Estimate 10–20 h → 8–16 h |
| 2026-10-20 | minor | Gap 6 #3673: Character encoding accepts Identity-H/V with Adobe CJK collections, or a predefined non-Identity CMap; negative and indirect-reference regressions and a read-only automation test passed after failing before the fix. Per-glyph validation and embedded-font extraction remain separate. Scores and estimates unchanged. |
| 2026-10-17 | minor | Gap 6: the redaction audit counts a cover over one word of a long line instead of a clean bill (#2662, fixed by #2698). Estimates unchanged. |
| 2026-10-15 | minor | Gap 12: the text oracle scores reading order as well as word F1, which is a bag of words and cannot see order; the first measurement separated 18 improvements from 6 regressions in a change F1 called unchanged on 26 of 29 files. Estimates unchanged. |
| 2026-10-14 | minor | M1: raw-deflate fallback preserves decoding-limit errors in strict and tolerant decoding; synthetic filter and COS stream regressions. Estimates unchanged. |
| 2026-10-15 | minor | Gap 3: find and replace in Edit text mode (the Find box's Replace row, `text_replace`); each match is rewritten inside its own paragraph, and matches in form fields, comments or across paragraphs are left and counted. Estimates unchanged. |
| 2026-10-15 | patch | Gap 24: record localization and installers as partial (unusable Chinese, Telugu and Arabic; unsigned Linux packages) |
| 2026-10-13 | minor | Gap 6: Organize Pages selects and reveals the current page on open, including after an earlier grid selection elsewhere (#1910). Estimates unchanged. |
| 2026-10-12 | minor | Gap 6: rubber stamps, explicit image rectangles and PDF-page stamps read upright on rotated pages (#1398). Estimates unchanged. |
| 2026-10-12 | minor | #1316: replacing a line or paragraph keeps a neighbouring line whose glyph box overlaps. Gap 3 remains. Estimates unchanged. |
| 2026-10-12 | minor | Exclusive image crops resize with their pixels across nested states, intervening operators and content streams; shared clips remain fixed. Synthetic engine/tool regressions and private image save/reopen checks; estimates unchanged. |
| 2026-10-12 | minor | Gap 13: measured large-file memory; edits no longer keep the previous working file while writing the next (peak 3 → 2 copies); file-backed input recorded as blocked on gap 2 |
| 2026-10-11 | minor | Closed gap 4: the web build prints through the browser's print dialog (sheets drawn by Brother Pdfly at 150–300 dpi, one per printed page); number kept |
| 2026-10-11 | minor | Word invoice failure #773 has synthetic regression coverage; broader Office conversion remains gap 8. |
| 2026-10-11 | minor | Contributor fork: mixed-style visual regions, source-font space reuse and a read-only textless background. Embedded sfnt source faces and Mac subset Unicode mappings keep edit baselines stable; live frames follow Apply/Save geometry as text grows or shrinks. Engine/tool/UI regressions and private all-page checks cover the changes; full matching font import, CFF, range styles, shaping and private Chinese typing checks added; legacy programs and general fidelity remain open; estimates unchanged |
| 2026-10-11 | patch | Gap 2: 23 hayro-interpret and 10 hayro patches after axial and radial shadings became native gradients (backport of hayro 0.8) |
| 2026-10-11 | minor | Closed gap 1 (#774, fixed by #836; numbers kept, its interop suite moved to gap 12); gap 6 lists the fixed #799–#821 batch; gap 3 and 16 updated for #844 (same-page move), #740 (column select) and #759 (1:1 touchpad scrolling) |
| 2026-10-10 | minor | Removed the alpha markers: with the cross-app gate rule, gaps 1 and 8 are partial sub-cases, not blockers; stage alpha |
| 2026-10-10 | minor | Marked the alpha blockers (gap 1 and the Office part of gap 8) after the core-workflow gate put the stage at pre-alpha |
| 2026-10-10 | major | Created. Ranked 24 gaps from the 2026-10-10 re-measure, the open GitHub issues and the former ROADMAP.md §Where we're lacking and where we're going (renderer, hardening, fidelity, editing, Pro workflows, 1.0 polish), which this file replaces |
