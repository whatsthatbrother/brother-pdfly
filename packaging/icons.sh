#!/usr/bin/env bash
# Regenerate the Brother Pdfly app icons from assets/app-icon/pdfcraft.svg and the Windows PDF file icon
# from assets/app-icon/pdfcraft-document.svg. Both are master vectors.
#
# Needs: resvg (brew install resvg / cargo install resvg) and python3 (stdlib only, for the .ico).
# On macOS, iconutil also writes the .icns. The outputs are committed, so building and packaging
# never need these tools. After running it, update the sha256 values in ATTRIBUTION.toml, then
# `cargo xtask assets --write`.
#
#   packaging/icons.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIR="$ROOT/assets/app-icon"
SVG="$DIR/pdfcraft.svg"
ID="io.github.whatsthatbrother.BrotherPdfly"  # pdfcraft_brand::APP_ID
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

if command -v resvg >/dev/null; then RENDERER=resvg
elif command -v rsvg-convert >/dev/null; then RENDERER=rsvg-convert
else echo "error: neither resvg nor rsvg-convert found (brew install resvg)" >&2; exit 1; fi

# The master is a full-bleed tile: right for Windows and Linux. macOS icons follow
# Apple's grid instead: an 824 px body centred on a transparent 1024 canvas.
MAC="$TMP/macos.svg"
# The master nested inline (not linked through <image>), so every renderer draws it.
python3 - "$SVG" "$MAC" <<'PY'
import re, sys
master = open(sys.argv[1]).read()
box = re.search(r'viewBox="([^"]+)"', master).group(1)
inner = re.sub(r"^.*?<svg[^>]*>", "", master, count=1, flags=re.S).rsplit("</svg>", 1)[0]
open(sys.argv[2], "w").write('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">'
    '<svg x="100" y="100" width="824" height="824" viewBox="' + box + '">' + inner + "</svg></svg>")
PY

render() {
  local src="$1" size="$2" out="$3"
  if [ "$RENDERER" = resvg ]; then resvg -w "$size" -h "$size" "$src" "$out" </dev/null
  else rsvg-convert -w "$size" -h "$size" "$src" -o "$out" </dev/null; fi
}

# 1024 px PNG on Apple's grid (also the runtime Dock icon on macOS, see apps/pdfcraft/src/main.rs).
render "$MAC" 1024 "$DIR/pdfcraft-1024.png"

# Linux hicolor theme (full bleed; hicolor/256x256 is also the runtime icon on Windows and Linux).
for s in 16 24 32 48 64 128 256 512; do
  mkdir -p "$DIR/hicolor/${s}x${s}/apps"
  render "$SVG" "$s" "$DIR/hicolor/${s}x${s}/apps/$ID.png"
done
mkdir -p "$DIR/hicolor/scalable/apps"
cp "$SVG" "$DIR/hicolor/scalable/apps/$ID.svg"

# Windows .ico: PNG-compressed entries, 16-256 px. The document icon has its own resource
# in pdfcraft.exe; the app icon remains the first/default icon.
# The document icon (pdfcraft-document) is unchanged artwork; regenerate it too with ICONS_DOCUMENT=1.
for name in pdfcraft ${ICONS_DOCUMENT:+pdfcraft-document}; do
  ICO_PNGS=()
  for s in 16 20 24 32 40 48 64 128 256; do
    render "$DIR/$name.svg" "$s" "$TMP/$name-$s.png"
    ICO_PNGS+=("$TMP/$name-$s.png")
  done
  python3 - "$DIR/$name.ico" "${ICO_PNGS[@]}" <<'PY'
import struct, sys
out, pngs = sys.argv[1], sys.argv[2:]
blobs = [open(p, "rb").read() for p in pngs]
head = struct.pack("<HHH", 0, 1, len(blobs))
entries, data, offset = b"", b"", 6 + 16 * len(blobs)
for b in blobs:
    w, h = struct.unpack(">II", b[16:24])  # IHDR
    entries += struct.pack("<BBBBHHII", w % 256, h % 256, 0, 0, 1, 32, len(b), offset)
    data += b
    offset += len(b)
open(out, "wb").write(head + entries + data)
PY
done

# macOS .icns.
if command -v iconutil >/dev/null; then
  SET="$TMP/pdfcraft.iconset"
  mkdir -p "$SET"
  for s in 16 32 128 256 512; do
    render "$MAC" "$s" "$SET/icon_${s}x${s}.png"
    render "$MAC" $((s * 2)) "$SET/icon_${s}x${s}@2x.png"
  done
  iconutil -c icns -o "$DIR/pdfcraft.icns" "$SET"
else
  # Without iconutil: an .icns of PNG entries (ic07-ic10 hold 128-1024 px PNGs; macOS reads them).
  for s in 128 256 512 1024; do render "$MAC" "$s" "$TMP/mac-$s.png"; done
  python3 - "$DIR/pdfcraft.icns" "$TMP" <<'PY'
import struct, sys
out, tmp = sys.argv[1], sys.argv[2]
body = b""
for kind, size in ((b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024)):
    png = open(f"{tmp}/mac-{size}.png", "rb").read()
    body += kind + struct.pack(">I", 8 + len(png)) + png
open(out, "wb").write(b"icns" + struct.pack(">I", 8 + len(body)) + body)
PY
fi

# The suite's app tiles (Brother Workly Office Setup).
for a in pdfly slidely docly sheetly notely; do
  render "$ROOT/assets/brand/apps/$a.svg" 128 "$ROOT/assets/brand/apps/$a.png"
done
echo "icons written to $DIR"
