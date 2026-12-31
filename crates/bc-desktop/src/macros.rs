//! The Macro menu (spec B18-B19): CPython 3.12, the runtime bundled with the program, embedded in it and started
//! once before the menu bar is built; the macro scripts in the Macros folders run then and register their macros
//! with the program's own module (`import braillecraft`), and each registered macro is an item of the Macro menu,
//! ids 3001 on in the order registered. Python runs on the window's thread only, so a macro is handed the program's
//! documents as they are. When the runtime is missing or does not start, nothing is registered and the menu bar has
//! no Macro menu; Global, Python Options still keeps its settings.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use pyo3::exceptions::{PySystemError, PyTypeError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyFunction, PyInt, PyList, PyString};

use crate::app::{self, DocKind, Style};
use crate::python_options::PythonSettings;

/// The first macro's command id less one; the dispatcher runs ids FIRST_ID + 1 to LAST_ID.
pub const FIRST_ID: i32 = 3000;
pub const LAST_ID: i32 = 3099;

/// Log levels as the program shows them (wx_log maps Python's to these).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Error,
    Warning,
    Message,
    Debug,
}

thread_local! {
    static STARTED: Cell<bool> = const { Cell::new(false) };
    /// The registered macros in order: the name as given and the function.
    static MACROS: RefCell<Vec<(String, Py<PyAny>)>> = const { RefCell::new(Vec::new()) };
    /// What was logged since the log was last shown.
    static LOG: RefCell<Vec<(Level, String)>> = const { RefCell::new(Vec::new()) };
}

/// The names of the registered macros, in order (the Macro menu's items).
pub fn names() -> Vec<String> {
    MACROS.with(|m| m.borrow().iter().map(|(n, _)| n.clone()).collect())
}

/// Whether the runtime started.
pub fn started() -> bool {
    STARTED.with(|s| s.get())
}

fn log(level: Level, text: String) {
    LOG.with(|l| l.borrow_mut().push((level, text)));
}

/// The bundled runtime's folder: python/ where the installers put it beside the program's data (main.rs
/// resource_dir), else the one the program was built with (runs from the build tree).
fn runtime_home() -> Option<PathBuf> {
    let marker = if cfg!(windows) { "Lib/os.py" } else { "lib/python3.12/os.py" };
    bc_core::paths::resource_dir("python", "python", marker)
        .or_else(|| Some(PathBuf::from(env!("BC_PYTHON_BUILD_HOME"))).filter(|h| h.join(marker).is_file()))
}

/// The runtime's own library folders, put on the module path when Include Built-In Library is on.
fn builtin_paths(home: &Path) -> Vec<PathBuf> {
    if cfg!(windows) {
        vec![home.join("Lib"), home.join("DLLs"), home.join("Lib").join("site-packages")]
    } else {
        let lib = home.join("lib").join("python3.12");
        vec![lib.clone(), lib.join("lib-dynload"), lib.join("site-packages")]
    }
}

/// The Custom Library Path setting split at ';', where "\;" is a ';' in a folder name (B18.1.4a); empty parts are
/// left out (INFERENCE: wxSplit keeps them, and an empty entry is the current folder to Python).
fn split_library(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&';') => {
                parts.last_mut().unwrap().push(';');
                chars.next();
            }
            ';' => parts.push(String::new()),
            _ => parts.last_mut().unwrap().push(c),
        }
    }
    parts.retain(|p| !p.is_empty());
    parts
}

/// The macro folders, in the order they are read (B18.4.1): Macros in the user's settings folder, then Macros
/// beside the program (INFERENCE: the program's folder stands for both the shared settings folder and the
/// configuration folder, as it does for shared templates).
fn macro_folders() -> Vec<PathBuf> {
    let program = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("Macros")));
    bc_core::paths::settings_dir().map(|d| d.join("Macros")).into_iter().chain(program).collect()
}

/// Starts the runtime and reads the macro folders, once per run, before the menu bar is built (B18.1). False when
/// the runtime is missing or did not start.
pub fn start() -> bool {
    let Some(home) = runtime_home() else { return false };
    start_with(&home, &PythonSettings::load(), &macro_folders())
}

fn wide(s: &str) -> Option<std::ffi::CString> {
    std::ffi::CString::new(s).ok()
}

/// Starts CPython isolated (no PYTHON* variable, no user site folder, no folder of the host's Python) with `home` as
/// its home and the module path the settings give, with the module `braillecraft` built in; then the logging set
/// up from the settings and every folder's scripts.
pub fn start_with(home: &Path, settings: &PythonSettings, folders: &[PathBuf]) -> bool {
    if started() {
        return true;
    }
    let mut paths: Vec<String> = split_library(&settings.library);
    if settings.include_builtin {
        paths.extend(builtin_paths(home).iter().map(|p| p.display().to_string()));
    }
    pyo3::append_to_inittab!(braillecraft);
    use pyo3::ffi;
    let ok = unsafe {
        let mut pre = std::mem::MaybeUninit::<ffi::PyPreConfig>::uninit();
        ffi::PyPreConfig_InitIsolatedConfig(pre.as_mut_ptr());
        // Text and file names are UTF-8 whatever the system's locale (INFERENCE: spec B18.1.3c names a Windows
        // file name encoding setting here).
        (*pre.as_mut_ptr()).utf8_mode = 1;
        if ffi::PyStatus_Exception(ffi::Py_PreInitialize(pre.as_ptr())) != 0 {
            return false;
        }
        let mut config = std::mem::MaybeUninit::<ffi::PyConfig>::uninit();
        let c = config.as_mut_ptr();
        ffi::PyConfig_InitIsolatedConfig(c);
        let mut ok = match wide(&home.display().to_string()) {
            Some(h) => ffi::PyStatus_Exception(ffi::PyConfig_SetBytesString(c, &mut (*c).home, h.as_ptr())) == 0,
            None => false,
        };
        for p in &paths {
            let Some(p) = wide(p) else { continue };
            let w = ffi::Py_DecodeLocale(p.as_ptr(), std::ptr::null_mut());
            if w.is_null() {
                ok = false;
                break;
            }
            ok &= ffi::PyStatus_Exception(ffi::PyWideStringList_Append(&mut (*c).module_search_paths, w)) == 0;
            ffi::PyMem_RawFree(w.cast());
        }
        // Set even when the list is empty: Python then looks nowhere else (B18.1.3e).
        (*c).module_search_paths_set = 1;
        if ok {
            ok = ffi::PyStatus_Exception(ffi::Py_InitializeFromConfig(c)) == 0;
        }
        ffi::PyConfig_Clear(c);
        ok
    };
    if !ok {
        return false;
    }
    STARTED.with(|s| s.set(true));
    Python::attach(|py| {
        if !settings.log_file.is_empty() {
            if let Err(e) = start_logging(py, settings) {
                e.print(py);
            }
        }
        for folder in folders {
            if folder.is_dir() {
                run_folder(py, folder);
            }
        }
    });
    true
}

/// Python's logging to the Logging Destination file at the Logging Level (B18.1.5), as the program's own start-up
/// lines.
fn start_logging(py: Python<'_>, settings: &PythonSettings) -> PyResult<()> {
    let level = match settings.log_level {
        0 => "CRITICAL",
        1 => "ERROR",
        2 => "WARNING",
        4 => "DEBUG",
        _ => "INFO",
    };
    let logging = py.import("logging")?;
    let kw = PyDict::new(py);
    kw.set_item("filename", &settings.log_file)?;
    kw.set_item("level", logging.getattr(level)?)?;
    logging.call_method("basicConfig", (), Some(&kw))?;
    Ok(())
}

/// A folder's __init__.py, then each subfolder the same way, parent first, depth first (B18.4.2); false after a
/// script failed, which ends this folder's tree. Hidden folders are skipped; subfolders in name order (INFERENCE:
/// the order Windows lists them).
fn run_folder(py: Python<'_>, folder: &Path) -> bool {
    let init = folder.join("__init__.py");
    if init.is_file() && !run_file(py, &init) {
        return false;
    }
    let mut subs: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|r| r.flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).collect())
        .unwrap_or_default();
    subs.sort();
    subs.iter().all(|s| run_folder(py, s))
}

/// Runs a script as the main module of the one interpreter, with __file__ set while it runs (B18.4.3). A failure
/// is printed to the standard error as Python does for a script, and is not shown in the window (B18.4.6).
fn run_file(py: Python<'_>, path: &Path) -> bool {
    let run = || -> PyResult<()> {
        let source = std::fs::read(path).map_err(|e| PyErr::new::<pyo3::exceptions::PyOSError, _>(e.to_string()))?;
        let main = py.import("__main__")?.dict();
        let builtins = py.import("builtins")?;
        let file = path.display().to_string();
        let code = builtins.getattr("compile")?.call1((pyo3::types::PyBytes::new(py, &source), &file, "exec"))?;
        main.set_item("__file__", &file)?;
        let result = builtins.getattr("exec")?.call1((code, &main));
        let _ = main.del_item("__file__");
        result.map(|_| ())
    };
    match run() {
        Ok(()) => true,
        Err(e) => {
            e.print(py);
            false
        }
    }
}

/// Custom Python Script (Global, PDF Importer; spec 29 sections 1 and 3): the script reads the PDF in place of the
/// program's own reader. It runs with the names the original's header gives it: nameIn and nameOut (the PDF, and the
/// file it writes the text with codes to, in UTF-8), DXBTS, DXBTE and line_break, elem_map, allow_pdf_a,
/// user_la_params (pdfminer's LAParams where the script's library has pdfminer, else an object with the same fields),
/// header_height and footer_height in points.
pub fn pdf_script(script: &Path, pdf: &[u8], opts: &bc_core::pdf_import::PdfOptions, styles: &[String]) -> Result<String, String> {
    if !started() {
        return Err(bc_core::mark!("The Custom Python Script of Global, PDF Importer cannot run: BrailleCraft's Python did not start.").into());
    }
    // A folder of its own that was not there before.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let folder = std::env::temp_dir().join(format!("braillecraft-pdf-{}-{now}", std::process::id()));
    let (input, output) = (folder.join("in.pdf"), folder.join("out.txt"));
    let run = || -> Result<String, String> {
        std::fs::create_dir(&folder).and_then(|_| std::fs::write(&input, pdf)).map_err(|e| format!("{}: {e}", folder.display()))?;
        let source = std::fs::read(script).map_err(|e| format!("{}: {e}", script.display()))?;
        Python::attach(|py| {
            script_run(py, script, &source, (&input, &output), opts, styles).map_err(|e| {
                let place = e.traceback(py).and_then(|t| t.format().ok()).unwrap_or_default();
                format!("{}\n{place}{e}", script.display())
            })
        })?;
        let text = std::fs::read(&output).map_err(|_| bc_core::tr!("{} wrote no text to nameOut.", script.display()))?;
        Ok(String::from_utf8_lossy(&text).into_owned())
    };
    let got = run();
    let _ = std::fs::remove_dir_all(&folder);
    got
}

fn script_run(py: Python<'_>, script: &Path, source: &[u8], (input, output): (&Path, &Path), opts: &bc_core::pdf_import::PdfOptions, styles: &[String]) -> PyResult<()> {
    use bc_core::doctext::{CLOSE, OPEN};
    let names = PyDict::new(py);
    let builtins = py.import("builtins")?;
    names.set_item("__builtins__", &builtins)?;
    names.set_item("__name__", "__main__")?;
    let file = script.display().to_string();
    names.set_item("__file__", &file)?;
    for module in ["os", "sys", "logging"] {
        names.set_item(module, py.import(module)?)?;
    }
    names.set_item("nameIn", input.display().to_string())?;
    names.set_item("nameOut", output.display().to_string())?;
    names.set_item("DXBTS", OPEN.to_string())?;
    names.set_item("DXBTE", CLOSE.to_string())?;
    names.set_item("line_break", format!("{OPEN}l{CLOSE}"))?;
    let map = PyDict::new(py);
    for (tag, codes) in bc_core::pdf_import::element_map(styles) {
        map.set_item(tag, codes)?;
    }
    names.set_item("elem_map", map)?;
    names.set_item("allow_pdf_a", opts.allow_tagged)?;
    names.set_item("header_height", opts.header_height)?;
    names.set_item("footer_height", opts.footer_height)?;
    let la = PyDict::new(py);
    la.set_item("line_overlap", opts.la.line_overlap)?;
    la.set_item("char_margin", opts.la.char_margin)?;
    la.set_item("line_margin", opts.la.line_margin)?;
    la.set_item("word_margin", opts.la.word_margin)?;
    la.set_item("boxes_flow", opts.la.boxes_flow)?;
    la.set_item("detect_vertical", opts.la.detect_vertical)?;
    la.set_item("all_texts", opts.la.all_texts)?;
    let class = match py.import("pdfminer.layout") {
        Ok(m) => m.getattr("LAParams")?,
        Err(_) => py.import("types")?.getattr("SimpleNamespace")?,
    };
    names.set_item("user_la_params", class.call((), Some(&la))?)?;
    let code = builtins.getattr("compile")?.call1((pyo3::types::PyBytes::new(py, source), &file, "exec"))?;
    match builtins.getattr("exec")?.call1((code, &names)) {
        // A script that ends itself with sys.exit() has done its work.
        Err(e) if e.is_instance_of::<pyo3::exceptions::PySystemExit>(py) && e.value(py).getattr("code").is_ok_and(|c| c.is_none() || c.extract::<i32>().is_ok_and(|n| n == 0)) => Ok(()),
        r => r.map(|_| ()),
    }
}

/// Macro, the item with command id `id`: its function called with no arguments (B19.3.4). An exception it raises
/// is logged as errors (its repr, then each frame from where it was raised outwards), and the log is shown.
pub fn run(id: i32) {
    let Some(func) = MACROS.with(|m| m.borrow().get((id - FIRST_ID - 1) as usize).map(|(_, f)| Python::attach(|py| f.clone_ref(py)))) else {
        return;
    };
    Python::attach(|py| {
        if let Err(e) = func.call0(py) {
            log(Level::Error, e.value(py).repr().map(|r| r.to_string()).unwrap_or_default());
            let mut frame = e.traceback(py).and_then(|t| t.getattr("tb_frame").ok());
            while let Some(f) = frame.filter(|f| !f.is_none()) {
                log(Level::Error, format!("{}\n", f.repr().map(|r| r.to_string()).unwrap_or_default()));
                frame = f.getattr("f_back").ok();
            }
        }
    });
    show_log();
}

/// Shows what was logged since the last time, in one box (B19.4.3): with the warning icon when an error or a
/// warning is among it. Debug messages go to the standard error only.
pub fn show_log() {
    let all = LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
    let shown: Vec<&(Level, String)> = all.iter().filter(|(l, t)| if *l == Level::Debug { eprintln!("{t}"); false } else { true }).collect();
    if shown.is_empty() {
        return;
    }
    let text = shown.iter().map(|(_, t)| t.trim_end()).collect::<Vec<_>>().join("\n");
    if shown.iter().any(|(l, _)| *l <= Level::Warning) {
        crate::commands::error_box(&text);
    } else {
        crate::commands::message(&text);
    }
}

// ------------------------------------------------------------------ the braillecraft module (B19.1)

/// Progress of an import done by Python; BrailleCraft's imports are its own, so there is none to show.
#[pyfunction]
#[pyo3(signature = (n, /))]
fn set_progress(n: &Bound<'_, PyInt>) {
    let _ = n;
}

#[pyfunction]
#[pyo3(signature = (n, /))]
fn set_progress_total(n: &Bound<'_, PyInt>) {
    let _ = n;
}

/// Python's logging levels to the program's: 10 Debug, 20 Info, 30 Warning, 40 Error and 50 Critical; False (and
/// nothing logged) for any other.
fn level_of(level: i32) -> Option<Level> {
    match level {
        10 => Some(Level::Debug),
        20 => Some(Level::Message),
        30 => Some(Level::Warning),
        40 | 50 => Some(Level::Error),
        _ => None,
    }
}

#[pyfunction]
#[pyo3(signature = (level, message, /))]
fn wx_log(level: i32, message: String) -> bool {
    level_of(level).map(|l| log(l, message)).is_some()
}

/// The document in the topmost window, or None.
#[pyfunction]
fn get_topmost_doc() -> Option<Document> {
    let (key, kind) = app::try_with_value(|a| a.active.map(|i| (a.docs[i].key, a.docs[i].kind))).flatten()?;
    Some(Document { first: String::new(), last: String::new(), is_braille: (kind == DocKind::Braille) as i32, is_print: (kind == DocKind::Print) as i32, key: Some(key) })
}

/// Adds a macro: None when a macro of that name (case ignored) is registered already, else its command id
/// (INFERENCE: a float, as spec B19.1 has it built with "d", where the value read is not the id).
#[pyfunction]
#[pyo3(signature = (name, func, /))]
fn register_macro(name: String, func: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    if !func.is_instance_of::<PyFunction>() {
        return Err(PyTypeError::new_err(format!("register_macro() argument 2 must be function, not {}", func.get_type().name()?)));
    }
    Ok(MACROS.with(|m| {
        let mut m = m.borrow_mut();
        if m.iter().any(|(n, _)| n.to_lowercase() == name.to_lowercase()) {
            return None;
        }
        m.push((name, func.clone().unbind()));
        Some((FIRST_ID as usize + m.len()) as f64)
    }))
}

#[pymodule]
fn braillecraft(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(set_progress, m)?)?;
    m.add_function(wrap_pyfunction!(set_progress_total, m)?)?;
    m.add_function(wrap_pyfunction!(wx_log, m)?)?;
    m.add_function(wrap_pyfunction!(get_topmost_doc, m)?)?;
    m.add_function(wrap_pyfunction!(register_macro, m)?)?;
    m.add_class::<Document>()?;
    Ok(())
}

// ------------------------------------------------------------------ braillecraft.Document (B19.2)

/// A document window's document, as a macro sees it. It holds the document's key, not the document: a document
/// closed since is no document, and reading or setting it then fails.
#[pyclass(module = "braillecraft", subclass)]
struct Document {
    first: String,
    last: String,
    /// "set only for braille documents" / "set only for print documents": 1 or 0, read only.
    #[pyo3(get)]
    is_braille: i32,
    #[pyo3(get)]
    is_print: i32,
    key: Option<u64>,
}

/// These fail without an exception set in spec B19.2, which Python reports as a SystemError.
fn no_document() -> PyErr {
    PySystemError::new_err("error return without exception set")
}

/// Runs `f` with the program's state and the index of the document `key`, when both are there.
fn with_doc<R>(key: Option<u64>, f: impl FnOnce(&mut app::App, usize) -> R) -> PyResult<R> {
    let key = key.ok_or_else(no_document)?;
    app::try_with_value(|a| a.index_of(key).map(|i| f(a, i))).flatten().ok_or_else(no_document)
}

/// A document's running text (codes marked 0x1C ... 0x1F) as `content` gives it: in a braille document each
/// character 0x21 to 0x7D outside a code is its braille cell (U+2800 on); a space stays a space (B19.2).
fn content_out(running: &str, braille: bool) -> String {
    let mut in_code = false;
    running
        .chars()
        .map(|c| {
            match c {
                '\u{1c}' => in_code = true,
                '\u{1f}' => in_code = false,
                _ => {}
            }
            if braille && !in_code && ('\u{21}'..='\u{7d}').contains(&c) {
                char::from_u32(0x2800 + bc_core::picture::cell_dots(c as u8) as u32).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

/// The text given to `content`, as running text: in a braille document each braille cell U+2800 to U+28FF, inside
/// codes too, is its braille ASCII character (dots 7 and 8 left out).
fn content_in(text: &str, braille: bool) -> String {
    text.chars()
        .map(|c| match c as u32 {
            0x2800..=0x28ff if braille => bc_core::emboss::NA_CELLS[(c as u32 - 0x2800) as usize & 0x3f] as char,
            _ => c,
        })
        .collect()
}

#[pymethods]
impl Document {
    /// A Document of no window (the module's template constructor): braille when is_braille is true, else print.
    #[new]
    #[pyo3(signature = (first = String::new(), last = String::new(), is_braille = None, is_print = None))]
    fn new(first: String, last: String, is_braille: Option<&Bound<'_, PyAny>>, is_print: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
        let b = is_braille.map(|v| v.is_truthy()).transpose()?.unwrap_or(false);
        // Both given: braille; neither: print (B19.2), so is_print is always the other of is_braille.
        is_print.map(|v| v.is_truthy()).transpose()?;
        Ok(Document { first, last, is_braille: b as i32, is_print: !b as i32, key: None })
    }

    /// "Return the name, combining the first and last name": a fixed text (spec B19.2).
    fn name(&self) -> &'static str {
        let _ = (&self.first, &self.last);
        "Hello, world"
    }

    /// The document window's title.
    #[getter]
    fn title(&self) -> PyResult<String> {
        with_doc(self.key, |a, i| a.docs[i].full_name())
    }

    /// Every assignment fails (B19.2).
    #[setter]
    fn set_title(&self, _value: &Bound<'_, PyAny>) -> PyResult<()> {
        Err(no_document())
    }

    /// The whole text, codes marked U+001C ... U+001F.
    #[getter]
    fn content(&self) -> PyResult<String> {
        with_doc(self.key, |a, i| {
            let d = &a.docs[i];
            content_out(&d.shown().to_running(), d.kind == DocKind::Braille)
        })
    }

    /// Replaces the whole text; all a macro changes is one Edit, Undo step.
    #[setter]
    fn set_content(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let text = value.cast::<PyString>().map_err(|_| no_document())?.to_str()?.to_string();
        with_doc(self.key, |a, i| {
            let running = content_in(&text, a.docs[i].kind == DocKind::Braille);
            a.edit(i, 0, usize::MAX, &bc_core::doctext::Shown::from_running(&running));
        })
    }

    /// "an dictionary of styles": a new dict of name: [beginning codes, ending codes] each time.
    #[getter]
    fn styles<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let styles = with_doc(self.key, |a, i| a.docs[i].styles.clone())?;
        let dict = PyDict::new(py);
        for s in styles {
            dict.set_item(s.name, PyList::new(py, [s.begin, s.end])?)?;
        }
        Ok(dict)
    }

    /// Replaces every style of the document by the dict's (B19.2): items whose key is not a str or whose value is
    /// not a list are left out; not undoable and the document is not marked changed (spec B19.2).
    #[setter]
    fn set_styles(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let mut new = Vec::new();
        if let Ok(dict) = value.cast::<PyDict>() {
            for (k, v) in dict.iter() {
                let (Ok(name), Ok(list)) = (k.cast::<PyString>(), v.cast::<PyList>()) else { continue };
                let part = |n: usize| -> PyResult<String> { Ok(list.get_item(n).map_err(|_| no_document())?.cast::<PyString>().map_err(|_| no_document())?.to_str()?.to_string()) };
                let name = name.to_str()?.to_string();
                new.push(Style { nested: !name.ends_with('.'), name, begin: part(0)?, end: part(1)? });
            }
        }
        with_doc(self.key, |a, i| {
            a.docs[i].styles = new;
            a.show_area(i, None);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_setting_split() {
        assert_eq!(split_library(r"C:\a;D:\b\;c;;"), vec![r"C:\a".to_string(), r"D:\b;c".to_string()]);
        assert!(split_library("").is_empty());
    }

    #[test]
    fn braille_content_both_ways() {
        // "A" is dot 1, "," dot 6; inside a code nothing changes on the way out.
        assert_eq!(content_out("A,\u{1c}p\u{1f} ~", true), "\u{2801}\u{2820}\u{1c}p\u{1f} ~");
        assert_eq!(content_in("\u{2801}\u{2820}\u{28c1}", true), "A,A");
        assert_eq!(content_out("A", false), "A");
    }

    /// The plan's test: the bundled interpreter starts isolated with its own home, imports braillecraft and
    /// registers a macro from a macro folder's script.
    #[test]
    fn embedded_interpreter_starts_isolated_and_registers_a_macro() {
        let home = runtime_home().expect("the bundled Python runtime");
        let folder = std::env::temp_dir().join(format!("bc-macros-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        std::fs::write(folder.join("__init__.py"), "import braillecraft\ndef first(): pass\nr = braillecraft.register_macro('First', first)\n").unwrap();
        std::fs::write(folder.join("sub").join("__init__.py"), "import braillecraft\nassert braillecraft.register_macro('FIRST', lambda: 0) is None\nbraillecraft.register_macro('Second', lambda: 0)\n").unwrap();
        assert!(start_with(&home, &PythonSettings::default(), std::slice::from_ref(&folder)));
        std::fs::remove_dir_all(&folder).ok();
        assert_eq!(names(), vec!["First".to_string(), "Second".to_string()]);
        Python::attach(|py| {
            let sys = py.import("sys").unwrap();
            assert_eq!(sys.getattr("flags").unwrap().getattr("isolated").unwrap().extract::<i32>().unwrap(), 1);
            let prefix: String = sys.getattr("base_prefix").unwrap().extract().unwrap();
            assert_eq!(PathBuf::from(prefix).canonicalize().unwrap(), home.canonicalize().unwrap());
            let main = py.import("__main__").unwrap();
            assert_eq!(main.getattr("r").unwrap().extract::<f64>().unwrap(), 3001.0);
            let bc = py.import("braillecraft").unwrap();
            assert!(bc.getattr("wx_log").unwrap().call1((20, "hello")).unwrap().extract::<bool>().unwrap());
            assert!(!bc.getattr("wx_log").unwrap().call1((25, "x")).unwrap().extract::<bool>().unwrap());
            assert!(bc.getattr("register_macro").unwrap().call1(("x", 1)).is_err());
            let d = bc.getattr("Document").unwrap().call0().unwrap();
            assert_eq!(d.getattr("is_print").unwrap().extract::<i32>().unwrap(), 1);
            assert!(d.getattr("title").is_err());
        });
        // The Custom Python Script of Global, PDF Importer (here, as the interpreter runs on this thread only).
        let script = std::env::temp_dir().join(format!("bc-pdf-script-{}.py", std::process::id()));
        let opts = bc_core::pdf_import::PdfOptions { header_height: 36.0, ..Default::default() };
        std::fs::write(&script, "data = open(nameIn, 'rb').read()\ndef text():\n    return elem_map['P'][0] + str(len(data)) + ' ' + str(header_height) + ' ' + str(user_la_params.char_margin) + line_break\nwith open(nameOut, 'w', encoding='utf-8') as f:\n    f.write(text())\n").unwrap();
        assert_eq!(pdf_script(&script, b"12345", &opts, &[]), Ok("\u{1c}es~para.\u{1f}5 36.0 2.0\u{1c}l\u{1f}".to_string()));
        std::fs::write(&script, "import sys\nsys.exit(0)\n").unwrap();
        assert!(pdf_script(&script, b"", &opts, &[]).unwrap_err().contains("wrote no text"));
        std::fs::write(&script, "x = 1\nboom()\n").unwrap();
        let e = pdf_script(&script, b"", &opts, &[]).unwrap_err();
        assert!(e.contains("line 2") && e.contains("NameError"), "{e}");
        std::fs::remove_file(&script).unwrap();
        LOG.with(|l| assert_eq!(l.borrow().as_slice(), &[(Level::Message, "hello".to_string())]));
    }
}
