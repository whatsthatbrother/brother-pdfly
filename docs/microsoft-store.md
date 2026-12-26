# Microsoft Store

Brother Pdfly goes to the Store as an MSIX package. Microsoft signs it, hosts it and updates it, so it needs no
certificate of ours and shows no SmartScreen warning. The MSI, the setup and the portable zip stay as they are.

## Before the name is reserved

**The name is an open risk.** "Brother" is a trademark of Brother Industries, Ltd., which makes printers and scanners
and has software for them. Store policies 10.1.1 and 11.2 ask for a name that doesn't suggest another company, and a
PDF app is close to what that company does. The Store may refuse the name, or the company may ask for its removal
later. This is no legal advice; the owner decides. The name in the Store is `displayName` in
`packaging/windows/store/identity.json` and can differ from the name of the program elsewhere, but people would then
see two names.

## Making the package

*Actions ▸ Microsoft Store package ▸ Run workflow*, with the id of a finished *Windows build* run or a release tag.
`packaging/windows/msix.ps1` packs the programs of that build's portable zip, without building again;
`packaging/windows/check-store-package.ps1` signs a copy with a certificate made on the spot, installs it on a clean
Windows, starts it, opens a PDF from its menu entry, combines, prints, removes it, and runs Microsoft's certification
kit. The package is attached to the run as `store-package`, unsigned, as the Store wants it. Nothing is published.

- `packaging/windows/store/identity.json` holds the name and publisher Partner Center gives. While `reserved` is
  `false` the package is a test and its file name says `store-test`.
- The Store takes no version that starts with 0, so the first number there is one more than ours: 0.24.1 is 1.24.1.0,
  and 1.0.0 will be 2.0.0.0. The app shows our own number.
- x64 only. No ARM64 build is made for Windows in this repository's workflows.

## What differs from the installed copy

- Updates come from the Store: the app asks GitHub nothing, and Help ▸ Check for updates says so
  (`crates/ui-egui/src/store.rs`).
- Settings, logs and recovery files are in the package's private folder
  (`%LOCALAPPDATA%\Packages\<package>\LocalCache`). They are separate from an installed copy's and go when it is removed.
- A PDF's menu has Open with and Combine files. "Create PDF with Brother Pdfly" for pictures is left out, because a
  package can only offer it by also offering itself as a program that opens pictures.
- `brother-pdfly-cli` works by its name in any terminal. AI agents set up from the window are given the program's
  own path, which has the version in it, so the entry has to be set up again after an update; by hand,
  `brother-pdfly-cli` as the command keeps working.

## Sending it (the owner)

1. Open a free individual account at <https://storedeveloper.microsoft.com>: a personal Microsoft account, an
   identity document and a selfie. The country can't be changed later. The publisher name is what people see.
2. Partner Center ▸ Apps and games ▸ New product ▸ MSIX or PWA app: reserve the name.
3. Product management ▸ Product identity: copy *Package/Identity/Name*, *Package/Identity/Publisher* and
   *Package/Properties/PublisherDisplayName* into `identity.json` exactly, and set `reserved` to `true`. They are not
   secret.
4. Make the package, download `store-package` from the run and upload the `.msix` in the submission.
5. Fill in the listing below, the age rating questions (no violence, no purchases, no content shared between people)
   and the privacy policy's address.
6. *Submission options* asks why the package needs `runFullTrust`:

   > Brother Pdfly is a desktop (Win32) PDF editor. It opens and saves the files people pick in any folder, prints
   > through Windows printer drivers and hands files over to its open window. These need an ordinary desktop program.

Microsoft then tests the app. When, and whether, it is approved is Microsoft's decision.

## The listing (English)

**Category:** Productivity. **Price:** Free. **Website:** <https://whatsthatbrother.github.io/workly/pdfly/>.
**Support:** <https://github.com/whatsthatbrother/brother-pdfly/issues>.
**Privacy policy:** `docs/privacy.md`, at an address people can open.

**Short description**

> Read, organize, fill, sign and secure PDFs. Fast, offline and private.

**Description**

> Brother Pdfly is a free, open-source PDF editor that works on your computer. Your documents are not uploaded, there
> is no account, and nothing is measured.
>
> Read: tabs, search, bookmarks, layers, light and dark themes.
> Edit: change text and pictures in a PDF, add text, links and page numbers.
> Organize: combine, split, rotate, reorder, crop and extract pages.
> Comment: highlight, notes, drawings, stamps and measurements.
> Forms: fill in forms and make your own.
> Sign: draw or type a signature, or sign with a digital certificate.
> Protect: passwords, redaction and removing hidden information.
> Scans: recognize text, so a scan can be searched and copied.
> Convert: export to Word, PowerPoint, HTML and pictures; make PDFs from pictures and text.
>
> Good to know: text is recognized best in clean scans; complicated page layouts can change in an export to Word; and
> some very complex forms do not run all their scripts.

**Search terms** (seven at most): pdf editor, pdf reader, merge pdf, split pdf, sign pdf, fill form, ocr

**Pictures:** at least one screenshot, 1366 × 768 or larger, PNG.
