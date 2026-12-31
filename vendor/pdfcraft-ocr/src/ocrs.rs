//! The pure-Rust engine: the ocrs crate with its pre-trained models, wrapped as a
//! [`Recognizer`] (`OcrsRecognizer`). Reading is offline and local; the models do not report a
//! confidence, so its words have `confidence: None`.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use rten_imageproc::{RectF, RotatedRect};

use super::{Line, MAX_PIXELS, MAX_SIDE, OcrError, Word};

/// The validated byte length of a `width` × `height` RGBA raster, with the same caps
/// [`OcrImage::new`] applies: zero sides are empty, sides over [`MAX_SIDE`] or totals over
/// [`MAX_PIXELS`] are too large. `Ocr::recognize` takes raw dimensions (they come from
/// callers, ultimately from documents, so they are untrusted), and the naive
/// `width * height * 4` overflows `u32` for absurd values — the caps are checked first, in
/// `usize`, so nothing overflows and nothing huge is ever touched.
fn checked_len(width: u32, height: u32) -> Result<usize, OcrError> {
    if width == 0 || height == 0 {
        return Err(OcrError::EmptyImage);
    }
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(OcrError::ImageTooLarge);
    }
    let pixels = (width as usize).checked_mul(height as usize).ok_or(OcrError::ImageTooLarge)?;
    if pixels > MAX_PIXELS as usize {
        return Err(OcrError::ImageTooLarge);
    }
    pixels.checked_mul(4).ok_or(OcrError::ImageTooLarge)
}

/// The languages the models read (ISO 639-1); all use the Latin alphabet without accents.
pub const LANGUAGES: &[(&str, &str)] = &[("en", "English")];

/// The model files, as named in ATTRIBUTION.toml.
pub const DETECTION_MODEL: &str = "text-detection.onnx";
pub const RECOGNITION_MODEL: &str = "text-recognition.onnx";

/// The (detection, recognition) file pairs a model folder may hold, preferred first: the current
/// ONNX files, then the legacy RTEN files.
pub const MODEL_PAIRS: [(&str, &str); 2] = [(DETECTION_MODEL, RECOGNITION_MODEL), ("text-detection.rten", "text-recognition.rten")];
/// Their SHA-256s, as in ATTRIBUTION.toml. [`Ocr::from_bytes`] loads nothing else: rten's ONNX
/// parser can spin forever on bytes that aren't a model (64 × 0xff does).
pub const DETECTION_MODEL_SHA256: &str = "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe";
pub const RECOGNITION_MODEL_SHA256: &str = "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5";

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub const ALPHABET: &str = " 0123456789!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~€ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// Where the two model files are.
#[derive(Clone, Debug, PartialEq)]
pub struct Models {
    pub detection: PathBuf,
    pub recognition: PathBuf,
}

impl Models {
    /// The models in `dir`, preferring current ONNX files over legacy RTEN files. An incomplete
    /// update never mixes formats or hides an intact legacy pair.
    pub fn in_dir(dir: &Path) -> Option<Models> {
        MODEL_PAIRS.into_iter().find_map(|(detection, recognition)| {
            let m = Models { detection: dir.join(detection), recognition: dir.join(recognition) };
            (m.detection.is_file() && m.recognition.is_file()).then_some(m)
        })
    }

}

/// How far each found line is widened before its image is cut out for recognition, as fractions
/// of the line's median word height: above and below every word, and before its first and after
/// its last word. ocrs grows each word box by a fixed 3 pixels, a sliver of a letter on a page
/// scanned at 300 dpi or more: the line images clipped the first and last letters ("The" read as
/// "he", "and" as "an", closing full stops lost), and the more so the higher the resolution.
/// Chosen on synthetic pages at 150 to 400 dpi, clean and noisy, and on MDPBench's pages. More
/// padding above and below costs small, noisy text (the recogniser scales each line image to a
/// fixed height, so the margin leaves less height for the letters): at 0.15 the 8 pt "Telefon"
/// label of a noisy form scanned at 150 dpi read "Teleton".
const LINE_PAD_ACROSS: f32 = 0.12;
const LINE_PAD_ALONG: f32 = 0.1;

/// Widen `line` (its word boxes, in reading order) as [`LINE_PAD_ACROSS`] and
/// [`LINE_PAD_ALONG`] say, after the lines were found, so finding them is unchanged. Returns the
/// box the words covered before, which the recognised words are clipped to: the text layer sizes
/// its text from them.
fn pad_line(line: &mut [RotatedRect]) -> Option<RectF> {
    let before = rten_imageproc::bounding_rect(line.iter())?;
    // A box's height runs along its up axis and its width along the line, whichever way the
    // line lies on the page.
    let mut heights: Vec<f32> = line.iter().map(RotatedRect::height).filter(|h| h.is_finite() && *h > 0.0).collect();
    heights.sort_by(f32::total_cmp);
    let height = heights.get(heights.len() / 2).copied().unwrap_or(0.0);
    let last = line.len().saturating_sub(1);
    for (i, r) in line.iter_mut().enumerate() {
        let along = if i == 0 || i == last { 2.0 * LINE_PAD_ALONG * height } else { 0.0 };
        let across = 2.0 * LINE_PAD_ACROSS * height;
        r.resize(r.width() + along, r.height() + across);
    }
    Some(before)
}

/// BrailleCraft: the widest gap between two words of a line, in heights of the taller one. The line finder joins the
/// lines of two columns that stand close together; read as one, their words run into each other.
const WIDEST_GAP: f32 = 1.5;

/// The found lines, cut where a gap wider than [`WIDEST_GAP`] says another column starts. Between columns the lines
/// above and below leave the same place empty; where they do not (but for one word, a speck of a photo), the gap is a
/// word the detector missed, and the line is read whole.
fn split_columns(lines: Vec<Vec<RotatedRect>>) -> Vec<Vec<RotatedRect>> {
    use rten_imageproc::BoundingRect;
    let boxes: Vec<RectF> = lines.iter().flatten().map(|w| w.bounding_rect()).collect();
    let column = |a: RectF, b: RectF| {
        let height = a.height().max(b.height());
        if b.left() - a.right() <= WIDEST_GAP * height {
            return false;
        }
        let (x, y) = ((a.right() + b.left()) / 2.0, (a.top() + a.bottom() + b.top() + b.bottom()) / 4.0);
        let crosses = |r: &&RectF| r.left() < x && r.right() > x && (r.top() + r.bottom() - 2.0 * y).abs() < 9.0 * height;
        boxes.iter().filter(crosses).count() <= 1
    };
    let mut out: Vec<Vec<RotatedRect>> = Vec::new();
    for line in lines {
        let mut before: Option<RectF> = None;
        for word in line {
            let own = word.bounding_rect();
            match out.last_mut() {
                Some(l) if before.is_some_and(|b| !column(b, own)) => l.push(word),
                _ => out.push(vec![word]),
            }
            before = Some(own);
        }
    }
    out
}

/// `rect` ([left, top, right, bottom]) clipped to `to`; unchanged if that leaves nothing: a word
/// wholly in the padding is a letter the line found had cut off, and keeps its own box.
fn clip(rect: [f32; 4], to: Option<RectF>) -> [f32; 4] {
    let Some(to) = to else { return rect };
    let [l, t, r, b] = rect;
    let clipped = [l.max(to.left()), t.max(to.top()), r.min(to.right()), b.min(to.bottom())];
    if clipped[0] < clipped[2] && clipped[1] < clipped[3] { clipped } else { rect }
}

/// Both boxes must substantially overlap along each axis for a fragment to be the same ink.
fn overlaps_fragment(a: &[f32; 4], b: &[f32; 4]) -> bool {
    (0..2).all(|axis| {
        let size = (a[axis + 2] - a[axis]).min(b[axis + 2] - b[axis]);
        let overlap = a[axis + 2].min(b[axis + 2]) - a[axis].max(b[axis]);
        size > 0.0 && overlap >= size * 0.6
    })
}

/// The detector can find the same ink in two different lines. A matching fragment needs both
/// substantial geometric overlap and a prefix/suffix of the fuller reading. Different text,
/// repeats on a single line and neighboring lines have no such evidence of duplication.
fn duplicate_of(word: &Word, len: usize, fuller: &Word, fuller_len: usize) -> bool {
    if !word.rect.iter().chain(&fuller.rect).all(|v| v.is_finite()) {
        return false;
    }
    if len == fuller_len {
        crate::merge::iou(&word.rect, &fuller.rect) >= 0.5 && word.text == fuller.text
    } else {
        len >= 3
            && len >= fuller_len.div_ceil(2)
            && overlaps_fragment(&word.rect, &fuller.rect)
            && (fuller.text.starts_with(&word.text) || fuller.text.ends_with(&word.text))
    }
}

/// Prefer the complete reading, then the line with more context. Only already retained words
/// can displace another one. Keep the surviving lines and their words in the detector's order.
fn remove_duplicate_detections(mut lines: Vec<Line>) -> Vec<Line> {
    let count = lines.iter().fold(0usize, |n, line| n.saturating_add(line.words.len()));
    // Match the existing comparison budget for merging OCR readings. Keep the original reading
    // if automatic deduplication would require too much work.
    if count.saturating_mul(count) > crate::merge::ROVER_MAX_COMPARISONS {
        return lines;
    }
    let mut candidates: Vec<_> = lines
        .iter()
        .enumerate()
        .flat_map(|(li, line)| line.words.iter().enumerate().map(move |(wi, word)| (li, wi, word.text.chars().count())))
        .collect();
    candidates.sort_by_key(|&(li, wi, len)| (std::cmp::Reverse(len), std::cmp::Reverse(lines[li].words.len()), li, wi));
    let mut accepted: Vec<(usize, usize, usize)> = Vec::new();
    let mut keep: Vec<Vec<bool>> = lines.iter().map(|line| vec![true; line.words.len()]).collect();
    for (li, wi, len) in candidates {
        let word = &lines[li].words[wi];
        if accepted
            .iter()
            .any(|&(other_li, other_wi, other_len)| other_li != li && duplicate_of(word, len, &lines[other_li].words[other_wi], other_len))
        {
            keep[li][wi] = false;
        } else {
            accepted.push((li, wi, len));
        }
    }
    for (line, keep) in lines.iter_mut().zip(keep) {
        let mut keep = keep.into_iter();
        line.words.retain(|_| keep.next().unwrap_or(true));
    }
    lines.retain(|line| !line.words.is_empty());
    lines
}

/// The largest model file [`Ocr::load`] reads; the bundled models are far smaller.
const MAX_MODEL_BYTES: u64 = 512 << 20;

/// A loaded recogniser. Loading takes a moment; keep one and reuse it.
pub struct Ocr {
    engine: ocrs::OcrEngine,
    /// The detection model's fixed input size, (width, height) pixels, when it declares one: a
    /// page much larger than that is detected in tiles.
    pub(crate) detector_input: Option<(u32, u32)>,
}

impl Ocr {
    pub fn load(models: &Models) -> Result<Ocr, OcrError> {
        // Read within a ceiling and load from memory: a model file may name external data files,
        // and `load_file` would map them (and allocate for their declared sizes) before any check.
        let load = |p: &Path| {
            let fail = |m: String| OcrError::Load(p.display().to_string(), m);
            let mut bytes = Vec::new();
            std::fs::File::open(p)
                .and_then(|f| {
                    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                    // One spare byte lets `read_to_end` reach EOF without growing the buffer.
                    bytes.reserve_exact(len.min(MAX_MODEL_BYTES + 1) as usize + 1);
                    std::io::Read::take(f, MAX_MODEL_BYTES + 1).read_to_end(&mut bytes)
                })
                .map_err(|e| fail(e.to_string()))?;
            if bytes.len() as u64 > MAX_MODEL_BYTES {
                return Err(fail("the model file is too large".into()));
            }
            rten::Model::load(bytes).map_err(|e| fail(e.to_string()))
        };
        Self::with_models(load(&models.detection)?, load(&models.recognition)?)
    }

    /// Load the models from the contents of their files, where there is no file system (the web
    /// build downloads them). Bytes that aren't the files ATTRIBUTION.toml names are an error.
    pub fn from_bytes(detection: Vec<u8>, recognition: Vec<u8>) -> Result<Ocr, OcrError> {
        let load = |name: &str, sha256: &str, data: Vec<u8>| {
            if sha256_hex(&data) != sha256 {
                return Err(OcrError::Load(name.into(), "not the expected model file (SHA-256 differs)".into()));
            }
            rten::Model::load(data).map_err(|e| OcrError::Load(name.into(), e.to_string()))
        };
        Self::with_models(load(DETECTION_MODEL, DETECTION_MODEL_SHA256, detection)?, load(RECOGNITION_MODEL, RECOGNITION_MODEL_SHA256, recognition)?)
    }

    /// Load the models from the contents of files the user installed (an OCR add-on's folder):
    /// no pinned digest, the trust [`Ocr::load`] gives the models folder. The caller reads the
    /// files and checks any digest their manifest lists; `name` names them in an error.
    pub fn from_installed_bytes(name: &str, detection: Vec<u8>, recognition: Vec<u8>) -> Result<Ocr, OcrError> {
        let load = |data: Vec<u8>| rten::Model::load(data).map_err(|e| OcrError::Load(name.into(), e.to_string()));
        Self::with_models(load(detection)?, load(recognition)?)
    }

    fn with_models(detection: rten::Model, recognition: rten::Model) -> Result<Ocr, OcrError> {
        let detector_input = detector_input(&detection);
        let params = ocrs::OcrEngineParams {
            detection_model: Some(detection),
            recognition_model: Some(recognition),
            alphabet: Some(ALPHABET.into()),
            ..Default::default()
        };
        let engine = ocrs::OcrEngine::new(params).map_err(|e| OcrError::Load("ocr engine".into(), e.to_string()))?;
        Ok(Ocr { engine, detector_input })
    }

    /// Recognise the text in an RGBA (or RGB, or grey) image, `width` × `height` pixels.
    pub fn recognize(&self, pixels: &[u8], width: u32, height: u32) -> Result<Vec<Line>, OcrError> {
        if pixels.is_empty() {
            return Err(OcrError::EmptyImage);
        }
        let want = checked_len(width, height)?;
        // ocrs wants 1 or 3 channels.
        let rgb: std::borrow::Cow<[u8]> = if pixels.len() == want {
            pixels.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<u8>>().into()
        } else {
            pixels.into()
        };
        let err = |e: &dyn std::fmt::Display| OcrError::Recognize(e.to_string());
        let source = ocrs::ImageSource::from_bytes(&rgb, (width, height)).map_err(|e| err(&e))?;
        let input = self.engine.prepare_input(source).map_err(|e| err(&e))?;
        let found = self.detect_words(&rgb, width, height, &input)?;
        let mut lines = split_columns(self.engine.find_text_lines(&input, &found));
        let before: Vec<Option<RectF>> = lines.iter_mut().map(|l| pad_line(l)).collect();
        let read = self.engine.recognize_text(&input, &lines).map_err(|e| err(&e))?;
        use ocrs::TextItem;
        let lines = read
            .into_iter()
            .zip(before)
            .filter_map(|(line, before)| line.map(|l| (l, before)))
            .map(|(line, before)| Line {
                words: line
                    .words()
                    .map(|w| {
                        let r = w.bounding_rect();
                        Word::new(w.to_string(), clip([r.left() as f32, r.top() as f32, r.right() as f32, r.bottom() as f32], before), "ocrs")
                    })
                    .filter(|w| !w.text.trim().is_empty())
                    .collect(),
            })
            .filter(|l| !l.words.is_empty())
            .collect();
        Ok(remove_duplicate_detections(lines))
    }

    /// The words in a page, `rgb` (1 or 3 bytes per pixel) prepared as `page`. A page at least
    /// twice the detector's input along an axis whose text is small once shrunk to that input
    /// ([`crate::pitch`]) is detected in overlapping tiles ([`crate::tiles`]), each word kept by the
    /// tile whose core holds its centre and moved back to page pixels.
    fn detect_words(&self, rgb: &[u8], width: u32, height: u32, page: &ocrs::OcrInput) -> Result<Vec<RotatedRect>, OcrError> {
        let err = |e: &dyn std::fmt::Display| OcrError::Recognize(e.to_string());
        let tiles = self.detector_input.map(|input| crate::tiles::tiles(width, height, input)).unwrap_or_default();
        let area = (width as usize).checked_mul(height as usize).filter(|&a| a > 0);
        let channels = area.and_then(|a| rgb.len().is_multiple_of(a).then(|| rgb.len() / a)).filter(|c| matches!(c, 1 | 3));
        let (Some(channels), Some(input), true) = (channels, self.detector_input, tiles.len() > 1) else {
            return self.engine.detect_words(page).map_err(|e| err(&e));
        };
        // Large print reads as well whole, at a quarter of the detection time.
        if !crate::pitch::lines(rgb, width, height, channels, input).wants_tiles() {
            return self.engine.detect_words(page).map_err(|e| err(&e));
        }
        let mut words = Vec::new();
        for tile in &tiles {
            let pixels = crate::tiles::crop(rgb, width, channels, tile.crop)
                .ok_or_else(|| OcrError::Recognize("a detection tile lies outside the page".into()))?;
            let source = ocrs::ImageSource::from_bytes(&pixels, (tile.width(), tile.height())).map_err(|e| err(&e))?;
            let input = self.engine.prepare_input(source).map_err(|e| err(&e))?;
            let (dx, dy) = (tile.crop[0] as f32, tile.crop[1] as f32);
            for word in self.engine.detect_words(&input).map_err(|e| err(&e))? {
                let centre = word.center();
                let (x, y) = (centre.x + dx, centre.y + dy);
                if tile.owns(x, y) {
                    words.push(RotatedRect::new(rten_imageproc::PointF::from_yx(y, x), word.up_axis(), word.width(), word.height()));
                }
            }
        }
        Ok(words)
    }
}

/// The detection model's input size, (width, height) pixels, if its input is an NCHW image of a
/// fixed size.
fn detector_input(model: &rten::Model) -> Option<(u32, u32)> {
    let id = *model.input_ids().first()?;
    let shape = model.node_info(id)?.shape()?;
    match shape.as_slice() {
        [_, _, rten::Dimension::Fixed(h), rten::Dimension::Fixed(w)] => Some((u32::try_from(*w).ok()?, u32::try_from(*h).ok()?)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use rten_imageproc::{PointF, Vec2};

    use super::*;

    /// A found line is widened by fractions of its word height: every word above and below, the
    /// first and the last word along the line; the box returned is the line's before.
    #[test]
    fn a_line_is_padded_by_its_word_height() {
        let word = |l: f32, r: f32| RotatedRect::from_rect(RectF::from_tlbr(100.0, l, 140.0, r));
        let mut line = vec![word(10.0, 90.0), word(100.0, 200.0), word(210.0, 260.0)];
        let before = pad_line(&mut line).unwrap();
        assert_eq!([before.left(), before.top(), before.right(), before.bottom()], [10.0, 100.0, 260.0, 140.0]);
        let (across, along) = (2.0 * 0.12 * 40.0, 2.0 * 0.1 * 40.0);
        assert!(line.iter().all(|r| (r.height() - (40.0 + across)).abs() < 1e-3));
        assert!((line[0].width() - (80.0 + along)).abs() < 1e-3 && (line[2].width() - (50.0 + along)).abs() < 1e-3);
        assert!((line[1].width() - 100.0).abs() < 1e-3, "a word inside the line keeps its width");
        // A box on its side (up axis horizontal) keeps its height across the line and its width
        // along it.
        let mut side = vec![RotatedRect::new(PointF::from_yx(0.0, 0.0), Vec2::from_yx(0.0, 1.0), 40.0, 80.0)];
        pad_line(&mut side).unwrap();
        assert!((side[0].height() - (80.0 + 2.0 * 0.12 * 80.0)).abs() < 1e-3 && (side[0].width() - (40.0 + 2.0 * 0.1 * 80.0)).abs() < 1e-3);
        assert!(pad_line(&mut []).is_none());
    }

    #[test]
    fn a_line_across_two_columns_is_cut_between_them() {
        let row = |y: f32, words: &[(f32, f32)]| words.iter().map(|&(l, r)| RotatedRect::from_rect(RectF::from_tlbr(y, l, y + 40.0, r))).collect::<Vec<_>>();
        let gap = [(10.0, 90.0), (105.0, 200.0), (270.0, 330.0), (345.0, 400.0)];
        let lengths = |lines: Vec<Vec<RotatedRect>>| split_columns(lines).iter().map(Vec::len).collect::<Vec<_>>();
        assert_eq!(lengths(vec![row(100.0, &gap), row(160.0, &gap)]), [2, 2, 2, 2]);
        // The lines above and below have words there: one was missed.
        let full = [(10.0, 120.0), (130.0, 260.0), (270.0, 400.0)];
        assert_eq!(lengths(vec![row(40.0, &full), row(100.0, &gap), row(160.0, &full)]), [3, 4, 3]);
        assert!(split_columns(Vec::new()).is_empty());
    }

    #[test]
    fn recognised_words_are_clipped_to_the_line_found() {
        let line = Some(RectF::from_tlbr(100.0, 10.0, 140.0, 260.0));
        assert_eq!(clip([4.0, 94.0, 60.0, 146.0], line), [10.0, 100.0, 60.0, 140.0]);
        // A word wholly in the padding keeps its own box rather than none.
        assert_eq!(clip([262.0, 94.0, 270.0, 146.0], line), [262.0, 94.0, 270.0, 146.0]);
        assert_eq!(clip([1.0, 2.0, 3.0, 4.0], None), [1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn overlapping_duplicate_lines_keep_a_complete_reading_in_its_original_line() {
        let word = |text, x0, y0, x1, y1| Word::new(text, [x0, y0, x1, y1], "ocrs");
        let lines = vec![
            // A detector may report a fragment first, in its own line.
            Line { words: vec![word("rderband.", 209.4, 25.0, 275.3, 35.0)] },
            Line {
                words: vec![
                    word("mit", 164.3, 25.0, 181.9, 35.0),
                    word("Förderband.", 189.4, 25.0, 245.8, 35.0),
                    word("Mit", 284.9, 25.0, 300.0, 35.0),
                ],
            },
            // Keep distinct ink nearby, even when it has the same spelling or overlaps in x.
            Line { words: vec![word("Förderband.", 189.4, 40.0, 245.8, 50.0)] },
            Line { words: vec![word("Mit", 302.0, 25.0, 318.0, 35.0)] },
            // A second reading of the exact same word, with a slightly different box.
            Line { words: vec![word("Mit", 285.5, 25.5, 300.5, 35.0)] },
            // A different reading is insufficient evidence to delete either word.
            Line { words: vec![word("anderes", 189.4, 25.0, 245.8, 35.0)] },
        ];
        let kept = remove_duplicate_detections(lines);
        let readings: Vec<Vec<&str>> = kept.iter().map(|line| line.words.iter().map(|w| w.text.as_str()).collect()).collect();
        assert_eq!(readings, vec![vec!["mit", "Förderband.", "Mit"], vec!["Förderband."], vec!["Mit"], vec!["anderes"]]);
    }

    /// Raw dimensions are untrusted (they come from callers, ultimately from documents): zero
    /// sides, sides or pixel totals over the caps, and products that would overflow the naive
    /// `width * height * 4` are errors, never panics, before anything is touched.
    #[test]
    fn raw_dimensions_are_capped_and_checked_not_panicked_at() {
        assert!(matches!(checked_len(0, 10), Err(OcrError::EmptyImage)));
        assert!(matches!(checked_len(10, 0), Err(OcrError::EmptyImage)));
        assert!(matches!(checked_len(MAX_SIDE + 1, 1), Err(OcrError::ImageTooLarge)));
        // 65536² would wrap u32 in the old `width * height * 4`; the side cap refuses it first.
        assert!(matches!(checked_len(u32::MAX, u32::MAX), Err(OcrError::ImageTooLarge)));
        // Legal sides whose product is over the 64 MP area cap.
        assert!(matches!(checked_len(MAX_SIDE, 7000), Err(OcrError::ImageTooLarge)));
        assert_eq!(checked_len(2, 2).unwrap(), 16);
        // Exactly the area cap fits: 8000 × 8000 = 64 MP.
        assert_eq!(checked_len(8000, 8000).unwrap(), 8000usize * 8000 * 4);
    }

    /// The current ONNX pair wins when an installation also retains both legacy models.
    #[test]
    fn model_discovery_prefers_the_complete_onnx_pair() {
        let dir = tempfile::tempdir().unwrap();
        for file in ["text-detection.onnx", "text-recognition.onnx"] {
            std::fs::write(dir.path().join(file), b"model").unwrap();
        }
        let expected = Some(Models { detection: dir.path().join("text-detection.onnx"), recognition: dir.path().join("text-recognition.onnx") });
        assert_eq!(Models::in_dir(dir.path()), expected, "a complete ONNX pair is sufficient");
        for file in ["text-detection.rten", "text-recognition.rten"] {
            std::fs::write(dir.path().join(file), b"model").unwrap();
        }
        assert_eq!(Models::in_dir(dir.path()), expected, "the complete ONNX pair takes precedence over legacy models");
    }

    /// An interrupted ONNX update still permits an intact legacy pair in the same directory.
    #[test]
    fn model_discovery_falls_back_to_legacy_when_the_onnx_pair_is_incomplete() {
        for current in ["text-detection.onnx", "text-recognition.onnx"] {
            let dir = tempfile::tempdir().unwrap();
            for file in [current, "text-detection.rten", "text-recognition.rten"] {
                std::fs::write(dir.path().join(file), b"model").unwrap();
            }
            assert_eq!(
                Models::in_dir(dir.path()),
                Some(Models { detection: dir.path().join("text-detection.rten"), recognition: dir.path().join("text-recognition.rten") }),
                "{current} alone must not hide a complete legacy pair"
            );
        }
    }

    /// Detection and recognition must come from one complete format pair, never a mixed update.
    #[test]
    fn model_discovery_refuses_mixed_format_pairs() {
        for pair in [["text-detection.onnx", "text-recognition.rten"], ["text-detection.rten", "text-recognition.onnx"]] {
            let dir = tempfile::tempdir().unwrap();
            for file in pair {
                std::fs::write(dir.path().join(file), b"model").unwrap();
            }
            assert_eq!(Models::in_dir(dir.path()), None, "{pair:?} is not a complete model pair");
        }
    }

    /// Existing source builds and PDFCRAFT_MODELS overrides retain their complete RTEN pair.
    #[test]
    fn model_discovery_keeps_legacy_only_installations() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Models::in_dir(dir.path()), None);
        std::fs::write(dir.path().join("text-detection.rten"), b"model").unwrap();
        assert_eq!(Models::in_dir(dir.path()), None, "one legacy model is incomplete");
        std::fs::write(dir.path().join("text-recognition.rten"), b"model").unwrap();
        assert_eq!(
            Models::in_dir(dir.path()),
            Some(Models { detection: dir.path().join("text-detection.rten"), recognition: dir.path().join("text-recognition.rten") })
        );
    }
}
