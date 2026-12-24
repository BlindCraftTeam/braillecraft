//! A PDF's pages as PNG pictures (Save As PNG, plan line D24): the pages Save As PDF makes of a document
//! (bc_core::pdf_export), drawn by craft-pdf's rasterizer at 300 dots to the inch, black on white, in grey where a page
//! has no colour.

use std::io::Write as _;

use craft_pdf::raster;
use craft_pdf::syntax::Pdf;

/// Page `index` (0-based) as a PNG file that says its size on paper.
pub fn png(pdf: &Pdf, index: usize) -> Result<Vec<u8>, String> {
    let page = pdf.pages().get(index).ok_or("the page is missing")?;
    let (w, h) = page.render_dimensions();
    let scale = (crate::DPI / 72.0).min(f64::from(raster::MAX_SIDE) / f64::from(w.max(h)).max(1.0));
    // The rasterizer drops a part of a dot at the edge: a hair more keeps 11 inches at 3300 dots.
    let options = raster::Options { scale: [(scale * 1.000_001) as f32; 2], background: [255, 255, 255, 255], ..Default::default() };
    let image = raster::render(page, &raster::RenderCache::new(), &Default::default(), &options).map_err(|e| e.to_string())?;
    encoded(image.bytes(), image.width, image.height, scale * 72.0).map_err(|e| e.to_string())
}

/// Every page as a PNG file, drawn on the computer's cores at the same time.
pub fn pngs(bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let of = crate::open(bytes)?.pages().len();
    let next = std::sync::atomic::AtomicUsize::new(0);
    // A drawn page takes some 35 MB while it is written.
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8).min(of.max(1));
    let work = || -> Result<Vec<(usize, Vec<u8>)>, String> {
        let pdf = crate::open(bytes)?;
        let mut out = Vec::new();
        loop {
            let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n >= of {
                return Ok(out);
            }
            out.push((n, png(&pdf, n)?));
        }
    };
    let done: Vec<_> = std::thread::scope(|s| {
        let running: Vec<_> = (0..workers).map(|_| s.spawn(work)).collect();
        running.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("a page could not be drawn".into()))).collect()
    });
    let mut pages = Vec::with_capacity(of);
    for part in done {
        pages.extend(part?);
    }
    pages.sort_by_key(|p| p.0);
    Ok(pages.into_iter().map(|p| p.1).collect())
}

/// The PNG file of red, green, blue and alpha pixels on a page of `dpi` dots to the inch.
fn encoded(rgba: &[u8], width: u32, height: u32, dpi: f64) -> std::io::Result<Vec<u8>> {
    let grey = rgba.chunks_exact(4).all(|p| p[0] == p[1] && p[1] == p[2]);
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let mut row = Vec::with_capacity(width as usize * 3 + 1);
    for line in rgba.chunks_exact(width as usize * 4) {
        row.clear();
        row.push(0);
        for p in line.chunks_exact(4) {
            row.extend_from_slice(if grey { &p[..1] } else { &p[..3] });
        }
        packed.write_all(&row)?;
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |name: &[u8; 4], data: &[u8]| {
        let mut crc = flate2::Crc::new();
        crc.update(name);
        crc.update(data);
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc.sum().to_be_bytes());
    };
    let mut head = [width.to_be_bytes(), height.to_be_bytes()].concat();
    head.extend_from_slice(&[8, if grey { 0 } else { 2 }, 0, 0, 0]);
    chunk(b"IHDR", &head);
    let per_metre = ((dpi / 0.0254).round() as u32).to_be_bytes();
    chunk(b"pHYs", &[&per_metre[..], &per_metre[..], &[1]].concat());
    chunk(b"IDAT", &packed.finish()?);
    chunk(b"IEND", &[]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page drawn, written and read back by the image library: its size at 300 dots to the inch and its ink.
    #[test]
    fn a_page_as_a_picture() {
        let image = image::GrayImage::from_fn(300, 200, |x, y| image::Luma([if x < 100 && y < 50 { 0 } else { 255 }]));
        let mut file = std::io::Cursor::new(Vec::new());
        image::DynamicImage::from(image).write_to(&mut file, image::ImageFormat::Png).unwrap();
        let pdf = crate::picture::to_pdf(&file.into_inner()).unwrap();
        let pages = pngs(&pdf).unwrap();
        assert_eq!(pages.len(), 1);
        let read = image::load_from_memory(&pages[0]).unwrap();
        assert_eq!((read.width(), read.height(), read.color()), (1250, 833, image::ColorType::L8));
        let read = read.to_luma8();
        assert!(read.get_pixel(20, 20)[0] < 10 && read.get_pixel(1200, 800)[0] > 245);
        assert!(pages[0].windows(4).any(|w| w == b"pHYs"));
        let coloured = encoded(&[255, 0, 0, 255, 0, 0, 255, 255], 2, 1, 300.0).unwrap();
        assert_eq!(image::load_from_memory(&coloured).unwrap().to_rgb8().into_raw(), [255, 0, 0, 0, 0, 255]);
    }
}
