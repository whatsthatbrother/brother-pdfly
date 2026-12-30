# Recognition models for more languages (day 80)

The `ocrs` models read only the Latin alphabet without accents, so a scan in Albanian, French, Macedonian or Greek comes out
wrong. Day 80 looked for models under a free licence that read more, and that run without new native code.

## What was found

PaddleOCR's PP-OCRv5 mobile recognition models, published by PaddlePaddle under Apache-2.0 (Hugging Face,
`PaddlePaddle/<group>_PP-OCRv5_mobile_rec_onnx`), each about 8 MB:

| Group | Reads | Characters in its list |
|---|---|---|
| `latin` | about 40 languages written in Latin letters, Albanian among them (ë, ç), French, German, Polish, Croatian… | 836 |
| `cyrillic` | Russian, Serbian, Macedonian (ѓ ќ љ њ џ) and other Cyrillic languages | 850 |
| `eslav` | Russian, Ukrainian, Belarusian, Bulgarian | 517 |
| `el` | Greek | 354 |

They run in RTen, the pure-Rust runtime `ocrs` already uses (`rten` 0.26 reads ONNX): no new native library and no new
runtime. The licence is on the list in `standards/licences.md`.

## What was tried here

Lines drawn with DejaVu Sans at 30 px, read by the models through `rten` 0.26 in a release build, with greedy reading of
the model's output:

| Line | Model | Read |
|---|---|---|
| Përshëndetje, çfarë bëni sot? | latin | the same |
| Prishtinë, Kosovë 2026 | latin | the same |
| Ödön Ångström François Łódź | latin | the same |
| Привет, как дела сегодня? | cyrillic, eslav | the same |
| Скопје, Македонија, ѓ ќ љ њ џ | cyrillic | all but ѓ |
| Καλημέρα, τι κάνετε σήμερα; | el | the same |

A line took 50 to 80 ms. These are clean, drawn lines, not scans: real scans will do less well.

The files tried came from the releases of `GreatV/oar-ocr` (Apache-2.0), which republishes the same conversions, because
Hugging Face can't be reached from where this was done. The models to ship must be fetched from PaddlePaddle's own
repositories and checked by SHA-256, as `cargo xtask models` does for the `ocrs` models.

## What it means for days 81 to 87

- **81:** a third engine in `crates/ocr`: `ocrs` finds the lines (its detection model reads any script), a PP-OCRv5 model
  reads them; `cargo xtask models` fetches the Latin model and its character list; Albanian, French and German become
  languages Recognize text offers.
- **82:** the Cyrillic and Greek models the same way.
- **83 to 87:** as planned (turned and skewed pages, clean-up, doubtful words, smaller scans, tests).

Limits known now: the models give a score for each character, which has to be turned into a word's confidence. A line
mixing two alphabets needs two readings. The models add about 8 MB each to the download, so they should be an add-on to
fetch, not part of the installer.
