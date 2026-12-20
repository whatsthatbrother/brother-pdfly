# Brother Pdfly app icon

<img src="pdfcraft-small.svg" alt="Brother Pdfly app icon: a white page with a blue letter b on a blue tile" width="128">

**Design:** a white page with a folded corner on a blue tile, a bold blue lower-case **b** (Brother) on the
page, and an amber wing leaving the page (pdf*ly*). A placeholder mark until a final logo is drawn: replace
`pdfcraft.svg` and run `packaging/icons.sh`.

**Palette:**

| Colour | Hex | Used for |
|---|---|---|
| Brother blue (app colour) | `#2A4BD7` | the letter, the theme accent |
| Tile gradient | `#3B5BF0` → `#1E36B8` | the full-bleed field |
| Paper | `#FFFFFF` / fold `#C9D3FB` | the page |
| Amber | `#FFB020` | the wing |

**Tile:** `viewBox="0 0 512 512"`, a rounded square with `rx=112` that clips everything. Windows and Linux
icons use the full-bleed tile. macOS icons put it on Apple's grid (an 824 px body centred on a transparent
1024 px canvas).

Licence: [LICENSE.txt](LICENSE.txt) (`MIT OR Apache-2.0`, like the repo).

## Files

| File | What it is |
|---|---|
| `pdfcraft.svg` | the master vector; every PNG, `.ico` and `.icns` is rendered from it |
| `pdfcraft-small.svg` | a copy of the master for the in-app mark (About, home screen) and this README |
| `pdfcraft-1024.png` | 1024 px on Apple's grid; also the runtime Dock icon on macOS |
| `pdfcraft.icns` | macOS icon (16–1024 px) |
| `pdfcraft.ico` | Windows icon (16–256 px), embedded in `brother-pdfly.exe` by `apps/pdfcraft/build.rs` |
| `pdfcraft-document.svg` | Windows PDF file icon master: a Lucide document outline, red badge and outlined PDF lettering; no font dependency |
| `pdfcraft-document.ico` | Windows PDF file icon (16–256 px), embedded as resource 2 in `brother-pdfly.exe` |
| `hicolor/<n>x<n>/apps/io.github.whatsthatbrother.BrotherPdfly.png` | Linux hicolor theme, 16–512 px; the 256 px one is the runtime icon on Windows and Linux |
| `hicolor/scalable/apps/io.github.whatsthatbrother.BrotherPdfly.svg` | Linux scalable icon (copy of the master) |

Where it shows: `apps/pdfcraft/src/main.rs` sets the window icon (Dock, taskbar, Alt-Tab, launcher) and the
Wayland app id `io.github.whatsthatbrother.BrotherPdfly`; `packaging/linux/io.github.whatsthatbrother.BrotherPdfly.desktop` names the
hicolor icon.

Windows PDF files use resource 2 (`"brother-pdfly.exe",-2`) when Brother Pdfly is chosen as the default
reader; the app keeps resource 1. The document outline is adapted from Lucide `file-text`
1.49.0 (ISC); its badge and outlined lettering are original (`MIT OR Apache-2.0`), covered by
[LICENSE-document.txt](LICENSE-document.txt). Both icons are embedded, requiring no runtime
sidecar. This provides a file type icon; first-page thumbnails still need a thumbnail provider.

## Regenerate

```sh
packaging/icons.sh        # needs resvg and python3; iconutil (macOS) for the .icns
cargo xtask assets        # then update the sha256 values in ATTRIBUTION.toml and run with --write
```
