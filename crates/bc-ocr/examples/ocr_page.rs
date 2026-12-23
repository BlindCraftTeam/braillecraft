//! Prints the words text recognition reads on one page of a PDF, a line of output to each recognised line:
//! cargo run --release -p bc-ocr --example ocr_page -- <file.pdf> <page, 1-based> [models folder]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).expect("read the PDF");
    let page: usize = a[2].parse().expect("a page number");
    let models = a.get(3).map_or("target/ocr-models", String::as_str);
    let ocr = bc_ocr::load_dir(std::path::Path::new(models)).expect("load the models");
    let pdf = bc_ocr::open(&bytes).expect("open the PDF");
    let start = std::time::Instant::now();
    let words = bc_ocr::read_page(&pdf, page - 1, &ocr).expect("read the page");
    eprintln!("{} words, {:.2} s", words.len(), start.elapsed().as_secs_f32());
    let mut line: Option<f64> = None;
    let mut out = String::new();
    for w in words {
        if line.is_some_and(|y| y != w.rect[1]) {
            out.push('\n');
        } else if line.is_some() {
            out.push(' ');
        }
        line = Some(w.rect[1]);
        out.push_str(&w.text);
    }
    println!("{out}");
}
