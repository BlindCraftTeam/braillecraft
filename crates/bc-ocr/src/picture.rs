//! Picture files (PNG, JPEG, TIFF, GIF, BMP) as scanned pages (plan line D14): each picture written as a page of a PDF in
//! memory, which then goes the way of any scanned PDF (the pages drawn, read and laid out by the PDF import).

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use image::{DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader};

/// A page's longer side in points: 11 inches, as a letter page's. The dots per inch a file states are not used, as a
/// screenshot or a photo states 72 or 96 whatever it shows.
const LONG_SIDE: f64 = 792.0;

/// The pictures one TIFF may hold: past any scanned book, so that only a damaged file is stopped by it.
const MOST_PAGES: usize = 10_000;

/// The PDF of a picture file: a page for each picture of a TIFF, one page for the other kinds.
pub fn to_pdf(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let fail = |e: String| format!("This picture could not be read: {e}.");
    // The image crate reads a BigTIFF but does not name it.
    let tiff = bytes.starts_with(b"II\x2b\0") || bytes.starts_with(b"MM\0\x2b");
    let format = if tiff { ImageFormat::Tiff } else { image::guess_format(bytes).map_err(|e| fail(e.to_string()))? };
    let mut pdf = Pdf::default();
    if format == ImageFormat::Tiff {
        for at in tiff_pages(bytes).map_err(|e| fail(e.into()))? {
            pdf.page(&picture(&at.of(bytes), format).map_err(fail)?);
        }
    } else {
        pdf.page(&picture(bytes, format).map_err(fail)?);
    }
    Ok(pdf.end())
}

/// An ordinary image in greys, 0 black to 255 white, row by row, with its width and height (Layout, Picture, Add, plan
/// line D18): the first picture of the file, clear parts white; an SVG drawn at a longer side of `SVG_SIDE`.
pub fn greys(bytes: &[u8]) -> Result<(Vec<u8>, usize, usize), String> {
    let fail = |e: String| format!("This image could not be read: {e}.");
    #[cfg(feature = "svg")]
    if !is_known(bytes) {
        return svg(bytes).map_err(fail);
    }
    let image = if bytes.starts_with(b"II") || bytes.starts_with(b"MM") {
        let pages = tiff_pages(bytes).map_err(|e| fail(e.into()))?;
        picture(&pages[0].of(bytes), ImageFormat::Tiff)
    } else {
        image::guess_format(bytes).map_err(|e| e.to_string()).and_then(|f| picture(bytes, f))
    }
    .map_err(fail)?;
    let (w, h) = (image.width() as usize, image.height() as usize);
    Ok((image.into_raw(), w, h))
}

#[cfg(feature = "svg")]
fn is_known(bytes: &[u8]) -> bool {
    bytes.starts_with(b"II") || bytes.starts_with(b"MM") || image::guess_format(bytes).is_ok()
}

/// The longer side an SVG is drawn at: about ten pixels to a dot of the widest picture.
#[cfg(feature = "svg")]
const SVG_SIDE: f32 = 2000.0;

/// An SVG drawing in greys on white. Its words are not drawn (no fonts are built in), and it reads no other file: only
/// the images held in it are shown.
#[cfg(feature = "svg")]
fn svg(bytes: &[u8]) -> Result<(Vec<u8>, usize, usize), String> {
    use resvg::{tiny_skia, usvg};
    let mut resolvers = usvg::Resolvers::default();
    resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default(), &resolvers).map_err(|e| e.to_string())?;
    let size = tree.size();
    let scale = SVG_SIDE / size.width().max(size.height());
    let side = |v: f32| ((v * scale).round() as u32).max(1);
    let mut pixels = tiny_skia::Pixmap::new(side(size.width()), side(size.height())).ok_or("its size is wrong")?;
    pixels.fill(tiny_skia::Color::WHITE);
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixels.as_mut());
    // On white nothing is clear; the weights are those the image crate gives a colour's grey.
    let grey = |p: &tiny_skia::PremultipliedColorU8| ((u32::from(p.red()) * 2126 + u32::from(p.green()) * 7152 + u32::from(p.blue()) * 722) / 10000) as u8;
    Ok((pixels.pixels().iter().map(grey).collect(), pixels.width() as usize, pixels.height() as usize))
}

/// The picture in greys, turned as its camera says, on white.
fn picture(bytes: &[u8], format: ImageFormat) -> Result<GrayImage, String> {
    // The reader's own limit: 512 MB for the decoded picture.
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format).into_decoder().map_err(|e| e.to_string())?;
    let turned = decoder.orientation().map_err(|e| e.to_string())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    image.apply_orientation(turned);
    if !image.color().has_alpha() {
        return Ok(image.into_luma8());
    }
    let mut grey = image.into_luma_alpha8();
    for p in grey.pixels_mut() {
        let [l, a] = p.0.map(u32::from);
        p.0[0] = ((l * a + 255 * (255 - a)) / 255) as u8;
    }
    let (w, h) = grey.dimensions();
    GrayImage::from_raw(w, h, grey.pixels().map(|p| p.0[0]).collect()).ok_or_else(|| "its size is wrong".into())
}

/// Where a TIFF's header points at one of its pictures.
struct TiffPage {
    header: std::ops::Range<usize>,
    offset: Vec<u8>,
}

impl TiffPage {
    /// The file with its header pointing at this picture first, as the decoder reads the first.
    fn of(&self, bytes: &[u8]) -> Vec<u8> {
        let mut out = bytes.to_vec();
        out[self.header.clone()].copy_from_slice(&self.offset);
        out
    }
}

/// The pictures of a TIFF, or a BigTIFF, in the order its directories name each other; smaller copies of a page
/// (thumbnails) are left out.
fn tiff_pages(bytes: &[u8]) -> Result<Vec<TiffPage>, &'static str> {
    const CUT: &str = "the file is cut short";
    let little = bytes.starts_with(b"II");
    let number = |at: usize, len: usize| -> Option<u64> {
        let b = bytes.get(at..at.checked_add(len)?)?;
        let add = |n: u64, b: &u8| n << 8 | u64::from(*b);
        Some(if little { b.iter().rev().fold(0, add) } else { b.iter().fold(0, add) })
    };
    let big = number(2, 2).ok_or(CUT)? == 43;
    // The size of an offset, of the count of a directory's entries, and of an entry.
    let (word, count, entry) = if big { (8, 8, 20) } else { (4, 2, 12) };
    let header = if big { 8..16 } else { 4..8 };
    let mut pages = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut at = number(header.start, word).ok_or(CUT)?;
    while at != 0 && seen.insert(at) && seen.len() <= MOST_PAGES {
        let Ok(start) = usize::try_from(at) else { break };
        // A directory past the end of a damaged file: the pages before it are kept.
        let Some(entries) = number(start, count).and_then(|n| usize::try_from(n).ok()) else { break };
        let tag = |n: usize| start.checked_add(count + n * entry);
        // NewSubfileType (254), its first bit: a smaller copy of another picture of the file.
        let thumbnail = (0..entries.min(1000)).filter_map(tag).any(|e| {
            number(e, 2) == Some(254) && number(e + if big { 12 } else { 8 }, 4).is_some_and(|v| v & 1 == 1)
        });
        if !thumbnail {
            let offset = bytes.get(header.clone()).ok_or(CUT)?.len();
            let all = at.to_be_bytes();
            let mut offset = all[8 - offset..].to_vec();
            if little {
                offset.reverse();
            }
            pages.push(TiffPage { header: header.clone(), offset });
        }
        let Some(next) = entries.checked_mul(entry).and_then(|n| start.checked_add(count + n)) else { break };
        at = number(next, word).unwrap_or(0);
    }
    if pages.is_empty() {
        return Err(CUT);
    }
    Ok(pages)
}

/// A PDF of pictures: object 1 the catalog, 2 the page list, then three for each page (page, content, picture).
#[derive(Default)]
struct Pdf {
    objects: Vec<Vec<u8>>,
}

impl Pdf {
    fn page(&mut self, image: &GrayImage) {
        let (w, h) = (f64::from(image.width()), f64::from(image.height()));
        // At least 72 dots to the inch: a small picture is a small page.
        let scale = (LONG_SIDE / w.max(h)).min(1.0);
        let (pw, ph) = (w * scale, h * scale);
        let first = 3 + self.objects.len();
        self.objects.push(
            format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 {pw:.3} {ph:.3}]/Contents {} 0 R/Resources<</XObject<</P {} 0 R>>>>>>",
                first + 1,
                first + 2
            )
            .into_bytes(),
        );
        let content = format!("{pw:.3} 0 0 {ph:.3} 0 0 cm /P Do");
        self.objects.push(format!("<</Length {}>>\nstream\n{content}\nendstream", content.len()).into_bytes());
        let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        // Writing to memory does not fail.
        let _ = packed.write_all(image.as_raw());
        let packed = packed.finish().unwrap_or_default();
        let mut object = format!(
            "<</Type/XObject/Subtype/Image/Width {}/Height {}/ColorSpace/DeviceGray/BitsPerComponent 8/Filter/FlateDecode/Length {}>>\nstream\n",
            image.width(),
            image.height(),
            packed.len()
        )
        .into_bytes();
        object.extend_from_slice(&packed);
        object.extend_from_slice(b"\nendstream");
        self.objects.push(object);
    }

    fn end(self) -> Vec<u8> {
        let mut kids = String::new();
        for n in (0..self.objects.len()).step_by(3) {
            let _ = write!(kids, "{} 0 R ", n + 3);
        }
        let list = format!("<</Type/Pages/Count {}/Kids[{}]>>", self.objects.len() / 3, kids.trim_end());
        let mut objects = vec![b"<</Type/Catalog/Pages 2 0 R>>".to_vec(), list.into_bytes()];
        objects.extend(self.objects);
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut table = String::from("0000000000 65535 f \n");
        for (n, object) in objects.iter().enumerate() {
            let _ = write!(table, "{:010} 00000 n \n", out.len());
            out.extend_from_slice(format!("{} 0 obj\n", n + 1).as_bytes());
            out.extend_from_slice(object);
            out.extend_from_slice(b"\nendobj\n");
        }
        let start = out.len();
        let size = objects.len() + 1;
        out.extend_from_slice(format!("xref\n0 {size}\n{table}trailer\n<</Size {size}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n").as_bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Black on white, 300 by 200, with a black corner at the top left.
    fn corner() -> GrayImage {
        GrayImage::from_fn(300, 200, |x, y| image::Luma([if x < 30 && y < 20 { 0 } else { 255 }]))
    }

    fn encoded(image: DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    /// Page `n` drawn a dot to the point: its size, and whether its top left and bottom right are dark.
    fn drawn(pdf: &[u8], n: usize) -> ((u32, u32), bool, bool) {
        use craft_pdf::raster;
        let pdf = crate::open(pdf).unwrap();
        let options = raster::Options { scale: [1.0, 1.0], background: [255, 255, 255, 255], ..Default::default() };
        let i = raster::render(&pdf.pages()[n], &raster::RenderCache::new(), &Default::default(), &options).unwrap();
        let dark = |x: u32, y: u32| i.bytes()[((y * i.width + x) * 4) as usize] < 128;
        ((i.width, i.height), dark(8, 5), dark(i.width - 8, i.height - 5))
    }

    #[test]
    fn every_kind_becomes_a_page() {
        let grey = DynamicImage::from(corner());
        for (format, image) in [
            (ImageFormat::Png, grey.clone()),
            (ImageFormat::Jpeg, grey.clone()),
            (ImageFormat::Bmp, DynamicImage::from(grey.to_rgb8())),
            (ImageFormat::Gif, DynamicImage::from(grey.to_rgba8())),
            (ImageFormat::Tiff, DynamicImage::from(grey.to_rgb8())),
        ] {
            let pdf = to_pdf(&encoded(image, format)).unwrap();
            assert_eq!(drawn(&pdf, 0), ((300, 200), true, false), "{format:?}");
            assert_eq!(crate::open(&pdf).unwrap().pages().len(), 1, "{format:?}");
        }
        // Past 72 dots to the inch, the longer side is 11 inches.
        let large = to_pdf(&encoded(DynamicImage::new_luma8(2550, 3300), ImageFormat::Png)).unwrap();
        assert_eq!(drawn(&large, 0).0, (612, 792));
    }

    #[test]
    fn transparent_parts_are_white() {
        let clear = image::RgbaImage::from_fn(100, 50, |x, _| image::Rgba([0, 0, 0, if x < 50 { 255 } else { 0 }]));
        assert_eq!(drawn(&to_pdf(&encoded(clear.into(), ImageFormat::Png)).unwrap(), 0), ((100, 50), true, false));
    }

    /// A photo taken with the camera upside down: its orientation (3) in an EXIF block after the JPEG's first marker.
    #[test]
    fn a_photo_is_turned_as_its_camera_says() {
        let jpeg = encoded(corner().into(), ImageFormat::Jpeg);
        let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x03\0\0\0\0\0\0".to_vec();
        let mut turned = jpeg[..2].to_vec();
        turned.extend_from_slice(&[0xFF, 0xE1, 0, exif.len() as u8 + 2]);
        turned.append(&mut exif);
        turned.extend_from_slice(&jpeg[2..]);
        assert_eq!(drawn(&to_pdf(&turned).unwrap(), 0), ((300, 200), false, true));
    }

    /// Each picture of a TIFF is a page, but not a thumbnail; a directory that names itself ends the list.
    #[test]
    fn a_tiff_has_a_page_for_each_picture() {
        use tiff::encoder::{colortype::Gray8, TiffEncoder};
        use tiff::tags::Tag;
        fn write<K: tiff::encoder::TiffKind>(mut e: TiffEncoder<Cursor<&mut Vec<u8>>, K>) {
            for (w, thumbnail) in [(200u32, 0u32), (20, 1), (100, 0)] {
                let mut i = e.new_image::<Gray8>(w, 50).unwrap();
                i.encoder().write_tag(Tag::NewSubfileType, thumbnail).unwrap();
                i.write_data(&vec![0; w as usize * 50]).unwrap();
            }
        }
        let (mut small, mut big) = (Vec::new(), Vec::new());
        write(TiffEncoder::new(Cursor::new(&mut small)).unwrap());
        write(TiffEncoder::new_big(Cursor::new(&mut big)).unwrap());
        for bytes in [small, big] {
            let pdf = to_pdf(&bytes).unwrap();
            assert_eq!(crate::open(&pdf).unwrap().pages().len(), 2);
            assert_eq!((drawn(&pdf, 0).0, drawn(&pdf, 1).0), ((200, 50), (100, 50)));
        }
        assert_eq!(tiff_pages(b"II\x2a\0\x08\0\0\0\0\0\x08\0\0\0").unwrap().len(), 1);
    }

    #[test]
    fn a_damaged_picture_is_refused() {
        let png = encoded(corner().into(), ImageFormat::Png);
        for bad in [&png[..40], b"II\x2a\0", b"GIF89a", b"BM", b"hello", b""] {
            assert!(to_pdf(bad).unwrap_err().starts_with("This picture could not be read: "));
        }
    }

    #[test]
    fn an_image_in_greys() {
        let mut png = Vec::new();
        let image = image::RgbaImage::from_fn(3, 2, |x, _| image::Rgba([0, 0, 0, if x == 0 { 255 } else { 0 }]));
        image.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
        assert_eq!(greys(&png), Ok((vec![0, 255, 255, 0, 255, 255], 3, 2)));
        assert!(greys(b"\x89PNG\r\n\x1a\ncut").is_err() && greys(b"II*\0").is_err());
    }

    #[cfg(feature = "svg")]
    #[test]
    fn an_svg_is_drawn_without_its_words_or_other_files() {
        let dir = std::env::temp_dir().join(format!("bc-svg-{}.png", std::process::id()));
        image::GrayImage::new(8, 8).save(&dir).unwrap();
        let svg = |inner: &str| format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 40 20\">{inner}</svg>");
        let (grey, w, h) = greys(svg("<rect width=\"10\" height=\"20\"/>").as_bytes()).unwrap();
        assert_eq!((w, h, grey[0], grey[w - 1], grey[w / 4 - 10], grey[w / 4 + 10]), (2000, 1000, 0, 255, 0, 255));
        for inner in ["<text y=\"15\">word</text>".to_string(), format!("<image href=\"{0}\" width=\"40\" height=\"20\"/>", dir.display()), format!("<image href=\"file://{0}\" width=\"40\" height=\"20\"/>", dir.display())] {
            assert!(greys(svg(&inner).as_bytes()).unwrap().0.iter().all(|&v| v == 255), "{inner}");
        }
        std::fs::remove_file(&dir).unwrap();
        assert!(greys(b"<svg").is_err());
    }
}
