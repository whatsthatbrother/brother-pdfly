//! Reading lines of other alphabets with PaddleOCR's PP-OCRv5 models (Apache-2.0, fetched by `cargo xtask models`):
//! accented Latin letters (ë, ç, ö, ł, ő, … for about forty languages), Cyrillic and Greek. ocrs still finds the lines;
//! a model reads each, in RTen like ocrs. See docs/ocr-models.md.

use std::io::Read as _;
use std::path::Path;

use rten_tensor::NdTensor;
use rten_tensor::prelude::*;

use super::{OcrError, Word};

/// An alphabet a PP-OCRv5 model reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Latin,
    Cyrillic,
    Greek,
}

impl Script {
    pub const ALL: [Script; 3] = [Script::Latin, Script::Cyrillic, Script::Greek];

    /// The model and its list of characters, as `cargo xtask models` names them.
    pub fn files(self) -> (&'static str, &'static str) {
        match self {
            Script::Latin => ("latin-recognition.onnx", "latin-characters.txt"),
            Script::Cyrillic => ("cyrillic-recognition.onnx", "cyrillic-characters.txt"),
            Script::Greek => ("greek-recognition.onnx", "greek-characters.txt"),
        }
    }

    /// The languages it reads besides English.
    pub fn languages(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Script::Latin => LATIN_LANGUAGES,
            Script::Cyrillic => CYRILLIC_LANGUAGES,
            Script::Greek => &[("el", "Greek")],
        }
    }

    /// The alphabet language `code` is read in, when a model reads it.
    pub fn of(code: &str) -> Option<Script> {
        Script::ALL.into_iter().find(|s| s.languages().iter().any(|(c, _)| *c == code))
    }

    /// The one alphabet a set of languages is read in: none for English alone. A page is read in one alphabet, so a set
    /// that mixes two is refused.
    pub fn for_set(codes: &[String]) -> Result<Option<Script>, String> {
        let mut found: Option<Script> = None;
        for script in codes.iter().filter_map(|c| Script::of(c)) {
            match found {
                Some(first) if first != script => {
                    return Err(format!("a page is read in one alphabet; {} and {} together aren't read yet", first.name(), script.name()));
                }
                _ => found = Some(script),
            }
        }
        Ok(found)
    }

    /// Its name, for messages.
    pub fn name(self) -> &'static str {
        match self {
            Script::Latin => "Latin",
            Script::Cyrillic => "Cyrillic",
            Script::Greek => "Greek",
        }
    }
}

/// The languages the Cyrillic model reads (ISO 639-1), of those PaddleOCR lists for it.
pub const CYRILLIC_LANGUAGES: &[(&str, &str)] = &[
    ("ru", "Russian"),
    ("uk", "Ukrainian"),
    ("be", "Belarusian"),
    ("bg", "Bulgarian"),
    ("mk", "Macedonian"),
    ("sr-cyrl", "Serbian (Cyrillic)"),
    ("kk", "Kazakh"),
    ("ky", "Kyrgyz"),
    ("tg", "Tajik"),
    ("mn", "Mongolian"),
    ("tt", "Tatar"),
    ("ba", "Bashkir"),
    ("cv", "Chuvash"),
];

/// The languages the model reads besides English (ISO 639-1), as PaddleOCR lists them for it.
pub const LATIN_LANGUAGES: &[(&str, &str)] = &[
    ("sq", "Albanian"),
    ("af", "Afrikaans"),
    ("az", "Azerbaijani"),
    ("bs", "Bosnian"),
    ("ca", "Catalan"),
    ("cs", "Czech"),
    ("cy", "Welsh"),
    ("da", "Danish"),
    ("de", "German"),
    ("es", "Spanish"),
    ("et", "Estonian"),
    ("eu", "Basque"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("ga", "Irish"),
    ("gl", "Galician"),
    ("hr", "Croatian"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("is", "Icelandic"),
    ("it", "Italian"),
    ("lb", "Luxembourgish"),
    ("lt", "Lithuanian"),
    ("lv", "Latvian"),
    ("mt", "Maltese"),
    ("ms", "Malay"),
    ("nl", "Dutch"),
    ("no", "Norwegian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("ro", "Romanian"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("sr-latn", "Serbian (Latin)"),
    ("sv", "Swedish"),
    ("sw", "Swahili"),
    ("tl", "Tagalog"),
    ("tr", "Turkish"),
    ("uz", "Uzbek"),
    ("vi", "Vietnamese"),
];

/// The languages the built-in engine reads: English, and those of each model installed. What is installed is looked at
/// once a run.
pub fn built_in_languages() -> Vec<(&'static str, &'static str)> {
    static INSTALLED: std::sync::OnceLock<Vec<Script>> = std::sync::OnceLock::new();
    let installed = INSTALLED.get_or_init(|| Script::ALL.into_iter().filter(|s| ScriptReader::installed(*s)).collect());
    crate::LANGUAGES.iter().copied().chain(installed.iter().flat_map(|s| s.languages().iter().copied())).collect()
}

/// The height the model reads a line at, and the widest line image it is given.
const HEIGHT: usize = 48;
const MAX_WIDTH: usize = 3200;
/// The largest files read.
const MAX_MODEL_BYTES: u64 = 64 << 20;
const MAX_CHARACTERS_BYTES: u64 = 1 << 20;

/// A model, loaded.
pub struct ScriptReader {
    pub script: Script,
    model: rten::Model,
    /// The characters, in the model's order after its blank.
    characters: Vec<String>,
}

fn read_within(path: &Path, max: u64) -> Result<Vec<u8>, OcrError> {
    let fail = |m: String| OcrError::Load(path.display().to_string(), m);
    let mut bytes = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(max + 1).read_to_end(&mut bytes)).map_err(|e| fail(e.to_string()))?;
    if bytes.len() as u64 > max {
        return Err(fail("the file is too large".into()));
    }
    Ok(bytes)
}

impl ScriptReader {
    /// `script`'s model in `dir`, when both its files are there.
    pub fn in_dir(script: Script, dir: &Path) -> Option<Result<ScriptReader, OcrError>> {
        let (model, characters) = script.files();
        let (model, characters) = (dir.join(model), dir.join(characters));
        (model.is_file() && characters.is_file()).then(|| ScriptReader::load(script, &model, &characters))
    }

    /// `script`'s model in the first models folder that has it ([`crate::Models::search_dirs`]).
    pub fn find(script: Script) -> Option<Result<ScriptReader, OcrError>> {
        crate::Models::search_dirs().iter().find_map(|d| ScriptReader::in_dir(script, d))
    }

    /// Whether a models folder holds `script`'s model, without loading it.
    pub fn installed(script: Script) -> bool {
        let (model, characters) = script.files();
        crate::Models::search_dirs().iter().any(|d| d.join(model).is_file() && d.join(characters).is_file())
    }

    pub fn load(script: Script, model: &Path, characters: &Path) -> Result<ScriptReader, OcrError> {
        let text = String::from_utf8(read_within(characters, MAX_CHARACTERS_BYTES)?)
            .map_err(|_| OcrError::Load(characters.display().to_string(), "the list of characters isn't UTF-8".into()))?;
        let model =
            rten::Model::load(read_within(model, MAX_MODEL_BYTES)?).map_err(|e| OcrError::Load(model.display().to_string(), e.to_string()))?;
        Ok(ScriptReader::new(script, model, &text))
    }

    /// The model with its list of characters, one a line; the model's last class is a space.
    pub fn new(script: Script, model: rten::Model, characters: &str) -> ScriptReader {
        let mut characters: Vec<String> = characters.lines().map(|l| l.trim_end_matches('\r').to_string()).collect();
        characters.push(" ".into());
        ScriptReader { script, model, characters }
    }

    /// The words of the line cut out at `rect` ([left, top, right, bottom] pixels, with a margin) of `rgb` (`width`
    /// pixels wide, 1 or 3 bytes a pixel), placed in page pixels within `line`, the line without its margin, each with
    /// its confidence: how sure the model was of its letters.
    pub fn read_line(&self, rgb: &[u8], width: u32, height: u32, rect: [f32; 4], line: [f32; 4]) -> Result<Vec<Word>, OcrError> {
        let (w, h) = (width as usize, height as usize);
        let channels = if w * h > 0 && rgb.len() == w * h * 3 {
            3
        } else if rgb.len() == w * h {
            1
        } else {
            return Err(OcrError::EmptyImage);
        };
        let clamp = |v: f32, max: usize| (v.max(0.0) as usize).min(max);
        let (x0, y0, x1, y1) = (clamp(rect[0].floor(), w), clamp(rect[1].floor(), h), clamp(rect[2].ceil(), w), clamp(rect[3].ceil(), h));
        if x1 <= x0 + 1 || y1 <= y0 + 1 {
            return Ok(Vec::new());
        }
        let (lw, lh) = (x1 - x0, y1 - y0);
        let out_w = ((lw as f32 * HEIGHT as f32 / lh as f32).round() as usize).clamp(8, MAX_WIDTH);
        // Bilinear scaling into the model's input, its channels in BGR order, from -1 (black) to 1 (white).
        let mut input = NdTensor::<f32, 4>::zeros([1, 3, HEIGHT, out_w]);
        let at = |x: usize, y: usize, c: usize| -> f32 {
            let i = (y * w + x) * channels + if channels == 3 { c } else { 0 };
            f32::from(rgb.get(i).copied().unwrap_or(255))
        };
        for oy in 0..HEIGHT {
            let sy = (y0 as f32 + (oy as f32 + 0.5) * lh as f32 / HEIGHT as f32 - 0.5).clamp(y0 as f32, (y1 - 1) as f32);
            let (ya, fy) = (sy.floor() as usize, sy.fract());
            let yb = (ya + 1).min(y1 - 1);
            for ox in 0..out_w {
                let sx = (x0 as f32 + (ox as f32 + 0.5) * lw as f32 / out_w as f32 - 0.5).clamp(x0 as f32, (x1 - 1) as f32);
                let (xa, fx) = (sx.floor() as usize, sx.fract());
                let xb = (xa + 1).min(x1 - 1);
                for (bgr, c) in [2usize, 1, 0].into_iter().enumerate() {
                    let top = at(xa, ya, c) * (1.0 - fx) + at(xb, ya, c) * fx;
                    let bottom = at(xa, yb, c) * (1.0 - fx) + at(xb, yb, c) * fx;
                    input[[0, bgr, oy, ox]] = (top * (1.0 - fy) + bottom * fy) / 127.5 - 1.0;
                }
            }
        }
        let output = self.model.run_one(input.view().into(), None).map_err(|e| OcrError::Recognize(e.to_string()))?;
        let scores: NdTensor<f32, 3> = output.try_into().map_err(|_| OcrError::Recognize("the Latin model gave no scores".into()))?;
        let [_, steps, classes] = scores.shape();
        let mut read: Vec<(usize, &str, f32)> = Vec::new();
        let mut last = 0usize;
        for step in 0..steps {
            let row: Vec<f32> = (0..classes).map(|k| scores[[0, step, k]]).collect();
            let probabilities = probabilities(row);
            let (best, p) = probabilities.iter().copied().enumerate().fold((0, f32::MIN), |b, (k, v)| if v > b.1 { (k, v) } else { b });
            if best != 0
                && best != last
                && let Some(ch) = self.characters.get(best - 1)
            {
                read.push((step, ch.as_str(), p));
            }
            last = best;
        }
        Ok(words(&read, steps, [x0 as f32, y0 as f32, x1 as f32, y1 as f32], line))
    }
}

/// `row` as probabilities: as given when it already is one, else after softmax.
fn probabilities(row: Vec<f32>) -> Vec<f32> {
    let sum: f32 = row.iter().sum();
    if row.iter().all(|v| (0.0..=1.0).contains(v)) && (sum - 1.0).abs() < 0.05 {
        return row;
    }
    let max = row.iter().copied().fold(f32::MIN, f32::max);
    let e: Vec<f32> = row.iter().map(|v| (v - max).exp()).collect();
    let total: f32 = e.iter().sum::<f32>().max(f32::MIN_POSITIVE);
    e.into_iter().map(|v| v / total).collect()
}

/// The characters read at their steps, as words: each step covers an equal share of the line's width (`crop`), and a
/// word's height is the line's (`line`, before it was widened).
fn words(read: &[(usize, &str, f32)], steps: usize, crop: [f32; 4], line: [f32; 4]) -> Vec<Word> {
    let step_w = (crop[2] - crop[0]) / steps.max(1) as f32;
    let mut out = Vec::new();
    let mut current: Vec<&(usize, &str, f32)> = Vec::new();
    let mut flush = |current: &mut Vec<&(usize, &str, f32)>| {
        let (Some(first), Some(last)) = (current.first(), current.last()) else { return };
        let text: String = current.iter().map(|c| c.1).collect();
        let left = crop[0] + first.0 as f32 * step_w;
        let right = (crop[0] + (last.0 + 1) as f32 * step_w).max(left + 1.0);
        let mut word = Word::new(text, [left.max(line[0]), line[1].max(crop[1]), right.min(line[2].max(left + 1.0)), line[3].min(crop[3])], "ocrs");
        word.confidence = Some(100.0 * current.iter().map(|c| c.2).sum::<f32>() / current.len() as f32);
        out.push(word);
        current.clear();
    };
    for c in read {
        if c.1.trim().is_empty() {
            flush(&mut current);
        } else {
            current.push(c);
        }
    }
    flush(&mut current);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_read_at_their_steps_become_placed_words() {
        let read = [(1, "P", 0.9), (2, "ë", 0.7), (4, " ", 0.99), (6, "ç", 0.5), (9, "!", 1.0)];
        let w = words(&read, 10, [100.0, 0.0, 200.0, 40.0], [104.0, 5.0, 196.0, 35.0]);
        assert_eq!(w.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["Pë", "ç!"]);
        assert!(w[0].rect[0] >= 104.0 && w[0].rect[2] <= w[1].rect[0] && w[1].rect[2] <= 196.0, "{w:?}");
        assert_eq!((w[0].rect[1], w[0].rect[3]), (5.0, 35.0));
        assert!((w[0].confidence.unwrap() - 80.0).abs() < 1e-3 && (w[1].confidence.unwrap() - 75.0).abs() < 1e-3);
        assert!(words(&[(0, " ", 1.0)], 3, [0.0, 0.0, 10.0, 10.0], [0.0, 0.0, 10.0, 10.0]).is_empty());
    }

    #[test]
    fn a_language_set_is_read_in_one_alphabet() {
        let set = |codes: &[&str]| Script::for_set(&codes.iter().map(|c| c.to_string()).collect::<Vec<_>>());
        assert_eq!(set(&["en"]), Ok(None));
        assert_eq!(set(&["sq", "en"]), Ok(Some(Script::Latin)));
        assert_eq!(set(&["mk", "ru", "en"]), Ok(Some(Script::Cyrillic)));
        assert_eq!(set(&["el"]), Ok(Some(Script::Greek)));
        assert!(set(&["sq", "mk"]).is_err_and(|e| e.contains("Latin and Cyrillic")));
        for script in Script::ALL {
            assert!(script.languages().iter().all(|(c, _)| Script::of(c) == Some(script) && *c != "en"), "{script:?}");
        }
    }

    #[test]
    fn scores_become_probabilities_once() {
        let p = probabilities(vec![0.2, 0.8]);
        assert_eq!(p, [0.2, 0.8], "already probabilities");
        let p = probabilities(vec![2.0, 0.0]);
        assert!((p.iter().sum::<f32>() - 1.0).abs() < 1e-5 && p[0] > p[1]);
    }
}

#[cfg(test)]
mod reading_tests {
    use super::*;

    /// The Cyrillic and Greek models read a line too: the test's letters are Latin capitals, which Cyrillic shares in
    /// part (Н, Е, О), so only that the words are placed and scored is asked of them.
    #[test]
    fn every_installed_model_reads_a_line() {
        let (w, h, rgba) = crate::tests::test_image::hello();
        let rgb: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
        for script in Script::ALL {
            let Some(reader) = ScriptReader::find(script) else { continue };
            let words = reader.unwrap().read_line(&rgb, w, h, [0.0, 0.0, w as f32, h as f32], [0.0, 0.0, w as f32, h as f32]).unwrap();
            assert!(words.iter().all(|x| x.rect[2] <= w as f32 && x.confidence.is_some()), "{script:?}: {words:?}");
        }
    }

    /// The model reads a line drawn with the blocky 5×7 letters of the tests ("HELLO WORLD")
    /// as letters at the right places: its words come out in order, inside the line, with a confidence.
    #[test]
    fn a_line_is_read_into_placed_words() {
        let Some(Ok(reader)) = ScriptReader::find(Script::Latin) else {
            eprintln!("skipped: the Latin model is not installed");
            return;
        };
        let (w, h, rgba) = crate::tests::test_image::hello();
        let rgb: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
        let words = reader.read_line(&rgb, w, h, [0.0, 0.0, w as f32, h as f32], [2.0, 2.0, w as f32 - 2.0, h as f32 - 2.0]).unwrap();
        assert!(!words.is_empty());
        assert!(words.windows(2).all(|p| p[0].rect[0] <= p[1].rect[0]), "{words:?}");
        assert!(words.iter().all(|x| x.rect[0] >= 2.0 && x.rect[2] <= w as f32 - 2.0 && x.confidence.is_some()), "{words:?}");
        assert!(words.iter().any(|x| x.text.to_uppercase().contains("HEL")), "{words:?}");
        // A line outside the picture, or too thin, has nothing.
        assert!(reader.read_line(&rgb, w, h, [w as f32, 0.0, w as f32 + 9.0, 5.0], [0.0; 4]).unwrap().is_empty());
    }
}
