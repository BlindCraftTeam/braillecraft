//! pdfcraft-ocr, trimmed for BrailleCraft (vendor/pdfcraft-ocr/CHANGES-BrailleCraft.txt): the pure-Rust ocrs engine
//! with its pre-trained models (CC-BY-SA-4.0), reading the words in a page image with their boxes. The models read
//! the Latin alphabet (English and other languages written without accents).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod merge;
mod ocrs;
mod pitch;
mod tiles;

pub use ocrs::{ALPHABET, DETECTION_MODEL, DETECTION_MODEL_SHA256, LANGUAGES, MODEL_PAIRS, Models, Ocr, RECOGNITION_MODEL, RECOGNITION_MODEL_SHA256};

/// Hard cap on either side of an image any code in this crate will touch, in pixels; larger
/// images are rejected with [`OcrError::ImageTooLarge`] instead of being processed.
pub const MAX_SIDE: u32 = 10_000;

/// Hard cap on an image's TOTAL area, in pixels (64 MP): sides under [`MAX_SIDE`] can still
/// multiply out to a raster no engine should have to read; larger images are rejected with
/// [`OcrError::ImageTooLarge`] instead of being processed.
pub const MAX_PIXELS: u32 = 64_000_000;

#[derive(Debug, thiserror::Error)]
pub enum OcrError {
    #[error("the text recognition models are not installed (reinstall BrailleCraft)")]
    NoModels,
    #[error("loading {0}: {1}")]
    Load(String, String),
    #[error("text recognition failed: {0}")]
    Recognize(String),
    #[error("the image is empty")]
    EmptyImage,
    #[error("the image is larger than the {MAX_SIDE}-pixel side or {MAX_PIXELS}-pixel limit")]
    ImageTooLarge,
    #[error("the image buffer holds {got} bytes, expected {want} for {width}x{height} RGBA")]
    ImageSize { got: usize, want: usize, width: u32, height: u32 },
}

/// How a word's glyphs are turned in the image it was recognised in. A box alone cannot say:
/// a word turned a quarter has its baseline along one of the box's side edges. The reading
/// order along the baseline follows from the script; the orders below are those of
/// left-to-right text, and a right-to-left word turned the same way reads the opposite way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WordDirection {
    /// Upright, the letters' tops up: left-to-right text reads left to right along the box's
    /// bottom edge.
    #[default]
    Across,
    /// Turned a quarter clockwise, the letters' tops toward the right: left-to-right text reads
    /// top to bottom along the box's left edge.
    Down,
    /// Turned a quarter counter-clockwise, the letters' tops toward the left: left-to-right
    /// text reads bottom to top along the box's right edge.
    Up,
}

/// A recognised word: its text and its box in image pixels `[left, top, right, bottom]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub rect: [f32; 4],
    /// How the word is turned inside `rect` (upright unless the engine says otherwise).
    pub direction: WordDirection,
    /// How sure the engine is, 0–100, when it reports a confidence at all (`None`: the ocrs
    /// engine does not).
    pub confidence: Option<f32>,
    /// Which engine read this word: the recogniser's [`Recognizer::id`], or `"ROVER"` when two
    /// engines were merged and the surviving text is the merged choice.
    pub source: String,
}

impl Word {
    pub fn new(text: impl Into<String>, rect: [f32; 4], source: &str) -> Word {
        Word { text: text.into(), rect, direction: WordDirection::Across, confidence: None, source: source.into() }
    }

    /// Set the reading direction (builder style).
    pub fn with_direction(mut self, direction: WordDirection) -> Word {
        self.direction = direction;
        self
    }

    /// Set the confidence (builder style), clamped to the documented 0–100 scale (a negative
    /// value is 0, anything over 100 is 100). NaN means no confidence was reported (`None`),
    /// the same unknown the engines that report nothing carry.
    pub fn with_confidence(mut self, confidence: f32) -> Word {
        self.confidence = if confidence.is_nan() { None } else { Some(confidence.clamp(0.0, 100.0)) };
        self
    }
}

/// A recognised line of words, in reading order.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Line {
    pub words: Vec<Word>,
}

impl Line {
    pub fn text(&self) -> String {
        self.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
    }
}

