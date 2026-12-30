//! Save As PDF (plan line D9, spec D09-pdf-export.md): the document's pages as File, Print draws them
//! (page_draw), on PDF pages of the printer setup's paper, with every face embedded as a subset.
//!
//! The canvas works in twentieths of a point (1440 to the inch). Faces come from a craft-font-catalog catalog: the
//! installed fonts and the program's own on the desktop, the fetched ones in the web build. A face that is missing,
//! or whose licence forbids embedding, gives way to its metric-compatible family, then to the catalog's monospace
//! family (the printer's font asks for the Modern family); a character a face lacks is drawn in a fallback face that
//! has it; a missing bold or italic is drawn from the regular face, emboldened or slanted. Metrics are those Windows
//! GDI gives a TrueType face, so line steps match the reference's printing.
//!
//! The file is tagged (plan line D16): the document's structure (structure.rs) becomes the structure tree, each piece
//! of a line the content of the element its cells come from, and the headings the bookmarks.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use craft_font_catalog::{metric_family_candidates, subset_embedding, Catalog, FaceData, Generic, SubsetEmbedding};
use craft_pdf::write::backend as krilla;
use krilla::destination::XyzDestination;
use krilla::geom::{PathBuilder, Point, Transform};
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::tagging::{Artifact, ArtifactType, ContentTag, Identifier, ListNumbering, Node, SpanTag, TableHeaderScope, Tag, TagGroup, TagTree};
use krilla::text::{Font, GlyphId, KrillaGlyph};
use skrifa::raw::TableProvider;
use skrifa::MetadataProvider;

use crate::page_draw::{draw_page, fit, Canvas, Job, Part};
use crate::print_geometry::{margin_area, Device, Metrics};
use crate::printer_setup::PrinterSetup;
use crate::structure::{Role, Structure};

/// Canvas units to the point and to the inch.
const PER_POINT: f32 = 20.0;
const PER_INCH: i32 = 1440;
/// The width of a picture's dot outline: one screen pixel (1/96 inch), as the printer's pen of width 1.
const DOT_LINE: f32 = 72.0 / 96.0;
/// The faces tried for a character the face lacks, after the catalog's generic families (BrailleCraft's choice of
/// faces that cover many scripts on each system). The first two come with the program (ui/fonts/print).
const FALLBACK_FAMILIES: &[&str] = &[
    "DejaVu Sans",
    "Noto Sans Math",
    "Noto Sans",
    "Noto Sans Symbols",
    "Noto Sans Symbols 2",
    "Noto Sans CJK JP",
    "Arial Unicode MS",
    "Segoe UI",
    "Segoe UI Symbol",
    "MS Gothic",
    "SimSun",
    "Malgun Gothic",
    "Nirmala UI",
    "Arial",
    "Times New Roman",
    "Apple Symbols",
    "Hiragino Sans",
    "PingFang SC",
];

/// The PDF of `job`'s pages on the paper of `setup`, with the document's name as its title; also what Save As says
/// about the faces (one sentence each: a face replaced because it is not installed or may not be embedded).
pub fn pdf(job: &Job, setup: &PrinterSetup, catalog: &Catalog) -> Result<(Vec<u8>, Vec<String>), String> {
    // As PDF/UA-1 when the document meets the writer's checks of it, else tagged all the same without the claim.
    let made = |claim: bool| craft_pdf::write::guard(|| write(job, setup, catalog, claim));
    made(true).or_else(|_| made(false)).map_err(|e| e.0)
}

impl From<craft_pdf::write::WriteError> for PdfError {
    fn from(e: craft_pdf::write::WriteError) -> Self {
        PdfError(e.to_string())
    }
}

struct PdfError(String);

fn write(job: &Job, setup: &PrinterSetup, catalog: &Catalog, claim: bool) -> Result<(Vec<u8>, Vec<String>), PdfError> {
    let metadata = craft_pdf::write::Metadata {
        creator: "BrailleCraft".to_string(),
        producer: format!("BrailleCraft {}", env!("CARGO_PKG_VERSION")),
        title: Some(job.title.clone()).filter(|t| !t.is_empty()),
        ..Default::default()
    };
    let mut configuration = krilla::configure::ConfigurationBuilder::new().with_version(krilla::configure::PdfVersion::Pdf17);
    if claim {
        configuration = configuration.with_accessibility_validator(krilla::configure::Accessibility::UA1);
    }
    let configuration = configuration.finish().map_err(craft_pdf::write::WriteError::Configuration)?;
    let settings = krilla::SerializeSettings { configuration, enable_tagging: true, ..Default::default() };
    let mut writer = craft_pdf::write::Writer::new_with_language(settings, metadata, job.language.clone());
    let mut tags = Tags::new(&job.structure);
    let sheet = Sheet::of(job, setup);
    let (w, h, l, t) = (sheet.width, sheet.height, sheet.area[0], sheet.area[1]);
    let fonts = Fonts::new(catalog);
    let found = {
        let mut measure = PdfCanvas { fonts: &fonts, surface: None, font: None, tags: None };
        fit(&mut measure, job, sheet.area[2] - l, sheet.area[3] - t)
    };
    let settings = PageSettings::from_wh(w as f32 / PER_POINT, h as f32 / PER_POINT).ok_or_else(|| PdfError(crate::mark!("The page size is not valid.").to_string()))?;
    let pages = job.pages.len().max(1);
    for n in 1..=pages {
        tags.page = n - 1;
        let mut page = writer.document_mut().start_page_with(settings.clone());
        let mut surface = page.surface();
        {
            let mut canvas = PdfCanvas { fonts: &fonts, surface: Some(&mut surface), font: None, tags: Some(&mut tags) };
            draw_page(&mut canvas, job, &found, l, t, n);
        }
        surface.finish();
        page.finish();
    }
    let document = writer.document_mut();
    document.set_outline(tags.bookmarks(&job.title));
    document.set_tag_tree(tags.tree(job.language.clone()));
    let notes = fonts.notes.borrow().clone();
    Ok((writer.finish()?, notes))
}

/// The paper of a printer setup in canvas units (tenths of a millimetre to twentieths of a point, turned for
/// landscape), all of it printable, and the margin area on it (left, top, right, bottom) as margin_area works it out
/// for the job's margins.
pub struct Sheet {
    pub width: i32,
    pub height: i32,
    pub area: [i32; 4],
}

impl Sheet {
    pub fn of(job: &Job, setup: &PrinterSetup) -> Sheet {
        let (pw, ph) = if setup.landscape { (setup.paper.1, setup.paper.0) } else { setup.paper };
        let units = |tenths_mm: i32| (i64::from(tenths_mm) * i64::from(PER_INCH) / 254) as i32;
        let (w, h) = (units(pw).max(1), units(ph).max(1));
        let device = Device { paper: (w, h), offset: (0, 0), printable: (w, h), ppi: (PER_INCH, PER_INCH) };
        let [l, t, r, b] = margin_area(&device, job.margins);
        Sheet { width: w, height: h, area: [l, t, r.max(l + 1), b.max(t + 1)] }
    }
}

/// The page font as Save As PDF finds it for a job: the face's family name and file, the point size, and the line
/// step in twentieths of a point; with what Save As says about the face. None when no face can be found.
pub struct PageFace {
    pub family: String,
    pub data: Vec<u8>,
    pub points: i32,
    pub step: i32,
    pub notes: Vec<String>,
}

/// The page face of `job` on the paper of `setup` (Save As Word of a braille document lays its lines out with it).
pub fn page_face(job: &Job, setup: &PrinterSetup, catalog: &Catalog) -> Option<PageFace> {
    let sheet = Sheet::of(job, setup);
    let fonts = Fonts::new(catalog);
    let mut measure = PdfCanvas { fonts: &fonts, surface: None, font: None, tags: None };
    let found = fit(&mut measure, job, sheet.area[2] - sheet.area[0], sheet.area[3] - sheet.area[1]);
    let face = fonts.face(&job.face, false, false)?;
    let family = face.data.skrifa().and_then(|f| family_name(&f)).unwrap_or_else(|| job.face.clone());
    Some(PageFace { family, data: face.data.bytes().to_vec(), points: found.size, step: found.step, notes: face.notes.clone() })
}

/// A face's family name (name ID 1) as the font gives it.
fn family_name(font: &skrifa::FontRef<'_>) -> Option<String> {
    font.localized_strings(skrifa::string::StringId::FAMILY_NAME).english_or_first().map(|s| s.to_string())
}

/// A face ready to measure and draw: its data, Krilla's copy for embedding, its metrics in font units as Windows
/// GDI gives them, and what has to be made up for the style asked for.
struct Face {
    data: FaceData,
    shaper: harfrust::ShaperData,
    font: Font,
    upem: f32,
    ascent: i32,
    descent: i32,
    leading: i32,
    underline_position: i32,
    underline_thickness: i32,
    synthetic_bold: bool,
    synthetic_italic: bool,
    /// What Save As says when this face is drawn with: the face asked for was replaced by it.
    notes: Vec<String>,
}

impl Face {
    fn load(data: FaceData, bold: bool, italic: bool, weight: f32, is_italic: bool) -> Option<Face> {
        let font = craft_pdf::write::font(data.bytes(), data.index(), None).ok()?;
        let (upem, ascent, descent, leading, underline_position, underline_thickness) = {
            let f = data.skrifa()?;
            let upem = f.head().ok()?.units_per_em().max(1);
            let hhea = f.hhea().ok()?;
            let (h_ascent, h_descent, gap) = (i32::from(hhea.ascender().to_i16()), -i32::from(hhea.descender().to_i16()), i32::from(hhea.line_gap().to_i16()));
            // GDI's tmAscent and tmDescent are the OS/2 table's Windows metrics; tmExternalLeading is the hhea line
            // gap less what those add over the hhea ascender and descender, not below 0.
            let (ascent, descent) = match f.os2() {
                Ok(os2) => (i32::from(os2.us_win_ascent()), i32::from(os2.us_win_descent())),
                Err(_) => (h_ascent, h_descent),
            };
            let leading = (gap - ((ascent + descent) - (h_ascent + h_descent))).max(0);
            let (position, thickness) = match f.post() {
                Ok(post) => (i32::from(post.underline_position().to_i16()), i32::from(post.underline_thickness().to_i16())),
                Err(_) => (-i32::from(upem) / 10, i32::from(upem) / 20),
            };
            (f32::from(upem), ascent, descent, leading, position, thickness.max(1))
        };
        let shaper = harfrust::ShaperData::new(&data.harfrust()?);
        Some(Face {
            data,
            shaper,
            font,
            upem,
            ascent,
            descent,
            leading,
            underline_position,
            underline_thickness,
            synthetic_bold: bold && weight < 600.0,
            synthetic_italic: italic && !is_italic,
            notes: Vec::new(),
        })
    }

    fn covers(&self, c: char) -> bool {
        self.data.skrifa().is_some_and(|f| f.charmap().map(c).is_some())
    }

    /// The glyphs of `text` shaped in this face, with each glyph's byte range in `text` and its advance and
    /// offsets in font units.
    fn shape(&self, text: &str) -> Vec<(u32, std::ops::Range<usize>, i32, i32, i32)> {
        let Some(font) = self.data.harfrust() else { return Vec::new() };
        let shaper = self.shaper.shaper(&font).build();
        let mut buffer = harfrust::UnicodeBuffer::new();
        buffer.push_str(&text.chars().map(|c| like(c).filter(|&l| !self.covers(c) && self.covers(l)).unwrap_or(c)).collect::<String>());
        buffer.guess_segment_properties();
        let out = shaper.shape(buffer, harfrust::ShapeOptions::new());
        let infos = out.glyph_infos();
        let positions = out.glyph_positions();
        // A glyph's text runs from its cluster to the next larger cluster (the text's end for the last).
        let mut starts: Vec<usize> = infos.iter().map(|i| i.cluster as usize).collect();
        starts.sort_unstable();
        starts.dedup();
        infos
            .iter()
            .zip(positions)
            .map(|(info, pos)| {
                let start = info.cluster as usize;
                let end = starts.iter().copied().find(|&s| s > start).unwrap_or(text.len());
                (info.glyph_id, start..end, pos.x_advance, pos.x_offset, pos.y_offset)
            })
            .collect()
    }
}

/// The sign a character may be drawn as where no face has it, as long in UTF-8: the angle brackets of mathematics for
/// text, which formulas are read with.
fn like(c: char) -> Option<char> {
    match c {
        '\u{2329}' | '\u{3008}' => Some('\u{27e8}'),
        '\u{232a}' | '\u{3009}' => Some('\u{27e9}'),
        _ => None,
    }
}

/// The faces of one export, found once each: by face name and style (bold, italic), and the fallback faces.
struct Fonts<'a> {
    catalog: &'a Catalog,
    faces: RefCell<HashMap<(String, bool, bool), Option<Rc<Face>>>>,
    fallbacks: RefCell<Option<Vec<Rc<Face>>>>,
    notes: RefCell<Vec<String>>,
}

impl<'a> Fonts<'a> {
    fn new(catalog: &'a Catalog) -> Self {
        Fonts { catalog, faces: RefCell::new(HashMap::new()), fallbacks: RefCell::new(None), notes: RefCell::new(Vec::new()) }
    }

    fn note(&self, text: String) {
        let mut notes = self.notes.borrow_mut();
        if !notes.contains(&text) {
            notes.push(text);
        }
    }

    /// The face for `name` in a style: the named family, its metric-compatible families, then the monospace family.
    fn face(&self, name: &str, bold: bool, italic: bool) -> Option<Rc<Face>> {
        let key = (name.to_string(), bold, italic);
        if let Some(found) = self.faces.borrow().get(&key) {
            return found.clone();
        }
        let style = match (bold, italic) {
            (false, false) => "Regular",
            (true, false) => "Bold",
            (false, true) => "Italic",
            (true, true) => "Bold Italic",
        };
        let mut names: Vec<String> = vec![name.to_string()];
        names.extend(metric_family_candidates(name).iter().map(|s| s.to_string()));
        names.extend(self.catalog.generic_family(Generic::Monospace));
        let mut found = None;
        let mut refused: Vec<String> = Vec::new();
        for (k, family) in names.iter().enumerate() {
            let Some((info, _)) = self.catalog.resolve(family, style) else { continue };
            let Ok(data) = self.catalog.face_data(&info) else { continue };
            if matches!(subset_embedding(data.bytes(), data.index()), SubsetEmbedding::Restricted | SubsetEmbedding::BitmapOnly) {
                refused.push(info.family.clone());
                continue;
            }
            let Some(mut face) = Face::load(data, bold, italic, info.weight, info.italic) else { continue };
            for family in &refused {
                face.notes.push(crate::tr!("The font {family} may not be embedded in a PDF file; {} was used.", info.family, family));
            }
            if k > 0 && refused.is_empty() {
                face.notes.push(crate::tr!("The font {name} is not available; {} was used.", info.family, name));
            }
            found = Some(Rc::new(face));
            break;
        }
        self.faces.borrow_mut().insert(key, found.clone());
        found
    }

    /// The faces tried, in order, for a character the face lacks.
    fn fallbacks(&self) -> Vec<Rc<Face>> {
        if let Some(list) = self.fallbacks.borrow().as_ref() {
            return list.clone();
        }
        let mut names: Vec<String> = [Generic::Monospace, Generic::SansSerif, Generic::Serif].into_iter().filter_map(|g| self.catalog.generic_family(g)).collect();
        names.extend(FALLBACK_FAMILIES.iter().map(|s| s.to_string()));
        let mut list: Vec<Rc<Face>> = Vec::new();
        let mut seen: Vec<(Result<std::path::PathBuf, String>, u32)> = Vec::new();
        for family in names {
            let Some((info, _)) = self.catalog.resolve(&family, "Regular") else { continue };
            // Faces given as bytes have no file (the web version).
            let id = (info.path.clone().ok_or_else(|| info.family.clone()), info.index);
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            let Ok(data) = self.catalog.face_data(&info) else { continue };
            if matches!(subset_embedding(data.bytes(), data.index()), SubsetEmbedding::Restricted | SubsetEmbedding::BitmapOnly) {
                continue;
            }
            if let Some(face) = Face::load(data, false, false, info.weight, info.italic) {
                list.push(Rc::new(face));
            }
        }
        *self.fallbacks.borrow_mut() = Some(list.clone());
        list
    }
}

/// A face at a size with the underline bit: what page_draw's canvas hands back as a font.
#[derive(Clone)]
struct PdfFont {
    face: Rc<Face>,
    /// The size in canvas units (twentieths of a point).
    size: f32,
    underline: bool,
    bold: bool,
    italic: bool,
}

impl PdfFont {
    fn scale(&self, font_units: i32) -> i32 {
        (font_units as f32 * self.size / self.face.upem).round() as i32
    }
}

struct PdfCanvas<'a, 's, 'p, 'j> {
    fonts: &'a Fonts<'a>,
    surface: Option<&'s mut krilla::surface::Surface<'p>>,
    font: Option<PdfFont>,
    tags: Option<&'s mut Tags<'j>>,
}

/// What has been drawn of each element of the document, for the structure tree and the bookmarks.
struct Tags<'j> {
    structure: &'j Structure,
    /// Each element's pieces on the pages, with the document place each starts at.
    content: Vec<Vec<(usize, Identifier)>>,
    /// The page (from 0) and the top of each element's first line, in canvas units.
    first: Vec<Option<(usize, i32)>>,
    /// The document places drawn so far: text drawn again (a table's headings on its next page) is not read twice.
    drawn: Vec<bool>,
    page: usize,
    /// The first place on the current line, and whether a space follows the line's last word.
    line_place: usize,
    line_space: bool,
    /// The text now drawn is the line's last and takes that space.
    add_space: bool,
}

impl<'j> Tags<'j> {
    fn new(structure: &'j Structure) -> Tags<'j> {
        let n = structure.elements.len();
        Tags { structure, content: vec![Vec::new(); n], first: vec![None; n], drawn: Vec::new(), page: 0, line_place: 0, line_space: false, add_space: false }
    }

    /// The element each cell of a line is read in. A cell the formatter added goes with the text before it when it is
    /// a space, and with the text around it when it stands inside one element's; else (the indentation, a page number,
    /// a hyphen at the line's end) it is not read.
    fn elements(&mut self, line: &crate::format::Line, text: &[char]) -> Vec<Option<usize>> {
        let places: Vec<Option<usize>> = (0..text.len()).map(|k| line.sources.get(k)).collect();
        let own: Vec<Option<usize>> = places
            .iter()
            .map(|p| p.filter(|&p| !self.drawn.get(p).copied().unwrap_or(false)).and_then(|p| self.structure.element(p)))
            .collect();
        let mut after: Vec<Option<usize>> = vec![None; text.len()];
        let mut next = None;
        for k in (0..text.len()).rev() {
            next = own[k].or(next);
            after[k] = next;
        }
        let mut before = None;
        let out = (0..text.len())
            .map(|k| match (own[k], places[k]) {
                (Some(e), _) => {
                    before = Some(e);
                    before
                }
                (None, Some(_)) if text[k] != ' ' => None,
                _ if text[k] == ' ' => before,
                _ => before.filter(|_| before == after[k]),
            })
            .collect();
        for p in places.iter().flatten() {
            if self.drawn.len() <= *p {
                self.drawn.resize(p + 1, false);
            }
            self.drawn[*p] = true;
        }
        self.line_place = places.iter().flatten().next().copied().unwrap_or(self.line_place);
        self.line_space = places.last().copied().flatten().is_some_and(|p| self.structure.ends_word(p));
        out
    }

    fn keep(&mut self, element: usize, place: usize, top: i32, id: Identifier) {
        self.content[element].push((place, id));
        self.first[element].get_or_insert((self.page, top));
    }

    fn tree(&self, language: Option<String>) -> TagTree {
        let mut tree = TagTree::new().with_lang(language);
        for (_, node) in self.nodes(0) {
            tree.push(node);
        }
        tree
    }

    /// An element's pieces and the elements in it, in the document's order, each with the place it starts at.
    fn nodes(&self, element: usize) -> Vec<(usize, Node)> {
        let mut out: Vec<(usize, Node)> = self.content[element].iter().map(|(p, id)| (*p, Node::from(*id))).collect();
        for &child in &self.structure.elements[element].children {
            let nodes = self.nodes(child);
            if let Some(&(place, _)) = nodes.first() {
                out.push((place, Node::Group(self.group(child, nodes.into_iter().map(|n| n.1).collect()))));
            }
        }
        out.sort_by_key(|n| n.0);
        out
    }

    fn group(&self, element: usize, nodes: Vec<Node>) -> TagGroup {
        let e = &self.structure.elements[element];
        match &e.role {
            Role::Root => TagGroup::with_children(Tag::Div, nodes),
            Role::Heading(n) => {
                let level = std::num::NonZeroU16::new(u16::from(*n)).unwrap_or(std::num::NonZeroU16::MIN);
                TagGroup::with_children(Tag::Hn(level, Some(self.title(element))), nodes)
            }
            Role::Paragraph => TagGroup::with_children(Tag::P, nodes),
            Role::Quote => TagGroup::with_children(Tag::BlockQuote, nodes),
            Role::List => TagGroup::with_children(Tag::L(ListNumbering::None), nodes),
            Role::Item => TagGroup::with_children(Tag::LI, vec![Node::Group(TagGroup::with_children(Tag::LBody, nodes))]),
            Role::Table => TagGroup::with_children(Tag::Table, nodes),
            Role::Row => TagGroup::with_children(Tag::TR, nodes),
            Role::HeaderCell => TagGroup::with_children(Tag::TH(TableHeaderScope::Column), nodes),
            Role::Cell => TagGroup::with_children(Tag::TD, nodes),
            Role::Figure(text) => TagGroup::with_children(Tag::Figure(Some(text.clone())), nodes),
            Role::Formula(text) => TagGroup::with_children(Tag::Formula(Some(text.clone())), nodes),
        }
    }

    fn title(&self, element: usize) -> String {
        let words: Vec<&str> = self.structure.elements[element].title.split_whitespace().collect();
        if words.is_empty() { "Heading".to_string() } else { words.join(" ") }
    }

    /// The headings as nested bookmarks; the document's name alone when it has none.
    fn bookmarks(&self, name: &str) -> Outline {
        let mut open: Vec<(u8, OutlineNode)> = Vec::new();
        let mut outline = Outline::new();
        let close = |open: &mut Vec<(u8, OutlineNode)>, outline: &mut Outline, level: u8| {
            while open.last().is_some_and(|o| o.0 >= level) {
                let Some((_, node)) = open.pop() else { break };
                match open.last_mut() {
                    Some((_, parent)) => parent.push_child(node),
                    None => outline.push_child(node),
                }
            }
        };
        let mut any = false;
        for (i, e) in self.structure.elements.iter().enumerate() {
            let (Role::Heading(level), Some((page, top))) = (&e.role, self.first[i]) else { continue };
            close(&mut open, &mut outline, *level);
            let at = XyzDestination::new(page, Point::from_xy(0.0, top.max(0) as f32 / PER_POINT));
            open.push((*level, OutlineNode::new(self.title(i), at)));
            any = true;
        }
        close(&mut open, &mut outline, 0);
        if !any {
            let name = if name.is_empty() { "Document" } else { name };
            outline.push_child(OutlineNode::new(name.to_string(), XyzDestination::new(0, Point::from_xy(0.0, 0.0))));
        }
        outline
    }
}

/// A run of text in one face: the face (the font's own, or a fallback with the same size and style) and the text.
struct Piece<'t> {
    face: Rc<Face>,
    text: &'t str,
}

impl PdfCanvas<'_, '_, '_, '_> {
    /// `text` cut into runs of one face: the font's face where it has the character, else the first fallback face
    /// that has it (a combining mark stays with the character before it).
    fn pieces<'t>(&self, font: &PdfFont, text: &'t str) -> Vec<Piece<'t>> {
        let mut out: Vec<Piece<'t>> = Vec::new();
        let mut fallbacks: Option<Vec<Rc<Face>>> = None;
        let mut start = 0;
        let mut current: Option<Rc<Face>> = None;
        for (i, c) in text.char_indices() {
            let face = if font.face.covers(c) || c.is_whitespace() || c.is_control() || is_mark(c) {
                current.clone().filter(|_| is_mark(c)).unwrap_or_else(|| font.face.clone())
            } else {
                let list = fallbacks.get_or_insert_with(|| self.fonts.fallbacks());
                let drawn = |c: char| list.iter().find(|f| f.covers(c)).cloned();
                drawn(c).or_else(|| drawn(like(c)?)).unwrap_or_else(|| font.face.clone())
            };
            if current.as_ref().is_some_and(|f| !Rc::ptr_eq(f, &face)) {
                if let Some(f) = current.take() {
                    out.push(Piece { face: f, text: &text[start..i] });
                }
                start = i;
            }
            current = Some(face);
        }
        if let Some(f) = current {
            out.push(Piece { face: f, text: &text[start..] });
        }
        out
    }

    /// Save As's notes about the faces a piece of text is drawn or measured in.
    fn used(&self, pieces: &[Piece<'_>]) {
        for piece in pieces {
            for note in &piece.face.notes {
                self.fonts.note(note.clone());
            }
        }
    }

    fn width_of(&self, font: &PdfFont, text: &str) -> i32 {
        let pieces = self.pieces(font, text);
        self.used(&pieces);
        pieces
            .iter()
            .map(|p| {
                let units: i32 = p.face.shape(p.text).iter().map(|g| g.2).sum();
                (units as f32 * font.size / p.face.upem).round() as i32
            })
            .sum()
    }
}

/// A combining mark, drawn in the face of the character it sits on.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}')
}

impl Canvas for PdfCanvas<'_, '_, '_, '_> {
    type Font = PdfFont;

    fn font(&mut self, face: &str, points: i32, attr: u8) -> Option<PdfFont> {
        let (bold, italic) = (attr & 1 != 0, attr & 2 != 0);
        let found = self.fonts.face(face, bold, italic)?;
        Some(PdfFont { face: found, size: points.max(1) as f32 * PER_POINT, underline: attr & 4 != 0, bold, italic })
    }

    fn set_font(&mut self, font: &PdfFont) {
        self.font = Some(font.clone());
    }

    fn full_extent(&mut self, text: &str) -> (i32, Metrics) {
        let Some(font) = self.font.clone() else { return (0, Metrics::default()) };
        let width = self.width_of(&font, text);
        (width, Metrics { ascent: font.scale(font.face.ascent), descent: font.scale(font.face.descent), leading: font.scale(font.face.leading) })
    }

    fn text_width(&mut self, text: &str) -> i32 {
        match self.font.clone() {
            Some(font) => self.width_of(&font, text),
            None => 0,
        }
    }

    fn elements(&mut self, line: &crate::format::Line, text: &[char]) -> Vec<Option<usize>> {
        self.tags.as_deref_mut().map(|t| t.elements(line, text)).unwrap_or_default()
    }

    fn begin(&mut self, part: Part) {
        let (Some(surface), Some(tags)) = (self.surface.as_deref_mut(), self.tags.as_deref_mut()) else { return };
        let artifact = |kind| ContentTag::Artifact(Artifact::with_kind(kind));
        match part {
            Part::Text { element: Some(e), top, last } => {
                let id = surface.start_tagged(ContentTag::Span(SpanTag::empty()));
                let place = tags.line_place;
                tags.keep(e, place, top, id);
                tags.add_space = last && tags.line_space;
            }
            Part::Text { element: None, .. } => _ = surface.start_tagged(artifact(ArtifactType::PaginationOther)),
            Part::LineNumber => _ = surface.start_tagged(artifact(ArtifactType::LineNumber)),
            Part::Picture(place) => match tags.structure.element(place) {
                Some(e) => {
                    let id = surface.start_tagged(ContentTag::Other);
                    tags.keep(e, place, 0, id);
                }
                None => _ = surface.start_tagged(artifact(ArtifactType::Other)),
            },
        }
    }

    fn end(&mut self) {
        if let (Some(surface), Some(tags)) = (self.surface.as_deref_mut(), self.tags.as_deref_mut()) {
            surface.end_tagged();
            tags.add_space = false;
        }
    }

    fn draw_text(&mut self, text: &str, x: i32, top: i32) {
        let Some(font) = self.font.clone() else { return };
        // A line's last word is followed by a space, so it does not run into the next line's first when read.
        let spaced = self.tags.as_ref().is_some_and(|t| t.add_space).then(|| format!("{text} "));
        let text = spaced.as_deref().unwrap_or(text);
        let pieces = self.pieces(&font, text);
        self.used(&pieces);
        let Some(surface) = self.surface.as_deref_mut() else { return };
        let base = top + font.scale(font.face.ascent);
        let mut pen = x as f32;
        let size_pt = font.size / PER_POINT;
        for piece in &pieces {
            let face = &piece.face;
            let shaped = face.shape(piece.text);
            let glyphs: Vec<KrillaGlyph> = shaped
                .iter()
                .map(|(id, range, advance, dx, dy)| {
                    KrillaGlyph::new(GlyphId::new(*id), *advance as f32 / face.upem, *dx as f32 / face.upem, *dy as f32 / face.upem, 0.0, range.clone(), None)
                })
                .collect();
            let width: f32 = shaped.iter().map(|g| g.2 as f32 * font.size / face.upem).sum();
            let origin = Point::from_xy(pen / PER_POINT, base as f32 / PER_POINT);
            // A style the face does not have: slanted by a fifth of the height (as fonts' synthetic italics are), and
            // emboldened by outlining the glyphs with a thirtieth of the size.
            let slant = font.italic && face.synthetic_italic;
            let embolden = font.bold && face.synthetic_bold;
            if slant {
                // x' = x - 0.2 (y - baseline), the page's y running down.
                surface.push_transform(&Transform::from_row(1.0, 0.0, -0.2, 1.0, 0.2 * origin.y, 0.0));
            }
            if embolden {
                surface.set_stroke(Some(Stroke { width: size_pt / 30.0, ..Default::default() }));
            }
            surface.set_fill(Some(Fill::default()));
            surface.draw_glyphs(origin, &glyphs, face.font.clone(), piece.text, size_pt, false);
            if embolden {
                surface.set_stroke(None);
            }
            if slant {
                surface.pop();
            }
            pen += width;
        }
        if font.underline {
            let face = &font.face;
            let y = (base - font.scale(face.underline_position)) as f32 / PER_POINT;
            let thickness = (font.scale(face.underline_thickness) as f32 / PER_POINT).max(0.25);
            let mut pb = PathBuilder::new();
            pb.move_to(x as f32 / PER_POINT, y);
            pb.line_to(pen / PER_POINT, y);
            if let Some(path) = pb.finish() {
                surface.set_fill(None);
                surface.set_stroke(Some(Stroke { width: thickness, ..Default::default() }));
                surface.draw_path(&path);
                surface.set_stroke(None);
                surface.set_fill(Some(Fill::default()));
            }
        }
    }

    fn draw_ellipse(&mut self, x: i32, y: i32, width: i32, height: i32) {
        let Some(surface) = self.surface.as_deref_mut() else { return };
        // The ellipse as four cubic curves (the usual 0.5523 of the radius for the control points).
        let (rx, ry) = (width.max(1) as f32 / PER_POINT / 2.0, height.max(1) as f32 / PER_POINT / 2.0);
        let (cx, cy) = (x as f32 / PER_POINT + rx, y as f32 / PER_POINT + ry);
        let (kx, ky) = (rx * 0.552_284_8, ry * 0.552_284_8);
        let mut pb = PathBuilder::new();
        pb.move_to(cx + rx, cy);
        pb.cubic_to(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry);
        pb.cubic_to(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy);
        pb.cubic_to(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry);
        pb.cubic_to(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy);
        pb.close();
        if let Some(path) = pb.finish() {
            surface.set_fill(None);
            surface.set_stroke(Some(Stroke { width: DOT_LINE, ..Default::default() }));
            surface.draw_path(&path);
            surface.set_stroke(None);
            surface.set_fill(Some(Fill::default()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctext::Shown;
    use crate::format::{format, Layout};
    use crate::print_geometry::PageFont;

    /// A catalog of exactly the program's fonts: the braille fonts and the Liberation families (ui/fonts).
    fn shipped_fonts() -> Catalog {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/fonts");
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        for d in [dir.clone(), dir.join("print")] {
            for e in std::fs::read_dir(&d).unwrap_or_else(|e| panic!("{}: {e}", d.display())).flatten() {
                if e.path().extension().is_some_and(|x| x == "ttf") {
                    files.push(e.path());
                }
            }
        }
        Catalog::of_files(files)
    }

    fn job(text: &str, layout: &Layout, page_font: PageFont, face: &str) -> Job {
        let shown = Shown::plain(text);
        let pages = format(&shown, layout, None);
        Job {
            title: "Test".to_string(),
            pages: pages.into_iter().map(|p| Some(Rc::new(p))).collect(),
            interline: Vec::new(),
            page_font,
            face: face.to_string(),
            size: None,
            lines: 25,
            chars: 40,
            line_numbers: false,
            number_face: face.to_string(),
            number_size: 10,
            margins: None,
            attributes: crate::format::text_attributes(&shown),
            structure: Structure::of(&shown),
            language: Some("en".to_string()),
        }
    }

    #[test]
    fn signs_of_formulas_are_drawn_in_the_programs_own_fonts() {
        // As files, and as bytes (the web version).
        let files = shipped_fonts();
        let bytes = Catalog::new(craft_font_catalog::FontEnv { os: craft_font_catalog::Os::None, ..Default::default() }).with_font_service(false);
        for f in ["LiberationMono-Regular", "DejaVuSans", "NotoSansMath-Regular"] {
            let path = format!("{}/../../ui/fonts/print/{f}.ttf", env!("CARGO_MANIFEST_DIR"));
            bytes.add_bytes(std::fs::read(path).unwrap(), craft_font_catalog::Source::Bundled, &craft_font_catalog::Limits::default()).unwrap();
        }
        for catalog in [files, bytes] {
            let fonts = Fonts::new(&catalog);
            let list = fonts.fallbacks();
            for c in "\u{2208}\u{2282}\u{21d2}\u{211d}\u{230a}\u{2297}\u{22c6}\u{23de}\u{23df}\u{27e8}\u{1d431}".chars() {
                assert!(list.iter().any(|f| f.covers(c)), "{c}");
            }
            let face = list.iter().find(|f| f.covers('\u{27e8}')).unwrap();
            assert_eq!(face.shape("x\u{2329}x"), face.shape("x\u{27e8}x"));
            assert_eq!(face.shape("x\u{3008}x"), face.shape("x\u{27e8}x"));
            assert_eq!(face.shape("x\u{3008}x")[1].1, 1..4);
            assert!(face.shape("\u{3008}")[0].0 != 0);
        }
    }

    #[test]
    fn print_document_becomes_a_pdf_with_its_text_and_embedded_face() {
        let catalog = shipped_fonts();
        let j = job("Hello world, a print page.", &Layout::print(40, 25), PageFont::Print, "Courier New");
        let (bytes, notes) = pdf(&j, &PrinterSetup::default(), &catalog).unwrap_or_else(|e| panic!("{e}"));
        assert!(bytes.starts_with(b"%PDF-"));
        // Courier New is not among the shipped fonts: its metric-compatible family stands in, and Save As says so.
        assert!(notes.iter().any(|n| n.contains("Courier New") && n.contains("Liberation Mono")), "{notes:?}");
        let text = pdf_extract::extract_text_from_mem(&bytes).unwrap_or_else(|e| panic!("{e}"));
        assert!(text.contains("Hello world, a print page."), "{text}");
        let raw = String::from_utf8_lossy(&bytes);
        assert!(raw.contains("/FontFile2"), "the face is embedded");
        // Letter paper: 612 by 792 points.
        assert!(raw.contains("/MediaBox[0 0 612 792]"), "letter paper");
    }

    #[test]
    fn braille_page_is_drawn_in_the_braille_font_with_its_cells_as_text() {
        let catalog = shipped_fonts();
        let j = job(",hello _w", &Layout::braille(40, 25), PageFont::Braille, "BrailleCraft North American");
        let (bytes, notes) = pdf(&j, &PrinterSetup::default(), &catalog).unwrap_or_else(|e| panic!("{e}"));
        assert!(notes.is_empty(), "{notes:?}");
        let text = pdf_extract::extract_text_from_mem(&bytes).unwrap_or_else(|e| panic!("{e}"));
        assert!(text.contains(",hello _w"), "{text}");
        assert!(String::from_utf8_lossy(&bytes).contains("BrailleCraft"), "the braille face by name");
    }

    #[test]
    fn interline_print_and_line_numbers_are_on_the_braille_page() {
        let catalog = shipped_fonts();
        let mut j = job(",hello _w", &Layout::braille(40, 25), PageFont::Braille, "BrailleCraft North American");
        j.interline = vec![vec![Some("Hello world".to_string())]];
        j.line_numbers = true;
        j.number_face = "BrailleCraft North American".to_string();
        let (bytes, notes) = pdf(&j, &PrinterSetup::default(), &catalog).unwrap_or_else(|e| panic!("{e}"));
        // Times New Roman is not among the shipped fonts: Liberation Serif draws the interline print.
        assert_eq!(notes, ["The font Times New Roman is not available; Liberation Serif was used."]);
        let text = pdf_extract::extract_text_from_mem(&bytes).unwrap_or_else(|e| panic!("{e}"));
        assert!(text.contains("Hello world") && text.contains(",hello _w"), "{text}");
        // The line numbers down both sides: 1 to 25, twice.
        assert!(text.contains("25"), "{text}");
        assert!(String::from_utf8_lossy(&bytes).contains("LiberationSerif"));
    }

    /// The structure tree, read back from the file: the elements in order, a word broken at a line's end joined, the
    /// running head and page number left out, and the claim of PDF/UA-1.
    #[test]
    fn the_pdf_is_tagged() {
        let catalog = shipped_fonts();
        let shown = Shown::marked("[es~h1.]One[ee~h1.][p]Some words that fill more than a line of the page[p][es~list.][hl1]a[hl1]b[ee~list.][gd~vp:l2x1~pq~alt:Map]");
        let mut j = job("", &Layout::print(40, 25), PageFont::Print, "Liberation Mono");
        j.pages = format(&shown, &Layout::print(40, 25), None).into_iter().map(|p| Some(Rc::new(p))).collect();
        j.structure = Structure::of(&shown);
        let mut tags = Tags::new(&j.structure);
        let page = j.pages[0].clone().unwrap();
        let first: Vec<_> = page.lines.iter().find(|l| l.text.contains("Some")).map(|l| tags.elements(l, &l.text.chars().collect::<Vec<_>>())).unwrap();
        assert_eq!(j.structure.elements[first.iter().flatten().next().copied().unwrap()].role, Role::Paragraph);
        // The same line again is not read twice.
        let again = page.lines.iter().find(|l| l.text.contains("Some")).map(|l| tags.elements(l, &l.text.chars().collect::<Vec<_>>())).unwrap();
        assert!(again.iter().flatten().next().is_none(), "{again:?}");
        let (bytes, _) = pdf(&j, &PrinterSetup::default(), &catalog).unwrap_or_else(|e| panic!("{e}"));
        let raw = String::from_utf8_lossy(&bytes);
        assert!(raw.contains("pdfuaid:part") && raw.contains("/StructTreeRoot") && raw.contains("/Lang(en)"), "claim, tree and language");
        // Object streams are not used, so the elements stand in the file as they are.
        for (tag, count) in [("/S/H1", 1), ("/S/P/", 1), ("/S/L/", 1), ("/S/LI", 2), ("/S/LBody", 2), ("/S/Figure", 1), ("/Alt(Map)", 1)] {
            assert_eq!(raw.matches(tag).count(), count, "{tag}");
        }
        assert!(raw.contains("/Outlines"), "the heading is a bookmark");
    }

    #[test]
    fn auto_size_fills_the_page_as_printing_finds_it() {
        // 40 cells and 25 lines in Liberation Mono (600 of 1000 units wide) on letter paper with one-inch margins:
        // 6.5 inches across, so the largest size whose "a" fits 40 times is 19 points (0.6 x 19 x 40 = 456 <= 468).
        let catalog = shipped_fonts();
        let j = job("x", &Layout::print(40, 25), PageFont::Print, "Liberation Mono");
        let fonts = Fonts::new(&catalog);
        let mut c = PdfCanvas { fonts: &fonts, surface: None, font: None, tags: None };
        let w = 1440 * 85 / 10 - 2 * 1440;
        let h = 1440 * 11 - 2 * 1440;
        let found = fit(&mut c, &j, w, h);
        assert_eq!(found.size, 19);
        assert_eq!(found.char_w, 228, "0.6 em at 19 points, in twentieths of a point");
    }
}
