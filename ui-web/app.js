// BrailleCraft web build: the desktop program's menus and dialogs (ui-web/tables.js, generated from the desktop's own
// tables), a document editor with the translated line and status line, and the core (bc-web, WebAssembly) for
// documents, translation, embosser setups and embossing.

import { MENUS, DIALOGS } from "./tables.js";

// ------------------------------------------------------------------ the interface language

// The texts of the interface language by the English ones, from its catalog (tables/ui/*.po, bc_core::ui_text);
// empty for English. Those with places for values also by their English with every place written {}.
const words = new Map();
const patterns = new Map();
const PLACE = /\{\w*\}/g;
// A text in the interface language, or itself: tr("text"), or a template after tr, whose values go into the places of its text.
function tr(english, ...values) {
  if (typeof english === "string") return words.get(english) ?? english;
  const found = patterns.get(english.join("{}"));
  if (!found) return String.raw({ raw: english }, ...values);
  let next = 0;
  return found.text.replace(PLACE, (place) => values[place === "{}" ? next++ : found.places.indexOf(place)] ?? place);
}
// Marks a text for the catalogs that is looked up where it is shown.
const mark = (english) => english;
// The texts of the page itself (index.html): the elements marked data-tr, and the names of those marked data-tr-label.
const pageTexts = [...document.querySelectorAll("[data-tr]")].map((e) => [e, e.textContent]).concat(
  [...document.querySelectorAll("[data-tr-label]")].map((e) => [e, e.getAttribute("aria-label"), "aria-label"]));

// The names given to untitled documents, in whichever language was in use.
const untitledNames = new Set();

const UI_LANGUAGE = "UserLanguage";
let uiLanguages = null;
let uiLanguage = "en";
// The languages there are: English, and those with a catalog (tables/ui/languages.tsv, made by
// tools/ui/make_catalog.py: the tag, its own name and its English name).
async function interfaceLanguages() {
  if (!uiLanguages) {
    let text = "";
    try {
      const response = await fresh("tables/ui/languages.tsv");
      if (response.ok) text = await response.text();
    } catch {
      // English is there without it.
    }
    const listed = text.split("\n").filter(Boolean).map((l) => l.split("\t"));
    uiLanguages = [["en", "English", "English"], ...listed].map(([id, native, english]) => ({ id, native, english }));
  }
  return uiLanguages;
}

// The language's catalog put to use, in the page and in the core. The language set, or else the browser's; `id` when
// one is chosen now.
async function useInterfaceLanguage(id) {
  const set = id ?? localStorage.getItem(`braillecraft.${UI_LANGUAGE}`);
  const wanted = set ? [set] : [...navigator.languages];
  if (!id && /^en\b/i.test(wanted[0] ?? "en")) return;
  const list = await interfaceLanguages();
  const find = (tag) => list.find((l) => l.id.toLowerCase() === tag.toLowerCase());
  const chosen = wanted.map((tag) => find(tag) ?? find(tag.split("-")[0])).find(Boolean)?.id ?? "en";
  const catalog = async (tag) => {
    const response = find(tag) && tag !== "en" ? await fresh(`tables/ui/${tag}.po`) : null;
    return response?.ok ? response.text() : "";
  };
  await loadCore();
  if (!core) return;
  const base = chosen.includes("-") ? await catalog(chosen.split("-")[0]) : "";
  words.clear();
  patterns.clear();
  for (const [english, text] of JSON.parse(core.ui_language(base, await catalog(chosen)))) {
    words.set(english, text);
    const places = english.match(PLACE);
    if (places) patterns.set(english.replace(PLACE, "{}"), { places, text });
  }
  uiLanguage = chosen;
  // The language of the menus and dialogs, for screen readers; the documents keep what they had.
  document.documentElement.lang = chosen;
  for (const [e, english, attribute] of pageTexts) {
    if (attribute) e.setAttribute(attribute, tr(english));
    else e.textContent = tr(english);
  }
}

const $ = (id) => document.getElementById(id);
// The text field, and the document in it as the rest of the program works with it: the field shows the document as the
// desktop program's editing area does (its laid-out page lines, or the rows of the coded view), while `editor` has the
// document's own text, and places in it, behind the same properties and methods.
const editorField = $("editor");
const editor = new Proxy(editorField, {
  get(field, key) {
    if (area.on && Object.hasOwn(AREA, key)) {
      const own = Object.getOwnPropertyDescriptor(AREA, key);
      return own.get ? own.get() : own.value;
    }
    const value = field[key];
    return typeof value === "function" ? value.bind(field) : value;
  },
  set(field, key, value) {
    const own = area.on && Object.getOwnPropertyDescriptor(AREA, key)?.set;
    if (own) own(value);
    else field[key] = value;
    return true;
  },
});
const translated = $("translated");
const statusLine = $("status");

// ------------------------------------------------------------------ the core

let core = null;
let coreLoading = null;
const engines = {};

// The program's own files, from the server when it has newer ones than the browser kept: after an update files of two
// versions do not come together (start.js does the same for the files the page starts with).
const fresh = (path) => fetch(path, { cache: "no-cache" });
// One of the program's WebAssembly modules, started: its glue (`path`, with `query` for a copy of its own) and its
// module of the same version.
async function freshModule(path, query = "") {
  await fresh(`${path}.js${query}`);
  const m = await import(`./${path}.js${query}`);
  await m.default({ module_or_path: fresh(`${path}_bg.wasm`) });
  return m;
}

// The core's browser glue (pkg/bc_web.js) is made by wasm-bindgen when the site is built; without it the page
// still opens, edits, saves text and shows every menu and dialog.
// The page's own files were not all served (pkg/bc_web.js and its WebAssembly): as the desktop program says when
// its translation tables are missing.
const CORE_MISSING = mark("The translation tables were not found beside the program.");
const loadCore = () => (coreLoading ??= readCore());
async function readCore() {
  try {
    const m = await freshModule("pkg/bc_web");
    m.watch_for_crash(document.lastModified);
    core = m;
  } catch {
    core = null;
  }
  // The Excel import's built-in date format follows the browser locale's short date: month first or not.
  if (core?.set_month_first_date) {
    const order = new Intl.DateTimeFormat(undefined, { dateStyle: "short" }).formatToParts(new Date(2023, 2, 15))
      .map((p) => p.type).filter((t) => t === "year" || t === "month" || t === "day");
    core.set_month_first_date(order[0] === "month");
  }
}

// The page is made in the interface language; for English there is nothing to wait for.
await useInterfaceLanguage().catch((e) => console.error(e));

// When the core stops on an error of its own (plan line B48): it cannot go on, and the page can do little without it.
// The changed documents are autosaved if that still works, a report can be saved as a file (nothing is sent
// anywhere), and the page starts again, where the Autosave Recovery Wizard offers the documents. The core calls this
// from its panic; a fault or a full stack in it comes as an error of the page.
let stopped = false;
let lastCommand = null;
globalThis.brailleCraftStopped = (report) => {
  if (stopped) return;
  stopped = true;
  const calls = new Error().stack ?? "";
  // Once what was running has ended.
  setTimeout(() => sayStopped(`${report}Browser: ${navigator.userAgent}\nTime: ${new Date().toISOString()}\nLast menu command: ${lastCommand ?? "none"}\n\nCalls:\n${calls}\n`), 0);
};
function coreFault(error) {
  const inCore = error instanceof WebAssembly.RuntimeError || (error instanceof RangeError && /wasm/.test(error.stack ?? ""));
  if (inCore) globalThis.brailleCraftStopped(`BrailleCraft crash report\nError: ${error}\n${error.stack ?? ""}\n`);
}
window.addEventListener("error", (e) => coreFault(e.error));
window.addEventListener("unhandledrejection", (e) => coreFault(e.reason));

async function sayStopped(report) {
  let kept = true;
  if (docs.some((slot, i) => (i === active ? doc : slot.state).dirty)) {
    try {
      if (!autosave.started || autosave.failed) throw new Error("no autosave");
      // The document in front last changed after its last autosave; the core may still be able to give it.
      if (doc.dirty) await documentBytes(1);
      autosave.running = false;
      await autosavePass();
      kept = !autosave.failed;
    } catch {
      kept = false;
    }
  }
  const text = tr("BrailleCraft has stopped because of an error in the program.\n");
  const save = await messageBox(`${tr(text)}${tr("Would you like to save a crash report? It is a text file in your downloads; BrailleCraft sends it to no one, and it can quote a few words of the document.")}`, true, false, false, tr("BrailleCraft Crash Report"));
  if (save) download("braillecraft-crash.txt", new TextEncoder().encode(report), "text/plain");
  if (kept) {
    await messageBox("The page now starts again. Documents with changes are offered there.", false, false, false, tr("BrailleCraft Crash Report"));
    location.reload();
  } else {
    await messageBox("The changes could not be kept. Copy what you need out of the page, then load the page again.", false, false, false, tr("BrailleCraft Crash Report"));
  }
}

// PDF files are read by a second copy of the core's module: its PDF reader stops with a panic on some damaged files,
// which ends the module it runs in. That copy is then let go, and the file is said to be damaged, as the desktop
// program does.
let pdfModule = null;
let pdfModules = 0;
async function pdfReader(work) {
  pdfModule ??= await freshModule("pkg/bc_web", `?pdf=${++pdfModules}`);
  try {
    return work(pdfModule);
  } catch (e) {
    if (!(e instanceof WebAssembly.RuntimeError || e instanceof RangeError)) throw e;
    pdfModule = null;
    throw new Error(tr("This PDF could not be read: the file is damaged or uses something the PDF reader does not handle."));
  }
}

async function engine(name) {
  if (!core) {
    return null;
  }
  if (!engines[name]) {
    const response = await fresh(`tables/${name}.bmt`);
    if (!response.ok) {
      return null;
    }
    engines[name] = new core.Engine(await response.text());
  }
  return engines[name];
}

// The shipped table each rules table code is recreated as (tables/index.tsv: rules, scan, table, language), the
// first line for a code chosen, as the desktop program's table set finds it.
let tableIndex = null;
// The number of tables the index lists (the About box's count, as the desktop program's table set counts them).
let tableCount = 0;
async function tableFor(code) {
  if (!tableIndex) {
    tableIndex = new Map();
    try {
      const response = await fresh("tables/index.tsv");
      for (const line of response.ok ? (await response.text()).split("\n") : []) {
        const [rules, , table] = line.split("\t");
        if (!rules || rules.startsWith("#") || !table) continue;
        tableCount += 1;
        if (!tableIndex.has(rules)) tableIndex.set(rules, table.trim());
      }
    } catch {
      // No index: no table is found.
    }
  }
  return tableIndex.get(code) ?? null;
}

// The engine for the document's own rules table: print-to-braille for a print document, braille-to-print for a
// braille one (or `braille` given). Answers the engine (null when the table is not in this copy), the document's
// file and the table code.
async function documentEngine(braille = doc.kind === "braille") {
  const file = await documentFile();
  const code = file.tables[braille ? 2 : 0];
  const name = await tableFor(code);
  return { e: name ? await engine(name) : null, file, code };
}

// Translates `text` (editor form, braille in North American braille) with engine `e`, the document's file `file`
// and its initial codes, with the language switches of the table list, as the desktop program does. A switch asks
// for a table the page has not fetched yet: it is fetched and the text translated again, until nothing new is
// asked for; a table not in this copy stays on the current table, as an unknown code does.
const translateText = async (e, text, file, braille, scan) => (await translateAt(e, text, file, braille, null, scan)).running;

// As translateText, with the caret at place `caret` of `text` (null for none): {running, caret}, its place in the
// translation. `scan` names the scan table the text is read through, the document's own unless given.
async function translateAt(e, text, file, braille, caret, scan = file.tables[braille ? 3 : 1]) {
  const list = (await languages()) ?? new core.LanguageList("");
  return withLanguages(list, () => {
    const out = e.translate_document(text, file, scan, list, braille, caret ?? undefined);
    try {
      return { running: out.running, caret: out.caret };
    } finally {
      out.free();
    }
  });
}

// Runs `work`, a translation with the language switches of `list`, again and again until no switch asks for a table
// that is not here yet.
async function withLanguages(list, work) {
  for (let pass = 0; ; pass++) {
    const out = work();
    const missing = list.missing();
    if (!missing.length || pass >= 8) return out;
    for (const code of missing) {
      const name = await tableFor(code);
      let source = null;
      try {
        const response = name ? await fresh(`tables/${name}.bmt`) : null;
        source = response?.ok ? await response.text() : null;
      } catch {
        source = null;
      }
      try {
        if (source) list.add_table(code, source);
        else list.add_absent(code);
      } catch {
        list.add_absent(code);
      }
    }
  }
}

// The translation table sets by language (tables/languages.tsv), for Document, Translation and Learning Tables.
let languageList = null;
async function languages() {
  if (!languageList && core) {
    try {
      const response = await fresh("tables/languages.tsv");
      if (response.ok) languageList = new core.LanguageList(await response.text());
    } catch {
      languageList = null;
    }
  }
  return languageList;
}

// The embosser models (embossers/embossers.txt beside the page).
let catalog = null;
// Whether the status line has asked for it, for a document with an embosser setup.
let catalogAsked = false;
async function embossers() {
  if (!core) {
    return null;
  }
  if (!catalog) {
    try {
      const response = await fresh("embossers/embossers.txt");
      if (!response.ok) {
        return null;
      }
      catalog = new core.Embossers(await response.text(), null);
    } catch {
      return null;
    }
  }
  return catalog;
}

// The braille encodings (fonts/encodings.json), in their listed order.
let encodingTable = null;
async function encodings() {
  if (!encodingTable) {
    try {
      encodingTable = (await (await fresh("fonts/encodings.json")).json()).sort((a, b) => a.order - b.order);
    } catch {
      encodingTable = [];
    }
  }
  return encodingTable;
}

// The output encodings: the byte sent for each of the 64 cells in an encoding, empty for North American English,
// which the byte pipeline sends itself; a character above one byte is sent as a space.
async function encodingCodes(name) {
  if (/^north american english$/i.test(name ?? "")) {
    return new Uint8Array(0);
  }
  const enc = (await encodings()).find((e) => e.name.toLowerCase() === (name ?? "").toLowerCase());
  if (!enc) {
    return new Uint8Array(0);
  }
  const codes = new Uint8Array(64);
  for (let p = 0; p < 64; p++) {
    const first = [...(enc.cells[p] ?? "")][0];
    const c = first ? first.codePointAt(0) : 0x2800 + p;
    codes[p] = c <= 0xff ? c : 0x20;
  }
  return codes;
}

// The template File, New gives a document (the built-in default, "English (UEB) - basic"): its text, read once
// from templates/ beside the page.
let defaultTemplate = null;
let defaultTemplateName = null;
async function templateText() {
  // The template File, New marked as the default (kept as DefaultTemplate), else the built-in default.
  const want = store.get("DefaultTemplate") ?? "English (UEB) - basic";
  if (defaultTemplate === null || defaultTemplateName !== want) {
    defaultTemplateName = want;
    try {
      const list = await templateNames();
      const t = list.find((t) => t.name === want) ?? list.find((t) => t.name === "English (UEB) - basic");
      defaultTemplate = t ? await templateFileText(t) : "";
    } catch {
      defaultTemplate = "";
    }
  }
  return defaultTemplate;
}

async function fetchBytes(path) {
  const response = await fresh(path);
  if (!response.ok) {
    throw new Error(tr`${path} was not found.`);
  }
  return new Uint8Array(await response.arrayBuffer());
}

// ------------------------------------------------------------------ kept settings

// The browser keeps this viewer's settings (the desktop program keeps them in its settings file). A browser that
// keeps nothing (a private window) still works; the settings then last until the page is closed.
const memory = new Map();
const store = {
  get(key) {
    try {
      return localStorage.getItem(`braillecraft.${key}`) ?? memory.get(key) ?? null;
    } catch {
      return memory.get(key) ?? null;
    }
  },
  set(key, value) {
    memory.set(key, value);
    try {
      if (value === null) {
        localStorage.removeItem(`braillecraft.${key}`);
      } else {
        localStorage.setItem(`braillecraft.${key}`, value);
      }
    } catch {
      // Kept in memory only.
    }
  },
  json(key, fallback) {
    try {
      const v = this.get(key);
      return v ? JSON.parse(v) : fallback;
    } catch {
      return fallback;
    }
  },
  // Every key of `section` (keys named "section.key") taken out.
  clearSection(section) {
    const prefix = `${section}.`;
    for (const k of [...memory.keys()]) if (k.startsWith(prefix)) memory.delete(k);
    try {
      const full = `braillecraft.${prefix}`;
      for (let i = localStorage.length - 1; i >= 0; i--) {
        const k = localStorage.key(i);
        if (k?.startsWith(full)) localStorage.removeItem(k);
      }
    } catch {
      // Kept in memory only.
    }
  },
};

// Global, Notification Settings, OK: every kept "do not show this again" answer is forgotten
// these sections.
async function notificationSettings() {
  const { result } = await showDialog(1023);
  if (result === "ok") for (const s of ["Mutable", "AddIns", "EmbossTV", "EmbossTVTemp"]) store.clearSection(s);
}

// Embosser setups, as the desktop program keeps them: the list of names, one value per setup, the default setup,
// and the layout new documents take with its cells and lines.
const NEW_LAYOUT = { form: "", top_margin: 0, binding: 0, interpoint: false, banner: false, interline: 0 };
// The setups as Embosser Setup has changed them so far, while it is open; kept only on its OK.
let setupChanges = null;
const setupNames = () => setupChanges?.map(shownName) ?? store.json("embosser.setups", []);
const loadSetup = (name) =>
  setupChanges ? (setupChanges.find((s) => shownName(s) === name) ?? null) : store.json(`embosser.setup.${name}`, null);
const defaultSetup = () => store.get("embosser.default") || "";
const setDefaultSetup = (name) => store.set("embosser.default", name);
const defaultLayout = () => store.json("embosser.layout", [NEW_LAYOUT, 40, 25]);
const saveDefaultLayout = (layout, cells, lines) => store.set("embosser.layout", JSON.stringify([layout, cells, lines]));
const shownName = (s) => (s.name.trim() ? s.name : s.model);

// Embosser Setup opens: from here to endSetupChanges the setups are read from and changed in a list of their own. Each
// has its own page: the default setup the layout new documents take, another kept without one its model's.
function beginSetupChanges(cat) {
  const [layout, cells, lines] = defaultLayout();
  const setups = setupNames().map(loadSetup).filter(Boolean);
  for (const s of setups) {
    s.page ??= shownName(s) === defaultSetup() ? { layout, cells, lines } : JSON.parse(cat.new_page(JSON.stringify(s)));
  }
  setupChanges = setups;
}

// Embosser Setup closes: with `keep` (its OK) the changed setups are kept, else they are as they were.
function endSetupChanges(keep) {
  const setups = setupChanges;
  setupChanges = null;
  if (!keep) return;
  const names = setups.map(shownName);
  for (const gone of setupNames().filter((n) => !names.includes(n))) store.set(`embosser.setup.${gone}`, null);
  for (const s of setups) store.set(`embosser.setup.${shownName(s)}`, JSON.stringify(s));
  store.set("embosser.setups", JSON.stringify(names));
}

// New setups take the European order of default forms when the browser's region is one counted as
// European (its country code begins with 3 or 4, spec 25 12.3); a language without a region takes its likely one.
const european = () => {
  try {
    const region = new Intl.Locale(navigator.language || "en-US").maximize().region || "";
    return core.a4Region(region);
  } catch {
    return false;
  }
};

// ------------------------------------------------------------------ the document

// Global settings, as the desktop program keeps them; the defaults are those of spec 18.
const DEFAULT_VIEWS = {
  translated_font: "simbraille",
  print_full_page: false,
  print_codes: false,
  print_translated: false,
  braille_font: "braille", // braille documents open in the braille font (owner direction, queue line T4)
  braille_full_page: false,
  braille_codes: false,
  braille_translated: true,
  six_key: true,
};
const DEFAULT_FONTS = {
  print_face: "Courier New",
  print_size: 12,
  braille_size: 18,
  status_face: "Segoe UI",
  status_size: 12,
  print_auto: true,
  print_output_size: 12,
  braille_output_size: 18,
};
const DEFAULT_SHORTCUTS = {
  grade0: "[cz]",
  flush_right_leader: '[fr;p~".]',
  cbc: "[cb]",
  new_line: "[<]",
  new_page: "[pg]",
  new_ref_page: "[lea]",
  page_nav: 0,
  control_page_nav: 1,
};
// The words Display, TranslatedLineCodes is kept as, in the order View Preferences lists them.
const LINE_CODE_WORDS = ["hide", "noidle", "show"];
const settings = {
  views: { ...DEFAULT_VIEWS, ...store.json("views.default", {}) },
  fonts: { ...DEFAULT_FONTS, ...store.json("fonts", {}) },
  shortcuts: { ...DEFAULT_SHORTCUTS, ...store.json("shortcuts", {}) },
  encoding: store.get("encoding") || "north-american",
  uia: store.get("uia") === "1",
  // Global, Internationalization: braille shown as Unicode braille patterns, and reported to screen readers so.
  preferPatterns: store.get("PreferBraillePatterns") === "1",
  accessPatterns: store.get("AccessUseBraillePatterns") !== "0",
  verbose: store.get("verbose") === "1",
  sixKeySet: store.get("sixkey.set") || "fdsjkl",
  // Global, View Preferences: line numbers beside a braille page (printed; spec 24 3d), the margin bell position,
  // when the Cursor Locator shows, and the codes the translated line shows (0 none, 1 all but idle, 2 all), kept
  // under the desktop program's names (spec 24 2d.2).
  lineNumbers: store.get("Display.ShowLineNumbers") === "yes",
  bellPosition: Number.parseInt(store.get("Display.BellPosition") ?? "0", 10) || 0,
  locatorOnOpen: store.get("Display.CaretLocOnCreate") !== "no",
  locatorOnViewSwitch: store.get("Display.CaretLocOnViewSwitch") !== "no",
  locatorOnShift: store.get("Display.CaretLocOnShift") !== "no",
  // A word not understood keeps the default, all but idle.
  lineCodes: ((i) => (i >= 0 ? i : 1))(LINE_CODE_WORDS.indexOf((store.get("Display.TranslatedLineCodes") ?? "").trim().toLowerCase())),
};

// A new document's view, from Global, Default Views.
// The view fonts, in the order a document file numbers them.
const VIEW_FONTS = ["print", "braille", "simbraille"];
function newView(braille) {
  const v = settings.views;
  return {
    font: braille ? v.braille_font : "print",
    full_page: braille ? v.braille_full_page : v.print_full_page,
    codes: braille ? v.braille_codes : v.print_codes,
    translated: braille ? v.braille_translated : v.print_translated,
    six_key: braille && v.six_key,
  };
}

const doc = { kind: "print", name: untitled(false, 1), file: null, view: newView(false) };
// Every open document (plan line B38), in the order of the tab bar and of the list at the end of the View menu.
// The active one lives in `doc` and the editing area; each other one is kept in its slot as it was left: its fields
// (`state`), its text, selection and scroll place, the bytes of its file while it is changed (for autosave), and
// its autosave numbers (`asv`, the record now and the one before); the core keeps its codes under the slot's id.
const docs = [];
let active = -1;
let nextSlot = 1;
const newSlot = () => ({ id: nextSlot++, state: null, text: "", sel: [0, 0], scroll: 0, bytes: null, asv: [-1, -1] });
docs.push(newSlot());
active = 0;
// The untitled documents made so far of each kind, which number the next one (as the desktop program counts them).
const untitledCount = { print: 1, braille: 0 };
function untitledName(braille) {
  const kind = braille ? "braille" : "print";
  untitledCount[kind] += 1;
  return untitled(braille, untitledCount[kind]);
}
function untitled(braille, number) {
  const name = braille ? tr`Untitled Braille Document ${number}` : tr`Untitled Print Document ${number}`;
  untitledNames.add(name);
  return name;
}
// Whether the document file last opened was in the recent documents list.
let inRecentList = false;

// A new document takes the default embosser setup and layout, as in the desktop program.
function embosserDefaults() {
  const [layout, cells, lines] = defaultLayout();
  doc.embosser = defaultSetup();
  doc.layout = { ...layout };
  newPage();
  // A print document's embosser page, kept apart from its print page (spec 05 section A10).
  doc.embPage = [cells, lines];
  // A braille document's own Printer Setup page (spec A16.2): the Global, Printer Setup page size to start with.
  doc.printPage = globalPrintPage();
  doc.printPageOwn = false;
  doc.doubleSize = 0;
}

// The page a new document is laid out on: the default embosser layout's for braille, the Global, Printer Setup page's for
// print (as in the desktop program).
function newPage() {
  const [, cells, lines] = defaultLayout();
  const [printLines, printChars] = globalPrintPage();
  [doc.cells, doc.lines] = doc.kind === "braille" ? [cells, lines] : [printChars, printLines];
}

// The Global, Printer Setup page size, [lines per page, characters per line] (54 and 65 until it is changed).
function globalPrintPage() {
  if (!core) return [54, 65];
  const view = JSON.parse(core.printer_setup_view(store.get("printer.setup") || ""));
  return [view.lines, view.chars];
}
embosserDefaults();

// What the window calls document `d`: its name alone while it has none of its own, else with its kind, "New" until it is
// saved in the program's own format.
const isUntitled = (d) => !d.saved && untitledNames.has(d.name);
function docTitle(d = doc) {
  if (isUntitled(d)) return d.name;
  const kind = d.documentFile
    ? d.kind === "braille" ? tr("Braille Document") : tr("Print Document")
    : d.kind === "braille" ? tr("New Braille Document") : tr("New Print Document");
  return `${d.name} -- ${kind}`;
}

function showTitle() {
  const title = `BrailleCraft - [${docTitle()}]`;
  $("doc-title").textContent = title;
  document.title = title;
  // The tabs and the View menu's list carry the names too.
  showTabs();
}

// ------------------------------------------------------------------ the shown encoding, fonts and the view

// The braille encoding documents are shown in (Global, Internationalization), once encodings.json is read.
let currentEncoding = null;
async function loadEncoding() {
  const all = await encodings();
  currentEncoding = all.find((e) => e.id === settings.encoding) ?? all.find((e) => e.id === "north-american") ?? null;
}
const encodingNow = () => currentEncoding ?? { id: "north-american", name: "North American English", font: "North American", font_id: "north-american", cells: [] };
const naCells = () => encodingTable?.find((e) => e.id === "north-american")?.cells ?? [];

// Braille is kept, translated, saved and embossed in North American ASCII braille, whatever encoding it is shown in;
// these convert the shown text to it and back, codes keeping their text.
function toNA(text) {
  const e = encodingNow();
  return core && e.id !== "north-american" && e.cells.length ? core.convert_braille(text, JSON.stringify(e.cells), JSON.stringify(naCells())) : text;
}
function fromNA(text) {
  const e = encodingNow();
  return core && e.id !== "north-american" && e.cells.length ? core.convert_braille(text, JSON.stringify(naCells()), JSON.stringify(e.cells)) : text;
}

// The character the shown encoding gives a cell (dot pattern), Unicode braille when it lists none.
function cellChar(pattern) {
  return [...(encodingNow().cells[pattern] ?? "")][0] ?? String.fromCodePoint(0x2800 + pattern);
}

// Global, Internationalization, "Prefer Unicode Braille Patterns for Braille Display": a braille document shown in a
// braille font shows its cells as Unicode braille patterns read through the shown encoding (a character the
// encoding does not list is a blank cell), as the desktop program draws them; codes keep their text. The document
// keeps its own characters: docText holds the document while the text field shows the patterns, and an edit made
// in the field is taken as the change between the text last shown and the text now, its inserted part read back
// through the encoding, so the unchanged characters stay exactly as they were. On the web the text screen readers
// read is the text shown, so the dialog's screen reader choice follows the display here.
let docText = "";
let shownText = "";
let patternsShown = false;
function patternsOn() {
  return doc.kind === "braille" && settings.preferPatterns && doc.view.font !== "print";
}
function cellIndex() {
  const m = new Map();
  encodingNow().cells.forEach((chars, p) => {
    for (const c of chars ?? "") if (!m.has(c)) m.set(c, p);
  });
  // A hard hyphen, which the tables write for a minus sign, is the hyphen's cell.
  if (m.has("-") && !m.has("\u2011")) m.set("\u2011", m.get("-"));
  return m;
}
// Every character of `text` as its pattern, but the code spans (UTF-16 ranges, from the core's tracker when
// `codes` is not given) and line breaks.
function toPatterns(text, codes) {
  const cellOf = cellIndex();
  const spans = codes ?? (core ? core.editor_codes() : new Uint32Array(0));
  let out = "";
  let c = 0;
  for (let i = 0; i < text.length; i++) {
    while (c < spans.length && spans[c + 1] <= i) c += 2;
    const ch = text[i];
    if ((c < spans.length && spans[c] <= i && i < spans[c + 1]) || ch === "\n") {
      out += ch;
      continue;
    }
    const p = cellOf.get(ch);
    out += p === undefined ? "⠀" : String.fromCodePoint(0x2800 + p);
  }
  return out;
}
function fromPatterns(text) {
  return text.replace(/[⠀-⠿]/g, (ch) => cellChar(ch.codePointAt(0) - 0x2800));
}
// The document's text (what the core and the files work on) and the text field's content.
function editorText() {
  return patternsShown ? docText : editor.value;
}
function setEditorText(t) {
  docText = t;
  area.on = !!core;
  if (area.on) {
    patternsShown = false;
    area.sel = [t.length, t.length, "none"];
    area.stale = area.fresh = true;
    return;
  }
  patternsShown = patternsOn();
  editorField.value = patternsShown ? toPatterns(t) : t;
  shownText = editorField.value;
}

// The editing area (the core's area_ functions). `shown` is its text and `field` that text as the field has it (braille
// patterns when they are asked for); `sel` the selection in the document and `at` where that shows in the field: while
// the field's own selection is still there, `sel` is right to the place, as several places of the document (before and
// after a code that does not show) show at one. `next` is where a caret key left to the browser is to bring both.
const area = { on: false, shown: "", field: "", patterns: false, codes: false, sel: [0, 0, "none"], at: [0, 0], next: null, stale: false, fresh: false, composing: false };
const AREA = {
  get value() {
    return docText;
  },
  set value(t) {
    setEditorText(t);
  },
  get selectionStart() {
    return areaSelection()[0];
  },
  get selectionEnd() {
    return areaSelection()[1];
  },
  get selectionDirection() {
    return areaSelection()[2];
  },
  get scrollTop() {
    showArea();
    return editorField.scrollTop;
  },
  set scrollTop(y) {
    showArea();
    editorField.scrollTop = y;
  },
  setSelectionRange(from, to, direction = "none") {
    const end = Math.min(to, docText.length);
    area.sel = [Math.min(from, end), end, direction];
    area.next = null;
    if (!area.stale) placeSelection();
  },
  setRangeText(text, from, to, mode = "preserve") {
    let [a, b] = areaSelection();
    from ??= a;
    to ??= b;
    docText = docText.slice(0, from) + text + docText.slice(to);
    const end = from + text.length;
    if (mode === "end") a = b = end;
    else {
      a = a > to ? a + end - to : Math.min(a, from);
      b = b > to ? b + end - to : b > from ? end : b;
    }
    area.sel = [a, Math.max(a, b), "none"];
    area.stale = true;
  },
  select() {
    AREA.setSelectionRange(0, docText.length);
  },
};
function areaSelection() {
  if (area.stale || area.composing) return area.sel;
  const [from, to] = [editorField.selectionStart, editorField.selectionEnd];
  const next = area.next;
  if (next && from === next.at[0] && to === next.at[1]) {
    area.next = null;
    area.at = next.at;
    area.sel = next.sel;
  } else if (from !== area.at[0] || to !== area.at[1]) {
    area.next = null;
    area.at = [from, to];
    const all = from === 0 && to === area.shown.length && to > 0;
    const a = all ? 0 : core.area_to_document(from);
    area.sel = [a, all ? docText.length : from === to ? a : Math.max(a, core.area_to_document(to)), editorField.selectionDirection];
  }
  return area.sel;
}
function placeSelection() {
  const [from, to, direction] = area.sel;
  const a = Math.min(core.area_place(from), area.shown.length);
  const b = from === to ? a : Math.min(core.area_place(to), area.shown.length);
  if (editorField.selectionStart !== a || editorField.selectionEnd !== b || a !== b) editorField.setSelectionRange(a, b, direction);
  area.at = [a, b];
}
// The field shows the document as it is now, its view and its layout; the caret keeps its place, and its row on the
// screen over a change of view.
function showArea() {
  if (!area.on || area.composing || active < 0) return;
  const [from, to] = areaSelection();
  const codes = !!doc.view.codes;
  const kept = !area.fresh && codes !== area.codes ? rowOf(area.at[1]) * rowHeight() - editorField.scrollTop : null;
  syncNumbering();
  const shown = core.area_text(docText, doc.cells, doc.lines, doc.kind === "braille", codes);
  const patterns = patternsOn();
  if (shown === undefined && patterns === area.patterns && !area.stale) return;
  Object.assign(area, { shown: shown ?? area.shown, patterns, codes, stale: false });
  area.field = patterns ? toPatterns(area.shown, codes ? core.area_codes() : new Uint32Array(0)) : area.shown;
  if (editorField.value !== area.field) {
    const [top, left] = area.fresh ? [0, 0] : [editorField.scrollTop, editorField.scrollLeft];
    setFieldText(area.field);
    editorField.scrollTop = top;
    editorField.scrollLeft = left;
  }
  area.fresh = false;
  area.sel = [from, to, area.sel[2]];
  placeSelection();
  if (kept !== null) editorField.scrollTop = rowOf(area.at[1]) * rowHeight() - kept;
  drawOverField();
}
// The field's text becomes `now`. A whole new text costs the browser a second a key in a long book, so a small change is
// put in where it is, as typing it would; the page is not told of it as of typing.
function setFieldText(now) {
  const was = editorField.value;
  if (document.activeElement === editorField && Math.min(was.length, now.length) > 5000) {
    const n = Math.min(was.length, now.length);
    let a = 0;
    while (a < n && was[a] === now[a]) a++;
    let b = 0;
    while (b < n - a && was[was.length - 1 - b] === now[now.length - 1 - b]) b++;
    // Not inside a character of two units.
    const low = (t, k) => t.charCodeAt(k) >= 0xdc00 && t.charCodeAt(k) < 0xe000;
    if (a > 0 && (low(was, a) || low(now, a))) a--;
    if (b > 0 && low(now, now.length - b)) b--;
    if (Math.max(was.length, now.length) - a - b < 4000) {
      const put = now.slice(a, now.length - b);
      fieldChange = true;
      try {
        editorField.setSelectionRange(a, was.length - b);
        document.execCommand(put ? "insertText" : "delete", false, put);
      } finally {
        fieldChange = false;
      }
      if (editorField.value === now) return;
    }
  }
  editorField.value = now;
}
let fieldChange = false;
for (const kind of ["beforeinput", "input"]) window.addEventListener(kind, (e) => fieldChange && e.stopImmediatePropagation(), true);
// The row of place `at` of the area's text, from 0.
function rowOf(at) {
  let row = 0;
  for (let k = area.field.indexOf("\n"); k >= 0 && k < at; k = area.field.indexOf("\n", k + 1)) row++;
  return row;
}
// What the browser put in the field itself (an input method's text, a phone keyboard's) is made the document's.
async function takeFieldChange(inputType) {
  const [was, now] = [area.field, editorField.value];
  if (now === was) return;
  const n = Math.min(was.length, now.length);
  const caret = editorField.selectionStart;
  let b = 0;
  while (b < n && now.length - b > caret && was[was.length - 1 - b] === now[now.length - 1 - b]) b++;
  let a = 0;
  while (a < n - b && now[a] === was[a]) a++;
  const [end, typed] = [was.length - b, now.slice(a, now.length - b)];
  setFieldText(was);
  const [from, to] = area.sel;
  if (a !== area.at[0] || end !== area.at[1]) {
    const start = core.area_to_document(a);
    area.sel = [start, a === end ? start : Math.max(start, core.area_to_document(end)), "none"];
  } else area.sel = [from, to, "none"];
  area.next = null;
  placeSelection();
  const text = area.patterns ? fromPatterns(typed) : typed;
  if (text) await typeText(text);
  else takeOut(core.editor_taken(...area.sel.slice(0, 2), ""), "", inputType);
}

// After an edit in the field: the document takes the change, and the field shows the patterns again with the
// caret where it was.
function takeEdit() {
  if (!patternsShown) return;
  const now = editorField.value;
  if (now === shownText) return;
  const n = Math.min(now.length, shownText.length);
  let a = 0;
  while (a < n && now[a] === shownText[a]) a++;
  let b = 0;
  while (b < n - a && now[now.length - 1 - b] === shownText[shownText.length - 1 - b]) b++;
  const inserted = fromPatterns(now.slice(a, now.length - b));
  docText = docText.slice(0, a) + inserted + docText.slice(shownText.length - b);
  const [s, e, top] = [editor.selectionStart, editor.selectionEnd, editor.scrollTop];
  editor.value = toPatterns(docText);
  shownText = editor.value;
  editor.setSelectionRange(s, e);
  editor.scrollTop = top;
}
// The field shown again as the view and the settings now ask (a view font or encoding change), the caret kept.
function reshowEditor() {
  const [s, e, top] = [editor.selectionStart, editor.selectionEnd, editor.scrollTop];
  setEditorText(editorText());
  editor.setSelectionRange(s, e);
  editor.scrollTop = top;
}
// A line of braille (the translated line of a print document) as patterns, its bracketed codes kept.
function linePatterns(text) {
  const codes = [];
  const re = /\[[^\]\n]*\]/g;
  for (let m = re.exec(text); m; m = re.exec(text)) codes.push(m.index, m.index + m[0].length);
  return toPatterns(text, Uint32Array.from(codes));
}

// The braille fonts of the shown encoding ("BrailleCraft North American" and "BrailleCraft Sim North American"),
// loaded from fonts/ beside the page when first used.
const facesAdded = new Set();
function brailleFamily(kind) {
  const e = encodingNow();
  const family = `BrailleCraft ${kind === "SimBraille" ? "Sim " : ""}${e.font}`;
  if (!facesAdded.has(family) && "FontFace" in window) {
    facesAdded.add(family);
    const face = new FontFace(family, `url("fonts/BrailleCraft-${kind}-${e.font_id}.ttf")`);
    document.fonts.add(face);
    face.load().catch(() => {});
  }
  return family;
}

// A view font's CSS family and point size (Global, Fonts). A braille view font is shown in "RNIB Moon" when the
// document's print-to-braille table is a Moon table (its name starts with "ENMOCP") and that font is installed
// (spec A16.1).
function faceOf(font) {
  const f = settings.fonts;
  if (font === "print") return [`"${f.print_face}", monospace`, f.print_size];
  const own = `"${brailleFamily(font === "braille" ? "Braille" : "SimBraille")}", monospace`;
  const table = doc.file?.tables?.[0] ?? "";
  if (table.slice(0, 6).toUpperCase() === "ENMOCP" && moonInstalled()) return [`"RNIB Moon", ${own}`, f.braille_size];
  return [own, f.braille_size];
}

// The Full-Page font size (spec 27 section 9, unknown 3), as the desktop program fits it: sizes 5 to 48 are tried
// in turn; the first at which the window's width holds no more than the page's cells, or the editing area's height
// no more than its lines, stops the search and the size before it is taken (never less than 5); 47 when none stops
// it. The character measured is "a", as in the original.
function fullPageSize(face) {
  const ctx = (fullPageSize.canvas ??= document.createElement("canvas")).getContext("2d");
  if (!ctx) return 6;
  for (let size = 5; size <= 48; size++) {
    ctx.font = `${size}pt ${face}`;
    const m = ctx.measureText("a");
    const width = Math.max(m.width, 1);
    const height = Math.max((m.fontBoundingBoxAscent ?? size) + (m.fontBoundingBoxDescent ?? size / 3), 1);
    const cols = Math.floor(window.innerWidth / width);
    const rows = Math.floor(editor.clientHeight / height);
    if (cols <= doc.cells || rows <= doc.lines) return Math.max(size - 1, 5);
  }
  return 47;
}

// The document's view applied: its font (sized so one whole page fits the window in Full-Page view), the translated
// line's font (Global, Default Views, for print documents; the print font for braille documents) and whether it
// shows, the status line's font, and the View menu's marks.
function applyView() {
  const v = doc.view;
  let [face, size] = faceOf(v.font);
  const inSight = caretInSight();
  // Fitted with Full-Page on: the print font only outside the coded view, the braille fonts in either view.
  if (v.full_page && (v.font !== "print" || !v.codes)) size = fullPageSize(face);
  editor.style.fontFamily = face;
  editor.style.fontSize = `${size}pt`;
  const [lineFace, lineSize] = faceOf(doc.kind === "print" ? settings.views.translated_font : "print");
  translated.style.fontFamily = lineFace;
  translated.style.fontSize = `${lineSize}pt`;
  $("translated-section").hidden = !v.translated;
  statusLine.style.fontFamily = `"${settings.fonts.status_face}", system-ui, sans-serif`;
  statusLine.style.fontSize = `${settings.fonts.status_size}pt`;
  if (area.on ? !core : core || patternsShown !== patternsOn()) reshowEditor();
  refreshMenus();
  lastLine = null;
  showStatus();
  if (inSight) keepCaretSeen();
  showTranslatedLine();
}

const NOT_IN_CODED_VIEW = [1215, 1301];
// The menus' check marks follow the document: highlighting, its view, and its hyphenation.
function refreshMenus() {
  // With no document the commands that need one are greyed; they come back with a document (those greyed for
  // reasons of their own are set again by showStatus).
  for (const item of menubar.querySelectorAll("[data-id]")) {
    if (active < 0 && !NEEDS_NO_DOCUMENT(Number(item.dataset.id)) && item.getAttribute("aria-disabled") !== "true") {
      item.setAttribute("aria-disabled", "true");
      item.dataset.noDocument = "1";
    } else if (active >= 0 && item.dataset.noDocument) {
      item.removeAttribute("aria-disabled");
      delete item.dataset.noDocument;
    }
  }
  if (active < 0) return;
  const v = doc.view;
  const marks = {
    1209: doc.highlight !== null && doc.highlight !== undefined,
    1301: v.full_page,
    1303: v.font === "print",
    1304: v.font === "braille",
    1305: v.font === "simbraille",
    1307: v.six_key,
    1309: v.codes,
    1310: v.translated,
  };
  for (let id = 2901; id <= 2905; id++) marks[id] = (doc.hyphen ?? 2902) === id;
  // Document, Translation and Learning Tables follow the document's tables (filled when the list has loaded).
  refreshTableMenus();
  // Goto and Full-Page are the formatted view's only.
  for (const id of NOT_IN_CODED_VIEW) menubar.querySelector(`[data-id="${id}"]`)?.setAttribute("aria-disabled", String(!!v.codes));
  for (const [id, on] of Object.entries(marks)) {
    menubar.querySelector(`[data-id="${id}"]`)?.setAttribute("aria-checked", String(on));
  }
}

function caretLine() {
  if (area.on) {
    showArea();
    const at = area.at[1];
    const start = area.shown.lastIndexOf("\n", at - 1) + 1;
    const end = area.shown.indexOf("\n", at);
    return { line: rowOf(at) + 1, column: at - start + 1, text: area.shown.slice(start, end < 0 ? undefined : end) };
  }
  const before = editorText().slice(0, editor.selectionStart);
  const line = before.split("\n").length;
  const column = before.length - before.lastIndexOf("\n");
  const start = before.lastIndexOf("\n") + 1;
  const end = editorText().indexOf("\n", start);
  return { line, column, text: editorText().split("\n")[line - 1] ?? "", start, end: end < 0 ? editorText().length : end };
}

// The status line, as the desktop program shows it (bc_core::status): the current style, Page, Line and Column on the
// laid-out pages (left out in coded view), the character at the caret, and Keys.
// Gives the core the active document's page numbering, styles and embosser setup, which its pages are laid out with. A new document
// takes its template's, once its document file is made.
function syncNumbering() {
  syncHyphenation();
  // A braille document's pictures are laid out by its embosser setup.
  const setup = doc.embosser ? loadSetup(doc.embosser) : null;
  catalog?.set_pictures(setup ? JSON.stringify(setup) : "", !!doc.layout?.interpoint);
  if (doc.file) {
    core.set_page_numbering(Uint32Array.from(doc.file.page_numbers));
    doc.file.set_layout_styles();
    return;
  }
  core.set_page_numbering(new Uint32Array(5));
  core.clear_layout_styles();
  const d = doc;
  documentFile().then(() => {
    if (d !== doc) return;
    refreshMenus();
    showStatus();
  });
}

function showStatus() {
  if (active < 0) return;
  if (!core) {
    const { line, column } = caretLine();
    statusLine.textContent = `${tr("Current Style:")} ${tr("None")}  ${tr("Line:")}${line}  ${tr("Column:")}${column}`;
    return;
  }
  showArea();
  drawOverField();
  syncNumbering();
  // As in the desktop program, the text as it is shown (in the shown encoding) is laid out.
  const status = core.status_line(editorText(), doc.cells, doc.lines, doc.kind === "braille", editor.selectionStart, doc.view.codes, settings.verbose, doc.view.six_key, doc.highlight !== null && doc.highlight !== undefined, brailleKeyboard.connected);
  if (statusLine.textContent !== status) statusLine.textContent = status;
  // Table, Create is enabled outside a table and Table Properties inside one (spec 33 unknown 6).
  const inTable = core.editor_in_table(editor.selectionStart);
  menubar.querySelector('[data-id="1501"]')?.setAttribute("aria-disabled", String(inTable));
  menubar.querySelector('[data-id="1503"]')?.setAttribute("aria-disabled", String(!inTable));
  // Layout, Picture's Align and resolution items follow the picture at the caret and the document's embosser.
  if (catalog) {
    const model = (doc.embosser ? loadSetup(doc.embosser) : null)?.model ?? "";
    for (const [id, on, checked] of JSON.parse(catalog.picture_menu(model, core.editor_code_at(editor.selectionStart)))) {
      const item = menubar.querySelector(`[data-id="${id}"]`);
      item?.setAttribute("aria-disabled", String(!on));
      item?.setAttribute("aria-checked", String(checked));
    }
  }
  else if (doc.embosser && !catalogAsked) {
    catalogAsked = true;
    embossers().then((cat) => cat && showStatus());
  }
  // Cut, Copy, Join Styles and Join Lines work on a selection. (Clear without one is the Delete key.)
  for (const id of [1203, 1204, 1406, 1407]) menubar.querySelector(`[data-id="${id}"]`)?.setAttribute("aria-disabled", String(editor.selectionStart === editor.selectionEnd));
  // Spell Check and Find Misspelling work on a print document only (spec 37 7).
  for (const id of [1220, 1221]) menubar.querySelector(`[data-id="${id}"]`)?.setAttribute("aria-disabled", String(doc.kind !== "print"));
  // Layout, Generate Table of Contents: braille documents only.
  menubar.querySelector('[data-id="1413"]')?.setAttribute("aria-disabled", String(doc.kind !== "braille"));
  enableUndo();
}

// Edit, Highlight: from where it was turned on, the selection follows the caret.
function followHighlight() {
  const anchor = doc.highlight;
  if (anchor === null || anchor === undefined) return;
  const at = editor.selectionStart === editor.selectionEnd ? editor.selectionStart : null;
  if (at !== null && at !== anchor) editor.setSelectionRange(Math.min(at, anchor), Math.max(at, anchor), at < anchor ? "backward" : "forward");
}

// View, Translated Line, as the desktop program's: the caret's laid-out page line (the formatted view) or coded row
// (the coded view), translated (bc_core::translated_line). `lastLine` is the core's record of the line and of where
// the translation stood before it; set to null, everything is read again.
let lastLine = null;
async function showTranslatedLine() {
  if (active < 0 || !doc.view.translated || !core) return;
  const braille = doc.kind === "braille";
  const line = (lastLine ??= new core.TranslatedLine());
  if (!line.move_to(editor.selectionStart, doc.cells, doc.lines, braille, !!doc.view.codes, braille ? 42 : 65)) return;
  const { e, file } = await documentEngine();
  if (!e) {
    translated.textContent = braille ? tr("Error message 0") : "";
    return;
  }
  const list = (await languages()) ?? new core.LanguageList("");
  const encoding = encodingNow();
  const [cells, na] = braille && encoding.id !== "north-american" && encoding.cells.length ? [encoding.cells, naCells()].map((c) => JSON.stringify(c)) : ["", ""];
  // Another document, or changed tables or styles: this record was given up while something was fetched.
  const current = () => lastLine === line;
  if (!current()) return;
  try {
    const running = await withLanguages(list, () => (current() ? e.translated_line(line, file, file.tables[braille ? 3 : 1], list, braille, cells, na) : ""));
    if (!current()) return;
    // A print document's braille, shown in a braille font, as Unicode braille patterns when they are preferred.
    const patterns = !braille && settings.preferPatterns && settings.views.translated_font !== "print";
    // The codes the line shows: every code while the document shows its codes, else as Global, View Preferences says.
    // A hard hyphen, which the tables write for a minus sign, is shown as the hyphen it is on the page.
    const text = core.running_text(core.line_codes_running(running, doc.view.codes ? 2 : settings.lineCodes)).replaceAll("\u2011", "-");
    const shown = braille ? text : fromNA(text);
    translated.textContent = patterns ? linePatterns(shown) : shown;
  } catch (err) {
    translated.textContent = String(err.message ?? err);
  }
}

// Six-key entry (bc_core::sixkey, through the core's SixKey): the six keys of Global, View Preferences are dots 1 to
// 6, named by their place on the keyboard (KeyboardEvent.code). With View, Six-Key Entry on they chord with Shift up;
// in a braille document with it off, Shift and the six keys chord. The cell is typed when the first chord key comes
// up; Space during a chord types the cell at once and a space when the chord key comes up; a held chord key types
// the cell again on each repeat; the other letter keys do nothing while chording. Control, Alt and Meta keys go on.
let editorChord = null;
function sixKeyTyped(r, field) {
  const c = r === 64 ? " " : cellChar(r);
  keyEdit(field, "insertText", c, field.selectionStart, field.selectionEnd);
}
function sixKeyDown(e, field, chord) {
  if (!core || !chord || e.ctrlKey || e.altKey || e.metaKey) return;
  const braille = doc.kind === "braille";
  const r = chord.key_down(e.code, settings.sixKeySet, braille, !!doc.view.six_key, e.shiftKey, e.repeat);
  if (r === -1) return;
  e.preventDefault();
  if (r >= 0) sixKeyTyped(r, field);
}
function sixKeyUp(e, field, chord) {
  if (!core || !chord) return;
  const r = chord.key_up(e.code, settings.sixKeySet);
  if (r === -1) return;
  e.preventDefault();
  if (r >= 0) sixKeyTyped(r, field);
}
editor.addEventListener("keydown", (e) => {
  if (core && !editorChord) editorChord = new core.SixKey();
  sixKeyDown(e, editor, editorChord);
});
// Six-key entry in a dialog field: Edit, Find and the Header and Footer dialogs take the keys as the editing area
// does, with a chord of their own; the other dialogs type as usual.
function sixKeyField(field) {
  if (!core || !field) return;
  const chord = new core.SixKey();
  field.addEventListener("keydown", (e) => sixKeyDown(e, field, chord));
  field.addEventListener("keyup", (e) => sixKeyUp(e, field, chord));
}
// Tab, as in the desktop program: in a table to the next cell (Shift+Tab to the one before), elsewhere the tab code
// in the selection's place. F7 goes to the translated line, and from it back to the text; with the line not shown
// it beeps.
editor.addEventListener("keydown", (e) => {
  if (!core || e.metaKey || e.ctrlKey || e.altKey) return;
  if (e.key === "F7" && !e.shiftKey) {
    e.preventDefault();
    if (doc?.view.translated) translated.focus();
    else beep();
    return;
  }
  if (e.key !== "Tab") return;
  e.preventDefault();
  const to = core.editor_tab_move(places()[0], e.shiftKey);
  if (to < 0) return insertCodes("[>]");
  doc.highlight = null;
  cellMove(to, false);
});
// The caret goes to a table's cell at `to`, with `extend` the selection with it.
function cellMove(to, extend) {
  core.editor_run_ends();
  editor.setSelectionRange(...sorted([to, extend ? places()[1] : to]));
  keepCaretSeen();
  lastLine = null;
  showStatus();
  showTranslatedLine();
  // A caret the page moves is not spoken by a screen reader: the entry it came to is, as the scripts speak it.
  if (statusFields().inTable) READING_COMMANDS.find((c) => c.id === "tableEntry").run();
}
translated.tabIndex = -1;
translated.addEventListener("keydown", (e) => {
  if (e.key === "F7" && !e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey) {
    e.preventDefault();
    editor.focus();
  }
});

// The one-line prompts (dialog 30070), as in the desktop program: F9 or Ctrl+[ a code, Ctrl+F9 or Ctrl+< a style
// (Ctrl+Shift+Comma on US keyboards), Alt+F9 or Ctrl+] a character by its Unicode number.
editor.addEventListener("keydown", (e) => {
  if (!core || e.metaKey) return;
  const ctrl = e.ctrlKey && !e.altKey;
  let which = null;
  if (e.key === "F9") {
    if (e.altKey && !e.ctrlKey) which = "char";
    else if (ctrl) which = "style";
    else if (!e.ctrlKey && !e.altKey && !e.shiftKey) which = "code";
  } else if (ctrl && e.key === "[") which = "code";
  else if (ctrl && (e.key === "<" || (e.shiftKey && e.code === "Comma"))) which = "style";
  else if (ctrl && e.key === "]") which = "char";
  if (!which) return;
  e.preventDefault();
  promptKey(which);
});

// A prompt key: the prompt asks for one line, its default the code (or style) at the caret, which the answer then
// replaces; else the answer goes in at the caret. An empty answer or Cancel puts nothing in; an answer refused gives
// its message.
async function promptKey(which) {
  const [question, max] = JSON.parse(core.prompt_texts())[which];
  const at = editor.selectionStart;
  const def =
    which === "char"
      ? { text: "", from: null, to: null }
      : JSON.parse(core.editor_prompt_default(which === "style", at, doc.view.codes));
  const answer = await askText(question, def.text, max);
  editor.focus();
  if (answer === null) return;
  const out = JSON.parse(core.prompt_answer(which, answer));
  if (out.message) {
    await message(out.message);
    editor.focus();
    return;
  }
  if (out.put === null) return;
  const selected = def.from === null && editor.selectionStart !== editor.selectionEnd;
  if (selected && !(await yesNo(core.replace_question()))) return editor.focus();
  if (def.from !== null) editor.setSelectionRange(def.from, def.to);
  const from = editor.selectionStart;
  if (out.code) insertCodes(out.put);
  else insertText(out.put);
  // In place of a selection, the caret stays before it.
  if (selected) editor.setSelectionRange(from, from);
}

// Dialog 30070: `prompt` in its label and `def` in its field, all of it selected, with focus there. Answers the text
// typed, cut to `max` characters (the field itself takes any length), or null for Cancel. INFERENCE: the title is
// the resource's (empty); whether a title is set as it opens is not known.
async function askText(prompt, def, max) {
  const { result, d } = await showDialog("30070", {
    focus: 5,
    setup(d) {
      d.setText(4, prompt);
      d.setText(5, def);
    },
  });
  return result === "ok" ? [...d.text(5)].slice(0, max).join("") : null;
}

editor.addEventListener("keyup", (e) => sixKeyUp(e, editor, editorChord));

// Undo and Redo (Edit, Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z): the core keeps the steps of each document, as the desktop
// program's (bc_core::undo): a run of typing, a key, a whole command. An edit by a key tells it so by its input
// type; the program's own edits (input events without one) are kept together when the command that makes them ends.
const UNKNOWN = -1;
// The commands running, and the caret, anchor and style list as they were before what they changed.
const held = { depth: 0, places: null, styles: "" };
// The caret and anchor before the key's edit now coming.
let keyPlaces = null;
// The caret and the anchor.
function places() {
  const [from, to] = [editor.selectionStart, editor.selectionEnd];
  return editor.selectionDirection === "backward" ? [from, to] : [to, from];
}
// What the running command has changed so far is a step.
function keepHeld() {
  if (core) {
    const styles = held.styles && held.styles !== doc.file?.styles_json ? held.styles : "";
    core.editor_step("", ...(held.places ?? [UNKNOWN, UNKNOWN]), UNKNOWN, styles);
  }
  held.places = null;
  held.styles = "";
}
// Before a command changes the document's styles.
function holdStyles(file) {
  if (!held.styles) held.styles = file.styles_json;
}
// Runs `act`; all it changes in the document is one step.
async function oneStep(act) {
  beginStep();
  try {
    return await act();
  } finally {
    endStep();
  }
}
function beginStep() {
  if (held.depth++ > 0) return;
  held.places = places();
  core?.editor_run_ends();
}
function endStep() {
  if (--held.depth > 0) return;
  keepHeld();
  enableUndo();
}
// The menu items are greyed when there is nothing to undo or redo.
function enableUndo() {
  for (const [id, redo] of [[1201, false], [1202, true]]) {
    menubar.querySelector(`[data-id="${id}"]`)?.setAttribute("aria-disabled", String(active < 0 || !core?.editor_can_undo(redo)));
  }
}
const stepKind = (inputType) =>
  inputType === "insertText" ? "typed"
  : inputType === "insertCompositionText" ? "composed"
  : /^delete(Content|Word|SoftLine|HardLine)Backward$/.test(inputType) ? "backspace"
  : "";
editor.addEventListener("beforeinput", (e) => {
  if (e.inputType === "historyUndo" || e.inputType === "historyRedo") {
    e.preventDefault();
    undoStep(e.inputType === "historyUndo");
    return;
  }
  // A key while a command still runs (a save waiting for the browser): what the command changed is a step already.
  if (held.depth > 0) keepHeld();
  if (area.composing) return;
  keyPlaces = places();
  if (!core || e.isComposing) return;
  // Any of these edits ends Highlight.
  doc.highlight = null;
  if (e.inputType === "insertText" && e.data && doc.kind !== "braille" && typedWaits(e.data)) {
    e.preventDefault();
    typeText(e.data);
    return;
  }
  // Enter puts in the New Line code of Global, Shortcut Preferences.
  if (e.inputType === "insertLineBreak" || e.inputType === "insertParagraph") {
    e.preventDefault();
    insertCodes(settings.shortcuts.new_line);
    return;
  }
  // Text put in place of other text by the browser, and the keys that delete to the end of a line.
  if (e.inputType === "insertFromDrop" || e.inputType === "insertReplacementText") {
    e.preventDefault();
    const text = e.dataTransfer?.getData("text/plain") || e.data;
    if (text) pasteText(text);
    return;
  }
  const toEnd = /^delete(Soft|Hard)Line(Back|For)ward$/.exec(e.inputType);
  if (toEnd && editor.selectionStart === editor.selectionEnd) {
    const [caret, anchor] = places();
    editor.setSelectionRange(...sorted(core.area_move(toEnd[2] === "Back" ? "home" : "end", caret, anchor, true)));
  }
  const key = toEnd ? "" : DELETE_KEYS[e.inputType];
  const typed = e.inputType === "insertText" && e.data ? core.cell_text(e.data, doc.kind === "braille" ? shownCells() : "") : "";
  if (key === undefined && !typed) return e.preventDefault();
  e.preventDefault();
  const [from, to] = [editor.selectionStart, editor.selectionEnd];
  if (from === to && key === "back" && core.area_backspace_refused(from)) return beep();
  takeOut(core.editor_taken(from, to, key ?? ""), typed, e.inputType);
});
const DELETE_KEYS = { deleteByDrag: "", deleteContentBackward: "back", deleteWordBackward: "back-word", deleteContentForward: "forward", deleteWordForward: "forward-word", deleteByCut: "" };
// The cells of the encoding braille is shown in, for the core.
function shownCells() {
  const e = encodingNow();
  return JSON.stringify(e.cells.length ? e.cells : naCells());
}
// The parts of the text that core.editor_taken names taken out, last first so the codes left between them stay codes,
// and `text` put in at the caret: one edit, of a key when `inputType` names one.
function takeOut(plan, text, inputType) {
  keyPlaces = places();
  for (let k = plan.length - 2; k > 0; k -= 2) {
    editor.setRangeText("", plan[k], plan[k + 1], "end");
    takeEdit();
    core.editor_edit(editorText());
  }
  editor.setRangeText(text, plan[0], plan[0], "end");
  editor.dispatchEvent(new InputEvent("input", { inputType, bubbles: true }));
}
// Edit, Clear and the text of a Cut out; Paste's text in place of the selection.
function deleteSelection(key = "") {
  doc.highlight = null;
  takeOut(core.editor_taken(editor.selectionStart, editor.selectionEnd, key), "", "");
}
// The files typed or pasted text still needs: Chinese characters (Pinyin for Mandarin) and characters no saved
// document has a code for (Korean syllables, Greek vowels with their marks) go into a print document written out, as
// when a file with them is opened.
const typedLoaded = new Set();
const typedFiles = (text, table) => {
  const loaded = importFilesLoaded ? new Set(core.import_file_names()) : typedLoaded;
  return core.typed_file_names(text, table).filter((name) => !loaded.has(name) && !typedLoaded.has(name));
};
// Whether typed `text` waits for its files or is written out. A document whose table is not read yet may be a Chinese one.
const typedWaits = (text) => {
  const table = doc.file ? (doc.file.tables?.[0] ?? "") : "zhmpcp";
  return typedFiles(text, table).length > 0 || core.written_out(text, table);
};
// `text` with its Chinese characters written out as it goes in at `from` of a print document's text; the files it needs
// are fetched first.
async function hanText(text, from) {
  if (!core || doc.kind === "braille") return text;
  try {
    const table = (await documentFile())?.tables?.[0] ?? "";
    for (const name of typedFiles(text, table)) {
      core.import_add_file(name, await fetchBytes(`tables/${name}`));
      typedLoaded.add(name);
    }
    return core.han_text(text, JSON.stringify(wordOptions(table)), from);
  } catch {
    return text;
  }
}
// Typed text put in at the selection once the files it needs are there.
async function typeText(text) {
  text = await hanText(text, editor.selectionStart);
  const cells = doc.kind === "braille" ? shownCells() : "";
  takeOut(core.editor_taken(editor.selectionStart, editor.selectionEnd, ""), core.cell_text(text, cells), "insertText");
}
// What an input method composes stands in the field alone until it is done; then it goes in the document as typed text
// does.
editor.addEventListener("compositionstart", () => {
  areaSelection();
  area.composing = area.on;
});
editor.addEventListener("compositionend", (e) => {
  if (!area.composing) return;
  area.composing = false;
  keyPlaces = places();
  doc.highlight = null;
  takeFieldChange(e.data ? "insertText" : "deleteContentBackward");
});
async function pasteText(text) {
  if (!core) return insertText(text);
  text = await hanText(text, editor.selectionStart);
  doc.highlight = null;
  const put = core.editor_paste(text, doc.kind === "braille" ? shownCells() : "");
  takeOut(core.editor_taken(editor.selectionStart, editor.selectionEnd, ""), put, "");
}
// The keys that move the caret, as the desktop program's: the core gives the place, as the caret passes what does not
// show (a code, a blank a line ends with) one at a time. Where the browser's own move brings the caret to the same place
// it is left to the browser, whose screen readers follow it best.
const sorted = ([caret, anchor]) => [Math.min(caret, anchor), Math.max(caret, anchor), caret < anchor ? "backward" : "forward"];
function caretKey(e) {
  const [ctrl, alt, meta] = [e.ctrlKey, e.altKey, e.metaKey];
  const plain = !ctrl && !alt && !meta;
  const word = MAC ? alt && !ctrl && !meta : ctrl && !alt && !meta;
  const line = MAC && meta && !ctrl && !alt;
  switch (e.key) {
    case "ArrowLeft":
      return plain ? "left" : word ? "word-left" : line ? "home" : null;
    case "ArrowRight":
      return plain ? "right" : word ? "word-right" : line ? "end" : null;
    case "ArrowUp":
      return plain ? "up" : line ? "document-start" : word ? "paragraph-up" : null;
    case "ArrowDown":
      return plain ? "down" : line ? "document-end" : word ? "paragraph-down" : null;
    case "Home":
      return plain ? "home" : ctrl && !alt && !meta ? "document-start" : null;
    case "End":
      return plain ? "end" : ctrl && !alt && !meta ? "document-end" : null;
    case "PageUp":
      return plain || (ctrl && !alt && !meta) ? "page-up" : null;
    case "PageDown":
      return plain || (ctrl && !alt && !meta) ? "page-down" : null;
  }
  return null;
}
// Where the browser's own move by `key` brings the field's caret from `at`.
function fieldMove(key, at) {
  const text = area.field;
  const start = text.lastIndexOf("\n", at - 1) + 1;
  const lineEnd = (from) => (text.indexOf("\n", from) + 1 || text.length + 1) - 1;
  if (key === "left") return Math.max(0, at - 1);
  if (key === "right") return Math.min(text.length, at + 1);
  if (key === "home") return start;
  if (key === "end") return lineEnd(at);
  if (key === "up" && start > 0) return Math.min(text.lastIndexOf("\n", start - 2) + 1 + at - start, start - 1);
  if (key === "down" && lineEnd(at) < text.length) return Math.min(lineEnd(at) + 1 + at - start, lineEnd(lineEnd(at) + 1));
  return -1;
}
editor.addEventListener("keydown", (e) => {
  if (!area.on || area.composing || e.defaultPrevented || e.isComposing) return;
  // Alt+Up and Alt+Down go to the cell above or below in a table; elsewhere they do nothing (the browser would scroll),
  // but on the Mac, where Option with them moves by paragraphs.
  if (e.altKey && !e.ctrlKey && !e.metaKey && /^Arrow(Up|Down)$/.test(e.key)) {
    const to = core.editor_row_move(places()[0], e.key === "ArrowDown");
    if (to > -2 || !MAC) e.preventDefault();
    if (to === -1) beep();
    if (to >= 0) return cellMove(to, e.shiftKey || (doc.highlight !== null && doc.highlight !== undefined));
    if (to === -1 || !MAC) return;
  }
  const key = caretKey(e);
  if (!key) return;
  showArea();
  let [caret, anchor] = places();
  // In Highlight a move goes on with the selection, and Shift starts it again from the caret.
  const highlight = doc.highlight !== null && doc.highlight !== undefined;
  if (highlight && e.shiftKey) anchor = doc.highlight = caret;
  const extend = e.shiftKey || highlight;
  const page = key.startsWith("page");
  const mode = page ? settings.shortcuts[e.ctrlKey ? "control_page_nav" : "page_nav"] : 0;
  const rows = Math.floor(editorField.clientHeight / rowHeight());
  const kept = page ? rowOf(area.at[1]) * rowHeight() - editorField.scrollTop : 0;
  const to = page ? core.area_page(mode, key === "page-down", extend, rows, caret, anchor) : core.area_move(key, caret, anchor, extend);
  const sel = sorted(to);
  const own = editorField.selectionDirection === "backward" ? area.at[0] : area.at[1];
  const at = [core.area_place(sel[0]), core.area_place(sel[1])];
  const [target, other] = to[0] < to[1] ? at : [at[1], at[0]];
  const stays = extend ? other === (own === area.at[0] ? area.at[1] : area.at[0]) : area.at[0] === area.at[1];
  if (e.isTrusted && !highlight && stays && target !== own && fieldMove(key, own) === target) {
    area.next = { sel, at };
    return;
  }
  e.preventDefault();
  editor.setSelectionRange(...sel);
  if (page && kept >= 0 && kept < editorField.clientHeight) editorField.scrollTop = rowOf(target) * rowHeight() - kept;
  keepCaretSeen();
});
// The keys that move the caret end a run of typing.
editor.addEventListener("keydown", (e) => {
  if (/^(Arrow|Home$|End$|Page)/.test(e.key)) core?.editor_run_ends();
  if (!(e.ctrlKey || (MAC && e.metaKey)) || e.altKey) return;
  const k = e.key.toLowerCase();
  if (k === "z" || k === "y") {
    e.preventDefault();
    undoStep(k === "z" && !e.shiftKey);
  }
});
// A character typed or Backspace, from the program's own keys (six-key entry, the braille keyboard), as a key's edit.
function keyEdit(field, inputType, text, from, to) {
  if (field === editor) keyPlaces = places();
  field.setRangeText(text, from, to, "end");
  field.dispatchEvent(new InputEvent("input", { inputType, bubbles: true }));
}
// One step back (`back`) or forward again; nothing when there is none.
function undoStep(back) {
  if (!core || active < 0) return;
  keepHeld();
  const answer = core.editor_undo(!back, ...places(), doc.file?.styles_json ?? "");
  if (!answer) return;
  const step = JSON.parse(answer);
  if (step.text !== undefined) {
    if (patternsShown) {
      docText = docText.slice(0, step.from) + step.text + docText.slice(step.to);
      editor.value = toPatterns(docText);
      shownText = editor.value;
    } else editor.setRangeText(step.text, step.from, step.to);
  }
  if (step.styles && doc.file) doc.file.styles_json = step.styles;
  const { caret, anchor } = step;
  editor.setSelectionRange(Math.min(caret, anchor), Math.max(caret, anchor), caret < anchor ? "backward" : "forward");
  doc.dirty = true;
  lastLine = null;
  enableUndo();
  showStatus();
  showTranslatedLine();
}

editor.addEventListener("input", (e) => {
  if (area.composing) return;
  if (area.on && !area.stale && editorField.value !== area.field) {
    takeFieldChange(e.inputType);
    return;
  }
  // The document takes the edit (the field may show braille patterns), then the codes follow it
  // (bc_core::doctext, as in the desktop program); a code that lost a bracket goes as a whole, last first.
  takeEdit();
  if (core) {
    for (let remains = core.editor_edit(editorText()); remains.length; remains = core.editor_edit(editorText())) {
      for (let k = 0; k < remains.length; k += 2) editor.setRangeText("", remains[k], remains[k + 1], "end");
      takeEdit();
    }
    if (e.inputType || held.depth === 0) {
      core.editor_step(stepKind(e.inputType), ...(keyPlaces ?? [UNKNOWN, UNKNOWN]), editor.selectionStart, "");
      enableUndo();
    }
    keyPlaces = null;
  }
  doc.dirty = true;
  showStatus();
  keepCaretSeen();
  showTranslatedLine();
});
// The clipboard gets the selection's text without its codes; they are kept, and pasting that text brings them back.
for (const kind of ["copy", "cut"]) {
  editor.addEventListener(kind, (e) => {
    const [from, to] = [editor.selectionStart, editor.selectionEnd];
    if (!core || !e.clipboardData || from === to) return;
    e.preventDefault();
    e.clipboardData.setData("text/plain", core.editor_copy(from, to));
    if (kind === "cut") deleteSelection();
  });
}
editor.addEventListener("paste", (e) => {
  const text = e.clipboardData?.getData("text/plain");
  if (!core || text === undefined) return;
  e.preventDefault();
  if (text) pasteText(text);
});
// Text dropped in the editing area goes in where it is let go; the area's own selection moves there, and with Ctrl
// (Option on the Mac) a copy of it does.
editorField.addEventListener("dragstart", (e) => {
  if (!area.on) return;
  area.dragged = places();
  e.dataTransfer.setData("text/plain", core.editor_copy(editor.selectionStart, editor.selectionEnd));
});
editorField.addEventListener("dragend", () => (area.dragged = null));
editorField.addEventListener("drop", (e) => {
  const text = e.dataTransfer?.getData("text/plain");
  const spot = document.caretPositionFromPoint?.(e.clientX, e.clientY);
  if (!area.on || !text || spot?.offsetNode !== editorField) return;
  e.preventDefault();
  let at = core.area_to_document(spot.offset);
  const own = area.dragged && [Math.min(...area.dragged), Math.max(...area.dragged)];
  area.dragged = null;
  editorField.focus();
  if (own && !(MAC ? e.altKey : e.ctrlKey)) {
    if (at >= own[0] && at <= own[1]) return;
    editor.setSelectionRange(...own);
    deleteSelection();
    if (at > own[1]) at -= own[1] - own[0];
  }
  editor.setSelectionRange(at, at);
  pasteText(text);
});
// Leaving the page with changes not saved: the browser asks, as the desktop program does at Exit.
// A file dropped on the page would take the place of the program in the tab; nothing is done with it, as in the desktop
// program. Text can be dropped.
for (const kind of ["dragover", "drop"]) {
  window.addEventListener(kind, (e) => {
    if (!e.dataTransfer?.types.includes("Files")) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "none";
  });
}
window.addEventListener("beforeunload", (e) => {
  if (!stopped && docs.some((slot, i) => (i === active ? doc : slot.state).dirty)) e.preventDefault();
});
editor.addEventListener("keyup", () => {
  followHighlight();
  showStatus();
  showTranslatedLine();
});
editor.addEventListener("dblclick", () => {
  if (area.on) editor.setSelectionRange(...core.area_word(editor.selectionStart));
});
editor.addEventListener("click", () => {
  followHighlight();
  showStatus();
  showTranslatedLine();
});

function download(name, bytes, type = "application/octet-stream") {
  const url = URL.createObjectURL(new Blob([bytes], { type }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}

// The document's name without its file type: what stands after the last dot, when it looks like one.
function stem() {
  return doc.name.replace(/(?<=.)\.[a-z0-9]{1,5}$/i, "");
}

// ------------------------------------------------------------------ dialogs

// A label's text without its mnemonic marker, and the mnemonic letter.
function plain(label) {
  return (label ?? "").replace(/&(.)/g, "$1");
}
function mnemonic(label) {
  const m = /(?<!&)&([^&\s])/.exec(label ?? "");
  return m ? m[1].toUpperCase() : null;
}
// A label's text and its letter in the interface language.
const shown = (label) => plain(tr(label ?? ""));
const shownMnemonic = (label) => mnemonic(tr(label ?? ""));

// The controls of dialog or sheet page `rid` built into `form`, in resource order: each group box a
// fieldset around the controls inside it, each label tied to the control after it, radio buttons in their groups.
// OK and Cancel (ids 1 and 2) are left to the caller. Returns the controls by id (labels and texts included) and
// the Alt+letter keys.
function buildControls(rid, form) {
  const spec = DIALOGS[rid];
  const boxes = spec.controls.filter((c) => c.kind === "box");
  const inside = (c, b) => c.x >= b.x && c.y >= b.y && c.x < b.x + b.w && c.y < b.y + b.h;
  const fieldsets = new Map();
  const containerOf = (c) => {
    const box = boxes.filter((b) => b !== c && inside(c, b)).sort((a, b) => a.w * a.h - b.w * b.h)[0];
    if (!box) {
      return form;
    }
    if (!fieldsets.has(box.id)) {
      const fs = document.createElement("fieldset");
      const legend = document.createElement("legend");
      legend.textContent = shown(box.label);
      fs.append(legend);
      fs.dataset.mnemonic = shownMnemonic(box.label) ?? "";
      containerOf(box).append(fs);
      fieldsets.set(box.id, fs);
    }
    return fieldsets.get(box.id);
  };
  const keys = [];
  const controls = new Map();
  let group = null;
  let pendingLabel = null;
  const order = spec.controls.filter((c) => c.id !== 1 && c.id !== 2);
  for (const c of order) {
    if (c.kind !== "radio") {
      group = null;
    }
    if (c.kind === "box") {
      containerOf(c);
      continue;
    }
    const where = containerOf(c);
    const id = `dlg${rid}-c${c.id}`;
    let el;
    if (c.kind === "static") {
      const next = order[order.indexOf(c) + 1];
      if (next && ["text", "list", "combo"].includes(next.kind)) {
        pendingLabel = c;
        continue;
      }
      el = document.createElement("p");
      el.className = "text";
      el.textContent = shown(c.label);
      controls.set(c.id, el);
    } else if (c.kind === "text" || c.kind === "list" || c.kind === "combo") {
      const row = document.createElement("div");
      row.className = "row";
      const field = c.kind === "text" ? document.createElement("input") : document.createElement("select");
      field.id = id;
      if (c.kind === "text") {
        field.type = "text";
        field.value = c.value ?? "";
      }
      if (c.kind === "list") {
        field.size = 6;
      }
      if (pendingLabel && !shown(pendingLabel.label).trim()) {
        // A blank label names nothing: the field is named by the text before it, else its group. Some are filled at
        // run time (setText), and then show and name the field.
        const label = Object.assign(document.createElement("label"), { htmlFor: id, hidden: true });
        row.append(label);
        controls.set(pendingLabel.id, label);
        pendingLabel = null;
        const before = [...where.querySelectorAll(":scope > p.text")].at(-1)?.textContent;
        field.setAttribute("aria-label", before ?? where.querySelector("legend")?.textContent ?? shown(spec.title));
      } else if (pendingLabel) {
        const label = document.createElement("label");
        label.htmlFor = id;
        label.textContent = shown(pendingLabel.label);
        row.append(label);
        controls.set(pendingLabel.id, label);
        const k = shownMnemonic(pendingLabel.label);
        if (k) {
          keys.push([k, field]);
        }
        pendingLabel = null;
      } else {
        // A field with no label before it that stands on the row of a radio button or check box to its left (as Send
        // to Printer: and its printer list do) is named by that control and placed beside it;
        // any other is named by its group, as a screen reader would read it there.
        const beside = spec.controls.find((r) => ["radio", "check"].includes(r.kind) && r.x < c.x && Math.abs(r.y - c.y) <= 3 && controls.has(r.id));
        if (beside) {
          field.setAttribute("aria-label", shown(beside.label));
          const label = controls.get(beside.id).closest("label");
          let pair = label.parentElement;
          if (!pair.classList.contains("pair")) {
            pair = document.createElement("div");
            pair.className = "pair";
            label.replaceWith(pair);
            pair.append(label);
          }
          row.append(field);
          pair.append(row);
          controls.set(c.id, field);
          if (c.hidden) row.hidden = true;
          if (!c.enabled) field.setAttribute("disabled", "");
          continue;
        }
        field.setAttribute("aria-label", where.querySelector("legend")?.textContent ?? shown(spec.title));
      }
      row.append(field);
      el = row;
      controls.set(c.id, field);
    } else if (c.kind === "check" || c.kind === "radio") {
      const label = document.createElement("label");
      label.className = "row";
      const input = document.createElement("input");
      input.type = c.kind === "check" ? "checkbox" : "radio";
      input.id = id;
      if (c.kind === "radio") {
        if (!group || (c.style ?? "").includes("wxRB_GROUP")) {
          group = `dlg${rid}-g${c.id}`;
        }
        input.name = group;
      }
      label.append(input, document.createTextNode(shown(c.label)));
      const k = shownMnemonic(c.label);
      if (k) {
        input.dataset.mnemonic = k;
        keys.push([k, input]);
      }
      el = label;
      controls.set(c.id, input);
    } else {
      const button = document.createElement("button");
      button.type = "button";
      button.id = id;
      button.textContent = shown(c.label);
      const k = shownMnemonic(c.label);
      if (k) {
        button.dataset.mnemonic = k;
        keys.push([k, button]);
      }
      el = button;
      controls.set(c.id, button);
    }
    if (c.hidden) {
      el.hidden = true;
    }
    if (!c.enabled) {
      controls.get(c.id)?.setAttribute("disabled", "");
    }
    where.append(el);
  }
  // Alt with a group's letter moves to the first control in the group.
  for (const fs of fieldsets.values()) {
    const first = fs.querySelector("input, select, button");
    if (fs.dataset.mnemonic && first) {
      keys.push([fs.dataset.mnemonic, first]);
    }
  }
  return { controls, keys };
}

// An item of a list, shown in the interface language; its value is the program's own word, which the program goes by.
// A file type's endings are not part of what is translated.
function option(item) {
  const text = String(item);
  const at = text.indexOf(" (*.");
  return new Option(at < 0 ? tr(text) : tr(text.slice(0, at)) + text.slice(at), text);
}

// Helpers on a built dialog's controls (the desktop program's Dlg calls).
function dialogHelpers(controls) {
  const get = (id) => controls.get(id);
  return {
    get,
    text: (id) => get(id)?.value ?? "",
    setText(id, v) {
      const el = get(id);
      if (!el) return;
      if ("value" in el && el.tagName !== "BUTTON") el.value = v;
      else el.textContent = v;
      if (el.tagName === "LABEL" && el.hidden && v) {
        el.hidden = false;
        el.control?.removeAttribute("aria-label");
      }
    },
    number(id) {
      const v = (get(id)?.value ?? "").trim();
      return /^-?\d+$/.test(v) ? Number(v) : null;
    },
    checked: (id) => !!get(id)?.checked,
    setChecked(id, on) {
      if (get(id)) get(id).checked = !!on;
    },
    setItems(id, items, index) {
      const select = get(id);
      if (!select) return;
      select.replaceChildren(...items.map(option));
      select.selectedIndex = index ?? -1;
    },
    selected(id) {
      const s = get(id);
      return s && s.selectedIndex >= 0 ? s.options[s.selectedIndex].value : null;
    },
    chosenIn(id, items) {
      const t = this.selected(id);
      const i = items.indexOf(t);
      return i >= 0 ? i : null;
    },
    radio(ids) {
      const i = ids.findIndex((id) => get(id)?.checked);
      return i >= 0 ? i : null;
    },
    setRadio(ids, i) {
      ids.forEach((id, k) => this.setChecked(id, k === i));
    },
    enable(id, on) {
      const el = get(id);
      if (!el) return;
      if (["INPUT", "SELECT", "BUTTON", "TEXTAREA"].includes(el.tagName)) el.disabled = !on;
      else el.classList.toggle("disabled", !on);
    },
    hide(id) {
      const el = get(id);
      if (el) (el.closest(".row") ?? el).hidden = true;
    },
    show(id, on) {
      const el = get(id);
      if (el) (el.closest(".row") ?? el).hidden = !on;
    },
    // Every field's value, for the dialogs that remember what was chosen last (the desktop program's dialog memory).
    values() {
      const out = [];
      for (const [id, el] of controls) {
        if (el.tagName === "INPUT" && (el.type === "checkbox" || el.type === "radio")) out.push([id, el.checked]);
        else if (el.tagName === "INPUT") out.push([id, el.value]);
        else if (el.tagName === "SELECT") out.push([id, this.selected(id)]);
      }
      return out;
    },
    restore(values) {
      for (const [id, v] of values ?? []) {
        const el = get(id);
        if (!el) continue;
        if (typeof v === "boolean") el.checked = v;
        else if (el.tagName === "SELECT") {
          const i = [...el.options].findIndex((o) => o.value === v);
          if (i >= 0) el.selectedIndex = i;
        } else el.value = v;
      }
    },
  };
}

// Alt with a letter, in a dialog or on its shown page, as in the desktop program's dialogs: a button's letter presses
// it, a check box's or radio button's letter chooses it, and a label's or group's letter moves to its control.
function wireKeys(dialog, keysNow) {
  dialog.addEventListener("keydown", (e) => {
    if (e.altKey && !e.ctrlKey && e.key.length === 1) {
      const hit = keysNow().find(([k, el]) => k === e.key.toUpperCase() && !el.closest("[hidden]") && !el.disabled);
      if (hit) {
        e.preventDefault();
        const [letter, el] = hit;
        el.focus();
        // Only the control's own letter acts on it (a group's letter only moves to its first control).
        if (el.dataset.mnemonic === letter && !(el.type === "radio" && el.checked)) {
          el.click();
        }
      }
    }
  });
}

// OK and Cancel of dialog `rid` into `form`. OK (also Return in a field) runs `onOk`, which may keep the dialog open
// by answering false, as the desktop program's dialogs do after a message.
function addButtons(rid, dialog, form, controls, onOk) {
  const buttons = document.createElement("div");
  buttons.className = "buttons";
  for (const c of DIALOGS[rid].controls.filter((c) => c.id === 1 || c.id === 2)) {
    const button = document.createElement("button");
    button.textContent = shown(c.label);
    if (c.id === 1) {
      button.type = "submit";
      button.className = "default";
    } else {
      button.type = "button";
      button.addEventListener("click", () => dialog.close("cancel"));
    }
    buttons.append(button);
    controls.set(c.id, button);
  }
  // Buttons on OK's row that the resource gives before every other control (Rename style, Code List's Help) come after
  // Cancel, as the Tab key reaches them in the desktop program; the dialog opens on its first field.
  const others = DIALOGS[rid].controls.filter((c) => c.id !== 1 && c.id !== 2);
  const okRow = DIALOGS[rid].controls.find((c) => c.id === 1)?.y;
  for (const c of others.slice(0, Math.max(0, others.findIndex((c) => c.kind !== "button")))) {
    if (c.y === okRow && controls.get(c.id)) buttons.append(controls.get(c.id));
  }
  form.append(buttons);
  let busy = false;
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (busy) return;
    busy = true;
    try {
      if (!onOk || (await onOk())) {
        dialog.close("ok");
      }
    } finally {
      busy = false;
    }
  });
}

function newDialog(titleText, idBase) {
  const dialog = document.createElement("dialog");
  const heading = document.createElement("h2");
  heading.id = `${idBase}-title`;
  heading.textContent = tr(titleText);
  dialog.setAttribute("aria-labelledby", heading.id);
  dialog.append(heading);
  const form = document.createElement("form");
  form.method = "dialog";
  dialog.append(form);
  // Return in a list, or in a text of several lines that is only read, presses the default button, as in the desktop
  // program's dialogs (a browser submits a form only from a text field).
  form.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.altKey && !e.ctrlKey && (e.target.tagName === "SELECT" || (e.target.tagName === "TEXTAREA" && e.target.readOnly))) {
      e.preventDefault();
      form.requestSubmit();
    }
  });
  keepPlace(dialog, form);
  return { dialog, form };
}

// The document's caret, selection and scrolling, kept over the closing of a dialog: as the browser gives the focus
// back from a dialog with a text field, it puts the caret of the field behind at its start. They are noted as the
// dialog closes (by a button, Return or Escape) and put back before the command goes on.
function keepPlace(dialog, form) {
  let was = null;
  const note = () => (was = [editor.value, editor.scrollTop, editor.selectionStart, editor.selectionEnd, editor.selectionDirection]);
  form.addEventListener("submit", note);
  dialog.addEventListener("cancel", note);
  dialog.close = (value) => {
    note();
    HTMLDialogElement.prototype.close.call(dialog, value);
  };
  dialog.addEventListener("close", () => {
    if (!was) return;
    const [text, top, from, to, direction] = was;
    if (editor.value !== text || (editor.selectionStart === from && editor.selectionEnd === to)) return;
    editor.setSelectionRange(from, to, direction);
    editor.scrollTop = top;
  });
}

function closedPromise(dialog) {
  return new Promise((resolve) => {
    dialog.addEventListener("close", () => {
      // "ok", the id of a button that closes the dialog itself (as a string), or "cancel".
      resolve(dialog.returnValue || "cancel");
      dialog.remove();
    });
  });
}

// A shown dialog placed a third of the way down the room the window leaves below it, centred across.
function placeThird(dialog) {
  const room = Math.max(window.innerHeight - dialog.offsetHeight, 0);
  dialog.style.marginTop = `${Math.floor(room / 3)}px`;
  dialog.style.marginBottom = "auto";
}

function focusFirst(container) {
  const radios = [...container.querySelectorAll("input[type=radio]")];
  const first = [...container.querySelectorAll("input:not([type=hidden]), select, textarea, button")].find(
    // Of a group of radio buttons, the one chosen.
    (el) => !el.disabled && !el.closest("[hidden]") && !(el.type === "radio" && !el.checked && radios.some((r) => r.name === el.name && r.checked && !r.disabled)),
  );
  first?.focus();
  // A text field a dialog opens on has its text selected, as in the desktop program's dialogs: typing replaces it.
  if (first?.tagName === "INPUT" && first.type === "text") first.select();
}

// Dialog `rid` shown modally: `setup` fills it, `onOk` checks it. With `memory`, the values chosen last are put back
// after `setup` and kept on OK, as the desktop program's settings dialogs do. Answers how it was closed and its
// helpers.
// Dialog controls whose values are kept between runs as settings (spec 18 section 18.6): per
// dialog, [kind, control id, "Section.Key", words, default]. A flag is written "yes" or "no"; a choice (a combo box)
// and radios (ids from the given one on, one per word) are written as the word at the chosen index; text as typed;
// hundredths is a number shown with two decimals and kept in hundredths (the WordPerfect indent); seconds is shown as
// mm:ss (the autosave time). The defaults are the settings descriptor table's (spec 18 section 18.2b).
// The words of the HanScriptLanguage setting, by value (0 Mandarin to 3 Korean).
const HAN_LANGUAGES = [mark("Mandarin"), mark("Cantonese"), mark("Japanese"), mark("Korean"), mark("Zhuyin")];
const KEPT_SETTINGS = {
  1037: [
    ["choice", 7, "Hyperlinks.Action", ["url", "text", "both", "hyper"], 2],
    ["flag", 8, "Hyperlinks.RemoveDuplicates", null, true],
    ["flag", 19, "Hyperlinks.AutoTagCBC", null, true],
    ["flag", 20, "ImportOptions.AddSpaces", null, false],
    ["flag", 21, "ImportOptions.RemoveDashSpaces", null, false],
    ["choice", 23, "Word.UnknownCharacters", ["ignore", "asterisc", "hex"], 0],
    ["flag", 24, "Word.HanScriptAuto", null, true],
    ["radios", 26, "Word.HanScriptLanguage", HAN_LANGUAGES, 0],
  ],
  1035: [
    ["flag", 6, "WordPerfect.CBCForCourier", null, false],
    ["flag", 7, "WordPerfect.PreserveHardPageBreaks", null, true],
    ["flag", 8, "WordPerfect.CompressSkippedLines", null, true],
    ["flag", 9, "WordPerfect.MarkPrintPageBreaks", null, false],
    ["radios", 11, "WordPerfect.ParagraphStyle", ["None", "SkipLine", "NewlineTag", "SkipAndTag"], 1],
    ["hundredths", 16, "Wordperfect.Indent", null, 25],
    ["radios", 18, "WordPerfect.Units", ["Inches", "Centimeters"], 0],
  ],
  1036: [
    ["flag", 6, "Word.CBC", null, false],
    ["flag", 7, "Word.PreserveHardPageBreaks", null, true],
    ["flag", 8, "Word.PreserveSkippedLines", null, false],
    ["choice", 10, "Word.PrintPages", ["None", "Internal", "Scanned", "Publishers"], 0],
    ["flag", 11, "Word.BrailleFonts", null, false],
    ["flag", 12, "Word.AllowEmbeddedCodes", null, true],
    ["flag", 14, "Word.IgnoreBold", null, false],
    ["flag", 15, "Word.IgnoreItalics", null, false],
    ["flag", 16, "Word.IgnoreUnderline", null, false],
    ["flag", 17, "Word.IgnoreLanguageSwitches", null, true],
    ["typeform", 20, "Word.TypeformS"],
    ["typeform", 23, "Word.Typeform1"],
    ["typeform", 26, "Word.Typeform2"],
    ["typeform", 29, "Word.Typeform3"],
    ["typeform", 32, "Word.Typeform4"],
    ["typeform", 35, "Word.Typeform5"],
  ],
  // Global, File Locations. The two folders are kept as settings only: the browser's file pickers cannot be
  // started in a typed folder, and the autosaved documents are kept by the browser (IndexedDB), not in a folder.
  1060: [
    ["text", 7, "AutoSave.openPath", null, ""],
    ["text", 9, "AutoSave.savePath", null, ""],
    ["flag", 10, "AutoSave.Enabled", null, true],
    ["text", 12, "AutoSave.path", null, "[MYDOCS]\\BrailleCraft Autosaves"],
    ["seconds", 14, "AutoSave.Time", null, 300],
  ],
};

// The kinds a UEB typeform mapping of the Word Importer can be, and how the importer names each; a value (the text
// box after the kind's) follows the ones ending in ":".
const TYPEFORM_KINDS = [mark("(Unused)"), mark("Font Is"), mark("Font Contains"), mark("Highlight Is"), mark("Text Color Is"), mark("Drop Shadow"), mark("Outline")];
const TYPEFORM_NAMES = ["", "font:", "fontContains:", "highlight:", "textColor:", "dropShadow", "outline"];
const typeformEnabling = (d, id) => d.enable(id + 1, (TYPEFORM_NAMES[d.get(id)?.selectedIndex] ?? "").endsWith(":"));

const two = (n) => String(n).padStart(2, "0");

// The autosave time as File Locations shows it: whole minutes alone (300 is "5"), any other time as minutes and
// two-digit seconds (90 is "1:30").
const secondsText = (s) => (s % 60 === 0 ? String(s / 60) : `${Math.trunc(s / 60)}:${two(Math.abs(s % 60))}`);

// A time typed as "m:s" or as minutes alone, read as C's "%d:%d" and "%d" read it (text after the numbers is left);
// null when it starts with no number.
function parseSeconds(text) {
  const m = /^\s*([-+]?\d+)(?::\s*([-+]?\d+))?/.exec(text);
  return m ? Number(m[1]) * 60 + (m[2] === undefined ? 0 : Number(m[2])) : null;
}

// Global, File Locations: the autosave controls (11 to 14) only while Enable autosave (10) is checked, and OK only
// while it is unchecked or the time reads as more than no time, checked again on every change of the time.
function fileLocationsEnabling(d) {
  const update = () => {
    const on = d.checked(10);
    for (let id = 11; id <= 14; id++) d.enable(id, on);
    d.enable(1, !on || (parseSeconds(d.text(14)) ?? 0) > 0);
  };
  update();
  d.get(10)?.addEventListener("change", update);
  d.get(14)?.addEventListener("input", update);
}

// The samples of Global, Import Options (1037): a link in a page (11, its text not the address; the dialog's 16, its
// text the address) and what each is written as (13, 18) with the action chosen (7) and Remove Duplicates (8), which
// counts only with both the text and the address.
function hyperlinkSamples(d) {
  const address = "www.example.com";
  const text = tr("our site");
  d.setText(11, `<a href="${address}">${text}</a>`);
  const update = () => {
    const action = d.get(7)?.selectedIndex ?? 2;
    d.enable(8, action === 2);
    const written = (text, one) => (action === 0 ? address : action === 1 ? text : one ? address : `${text} (${address})`);
    d.setText(13, written(text, false));
    d.setText(18, written(address, d.checked(8)));
  };
  update();
  d.get(7)?.addEventListener("change", update);
  d.get(8)?.addEventListener("change", update);
}

// The dialog's controls set from the kept settings, or their defaults.
function restoreKept(d, kept) {
  const word = (key, words, dflt) => {
    const v = (store.get(key) ?? "").trim().toLowerCase();
    const i = words.findIndex((w) => w.toLowerCase() === v);
    return i >= 0 ? i : dflt;
  };
  for (const [kind, id, key, words, dflt] of kept) {
    const v = store.get(key);
    switch (kind) {
      case "flag":
        d.setChecked(id, v === null ? dflt : v.trim().toLowerCase() === "yes");
        break;
      case "choice": {
        const s = d.get(id);
        if (s) s.selectedIndex = word(key, words, dflt);
        break;
      }
      case "radios":
        d.setRadio(words.map((_, k) => id + k), word(key, words, dflt));
        break;
      case "text":
        d.setText(id, v ?? dflt);
        break;
      case "hundredths": {
        const n = v !== null && /^-?\d+$/.test(v.trim()) ? Number(v) : dflt;
        d.setText(id, `${Math.trunc(n / 100)}.${two(Math.abs(n % 100))}`);
        break;
      }
      case "seconds":
        d.setText(id, secondsText(v !== null && /^-?\d+$/.test(v.trim()) ? Number(v) : dflt));
        break;
      case "typeform": {
        const kept = (v ?? "").toLowerCase();
        const at = Math.max(0, TYPEFORM_NAMES.findIndex((n) => n && (n.endsWith(":") ? kept.startsWith(n.toLowerCase()) : kept === n.toLowerCase())));
        if (d.get(id)) d.get(id).selectedIndex = at;
        d.setText(id + 1, (v ?? "").slice(TYPEFORM_NAMES[at].length));
        typeformEnabling(d, id);
        break;
      }
    }
  }
}

// The dialog's controls written to the kept settings (on OK).
function saveKept(d, kept) {
  for (const [kind, id, key, words, dflt] of kept) {
    switch (kind) {
      case "flag":
        store.set(key, d.checked(id) ? "yes" : "no");
        break;
      case "choice": {
        const i = d.get(id)?.selectedIndex ?? -1;
        store.set(key, words[i >= 0 && i < words.length ? i : dflt]);
        break;
      }
      case "radios": {
        const i = d.radio(words.map((_, k) => id + k));
        store.set(key, words[i ?? dflt]);
        break;
      }
      case "text":
        store.set(key, d.text(id));
        break;
      case "hundredths": {
        // The number at the start of the text; what follows it is left ("1 cm" is 1).
        const x = Number.parseFloat(d.text(id));
        store.set(key, String(Number.isFinite(x) ? Math.round(x * 100) : dflt));
        break;
      }
      case "seconds":
        store.set(key, String(parseSeconds(d.text(id)) ?? dflt));
        break;
      case "typeform": {
        const name = TYPEFORM_NAMES[Math.max(0, d.get(id)?.selectedIndex ?? 0)];
        store.set(key, name + (name.endsWith(":") ? d.text(id + 1).trim() : ""));
        break;
      }
    }
  }
}

// With `focus`, focus starts in that control (its text selected) in place of the first one; with `third`, the
// dialog stands a third of the way down the room the window has below it, as the desktop program places
// Code List, Page Numbering, Shortcut Preferences and the learning step list.
async function showDialog(rid, { title, setup, onOk, memory, after, closes = [], focus, third } = {}) {
  const { dialog, form } = newDialog(title ?? DIALOGS[rid].title, `dlg${rid}`);
  // F1 in it opens its help page.
  dialog.dataset.rid = String(rid);
  const { controls, keys } = buildControls(rid, form);
  const d = dialogHelpers(controls);
  addButtons(rid, dialog, form, controls, onOk && (() => onOk(d)));
  // Buttons that close the dialog with their own id (the desktop program's closes_with).
  for (const id of closes) d.get(id)?.addEventListener("click", () => dialog.close(String(id)));
  wireKeys(dialog, () => keys);
  $("dialogs").append(dialog);
  const closed = closedPromise(dialog);
  setup?.(d);
  if (memory !== undefined) d.restore(store.json(`dialog.${rid}.${memory}`, null));
  // The settings kept between runs, over the dialog memory (spec 18 section 18.6).
  const kept = KEPT_SETTINGS[rid];
  if (kept) restoreKept(d, kept);
  after?.(d);
  dialog.showModal();
  if (third) placeThird(dialog);
  const start = focus !== undefined ? d.get(focus) : null;
  if (start) {
    start.focus();
    start.select?.();
  } else {
    focusFirst(form);
  }
  const result = await closed;
  if (result === "ok" && kept) saveKept(d, kept);
  if (result === "ok" && memory !== undefined) store.set(`dialog.${rid}.${memory}`, JSON.stringify(d.values()));
  return { result, d };
}

// A message box (the desktop program's message, yes_no, yes_no_cancel and ok_cancel): OK, or Yes and No, or Yes, No
// and Cancel, or OK and Cancel; Escape answers No, or Cancel when there is one. Answers "ok", "no" or "cancel".
async function messageBox(text, yesNo = false, cancel = false, okCancel = false, title = "BrailleCraft") {
  const { dialog, form } = newDialog(title, "message");
  dialog.setAttribute("role", "alertdialog");
  const p = document.createElement("p");
  p.className = "message";
  p.id = "message-text";
  p.textContent = tr(text);
  dialog.setAttribute("aria-describedby", p.id);
  form.append(p);
  const buttons = document.createElement("div");
  buttons.className = "buttons";
  const choices = okCancel ? [[tr("OK"), "ok"], [tr("Cancel"), "cancel"]] : !yesNo ? [[tr("OK"), "ok"]] : cancel ? [[tr("&Yes"), "ok"], [tr("&No"), "no"], [tr("Cancel"), "cancel"]] : [[tr("&Yes"), "ok"], [tr("&No"), "cancel"]];
  const keys = [];
  for (const [label, value] of choices) {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = plain(label);
    if (value === "ok") b.className = "default";
    b.addEventListener("click", () => dialog.close(value));
    const letter = mnemonic(label);
    if (letter) {
      b.dataset.mnemonic = letter;
      keys.push([letter, b]);
    }
    buttons.append(b);
  }
  // Alt+Y and Alt+N, as in the Windows program's message boxes.
  wireKeys(dialog, () => keys);
  form.append(buttons);
  $("dialogs").append(dialog);
  const closed = closedPromise(dialog);
  dialog.showModal();
  buttons.firstChild.focus();
  const answer = await closed;
  return cancel ? answer : answer === "ok";
}
const message = (text) => messageBox(text, false);
// The boxes titled "Note" and "Error" (the desktop program's note_box and error_box).
const noteBox = (text) => messageBox(text, false, false, false, mark("Note"));
const errorBox = (text) => messageBox(text, false, false, false, mark("Error"));

// A whole number field checked as a dialog checks one (an onOk): string 2644 when it is not a
// number, else `low` or `high` with the limit for %d when it is out of 1 ... 2147483647. On a failure the message is
// shown, the field gets focus with its text selected, and the dialog stays open.
// The number is read by the dialogs' whole-number rule (an optional "-" and digits, no spaces, no "+"), after the
// first `width` characters when a width is given.
async function checkNumber(d, field, low, high, width = 0) {
  const MAX = 0x7fffffff;
  const n = numberField(d.text(field), width);
  const text = n === null ? tr("The number entered is not valid.") : n < 1 ? tr(low).replace("%d", "1") : n > MAX ? tr(high).replace("%d", String(MAX)) : null;
  if (text === null) return true;
  await message(text);
  const el = d.get(field);
  el?.focus();
  el?.select?.();
  return false;
}
const yesNo = (text) => messageBox(text, true);
const okCancel = (text) => messageBox(text, false, false, true);
// A number field's number by the whole-number rule (bc_core::number_field), or null.
function numberField(text, width = 0) {
  if (core) return core.number_field(text, width) ?? null;
  const cut = width ? [...text].slice(0, width).join("") : text;
  return /^-?\d+$/.test(cut) ? Number(cut) : null;
}
// Yes, No or Cancel: true, false, or null for Cancel.
const yesNoCancel = async (text) => ({ ok: true, no: false })[await messageBox(text, true, true)] ?? null;

// The dialog a menu command opens: the one titled "Menu: Item".
function dialogFor(menuLabel, itemLabel) {
  const want = `${plain(menuLabel)}: ${plain(itemLabel)}`.replace(/\.\.\.$/, "").toLowerCase();
  for (const [rid, spec] of Object.entries(DIALOGS)) {
    if (!spec.panel && spec.title.replace(/\.\.\.$/, "").toLowerCase() === want) {
      return Number(rid);
    }
  }
  return null;
}

// ------------------------------------------------------------------ the embosser setup sheet

// The setup sheet (dialogs 10000 to 10004, spec 25 2d): `setup` shown, a changed copy answered on OK (null when
// cancelled). As spec 25 15 and 16 give, all four pages are made; a change of model fills the forms and
// the Device Settings and Advanced pages from the new model, makes the port list follow its ports, shows or hides the
// TranSend SE tab (only for a model with TranSend), and keeps the output, serial and TranSend SE values.
async function editSetup(setup, cat) {
  const lists = JSON.parse(core.setup_lists());
  const pages = [
    [10001, tr("General")],
    [10002, tr("Device Settings")],
    [10003, tr("TranSend SE")],
    [10004, tr("Advanced")],
  ];
  const title = tr`Embosser Setup - ${shownName(setup) || tr("Untitled Configuration")}`;
  const { dialog, form } = newDialog(title, "dlg10000");
  dialog.dataset.rid = "10000";
  const tablist = document.createElement("div");
  tablist.setAttribute("role", "tablist");
  tablist.setAttribute("aria-label", title);
  form.append(tablist);
  const built = [];
  const tabs = [];
  pages.forEach(([rid, name], i) => {
    const tab = document.createElement("button");
    tab.type = "button";
    tab.setAttribute("role", "tab");
    tab.id = `sheet-tab-${rid}`;
    tab.textContent = name;
    tablist.append(tab);
    tabs.push(tab);
    const panel = document.createElement("div");
    panel.setAttribute("role", "tabpanel");
    panel.id = `sheet-page-${rid}`;
    panel.className = "page";
    // F1 inside a tab opens that tab's page (help_map: Embosser Setup has one per tab).
    panel.dataset.rid = String(rid);
    panel.setAttribute("aria-labelledby", tab.id);
    tab.setAttribute("aria-controls", panel.id);
    form.append(panel);
    const { controls, keys } = buildControls(rid, panel);
    built.push({ panel, d: dialogHelpers(controls), keys });
    tab.addEventListener("click", () => showPage(i));
  });
  let current = 0;
  function showPage(i, focus = true) {
    current = i;
    tabs.forEach((t, k) => {
      t.setAttribute("aria-selected", String(k === i));
      t.tabIndex = k === i ? 0 : -1;
      built[k].panel.hidden = k !== i;
    });
    if (focus) tabs[i].focus();
  }
  // The tabs pattern: arrows, Home and End move between pages; Ctrl+PageDown and Ctrl+PageUp anywhere in the sheet.
  // A tab taken away (TranSend SE for a model without it) is passed over.
  const shownTabs = () => tabs.map((t, k) => k).filter((k) => !tabs[k].hidden);
  const step = (by) => {
    const shown = shownTabs();
    const at = Math.max(0, shown.indexOf(current));
    showPage(shown[(at + by + shown.length) % shown.length]);
  };
  tablist.addEventListener("keydown", (e) => {
    const shown = shownTabs();
    const moves = { ArrowRight: () => step(1), ArrowLeft: () => step(-1), Home: () => showPage(shown[0]), End: () => showPage(shown.at(-1)) };
    if (moves[e.key]) {
      e.preventDefault();
      moves[e.key]();
    }
  });
  dialog.addEventListener("keydown", (e) => {
    if (e.ctrlKey && (e.key === "PageDown" || e.key === "PageUp")) {
      e.preventDefault();
      step(e.key === "PageDown" ? 1 : -1);
    }
  });
  // Shows or takes away the TranSend SE tab; its page keeps its values either way (spec 25 15.1 and 15.4).
  const setTranSendTab = (on) => {
    tabs[2].hidden = !on;
    if (!on && current === 2) showPage(0, false);
  };
  const sheetControls = new Map();
  const general = built[0].d;
  const device = built[1].d;
  const advanced = built[3].d;
  const transend = built[2].d;
  const fill = (s, models) => fillSheet(general, device, advanced, s, cat, lists, models);
  // The sheet places Configuration location (8, 9) and Default Form (10, 11) at the same spot and shows
  // Configuration location (audit print-emboss E10); the setup's form follows its model.
  general.hide(10);
  general.hide(11);
  fill(setup, true);
  fillTranSend(transend, setup, lists);
  const hasModel = () => !(general.selected(5) ?? "(").startsWith("(");
  setTranSendTab(cat.flag(setup.model, "TranSend"));
  // The model prints only through its system printer driver: the Tiger driver out of Legacy Mode (spec A17.6).
  const printerOnly = () =>
    hasModel() && cat.setup_driver(general.selected(5), device.checked(24)) === "Emb_TigerEmbosserDriver";
  showGeneral(general, hasModel(), printerOnly());
  // The Device Settings groups shown again for the model, version and escape codes now chosen.
  const refreshDevice = () => {
    const model = hasModel() ? general.selected(5) : "";
    showDevice(device, cat, model, chosenVersion(device, cat, model), device.checked(6));
  };
  device.get(5).addEventListener("change", refreshDevice);
  device.get(6).addEventListener("change", refreshDevice);
  // The output controls follow the output, the port, the baud rate and Initialize Serial Port.
  const refreshOutput = () => {
    showOutput(general, advanced, hasModel(), printerOnly());
    paceOhtsuki(general, advanced, cat);
  };
  refreshOutput();
  for (const cid of [...OUTPUTS, 17, 21, 23]) general.get(cid)?.addEventListener("change", refreshOutput);
  // Send custom codes and Send one character at a time turn their fields on and off.
  for (const cid of [5, 20]) advanced.get(cid).addEventListener("change", () => showAdvanced(advanced));
  // Leave ET Speaks On goes with Manage ET Speaks.
  device.get(7).addEventListener("change", () => {
    device.setChecked(8, device.checked(7));
    device.enable(8, device.checked(7));
  });
  // Leaving a margin field holds both margins to their ranges; the range beside each field describes it.
  for (const cid of [27, 30]) {
    device.get(cid + 1).id = `dlg10002-c${cid + 1}`;
    device.get(cid).setAttribute("aria-describedby", `dlg10002-c${cid + 1}`);
    device.get(cid).addEventListener("blur", () => {
      const model = hasModel() ? general.selected(5) : "";
      showMargins(device, cat, model, ...cat.kept_margins(model, device.text(27), device.text(30)));
    });
  }
  // Legacy Mode: out of it the output becomes Send to Printer again; Write to Port and Write to File are made usable
  // or not only when the sheet opens or the model changes (spec A17.6).
  device.get(24)?.addEventListener("change", refreshOutput);
  // The setup's paper, which follows its model.
  let shownForm = setup.form;
  // The setup the pages show for model `model` (whose forms the form list holds), over `base` for what no page shows.
  const readSheet = (base, model) => {
    const s = structuredClone(base);
    s.model = model;
    s.form = shownForm;
    s.name = general.text(7).trim();
    s.all_users = general.selected(9) === LOCATIONS[1];
    const out = general.radio(OUTPUTS);
    s.output =
      out === 0
        ? { Printer: general.selected(16) ?? "" }
        : out === 2
          ? { File: general.text(18).trim() }
          : out === 3
          ? { Network: { host: general.text(34).trim(), port: core.network_port(general.text(36)) ?? 9100 } }
          : // With no port chosen (the list made again for a new model) the port stored before is kept (spec 25 16.3).
            { Port: general.selected(17) ?? base.output.Port ?? portList(cat, model)[0] ?? "" };
    s.serial_init = general.checked(21);
    s.baud = Number(general.selected(23)) || s.baud;
    s.parity = general.chosenIn(25, lists.parities) ?? s.parity;
    s.data_bits = Number(general.selected(27)) || s.data_bits;
    s.stop_bits = Number(general.selected(29)) || s.stop_bits;
    s.handshaking = general.chosenIn(31, lists.handshaking) ?? s.handshaking;
    s.version = chosenVersion(device, cat, model);
    s.escape_codes = device.checked(6);
    s.et_speaks_manage = device.checked(7);
    s.et_speaks_on = device.checked(8);
    s.seek_top_of_form = device.checked(9);
    s.tiger_legacy = device.checked(24);
    s.separate_graphics = (device.checked(10) ? 1 : 0) | (device.checked(11) ? 2 : 0);
    s.interpoint_enabled = device.checked(34);
    s.encoding = device.selected(37) ?? s.encoding;
    s.high_punctuation = device.chosenIn(39, lists.cases) === 1;
    s.upper_case = device.chosenIn(41, lists.cases) === 1;
    s.reverse_order = device.checked(44);
    s.vshift = device.chosenIn(46, VSHIFTS) ?? s.vshift ?? 0;
    const [left, right] = cat.kept_margins(model, device.text(27), device.text(30));
    const kept = (c) => (c === 27 ? left : c === 30 ? right : device.text(c));
    s.z_fold = device.checked(52);
    // Page 1 facing down, the serial number, the separator sheet and binding signatures, as 1 or 0.
    s.device_other = [
      ...JSON.parse(core.clamp_device_numbers(JSON.stringify([16, 21, 23, 27, 30, 33, 43].map((c) => [c, kept(c)])))),
      ...[12, 13, 14, 19].map((c) => [c, device.checked(c) ? "1" : "0"]),
      [18, device.chosenIn(18, lists.spacings) === 1 ? "1" : "0"],
    ];
    s.custom_codes = advanced.checked(5);
    s.start_codes = advanced.text(7);
    s.end_codes = advanced.text(9);
    s.end_of_line = advanced.chosenIn(12, lists.lineEnds) ?? 0;
    s.end_of_page = advanced.chosenIn(14, lists.pageEnds) ?? (base.end_of_page === 6 ? 6 : 0);
    s.eol_on_full_line = advanced.checked(15);
    s.eop_on_full_page = advanced.checked(16);
    s.pad_lines = advanced.checked(17);
    s.prompt_new_sheet = advanced.checked(18);
    s.one_at_a_time = advanced.checked(20);
    s.text_delay = Math.max(0, advanced.number(22) ?? 0);
    s.control_delay = Math.max(0, advanced.number(24) ?? 0);
    // Kept across a change of model (spec 25 15.4), so read whether the tab shows or not.
    readTranSend(transend, s, lists);
    return s;
  };
  // The port list is made again only when the model's ports differ, and then nothing in it is chosen (spec 25 16.1).
  let lastPorts = JSON.stringify(portList(cat, setup.model));
  // The model the pages show (the form list holds its forms).
  let shownModel = setup.model;
  general.get(5).addEventListener("change", () => {
    const model = hasModel() ? general.selected(5) : "";
    if (model) {
      // The setup as the pages show it, changed to the new model (spec 25 18.3).
      const shown = readSheet(setup, shownModel);
      const now = JSON.parse(cat.with_model(JSON.stringify(shown), model, european()));
      fill(now, false);
      shownForm = now.form;
      shownModel = model;
    }
    const ports = portList(cat, model);
    if (JSON.stringify(ports) !== lastPorts) {
      general.setItems(17, ports, -1);
      lastPorts = JSON.stringify(ports);
    }
    showGeneral(general, !!model, printerOnly());
    refreshOutput();
    setTranSendTab(!!model && cat.flag(model, "TranSend"));
    refreshDevice();
  });
  let answer = null;
  addButtons(10000, dialog, form, sheetControls, async () => {
    const model = general.selected(5) ?? "";
    if (model.startsWith("(")) {
      await message("Please select an embosser model.");
      return false;
    }
    const wrong = general.radio(OUTPUTS) === 3 && core.network_setup_error(general.text(34), general.text(36));
    if (wrong) {
      await message(wrong);
      return false;
    }
    const s = readSheet(setup, model);
    const unversioned = cat.version_missing(JSON.stringify(s));
    if (unversioned) {
      await message(unversioned);
      showPage(1, false);
      device.get(5).focus();
      return false;
    }
    const name = core.kept_setup_name(JSON.stringify(s), setupNames().filter((n) => n !== shownName(setup)));
    if (name === undefined) {
      await message(tr`You already have a configuration named "${shownName(s)}".  Please give a different name.`);
      return false;
    }
    answer = { ...s, name };
    return true;
  });
  wireKeys(dialog, () => built[current].keys);
  $("dialogs").append(dialog);
  const closed = closedPromise(dialog);
  showPage(0, false);
  dialog.showModal();
  focusFirst(built[0].panel);
  return (await closed) === "ok" ? answer : null;
}

// The General page's output buttons, as in the desktop program: Send to Printer, Write to Port, Write to File and Send
// to Network (plan line D11, BrailleCraft's own).
const OUTPUTS = [13, 14, 15, 32];

// The port of a Bluetooth embosser: the browser's own chooser lists the paired devices with a serial service, so one
// entry stands for them all.
const BLUETOOTH_PORT = "Bluetooth";

// The ports the Write to Port list holds for `model`: the model's own, and Bluetooth for one that takes a serial port,
// where the browser has Web Serial.
function portList(cat, model) {
  const ports = [...cat.ports(model)];
  return "serial" in navigator && ports.includes("com1") ? [...ports, BLUETOOTH_PORT] : ports;
}

// Page 10001 with or without a model, as the desktop program sets it when the sheet opens and on a change of model
// (spec 25 15.3, spec A17.6): with none, every control below the model choice is greyed; with one, the setup name,
// the configuration location and the form (6, 7, 10 to 13) are usable again, and Write to Port, Write to File and Send
// to Network (14, 15, 32) unless the model prints only through its printer driver.
function showGeneral(general, hasModel, printerOnly = false) {
  if (!hasModel) {
    for (let cid = 6; cid <= 36; cid++) general.enable(cid, false);
    return;
  }
  for (const cid of [6, 7, 10, 11, 12, 13]) general.enable(cid, true);
  general.enable(14, !printerOnly);
  general.enable(15, !printerOnly);
  general.enable(32, !printerOnly);
}

// The output controls for the output now chosen (spec 25 16.3), as in the desktop program: only the chosen output's
// own field is usable; the Serial group and Initialize Serial Port only for a port beginning "com", the serial
// settings only while it is checked; Advanced's Send one character at a time (20) only for a port or a file.
function showOutput(general, advanced, hasModel, printerOnly = false) {
  // A model that prints only through its system printer driver (the driver table marks the Tiger driver alone, out
  // of Legacy Mode) is sent to a printer: the output becomes Send to Printer (spec A17.6, audit print-emboss E12).
  if (hasModel && printerOnly && general.radio(OUTPUTS) !== 0) general.setRadio(OUTPUTS, 0);
  const kind = hasModel ? general.radio(OUTPUTS) : null;
  general.enable(16, kind === 0);
  general.enable(17, kind === 1);
  general.enable(18, kind === 2);
  general.enable(19, kind === 2);
  for (let cid = 33; cid <= 36; cid++) general.enable(cid, kind === 3);
  const serial = kind === 1 && (general.selected(17) ?? "").startsWith("com");
  general.enable(20, serial);
  general.enable(21, serial);
  for (let cid = 22; cid <= 31; cid++) general.enable(cid, serial && general.checked(21));
  advanced.enable(20, kind !== null && kind !== 0);
  showAdvanced(advanced);
}

// The Advanced page's fields that depend on a check box: the start and end codes on Send custom codes (5), the delays
// on Send one character at a time (20), itself usable.
function showAdvanced(advanced) {
  for (let cid = 6; cid <= 9; cid++) advanced.enable(cid, advanced.checked(5));
  const paced = advanced.checked(20) && !advanced.get(20).disabled;
  for (let cid = 21; cid <= 24; cid++) advanced.enable(cid, paced);
}

// An Ohtsuki on a port or a file is sent one character at a time (bc_core::emboss_sheet::ohtsuki_pace), when the sheet
// opens and after a change of the model, the output or the baud rate.
function paceOhtsuki(general, advanced, cat) {
  const kind = general.radio(OUTPUTS);
  if (kind !== 1 && kind !== 2) return;
  const output = kind === 1 ? { Port: general.selected(17) ?? "" } : { File: "" };
  const now = Math.max(0, advanced.number(24) ?? 0);
  const delay = cat.ohtsuki_delay(general.selected(5) ?? "", JSON.stringify(output), Number(general.selected(23)) || 9600, now);
  if (delay === undefined) return;
  advanced.setChecked(20, true);
  advanced.setText(24, String(delay));
  showAdvanced(advanced);
}

// The margin rows of Device Settings: the left margin's label, the two fields and the ranges beside them.
function showMargins(device, cat, model, left, right) {
  const m = JSON.parse(cat.margins(model, left, right));
  if (!m) return;
  device.setText(26, tr(m.label));
  device.setText(27, m.left);
  device.setText(28, m.left_range);
  device.setText(30, m.right);
  device.setText(31, m.right_range);
}

// The TranSend SE page (sheet page 10003) showing `s` (spec 25 section 14). A browser cannot list the system's
// printers or fonts, so lists 6 and 8 hold the setup's own ink printer and font (web build); the printer choice, the
// font size and the two ink adjustments are as in the desktop program.
function fillTranSend(d, s, lists) {
  d.setItems(5, lists.transendFilters, Math.min(s.transend_filter, 2));
  d.setItems(6, s.ink_printer ? [s.ink_printer] : [], 0);
  d.setItems(8, s.interline_font ? [s.interline_font] : [], 0);
  d.setRadio([10, 11, 12], Math.min(s.transend_font_size, 2));
  d.setText(15, String(s.ink_adjust_h));
  d.setText(17, String(s.ink_adjust_v));
}

// The TranSend SE page's values read into `s`: a list with nothing chosen leaves the value as it was; an adjustment
// that is not a whole number is stored as 0, as in the desktop program.
function readTranSend(d, s, lists) {
  s.transend_filter = d.chosenIn(5, lists.transendFilters) ?? s.transend_filter;
  s.ink_printer = d.selected(6) ?? s.ink_printer;
  s.interline_font = d.selected(8) ?? s.interline_font;
  s.transend_font_size = d.radio([10, 11, 12]) ?? s.transend_font_size;
  s.ink_adjust_h = d.number(15) ?? 0;
  s.ink_adjust_v = d.number(17) ?? 0;
}

// Shows setup `s` on the sheet's pages. `models` is set when the sheet opens: the model list, the setup name and the
// output are filled only then, because a change of model leaves them as they are (spec 25 15.3);
// the forms, the serial settings and the other pages are filled each time.
function fillSheet(general, device, advanced, s, cat, lists, models) {
  if (models) {
    const names = [mark("(Please select a model)"), ...cat.names()];
    general.setItems(5, names, Math.max(0, names.indexOf(s.model)));
    general.setText(7, s.name);
    // A browser cannot list the system's printers, so the printer list holds the setup's own printer when it has
    // one (web build); no other entry is added to this list (spec 25 14.6).
    const [kind, value] = Object.entries(s.output)[0];
    general.setItems(16, kind === "Printer" && value ? [value] : [], 0);
    general.setRadio(OUTPUTS, ["Printer", "Port", "File", "Network"].indexOf(kind));
    if (kind === "File") general.setText(18, value);
    if (kind === "Network") general.setText(34, value.host);
    general.setText(36, String(kind === "Network" ? value.port : 9100));
    // The model's ports (spec 25 16.1): with Write to Port the setup's port is chosen, else LPT1, either found without
    // regard to case; one not listed gives the first port.
    const ports = portList(cat, s.model);
    const want = (kind === "Port" ? value : "LPT1").toLowerCase();
    const at = ports.findIndex((p) => p.toLowerCase() === want);
    general.setItems(17, ports, at >= 0 ? at : ports.length ? 0 : -1);
  }
  // The serial settings: a change of model gives the new model's, apart from parity and Initialize Serial Port
  // (spec 25 18.3).
  general.setChecked(21, s.serial_init);
  general.setItems(23, lists.bauds, lists.bauds.indexOf(String(s.baud)));
  general.setItems(25, lists.parities, Math.min(s.parity, 3));
  general.setItems(27, ["7", "8"], s.data_bits === 8 ? 1 : 0);
  general.setItems(29, ["1", "2"], s.stop_bits === 2 ? 1 : 0);
  general.setItems(31, lists.handshaking, Math.min(s.handshaking, 2));
  const forms = JSON.parse(cat.forms(s.model));
  general.setItems(11, forms.map((f) => f.name), forms.findIndex((f) => f.id === s.form));
  general.enable(11, forms.length > 0);
  general.setItems(9, LOCATIONS, s.all_users ? 1 : 0);
  // Device settings: the version list holds the model's own versions.
  const versions = JSON.parse(cat.version_list(s.model));
  device.setItems(5, versions.items, versions.single || s.version === 0 ? 0 : Math.max(0, s.version - versions.first) + 1);
  device.setChecked(6, s.escape_codes);
  device.setChecked(7, !!s.et_speaks_manage);
  device.setChecked(8, !!s.et_speaks_on);
  device.setChecked(9, s.seek_top_of_form);
  device.setChecked(24, !!s.tiger_legacy);
  // Force new page before and after graphics: SeparateGraphics bits 1 and 2 (the model's until the page is kept).
  const separate = s.separate_graphics ?? Math.min(3, Math.max(0, cat.number(s.model, "SeparateGraphics")));
  device.setChecked(10, (separate & 1) !== 0);
  device.setChecked(11, (separate & 2) !== 0);
  device.setChecked(34, s.interpoint_enabled);
  let encodings = cat.encodings(s.model);
  if (!encodings.length) encodings = ["North American English"];
  device.setItems(37, encodings, Math.max(0, encodings.indexOf(s.encoding)));
  device.setItems(39, lists.cases, s.high_punctuation ? 1 : 0);
  device.setItems(41, lists.cases, s.upper_case ? 1 : 0);
  device.setChecked(44, s.reverse_order);
  device.setItems(46, VSHIFTS, Math.min(s.vshift ?? 0, 4));
  device.setChecked(52, s.z_fold);
  // The page's other fields as the setup has them; one it does not hold is empty (spec 25 18.3).
  const other = (cid) => s.device_other.find(([c]) => c === cid)?.[1] ?? "";
  for (const cid of [16, 21, 23, 27, 30, 33, 43]) device.setText(cid, other(cid));
  showMargins(device, cat, s.model, other(27), other(30));
  for (const cid of [12, 13, 14, 19]) device.setChecked(cid, Number(other(cid)) > 0);
  device.setItems(18, lists.spacings, other(18) === "1" ? 1 : 0);
  showDevice(device, cat, s.model, s.version, s.escape_codes);
  advanced.setChecked(5, s.custom_codes);
  advanced.setText(7, s.start_codes);
  advanced.setText(9, s.end_codes);
  advanced.setItems(12, lists.lineEnds, Math.min(s.end_of_line, 2));
  // Control-R (6, the Elekul 03) is not in the list: nothing is chosen, and it is kept.
  advanced.setItems(14, lists.pageEnds, s.end_of_page < 6 ? s.end_of_page : -1);
  advanced.setChecked(15, s.eol_on_full_line);
  advanced.setChecked(16, s.eop_on_full_page);
  advanced.setChecked(17, s.pad_lines);
  advanced.setChecked(18, s.prompt_new_sheet);
  advanced.setChecked(20, s.one_at_a_time);
  advanced.setText(22, String(s.text_delay));
  advanced.setText(24, String(s.control_delay));
}

// The General page's Configuration location choices, in their order; the second is the setup's all_users.
const LOCATIONS = [mark("Current user"), mark("All users on this computer")];

// The version number chosen in the Device Settings version list (5), filled for `model`.
function chosenVersion(device, cat, model) {
  const { items, first, single } = JSON.parse(cat.version_list(model));
  const place = Math.max(0, items.indexOf(device.selected(5)));
  return single ? first : place === 0 ? 0 : place + first - 1;
}

// The Interpoint 55 VSHIFT list (46): Auto Rotate, then a shift of 0 to 3 dot rows (setup vshift 0 to 4).
const VSHIFTS = [mark("Auto Rotate"), "0", "1", "2", "3"];

// The Device Settings page (spec 25, resource 10002; the desktop program's show_device):
// one group of controls per embosser driver at the same places, only the model's driver's group shown; the margin
// rows, the interpoint box and the encoding rows by the driver and by whether escape codes are in use; the Braillo
// rows by the model's SubModel number (15 to 18 for 1, 4, 5, 6 and 10; 19 to 23 for 9 and 11).
function showDevice(device, cat, model, version, escapes) {
  const driver = model ? cat.driver(model) : "";
  const index = driver === "Emb_IndexEmbosserDriver";
  const enabling = driver === "Emb_EnablingEmbosserDriver";
  const braillo = driver === "Emb_BrailloEmbosserDriver";
  const tiger = driver === "Emb_TigerEmbosserDriver";
  const elekul = driver === "Emb_ElekulEmbosserDriver";
  const flag = (k) => !!model && cat.flag(model, k);
  const inUse = flag("UsingEscapeCodes") || escapes;
  let margins, interpoint, encoding;
  if (tiger || elekul) [margins, interpoint, encoding] = [false, false, false];
  else if (index) [margins, interpoint, encoding] = [version < 4, true, true];
  else if (enabling) [margins, interpoint, encoding] = [!escapes, !escapes, true];
  else if (braillo) [margins, interpoint, encoding] = [false, false, true];
  else [margins, interpoint, encoding] = [!inUse, !inUse, true];
  const rows = margins && !!model;
  const sub = (set) => !!model && set.includes(cat.number(model, "SubModel"));
  const groups = [
    [4, 5, index],
    [6, 6, enabling],
    [7, 11, enabling && inUse],
    [12, 14, braillo],
    [15, 18, braillo && sub([1, 4, 5, 6, 10])],
    [19, 23, braillo && sub([9, 11])],
    [24, 24, tiger],
    [25, 25, margins],
    [26, 28, rows && !flag("NoLeftMargin")],
    [29, 31, rows && !flag("NoRightMargin")],
    [32, 33, rows && !flag("NoTopMargin")],
    [34, 34, interpoint],
    [35, 41, encoding],
    [42, 51, elekul],
    [52, 52, index],
  ];
  for (const [first, last, on] of groups) for (let cid = first; cid <= last; cid++) device.show(cid, on);
  for (let cid = 6; cid <= 31; cid++) device.enable(cid, !!model);
  device.enable(7, inUse && flag("ETSpeaks"));
  device.enable(8, inUse && flag("ETSpeaks") && device.checked(7));
  device.enable(9, inUse && flag("AllowSeekTOF"));
  device.enable(34, flag("CanDoInterpoint"));
  device.enable(52, flag("IndexZfold"));
}

// ------------------------------------------------------------------ Embosser Setup (dialog 1032)

const NO_EMBOSSER = mark("(No Target Embosser)");

function setupForms(cat, name) {
  const setup = name && loadSetup(name);
  return setup ? JSON.parse(cat.forms(setup.model)) : [];
}

function fillSetupList(d, selected) {
  const names = [NO_EMBOSSER, ...setupNames()];
  d.setItems(7, names, Math.max(0, names.indexOf(selected)));
}

// The form box sorts its items, so they go in sorted and the choice is found by text.
function fillSetupForms(d, cat, form) {
  const name = d.selected(7);
  const forms = setupForms(cat, name === NO_EMBOSSER ? "" : name);
  const names = forms.map((f) => f.name).sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
  const chosen = forms.find((f) => f.id === form)?.name;
  // With no target the page's own form is shown, greyed.
  if (names.length) d.setItems(13, names, Math.max(0, names.indexOf(chosen)));
  else d.setItems(13, form ? [core.formName(form)] : [], form ? 0 : -1);
}

// What applies to the setup chosen (spec 25 section 12): the form and the margins, Modify and Remove (Global) with a
// target only; Emboss in Interpoint and Interline Print when its embosser can and the setup says so, else cleared.
function applySetupTarget(d, cat, global) {
  const name = d.selected(7);
  const setup = name && name !== NO_EMBOSSER ? loadSetup(name) : null;
  const flag = (key) => !!setup && cat.flag(setup.model, key);
  for (const id of [12, 13, 18, 19, 20, 21]) d.enable(id, !!setup);
  for (const id of [9, 10]) d.enable(id, !!setup && global);
  const interpoint = flag("CanDoInterpoint") && setup.interpoint_enabled;
  const interline = flag("Interline") || (flag("TranSend") && !!setup.ink_printer?.trim());
  for (const [id, on] of [[22, interpoint], [24, interline]]) {
    d.enable(id, on);
    if (!on) d.setChecked(id, false);
  }
}

// Embosser Setup's page block ({ layout, cells, lines }) as its fields hold it, `form` its paper.
function readBlock(d, form, base) {
  const field = (cid, current) => {
    const n = d.number(cid);
    return n !== null && n >= 0 ? n : current;
  };
  const layout = {
    ...base.layout,
    form,
    top_margin: field(19, base.layout.top_margin),
    binding: field(21, base.layout.binding),
    interpoint: d.checked(22),
    banner: d.checked(23),
    interline: d.checked(24) ? 1 : 0,
  };
  return { layout, cells: field(15, base.cells), lines: field(17, base.lines) };
}

function showBlock(d, b) {
  d.setText(15, String(b.cells));
  d.setText(17, String(b.lines));
  d.setText(19, String(b.layout.top_margin));
  d.setText(21, String(b.layout.binding));
  d.setChecked(22, b.layout.interpoint);
  d.setChecked(23, b.layout.banner);
  d.setChecked(24, b.layout.interline !== 0);
}

// The setup chosen in the list, null for no target.
const chosenSetup = (d) => (d.selected(7) && d.selected(7) !== NO_EMBOSSER ? loadSetup(d.selected(7)) : null);

// Document / Global: Embosser Setup (dialog 1032, spec 25 section 2b). Document: the document's setup and its
// embosser page layout. Global: the default setup and the layout new documents take; New, Modify Embosser and
// Remove (Global only) open the setup sheet and change the kept setups.
async function embosserSetup(global) {
  const cat = await embossers();
  if (!cat) {
    await message("The embosser models were not found.");
    return;
  }
  const [defLayout, defCells, defLines] = defaultLayout();
  const [setupName, layout, cells, lines] = global
    ? [defaultSetup(), defLayout, defCells, defLines]
    : // A braille document shows its own cells and lines; a print document the default layout's.
      [doc.embosser, doc.layout, doc.kind === "braille" ? doc.cells : defCells, doc.kind === "braille" ? doc.lines : defLines];
  let chosen = null;
  // The setup whose page is in the fields (empty for "(No Target Embosser)"), that page as it was put there, and the
  // page a choice of no setup, or in Document mode of any setup, starts from.
  const shown = { setup: "", page: null, start: { layout: { ...layout }, cells, lines } };
  // The block as the dialog opened, corrected to its setup; the reformatting question compares with it on OK.
  let opened = null;
  // `how` (the catalog's fit_block, page_of_form or page_on) applied to a page for the setup chosen.
  const onChoice = (d, how, page) => {
    const s = chosenSetup(d);
    return JSON.parse(cat[how](s ? JSON.stringify(s) : "", JSON.stringify(page)));
  };
  // The page of the setup now chosen put into the fields: in Global mode the setup's own, in Document mode the
  // document's, corrected to the setup; the form box, and what is enabled, follow the choice.
  const showSetupPage = (d) => {
    const s = chosenSetup(d);
    shown.page = onChoice(d, "page_on", (global && s?.page) || shown.start);
    shown.setup = s ? shownName(s) : "";
    fillSetupForms(d, cat, shown.page.layout.form);
    showBlock(d, shown.page);
    applySetupTarget(d, cat, global);
  };
  // The page in the fields, on the paper shown there; with "(No Target Embosser)" the paper stays the block's own (spec
  // 25 12.1).
  const typedPage = (d) => {
    const form = chosenSetup(d) && setupForms(cat, d.selected(7)).find((f) => f.name === d.selected(13))?.id;
    return readBlock(d, form || shown.page.layout.form, shown.page);
  };
  // The page in the fields kept with the setup it is for (Global mode only).
  const keepPage = (page) => {
    if (!global) return;
    const s = shown.setup && loadSetup(shown.setup);
    if (s) s.page = page;
    else shown.start = page;
  };
  beginSetupChanges(cat);
  let result;
  try {
    ({ result } = await showDialog(1032, {
      title: global ? tr("Global: Embosser Setup") : undefined,
      setup(d) {
        fillSetupList(d, setupName);
        showSetupPage(d);
        opened = shown.page;
        // Another paper gives the page the lines and cells it is meant for.
        d.get(13).addEventListener("change", () => {
          shown.page = onChoice(d, "page_of_form", typedPage(d));
          showBlock(d, shown.page);
        });
        // The setup shown before is the one the fields belong to: its paper is found among its own forms.
        d.get(7).addEventListener("change", () => {
          const before = shown.setup && loadSetup(shown.setup);
          const form = before && JSON.parse(cat.forms(before.model)).find((f) => f.name === d.selected(13))?.id;
          keepPage(readBlock(d, form || shown.page.layout.form, shown.page));
          showSetupPage(d);
        });
        if (!global) {
          [8, 9, 10].forEach((b) => d.hide(b));
          return;
        }
        const sheet = async (modify) => {
          const old = modify ? chosenSetup(d) : null;
          if (modify && !old) return;
          keepPage(typedPage(d));
          const s = structuredClone(old) ?? JSON.parse(cat.new_setup("", european()));
          const changed = await editSetup(s, cat);
          if (changed) {
            if (old) {
              setupChanges[setupChanges.indexOf(old)] = changed;
            } else {
              changed.page = JSON.parse(cat.new_page(JSON.stringify(changed)));
              setupChanges.push(changed);
            }
            fillSetupList(d, shownName(changed));
            showSetupPage(d);
          }
          d.get(modify ? 9 : 8).focus();
        };
        d.get(8).addEventListener("click", () => sheet(false));
        d.get(9).addEventListener("click", () => sheet(true));
        d.get(10).addEventListener("click", async () => {
          const gone = chosenSetup(d);
          if (!gone) return;
          const name = shownName(gone);
          const text =
            setupNames().length === 1
              ? tr`Are you sure you want to remove embosser configuration "${name}"?  This is currently your only configuration; you will need to create another one before you can emboss.`
              : tr`Are you sure that you want to remove embosser configuration "${name}"?`;
          if (await yesNo(text)) {
            setupChanges.splice(setupChanges.indexOf(gone), 1);
            fillSetupList(d, NO_EMBOSSER);
            showSetupPage(d);
          }
          d.get(10).focus();
        });
      },
      async onOk(d) {
        const name = d.selected(7) === NO_EMBOSSER ? "" : d.selected(7) ?? "";
        // OK corrects the block to the setup: values it had to change are shown in message 3771 with the dialog kept
        // open; otherwise in Document mode cells or lines unlike the document's ask question 3773 first.
        const typed = typedPage(d);
        const fitted = onChoice(d, "fit_block", typed);
        const table = core.embosser_change_table(JSON.stringify(typed), JSON.stringify(fitted), true);
        if (table) {
          await message(tr`BrailleCraft has updated desired document settings to fit the selected page size.${table}`);
          showBlock(d, fitted);
          return false;
        }
        if (!global) {
          const change = core.embosser_change_table(JSON.stringify(opened), JSON.stringify(fitted), false);
          if (change && !(await okCancel(tr`Your document will be reformatted.${change}`))) return false;
        }
        keepPage(fitted);
        chosen = { name, layout: fitted.layout, cells: fitted.cells, lines: fitted.lines };
        return true;
      },
    }));
  } finally {
    endSetupChanges(global && result === "ok" && !!chosen);
  }
  if (result !== "ok" || !chosen) {
    return;
  }
  if (global) {
    setDefaultSetup(chosen.name);
    saveDefaultLayout(chosen.layout, chosen.cells, chosen.lines);
    return;
  }
  doc.embosser = chosen.name;
  doc.layout = chosen.layout;
  if (doc.kind === "braille") {
    doc.cells = chosen.cells;
    doc.lines = chosen.lines;
  } else {
    doc.embPage = [chosen.cells, chosen.lines];
  }
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

// At start-up, Global, Embosser Setup when no embosser is set up (spec 25 section 11).
async function embosserSetupAtStart() {
  if (setupNames().length === 0) {
    await embosserSetup(true);
    editor.focus();
  }
}

// ------------------------------------------------------------------ page ranges (File Print and File Emboss)

const PRINT_RANGE = [9, 10, 11, 12, 14];
const EMBOSS_RANGE = [9, 10, 11, 12, 13];

// All chosen, and the two range fields enabled only with the page numbers and page sequence numbers radios.
function wirePageRange(d, radios, fields) {
  d.setRadio(radios, 0);
  d.enable(fields[0], false);
  d.enable(fields[1], false);
  // The two fields sit beside their radio buttons and have no label of their own: each is named
  // by its radio button.
  d.get(fields[0]).setAttribute("aria-label", d.get(radios[3]).closest("label").textContent);
  d.get(fields[1]).setAttribute("aria-label", d.get(radios[4]).closest("label").textContent);
  radios.forEach((r, i) =>
    d.get(r).addEventListener("change", () => {
      d.enable(fields[0], i === 3);
      d.enable(fields[1], i === 4);
    }),
  );
}

async function copiesField(d, cid) {
  const n = d.number(cid);
  if (n !== null && n >= 1) {
    return n;
  }
  await message("You must print or emboss at least 1 copy, or press Cancel to avoid printing any.");
  return null;
}

// The pages the page range group asks for ({ pages: indexes, -1 for a blank page; text: the selection's own text
// when Selection lays it out as a document of its own, else null }), or null when a message was shown and the
// dialog stays open; the caret and the selection are the editor's as the dialog opened.
async function chosenPages(d, radios, fields, braille, caret, from, to) {
  const count = core.page_count(editorText(), doc.cells, doc.lines, braille);
  const pageOf = (pos) => core.page_of(editorText(), doc.cells, doc.lines, braille, Math.max(0, pos));
  let range;
  switch (d.radio(radios) ?? 0) {
    case 0:
      range = { kind: "pages", pages: [...Array(count).keys()] };
      break;
    case 1:
      range = { kind: "pages", pages: [pageOf(caret) - 1] };
      break;
    case 2: {
      // The selection laid out as a document of its own, all of its pages; no page: its
      // message -1, which has no text.
      const part = core.editor_part(from, to);
      const n = core.page_count(part, doc.cells, doc.lines, braille);
      if (!n) {
        await message("Error message -1");
        return null;
      }
      return { pages: [...Array(n).keys()], text: part };
    }
    case 3:
      // Page numbers are matched against the pages' own numbers; sequence numbers count the pages in order.
      range = JSON.parse(core.parse_page_numbers(d.text(fields[0]), editorText(), doc.cells, doc.lines, braille));
      break;
    default:
      range = JSON.parse(core.parse_range(d.text(fields[1]), count));
  }
  if (range.kind === "malformed") {
    await message(
      "The page range specified is not written properly.  Type your page range as in the following example, which requests pages 1 through 7, a blank page, and then page 9 only: 1-7,b,9",
    );
    return null;
  }
  if (range.kind === "empty") {
    await message("You must enter at least one page number.");
    return null;
  }
  if (range.kind === "none") {
    await message("That page range does not match any pages found in your document.");
    return null;
  }
  if (
    range.missing &&
    !(await yesNo("The page range you entered must be adjusted because not all pages you specified were found in this document. Do you wish to proceed anyway?"))
  ) {
    return null;
  }
  if (range.repeated && !(await yesNo("The page range you have specified implies that one or more pages will be printed more than once.  Do you wish to proceed?"))) {
    return null;
  }
  return { pages: range.pages, text: null };
}

// ------------------------------------------------------------------ File Print (dialog 1040)

// Whether a font named "RNIB Moon" is installed: text measured in it differs from the generic fallbacks. Looked up
// once.
function moonInstalled() {
  if (moonInstalled.found !== undefined) return moonInstalled.found;
  const ctx = document.createElement("canvas").getContext("2d");
  if (!ctx) return (moonInstalled.found = false);
  const width = (family) => {
    ctx.font = `24px ${family}`;
    return ctx.measureText("abcdefghijklmnopqrstuvwxyz0123456789").width;
  };
  moonInstalled.found = ["monospace", "serif"].every((g) => width(`"RNIB Moon", ${g}`) !== width(g));
  return moonInstalled.found;
}

// The CSS family a page prints in (spec A16.1): the view font's printing face, the Print font's face, "Braille",
// "SimBraille", or "RNIB Moon" for a braille view font when the document's print-to-braille table name starts with
// "ENMOCP" and the font is installed. The braille faces fall back to the program's own braille font.
function printFaceOf(font, table) {
  if (font === "print") return faceOf("print")[0];
  const own = `"${brailleFamily(font === "braille" ? "Braille" : "SimBraille")}", monospace`;
  if (moonInstalled() && table.slice(0, 6).toUpperCase() === "ENMOCP") return `"RNIB Moon", ${own}`;
  // BrailleCraft's own braille or SimBraille font for the display encoding (the fonts the program ships).
  return own;
}

// The height of a line of `family` at `points` (its ascent and descent), in CSS pixels; null when it cannot be
// measured.
// A picture drawn on a canvas at (x0, y0) with line height h (core picture_drawing, the desktop window's numbers,
// spec 39 section 6): a tactile picture's dots as hollow ellipses, as the original draws them; letter graphics as
// rows of text in the given font, each row's bottom two lines below the last (INFERENCE, as on the desktop).
function drawPicture(ctx, d, x0, y0, h, font, colour) {
  ctx.strokeStyle = ctx.fillStyle = colour;
  ctx.lineWidth = 1;
  if (d.boxes) {
    for (let i = 0; i + 3 < d.boxes.length; i += 4) {
      const [l, t, r, b] = d.boxes.slice(i, i + 4);
      ctx.beginPath();
      ctx.ellipse(x0 + d.x + (l + r) / 2, y0 + (t + b) / 2, Math.max((r - l) / 2, 0.5), Math.max((b - t) / 2, 0.5), 0, 0, 2 * Math.PI);
      ctx.stroke();
    }
    return;
  }
  ctx.font = font;
  ctx.textBaseline = "bottom";
  for (const [k, row] of (d.rows ?? []).entries()) ctx.fillText(row, x0, y0 + (2 * k + 2) * h);
}

// The width of "a" in a face at a point size, and the face's line box and ascent, in CSS pixels.
function fontBox(family, points) {
  const ctx = (lineHeightOf.canvas ??= document.createElement("canvas")).getContext("2d");
  const px = (points * 4) / 3;
  if (!ctx) return { width: px * 0.6, height: px * 1.2, ascent: px };
  ctx.font = `${points}pt ${family}`;
  const m = ctx.measureText("a");
  const ascent = m.fontBoundingBoxAscent ?? px;
  return { width: m.width, height: ascent + (m.fontBoundingBoxDescent ?? px * 0.2), ascent };
}

function lineHeightOf(family, points) {
  const ctx = (lineHeightOf.canvas ??= document.createElement("canvas")).getContext("2d");
  if (!ctx) return null;
  ctx.font = `${points}pt ${family}`;
  const m = ctx.measureText("a");
  const h = (m.fontBoundingBoxAscent ?? 0) + (m.fontBoundingBoxDescent ?? 0);
  return h > 0 ? h : null;
}

// The document's chosen pages printed through the browser's print dialog, `copies` times, a page per sheet; a
// braille document with each line's print above it, in 9-point Times New Roman, when interline print is chosen, and
// with its line numbers in a column on each side, in the editing window's font, when Global, View Preferences shows
// them (spec A16.5).
async function print() {
  if (!core) {
    window.print();
    return;
  }
  const braille = doc.kind === "braille";
  const [caret, from, to] = [editor.selectionStart, editor.selectionStart, editor.selectionEnd];
  let job = null;
  const { result } = await showDialog(1040, {
    setup(d) {
      d.setText(7, "1");
      wirePageRange(d, PRINT_RANGE, [15, 16]);
      // On a braille document the page-number choice reads "Braille page number(s)": the dialog copies control
      // 13's text into control 12 (spec 24, 2a); control 13 itself is not used.
      if (braille) d.get(12).closest("label").lastChild.textContent = d.get(13).closest("label").textContent;
      d.hide(13);
      // No page-number range when two pages carry the same page number; Interline Print starts from the
      // document's embosser layout and is the job's choice only (spec 24).
      d.enable(12, !core.page_numbers_repeat(editorText(), doc.cells, doc.lines, braille));
      // Interline Print starts checked when the layout has interline or DoubleSizePrint (spec A16.5).
      d.setChecked(17, braille && (doc.layout.interline !== 0 || (doc.doubleSize ?? 0) !== 0));
      d.enable(17, braille);
    },
    async onOk(d) {
      const copies = await copiesField(d, 7);
      if (copies === null) return false;
      const chosen = await chosenPages(d, PRINT_RANGE, [15, 16], braille, caret, from, to);
      if (chosen === null) return false;
      job = { copies, pages: chosen.pages, text: chosen.text, interline: braille && d.checked(17) };
      return true;
    },
  });
  if (result !== "ok") return;
  const pages = JSON.parse(core.page_lines(job.text ?? editorText(), doc.cells, doc.lines, braille, Int32Array.from(job.pages)));
  // Bold, italic and underline are printed with the Print font only.
  const runs = doc.view.font === "print" ? JSON.parse(core.page_runs(job.text ?? editorText(), doc.cells, doc.lines, braille, Int32Array.from(job.pages))) : [];
  const back = job.interline ? await documentEngine(true) : null;
  const area = $("print-area");
  area.replaceChildren();
  // The pages print in the document's view font in its printing face, at the Global, Fonts printed size unless that
  // is set to be found.
  const family = printFaceOf(doc.view.font, (await documentFile()).tables[0] ?? "");
  // The Braille and SimBraille printing faces step nine tenths of a line from one line to the next.
  const tight = doc.view.font !== "print" && !family.startsWith('"RNIB Moon"');
  // Line numbers: a braille document with the setting on, in coded view too, in the editing window's font.
  const numbers = braille && settings.lineNumbers;
  // The number column is as wide as "25" in that font; the text starts half that width after it, and the right
  // column half that width after the text block (spec 24, 3d).
  const [windowFamily, windowSize] = faceOf(doc.view.font);
  const ctx = document.createElement("canvas").getContext("2d");
  if (ctx) ctx.font = `${windowSize}pt ${windowFamily}`;
  const numberWidth = ctx ? ctx.measureText("25").width : 0;
  // The interline print stands in extra space above every line of the job, as high as its font and a tenth more.
  const inkBox = back?.e ? fontBox('"Times New Roman", serif', 9) : null;
  const extra = inkBox?.height ?? 0;
  // A point size's width of "a", its line box and the step from line to line (page_draw::fit).
  const measure = (points) => {
    const box = fontBox(family, points);
    return { points, ...box, step: Math.max(1, (box.height + extra * 1.1) * (tight ? 0.9 : 1)) };
  };
  const [paperW, paperH, left, top, right, bottom] = core.printer_page_box(printerSetupOf(false));
  let fit = null;
  if (settings.fonts.print_auto) {
    // Auto-determine: the largest size from 1 to 48 point at which the page's characters and lines fit the margins.
    const width = paperW - left - right - (numbers ? numberWidth * 2.5 : 0);
    for (let s = 1; s <= 48; s++) {
      const m = measure(s);
      if (fit && (m.width * doc.cells > width || m.step * doc.lines > paperH - top - bottom)) break;
      fit = m;
    }
  } else fit = measure(doc.view.font === "print" ? settings.fonts.print_output_size : settings.fonts.braille_output_size);
  const size = fit.points;
  area.style.fontSize = `${size}pt`;
  // The first baseline stands on the top margin, the font's ascent above it.
  const first = Math.max(0, top - fit.ascent) + extra * 1.1;
  // Pictures print as the screen draws them, over the blank lines they are laid on (spec 39 section 6), at three
  // canvas pixels a CSS pixel.
  const printFont = `${size}pt ${family}`;
  const lineH = Math.max(1, Math.round(fit.step));
  if (ctx) ctx.font = printFont;
  const printAvail = Math.round(doc.cells * (ctx ? ctx.measureText("a").width : 8));
  const pictures = JSON.parse(core.page_pictures(job.text ?? editorText(), doc.cells, doc.lines, braille, Int32Array.from(job.pages), lineH * 3, printAvail * 3));
  const pictureCanvas = (d) => {
    const c = document.createElement("canvas");
    c.width = Math.max(printAvail * 3, d.width ?? 0, 1);
    c.height = Math.max(d.lines * lineH * 3, 1);
    Object.assign(c.style, { position: "absolute", left: "0", top: "0", width: `${c.width / 3}px`, height: `${c.height / 3}px` });
    c.setAttribute("aria-hidden", "true");
    const g = c.getContext("2d");
    if (g) drawPicture(g, d, 0, 0, lineH * 3, `${size * 3}pt ${family}`, "#000");
    return c;
  };
  const number = (n, side) => {
    const span = document.createElement("span");
    span.className = "printed-number";
    span.style.fontFamily = windowFamily;
    span.style.fontSize = `${windowSize}pt`;
    span.style.width = `${numberWidth}px`;
    span.style[side === "left" ? "marginRight" : "marginLeft"] = `${numberWidth / 2}px`;
    span.textContent = String(n);
    return span;
  };
  for (let copy = 0; copy < job.copies; copy++) {
    for (const [p, lines] of pages.entries()) {
      const page = document.createElement("section");
      page.className = "printed-page";
      page.style.width = `${paperW}px`;
      // A little under the paper's height, so that rounding never starts another sheet.
      page.style.height = `${paperH - 1}px`;
      const drawn = new Map((pictures[p] ?? []).map(([i, d]) => [i, d]));
      const styled = new Map(runs[p] ?? []);
      for (const [i, line] of (lines ?? []).entries()) {
        // The interline print goes above its braille line.
        if (back?.e && line.trim()) {
          const ink = document.createElement("div");
          ink.className = "printed-ink";
          ink.style.fontFamily = '"Times New Roman", serif';
          ink.style.fontSize = "9pt";
          // From the line's first cell, its baseline a tenth of the extra space above the line's box.
          ink.style.left = `${left + (numbers ? numberWidth * 1.5 : 0)}px`;
          ink.style.top = `${first + i * fit.step - extra * 0.1 - inkBox.ascent}px`;
          ink.style.lineHeight = `${extra}px`;
          try {
            // A laid-out line holds no codes: its brackets are braille cells.
            ink.textContent = core.running_text(await translateText(back.e, toNA(core.plain_text(line.trimEnd())), back.file, true));
          } catch {
            ink.textContent = "";
          }
          page.append(ink);
        }
        const row = document.createElement("div");
        row.className = "printed-line";
        row.style.left = `${left}px`;
        row.style.top = `${first + i * fit.step}px`;
        row.style.lineHeight = `${fit.height}px`;
        const text = document.createElement("span");
        text.className = "printed-text";
        text.style.width = `${doc.cells}ch`;
        if (styled.has(i)) {
          for (const [part, attribute] of styled.get(i)) {
            const run = document.createElement("span");
            if (attribute & 1) run.style.fontWeight = "bold";
            if (attribute & 2) run.style.fontStyle = "italic";
            if (attribute & 4) run.style.textDecoration = "underline";
            run.textContent = part;
            text.append(run);
          }
        } else text.textContent = line || " ";
        if (drawn.has(i)) {
          text.style.position = "relative";
          text.append(pictureCanvas(drawn.get(i)));
        }
        if (numbers) row.append(number(i + 1, "left"), text, number(i + 1, "right"));
        else row.append(text);
        page.append(row);
      }
      area.append(page);
    }
  }
  // The page size of the document's Printer Setup, else the program's.
  const page = document.createElement("style");
  page.textContent = core.printer_page_css(printerSetupOf(false));
  document.head.append(page);
  window.print();
  page.remove();
  area.replaceChildren();
}

// ------------------------------------------------------------------ Printer Setup (dialog 1071)

// The kept setup (its settings text): the document's own when it has one, else the program's (Global, Printer
// Setup), as in the desktop program.
const printerSetupOf = (global) => (!global && doc.printer) || store.get("printer.setup") || "";

// Document, Printer Setup and Global, Printer Setup (dialog 1071, spec 24 2b): the paper, orientation and margins,
// and the formatted page size. Every document keeps its own page size here: a print document is laid out again on
// it; a braille document, laid out on its embosser page, only keeps it, and its file keeps it (spec A16.2).
// The browser chooses the printer in its own print dialog, so Printer... says so (web build).
async function printerSetup(global) {
  let setup = printerSetupOf(global);
  let size = [0, 0];
  const view = JSON.parse(core.printer_setup_view(setup));
  const own = doc.kind === "print" ? [doc.lines, doc.cells] : doc.printPage ?? globalPrintPage();
  const [lines, chars] = global ? [view.lines, view.chars] : own;
  const margins = [1155, 1156, 1157, 1158];
  const { result, d } = await showDialog(1071, {
    title: global ? tr("Global: Printer Setup...") : tr("Document: Printer Setup..."),
    setup(d) {
      d.setItems(1137, view.papers, view.papers.indexOf(view.paper));
      d.setItems(1138, [mark("Automatically Select")], 0);
      d.setRadio([1056, 1057], view.landscape ? 1 : 0);
      margins.forEach((c, i) => d.setText(c, view.margins[i]));
      d.setText(2003, String(lines));
      d.setText(2005, String(chars));
      d.get(1026)?.addEventListener("click", () => message("In the browser, the printer and its own settings are chosen in the browser's print dialog when you print."));
      d.get(1038)?.addEventListener("click", () => helpForCommand(global ? 3102 : 2602));
    },
    async onOk(d) {
      try {
        setup = core.printer_setup_read(setup, d.selected(1137) ?? "", d.radio([1056, 1057]) === 1, margins.map((c) => d.text(c)));
      } catch (e) {
        await message(e.message);
        return false;
      }
      // The page size: a corrected size is shown and asked about (question 1000); Cancel
      // keeps the dialog open on the corrected field.
      const [l, c, corrected] = JSON.parse(core.printer_page_check(d.text(2003), d.text(2005)));
      if (corrected) {
        d.setText(2003, String(l));
        d.setText(2005, String(c));
        if (!(await okCancel(core.printer_page_question(l, c)))) {
          const field = d.get(corrected === 1 ? 2003 : 2005);
          field.focus();
          field.select();
          return false;
        }
      }
      size = [l, c];
      return true;
    },
  });
  if (result !== "ok") return;
  const [newLines, newChars] = size;
  if (global) {
    store.set("printer.setup", core.printer_setup_page(setup, newLines, newChars));
  } else {
    // A print document is laid out on the new size; a braille document keeps it.
    if (doc.kind === "print") {
      doc.lines = newLines;
      doc.cells = newChars;
    } else {
      doc.printPage = [newLines, newChars];
    }
    doc.printPageOwn = true;
    doc.printer = setup;
  }
  applyView();
}

// ------------------------------------------------------------------ File Emboss (dialog 1039)

// Sends a job through Web Serial, the browser's serial port access, with the setup's serial settings (spec A17.10).
// Hardware handshaking is the browser's RTS/CTS flow control (Web Serial has none by DTR and DSR). Software
// handshaking (XON/XOFF) is done here: the port's answers are read while the job is written in pieces of 64 bytes,
// and writing stops after XOFF (0x13) until XON (0x11) comes; RTS and DTR are on. With no handshaking RTS and DTR
// are off. The job goes a page at a time (`job`: the page numbers and the pieces, start codes first and end codes
// last), the progress window showing each page; a job cancelled there stops at the next page with "Cancelling...".
async function sendSerial(setup, job, progress, sheetByte) {
  const port = await navigator.serial.requestPort();
  // The braille keyboard is the Typewriter embosser too: its reader lets the port go for the job.
  const keyboard = brailleKeyboard.port === port;
  if (keyboard) await stopBrailleKeyboard();
  try {
    await sendSerialTo(port, setup, job, progress, sheetByte);
  } finally {
    if (keyboard) startBrailleKeyboard(port);
  }
}

// Advanced, Prompt for new sheet: message 3783 before each page; false when Cancel is chosen, which ends the job. A
// SuppressFeedPrompts setting that is not 0 skips it.
async function nextSheet(setup) {
  if (!setup.prompt_new_sheet || !["", "0"].includes((store.get("SuppressFeedPrompts") ?? "").trim())) return true;
  return okCancel("Please insert the next braille sheet.");
}

// `sheetByte`: the byte the embosser sends when a new sheet is in, waited for before each page in place of the message.
async function sendSerialTo(port, setup, job, progress, sheetByte) {
  const options = { baudRate: setup.baud, dataBits: setup.data_bits, stopBits: setup.stop_bits };
  const software = setup.serial_init && setup.handshaking === 1;
  if (setup.serial_init) {
    options.parity = ["none", "even", "odd", "none"][setup.parity] ?? "none";
    options.flowControl = setup.handshaking === 0 ? "hardware" : "none";
  }
  await port.open(options);
  let reader = null;
  let reading = null;
  try {
    if (software) await port.setSignals({ dataTerminalReady: true, requestToSend: true });
    if (setup.serial_init && setup.handshaking === 2) {
      await port.setSignals({ dataTerminalReady: false, requestToSend: false });
    }
    // XON/XOFF: `paused` is set by XOFF and cleared by XON; `resume` wakes the writer waiting on it.
    let paused = false;
    let resume = null;
    let sheets = 0;
    if ((software || sheetByte !== undefined) && port.readable) {
      reader = port.readable.getReader();
      reading = (async () => {
        for (;;) {
          const { value, done } = await reader.read();
          if (done) return;
          for (const b of value ?? []) {
            if ((b & 0x7f) === sheetByte) sheets++;
            if (!software) continue;
            if (b === 0x13) paused = true;
            else if (b === 0x11) {
              paused = false;
              resume?.();
            }
          }
        }
      })().catch(() => {});
    }
    const newSheet = async () => {
      if (sheetByte === undefined) return nextSheet(setup);
      while (sheets === 0 && !progress.cancelled) await new Promise((r) => setTimeout(r, 50));
      if (progress.cancelled) return false;
      sheets--;
      return true;
    };
    const writer = port.writable.getWriter();
    // One character at a time: each byte by itself, then the setup's wait for a text or a control byte
    // (core emboss_out::Slow).
    const ownCodes = /^(brailletec|interpoint nv elekul 55)/i.test(setup.model);
    const slowly = async (bytes) => {
      for (const b of bytes) {
        if (progress.cancelled) return;
        while (paused) await new Promise((r) => (resume = r));
        await writer.write(Uint8Array.of(b));
        const wait = !ownCodes && (b < 0x20 || b > 0x7f) ? setup.control_delay : setup.text_delay;
        if (wait > 0) await new Promise((r) => setTimeout(r, wait));
      }
    };
    const write = async (bytes) => {
      if (setup.one_at_a_time) return slowly(bytes);
      if (!software) return writer.write(bytes);
      for (let at = 0; at < bytes.length; at += 64) {
        while (paused) await new Promise((r) => (resume = r));
        await writer.write(bytes.subarray(at, at + 64));
      }
    };
    try {
      const pieces = job.pieces.map((p) => Uint8Array.from(p));
      const last = pieces.length - 1;
      await write(pieces[0]);
      for (let k = 1; k < last; k++) {
        // The page is named before its sheet is waited for, and after the message that asks for one.
        const named = () => progress.status(28002, job.pages[k - 1] ?? k, job.labels?.[k - 1]);
        if (sheetByte !== undefined) named();
        if (progress.cancelled || !(await newSheet())) {
          progress.status(28004, 0);
          break;
        }
        named();
        await write(pieces[k]);
      }
      if (last > 0) await write(pieces[last]);
    } finally {
      writer.releaseLock();
    }
  } finally {
    if (reader) {
      await reader.cancel().catch(() => {});
      await reading;
      reader.releaseLock();
    }
    await port.close();
  }
}

// ------------------------------------------------------------------ the braille keyboard (spec B31)

// The EBrailler Cosmo's keys through Web Serial, where the browser has it: the port (FTDI vendor 0x0403, product
// 0xA6A7) at 38400 baud 8N1, opened when the page starts or the device is plugged in once the browser was given it
// (the Braille keyboard button of the Reading toolbar asks), the version command sent, then each key packet read
// (core.BrailleKeyboard) and carried out as the desktop program does (core.braille_key_action): a character typed
// into the field with the focus as a typed key is (the editing area's input handling makes the edit, the undo step,
// the status line and the announcement), a key given to the focus, a menu command run when it can be chosen. Keys
// shows + while it is connected.
const COSMO = { usbVendorId: 0x0403, usbProductId: 0xa6a7 };
const brailleKeyboard = { port: null, reader: null, connected: false };

async function startBrailleKeyboard(port) {
  if (!core || brailleKeyboard.port) return;
  try {
    await port.open({ baudRate: 38400, dataBits: 8, stopBits: 1, parity: "none", flowControl: "none" });
  } catch {
    return;
  }
  const parser = new core.BrailleKeyboard();
  brailleKeyboard.port = port;
  brailleKeyboard.connected = true;
  showStatus();
  try {
    const writer = port.writable.getWriter();
    await writer.write(core.BrailleKeyboard.hello());
    writer.releaseLock();
    brailleKeyboard.reader = port.readable.getReader();
    for (;;) {
      const { value, done } = await brailleKeyboard.reader.read();
      if (done) break;
      for (const b of value ?? []) {
        const data = parser.feed(b);
        if (data >= 0) brailleKey(data);
      }
    }
  } catch {
    // The device went away or the port was let go.
  } finally {
    brailleKeyboard.reader?.releaseLock();
    brailleKeyboard.reader = null;
    await port.close().catch(() => {});
    brailleKeyboard.port = null;
    brailleKeyboard.connected = false;
    showStatus();
  }
}

async function stopBrailleKeyboard() {
  const { reader, port } = brailleKeyboard;
  if (!port) return;
  await reader?.cancel().catch(() => {});
  while (brailleKeyboard.port === port) await new Promise((r) => setTimeout(r, 10));
}

async function findBrailleKeyboard() {
  if (!("serial" in navigator) || brailleKeyboard.port) return;
  const ports = await navigator.serial.getPorts();
  const port = ports.find((p) => {
    const i = p.getInfo();
    return i.usbVendorId === COSMO.usbVendorId && i.usbProductId === COSMO.usbProductId;
  });
  if (port) startBrailleKeyboard(port);
}

async function connectBrailleKeyboard() {
  try {
    startBrailleKeyboard(await navigator.serial.requestPort({ filters: [COSMO] }));
  } catch {
    // No device was chosen.
  }
}

if ("serial" in navigator) navigator.serial.addEventListener("connect", () => findBrailleKeyboard());

// One key: a field with the focus outside a dialog box is the editing area, or the editing area itself when the
// key goes to the document (bit 0x100); inside a dialog the field with the focus.
function brailleKey(data) {
  const focused = document.activeElement;
  const dialog = !!focused?.closest("dialog");
  const a = JSON.parse(core.braille_key_action(data, dialog));
  const field = a.document || focused === editorField ? editor : focused;
  const textField = field && (field.tagName === "TEXTAREA" || (field.tagName === "INPUT" && /^(text|search|number|)$/.test(field.type)));
  if (a.char !== undefined) {
    if (!textField) return;
    keyEdit(field, "insertText", a.char, field.selectionStart, field.selectionEnd);
  } else if (a.key) {
    // A key the page's own handlers see as pressed; the browser does no default action for it, so a text field's
    // caret moves and Backspace deletes here (INFERENCE: Up, Down, Tab, Escape and Enter are left to the handlers).
    const target = field ?? document.body;
    const down = new KeyboardEvent("keydown", { key: a.key, code: a.key, bubbles: true, cancelable: true });
    const go = target.dispatchEvent(down);
    target.dispatchEvent(new KeyboardEvent("keyup", { key: a.key, code: a.key, bubbles: true }));
    if (!go || !textField) return;
    const at = field.selectionStart;
    if (a.key === "ArrowLeft") field.setSelectionRange(Math.max(0, at - 1), Math.max(0, at - 1));
    else if (a.key === "ArrowRight") field.setSelectionRange(at + 1, at + 1);
    else if (a.key === "Backspace") {
      if (field === editor) return deleteSelection("back");
      const from = field.selectionStart === field.selectionEnd && at > 0 ? at - 1 : at;
      keyEdit(field, "deleteContentBackward", "", from, field.selectionEnd);
    }
  } else if (a.altF) {
    openMenu(tops[0], true);
  } else if (a.command !== undefined) {
    if (menubar.querySelector(`[data-id="${a.command}"]`)?.getAttribute("aria-disabled") === "true") return;
    run(a.command);
  }
}

// The embossing progress window (dialog 28000), shown without blocking the page while a job is sent: the job's name
// (11) and its status (12, announced to screen readers as it changes). Cancel, Enter, Space and Escape cancel.
function embossProgress(name) {
  const { dialog, form } = newDialog(DIALOGS["28000"].title, "dlg28000");
  const { controls } = buildControls("28000", form);
  const d = dialogHelpers(controls);
  let cancelled = false;
  let done = false;
  addButtons("28000", dialog, form, controls, null);
  const status = d.get(12);
  status?.setAttribute("role", "status");
  status?.setAttribute("aria-live", "polite");
  d.setText(11, name);
  d.setText(12, "");
  const cancel = () => {
    if (cancelled) return;
    cancelled = true;
    d.setText(12, core.progress_text(28004, 0, undefined));
  };
  d.get(2)?.addEventListener("click", cancel, { capture: true });
  dialog.addEventListener("keydown", (e) => {
    if (["Escape", "Enter", " "].includes(e.key)) {
      e.preventDefault();
      cancel();
    }
  });
  // The Cancel button would close the window; it stays until the job ends.
  dialog.addEventListener("close", () => {
    if (!done) {
      cancel();
      dialog.show();
    }
  });
  $("dialogs").append(dialog);
  dialog.show();
  placeThird(dialog);
  d.get(2)?.focus();
  return {
    get cancelled() {
      return cancelled;
    },
    // `label` is the page's own number (p2, III) when the job knows it.
    status(msgid, page, label) {
      if (msgid === 28004) cancel();
      else d.setText(12, core.progress_text(msgid, page, label ?? undefined));
    },
    close() {
      done = true;
      dialog.close();
      dialog.remove();
    },
  };
}

// File, Emboss (dialog 1039, spec 25 2a; 1038 for a TranSend SE embosser): the checks before a job in the order of
// spec 25 9.1, then the document's laid-out pages in the chosen range, `copies` times, through its setup's byte
// pipeline. The output is settled first: Write to File with no name asks for one ("Emboss to File", an Embossed
// Braille File, .ebf). Then the ink pass, when there is one, through the browser's print dialog, and prompt 3781;
// then the braille pass. A serial port goes through Web Serial and a USB port through WebUSB where the browser has
// them (with the progress window), a Bluetooth embosser too (a paired device with a serial service, in Web Serial's
// chooser; the line's settings are not its own). The browser reaches no printer queue or parallel port and makes no
// TCP connection (Send to Network, which says so), so those jobs, a port it cannot reach and Write to File are saved
// as a file, by the setup's file name or the document's name with .ebf.
async function emboss() {
  if (!core) {
    await message(CORE_MISSING);
    return;
  }
  // A document opened with a setup that is not kept has none (spec 25 10.1). INFERENCE: a document whose setup is
  // removed while it is open is treated as having no setup chosen (spec A17.7).
  const setup = doc.embosser ? loadSetup(doc.embosser) : null;
  if (!setup) {
    await message(core.no_setup_message());
    return;
  }
  const cat = await embossers();
  if (!cat) {
    await message("The embosser models were not found.");
    return;
  }
  const setupJson = JSON.stringify(setup);
  const verdict = cat.check(setupJson, JSON.stringify({ ...doc.layout, double_size: !!doc.doubleSize }), doc.cells, doc.lines);
  if (verdict.startsWith("stop:")) {
    await message(verdict.slice(5));
    return;
  }
  if (verdict.startsWith("ask:") && !(await yesNo(verdict.slice(4)))) {
    return;
  }
  const braille = doc.kind === "braille";
  const [caret, from, to] = [editor.selectionStart, editor.selectionStart, editor.selectionEnd];
  // The TranSend SE dialog has the pass choices (spec 25 17.1): Write Ink Print and Braille (17), Write Ink Print
  // Only (18), Write Braille Only (19); at open 19 when the document has no interline print, else 17. The choice
  // sets the document's interline print (1 for 17 and 18, 2 for 19) and the job's passes.
  const transend = cat.transend(setupJson);
  let job = null;
  const { result } = await showDialog(transend ? 1038 : 1039, {
    setup(d) {
      d.setText(7, "1");
      wirePageRange(d, EMBOSS_RANGE, [14, 15]);
      d.enable(12, !core.page_numbers_repeat(editorText(), doc.cells, doc.lines, braille));
      d.setText(23, shownName(setup));
      d.setText(25, core.formName(doc.layout.form));
      if (transend) {
        d.setText(21, setup.ink_printer);
        d.setRadio([17, 18, 19], doc.layout.interline === 0 ? 2 : 0);
      }
    },
    async onOk(d) {
      const copies = await copiesField(d, 7);
      if (copies === null) return false;
      const chosen = await chosenPages(d, EMBOSS_RANGE, [14, 15], braille, caret, from, to);
      if (chosen === null) return false;
      let flags = 0xff;
      if (transend) {
        const choice = d.radio([17, 18, 19]) ?? 0;
        // Cancel on the unsupported ink printer message leaves the dialog open.
        if (choice !== 2 && !(await inkPrinterAccepted(setup))) return false;
        doc.layout.interline = choice === 2 ? 2 : 1;
        flags = [0xff, 3, 0x1c][choice];
      }
      job = { copies, pages: chosen.pages, text: chosen.text, flags };
      return true;
    },
  });
  if (result !== "ok") return;
  const layoutJson = JSON.stringify(doc.layout);
  const inkPass = (job.flags & 1) !== 0 && !!setup.ink_printer && doc.layout.interline !== 0;
  const braillePass = (job.flags & 4) !== 0;
  // A SuppressFeedPrompts setting that is not 0 skips the prompts between passes (spec 25 17.5).
  const suppressed = !["", "0"].includes((store.get("SuppressFeedPrompts") ?? "").trim());
  const text = job.text === null ? storedText() : braille ? toNA(job.text) : job.text;
  const [kind, target] = Object.entries(setup.output)[0];
  // The output first, before any pass (audit print-emboss E14).
  let fileName = kind === "File" ? target.trim().split(/[\\/]/).pop() : `${stem()}.ebf`;
  if (kind === "File" && !fileName) {
    fileName = await embossFileName();
    if (!fileName) return;
  }
  if (inkPass) {
    await inkPrint(cat, setupJson, layoutJson, text, braille, job);
    // Before the braille pass, prompt 3781 with OK and Cancel; Cancel ends the job.
    if (braillePass && !suppressed && !(await okCancel("Place the printed copy in the Braille printer to emboss the document."))) return;
  }
  if (!braillePass) return;
  // A ManualInterpoint embosser with interpoint on embosses the fronts, then after prompt 3761 the backs (spec 25 19):
  // two braille passes, each a whole job (side 1 the fronts, 2 the backs; 0 every side).
  const sides = cat.manual_interpoint(setupJson, layoutJson) && (job.flags & 8) !== 0 ? [1, 2] : [0];
  const codes = await encodingCodes(setup.encoding);
  const ink = await ownInk(cat, setupJson, layoutJson, text, braille, job);
  // What a banner page says: the document's name and the date and time.
  const now = new Date();
  cat.set_banner(doc.name, now.getFullYear(), now.getMonth() + 1, now.getDate(), now.getHours(), now.getMinutes());
  // A Tiger (not in Legacy Mode) to a printer is driven through the system's printer driver, which embosses what is
  // drawn (spec 06 section 9.6): its sides are drawn and go through the browser's print dialog.
  const tiger = cat.tiger_job(setupJson, layoutJson, text, braille, doc.cells, doc.lines, job.copies, Int32Array.from(job.pages), codes, 0, new Date().getMonth(), ink, tigerOwn());
  if (tiger) {
    printTiger(JSON.parse(tiger));
    return;
  }
  const bluetooth = kind === "Port" && target === BLUETOOTH_PORT;
  const serial = kind === "Port" && (bluetooth || /^com/i.test(target)) && "serial" in navigator;
  const usb = kind === "Port" && /^usb/i.test(target) && "usb" in navigator;
  // The progress window (dialog 28000) while a job goes to a device: "Starting Document" at each pass, then
  // "Embossing Page N" before each page; Cancel stops the job at the next page.
  const progress = serial || usb ? embossProgress(doc.name) : null;
  try {
    for (const [n, side] of sides.entries()) {
      if (n > 0 && !suppressed && !(await okCancel("Please re-insert the stack of embossed sheets to emboss the second side."))) return;
      const args = [setupJson, layoutJson, text, braille, doc.cells, doc.lines, job.copies, Int32Array.from(job.pages), codes, side, new Date().getMonth(), ink];
      if (progress) {
        if (progress.cancelled) return;
        progress.status(28000, 0);
        const pieces = JSON.parse(cat.job_pieces(...args));
        try {
          if (serial) await sendSerial(bluetooth ? { ...setup, serial_init: false } : setup, pieces, progress, cat.sheet_byte(setupJson));
          else await sendUsb(setup, target, pieces, progress);
        } catch (err) {
          if (err?.name === "NotFoundError") return; // no port or device was chosen
          progress.close();
          await message(String(err.message ?? err));
          await message("Printing failed.");
          return;
        }
        continue;
      }
      download(fileName, cat.job(...args));
      if (kind === "Network") {
        await message(
          tr`A web page cannot connect to an embosser on the network, so the job for ${target.host} was saved as ${fileName}. The BrailleCraft desktop program can send to it.`,
        );
      } else if (kind !== "File") statusLine.textContent = tr`The job for ${kind === "Printer" ? target : target.toUpperCase()} was saved as ${fileName}.`;
    }
  } finally {
    progress?.close();
  }
}

// Write to File with no file name (spec 25, audit print-emboss E14): the name asked for every job, "Emboss to File",
// an Embossed Braille File (.ebf, put on a name typed without an extension), no name offered; asked again while it is
// empty; Cancel (null) ends the job quietly.
async function embossFileName() {
  for (;;) {
    let field;
    const ok = await ownDialog("Emboss to File", (form) => {
      field = labelledRow(form, "emboss-file-name", tr("File name:"), document.createElement("input"));
      field.type = "text";
      const type = labelledRow(form, "emboss-file-type", tr("Save as type:"), document.createElement("select"));
      type.append(option("Embossed Braille File (*.ebf)"));
    });
    if (!ok) return null;
    const name = field.value.trim().split(/[\\/]/).pop();
    if (name) return /\.[^.]+$/.test(name) ? name : `${name}.ebf`;
  }
}

// Before an ink pass (spec 25 17.1): the browser does not say which printer its print dialog will use, so the setup's
// ink printer is not known to be a supported one, and message 10272 with OK and Cancel is given, once a setup while
// the page runs; false when Cancel is chosen.
const inkWarned = new Set();
async function inkPrinterAccepted(setup) {
  if (!setup.ink_printer) return true;
  const name = shownName(setup);
  if (inkWarned.has(name)) return true;
  inkWarned.add(name);
  return okCancel("The printer selected for ink output is not supported. Enabling Technologies cannot provide any Technical Support on unsupported printers.");
}

// The ink pass (spec 25 14.3, 14.5, 17.4 and 17.7): for each chosen page, the print of each run of cells of its lines
// (its back-translation, codes as the ink shows them, or a row of full stops for a fill row), placed in twips by the
// setup's ink adjustments and the page layout (the core's ink_pass), in the setup's interline font, `copies` times,
// through the browser's print dialog, where the ink printer is chosen.
async function inkPrint(cat, setupJson, layoutJson, text, braille, job) {
  // The ink_font_size and ink_vshift settings of the setup's font size, under the desktop program's section names
  // (Embosser\TranSend\Small, LargeInterline, LargeOverlapped); -1 when not set.
  const section = `Embosser\\TranSend\\${["Small", "LargeInterline", "LargeOverlapped"][JSON.parse(setupJson).transend_font_size] ?? "Small"}`;
  const setting = (k) => (/^\s*-?\d+\s*$/.test(store.get(`${section}.${k}`) ?? "") ? Number.parseInt(store.get(`${section}.${k}`), 10) : -1);
  const ink = JSON.parse(cat.ink_pass(setupJson, layoutJson, text, braille, doc.cells, doc.lines, Int32Array.from(job.pages), setting("ink_font_size"), setting("ink_vshift")));
  const back = await documentEngine(true);
  const area = $("print-area");
  area.replaceChildren();
  const pt = (twips) => `${twips / 20}pt`;
  for (let copy = 0; copy < job.copies; copy++) {
    for (const items of ink.pages) {
      const page = document.createElement("section");
      page.className = "printed-page ink-page";
      for (const it of items) {
        const t = await inkText(back, it);
        if (!t.trim()) continue;
        const box = document.createElement("div");
        box.className = "printed-ink-run";
        Object.assign(box.style, { left: pt(it.x), top: pt(it.top), height: pt(it.bottom - it.top), width: pt(it.width), fontFamily: `"${ink.face}", serif`, fontSize: pt(ink.height) });
        box.textContent = t;
        page.append(box);
      }
      area.append(page);
    }
  }
  // Twips from the printable area's top left: the page with no margin of its own.
  const style = document.createElement("style");
  style.textContent = "@page { margin: 0; }";
  document.head.append(style);
  window.print();
  style.remove();
  area.replaceChildren();
}

// The print of one run of cells (an item of the core's ink_pass): its back-translation with codes as the ink shows
// them, or a fill row's full stops.
async function inkText(back, it) {
  if (it.fill !== null) return it.fill;
  let t = "";
  try {
    // The run's text taken with its codes (running_text keeps them for the translation).
    t = back?.e ? core.ink_text(await translateText(back.e, core.running_text(it.source), back.file, true)) : "";
  } catch {
    return "";
  }
  // One space at its end goes unless the document has a space before the span's end (spec A17.8).
  return !it.spaced && t.endsWith(" ") ? t.slice(0, -1) : t;
}

// The print of the job for an embosser that prints it itself (core emboss_ink), as JSON: for each side, for each of
// its lines, the runs of print, each with its cell; empty for any other embosser or with interline print off.
async function ownInk(cat, setupJson, layoutJson, text, braille, job) {
  const how = cat.own_ink(setupJson, layoutJson);
  if (how === 0) return "";
  if (how === 2) cat.set_ink_font(await fetchBytes("fonts/print/LiberationSans-Regular.ttf"));
  const { pages } = JSON.parse(cat.ink_pass(setupJson, layoutJson, text, braille, doc.cells, doc.lines, Int32Array.from(job.pages), -1, -1));
  const back = await documentEngine(true);
  const sides = [];
  for (const items of pages) {
    const side = [];
    for (const it of items) {
      while (side.length <= it.line) side.push([]);
      const t = await inkText(back, it);
      if (t.trim()) side[it.line].push([it.cell, t]);
    }
    sides.push(side);
  }
  return JSON.stringify(sides);
}

// The Tiger's settings that no dialog shows, under the desktop program's section name (core emboss::TigerOwn).
function tigerOwn() {
  const own = {};
  for (const k of ["extra_binding", "extra_top", "ink_font_name", "ink_font_size", "ink_vshift"]) {
    const v = store.get(`Embosser\\Tiger.${k}`);
    if (v != null) own[k] = String(v);
  }
  return JSON.stringify(own);
}

// A Tiger job through the browser's print dialog, where the Tiger's printer is chosen: each side's dots (hundredths of
// a millimetre from the printable area's top left, core tiger_job) as filled circles on a canvas at 12 pixels a
// millimetre, printed at their size, as many times as the core says, as the desktop program draws them on the printer.
function printTiger(tiger) {
  const area = $("print-area");
  area.replaceChildren();
  const px = 0.12;
  for (let copy = 0; copy < tiger.copies; copy++) {
    for (const [n, dots] of tiger.pages.entries()) {
      const page = document.createElement("section");
      page.className = "printed-page";
      let [w, h] = [1, 1];
      for (let i = 0; i + 1 < dots.length; i += 2) [w, h] = [Math.max(w, dots[i] + tiger.dot), Math.max(h, dots[i + 1] + tiger.dot)];
      const c = document.createElement("canvas");
      c.width = Math.ceil(w * px);
      c.height = Math.ceil(h * px);
      Object.assign(c.style, { width: `${w / 100}mm`, height: `${h / 100}mm`, display: "block" });
      c.setAttribute("aria-hidden", "true");
      const g = c.getContext("2d");
      if (g) {
        g.fillStyle = "#060708";
        for (let i = 0; i + 1 < dots.length; i += 2) {
          g.beginPath();
          g.arc(dots[i] * px, dots[i + 1] * px, Math.max((tiger.dot / 2) * px, 1), 0, 2 * Math.PI);
          g.fill();
        }
      }
      page.append(c);
      // The print, on a Tiger that prints ink: 12 point Times New Roman unless the settings say another, dots and ink each in the black the Tiger's
      // driver knows them by (the desktop program's print.rs).
      const pt = (twips) => `${twips / 20}pt`;
      for (const it of tiger.ink[n] ?? []) {
        page.classList.add("ink-page");
        const box = document.createElement("div");
        box.className = "printed-ink-run";
        Object.assign(box.style, { left: pt(it.x), top: pt(it.top), height: pt(it.bottom - it.top), width: pt(it.width), fontFamily: `${JSON.stringify(tiger.face)}, serif`, fontSize: `${tiger.size / 10}pt`, color: "#050607" });
        box.textContent = it.text;
        page.append(box);
      }
      area.append(page);
    }
  }
  const style = document.createElement("style");
  style.textContent = "@page { margin: 0; }";
  document.head.append(style);
  window.print();
  style.remove();
  area.replaceChildren();
}

// A job to a USB embosser through WebUSB, where the browser has it: the device chosen in the browser's list, the
// first interface with a bulk output endpoint claimed (a printer-class or FTDI interface), and the pieces written as
// the progress window counts the pages. An FTDI device (vendor 0x0403) is set to 38400 baud, 8 data bits, 1 stop
// bit, no parity first, as the desktop program's FTDI connection is (spec 25 21.1), and written in chunks of 512.
// The Typewriter driver's status and answer are not waited for (its messages go as bytes, spec 25 21.3).
// INFERENCE: the FTDI requests (reset 0, baud rate 3, data characteristics 4, the divisor 0xC04E for 3 MHz / 38400)
// are those of the chips' published USB protocol, not checked on a device here.
async function sendUsb(setup, target, job, progress) {
  const device = await navigator.usb.requestDevice({ filters: [] });
  await device.open();
  try {
    if (device.configuration === null) await device.selectConfiguration(1);
    let iface = null;
    let out = null;
    for (const i of device.configuration.interfaces) {
      const e = i.alternate.endpoints.find((p) => p.direction === "out" && p.type === "bulk");
      if (e && !iface) [iface, out] = [i, e];
    }
    if (!iface) throw new Error(tr`Cannot write to ${target}`);
    await device.claimInterface(iface.interfaceNumber);
    if (device.vendorId === 0x0403) {
      const port = device.configuration.interfaces.length > 1 ? iface.interfaceNumber + 1 : 0;
      const ctl = (request, value) => device.controlTransferOut({ requestType: "vendor", recipient: "device", request, value, index: port });
      await ctl(0, 0);
      await ctl(3, 0xc04e);
      await ctl(4, 8);
    }
    const pieces = job.pieces.map((p) => Uint8Array.from(p));
    const last = pieces.length - 1;
    const write = async (bytes) => {
      for (let at = 0; at < bytes.length; at += 512) await device.transferOut(out.endpointNumber, bytes.subarray(at, at + 512));
    };
    await write(pieces[0]);
    for (let k = 1; k < last; k++) {
      if (progress.cancelled || !(await nextSheet(setup))) {
        progress.status(28004, 0);
        break;
      }
      progress.status(28002, job.pages[k - 1] ?? k, job.labels?.[k - 1]);
      await write(pieces[k]);
    }
    if (last > 0) await write(pieces[last]);
  } finally {
    await device.close().catch(() => {});
  }
}

// ------------------------------------------------------------------ importing files

// The kinds read through an import chain (kinds as the core names them).
const CHAIN_KINDS = ["CodedText", "FormattedText", "CodedBraille", "FormattedBraille", "PreUebBraille", "Orbit"];

// What the desktop program says for an unsupported file, by its kind.
function importRefusal({ kind }) {
  return core.import_refusal(kind) || core.import_refusal("Unsupported");
}

// The templates as File, New lists them (templates/index.tsv), in alphabetical order.
let templateList = null;
async function templateNames() {
  if (!templateList) {
    try {
      const index = await (await fresh("templates/index.tsv")).text();
      templateList = index
        .split("\n")
        .filter((l) => l.trim() && !l.startsWith("#"))
        .map((l) => l.split("\t"))
        .filter((c) => c.length >= 3)
        .map((c) => ({ code: c[0].trim(), file: c[1], name: c[2].trim() }));
    } catch {
      templateList = [];
    }
    // The user's templates (Document, Create Template) first, so a name is found there before a shipped one; each
    // name listed once.
    const seen = new Set();
    templateList = [...userTemplates(), ...templateList]
      .filter((t) => !seen.has(t.name.toLowerCase()) && seen.add(t.name.toLowerCase()))
      .sort((a, b) => a.name.localeCompare(b.name));
  }
  return templateList;
}

// The templates made with Document, Create Template, kept in this browser (the desktop program's two template
// folders): UserTemplates lists them as {name, shared}; each one's file is kept under Template.<u|s>.<name>, a text
// template as it is, a document-file template as "b64:" and its bytes in base64.
function userTemplates() {
  return store.json("UserTemplates", []).map((t) => ({ code: "", file: null, name: t.name, user: true, shared: !!t.shared }));
}
const userTemplateKey = (name, shared) => `Template.${shared ? "s" : "u"}.${name}`;
function bytesToBase64(bytes) {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}
const base64ToBytes = (b) => Uint8Array.from(atob(b), (c) => c.charCodeAt(0));
// The text of template `t` (an entry of templateNames): a shipped one fetched, a user's one from the store.
async function templateFileText(t) {
  if (!t.user) return (await fresh(`templates/${t.file}.template`)).text();
  const kept = store.get(userTemplateKey(t.name, t.shared)) ?? "";
  return kept.startsWith("b64:") ? core.template_file_text(base64ToBytes(kept.slice(4)), await tocdefText(), t.name) : kept;
}
// A user's document-file template `t` as a document; null for a text template, a shipped one, or none.
function templateDocument(t) {
  const kept = t?.user ? store.get(userTemplateKey(t.name, t.shared)) ?? "" : "";
  if (!kept.startsWith("b64:")) return null;
  try {
    return core.read_document(base64ToBytes(kept.slice(4)));
  } catch {
    return null;
  }
}
// tocdef.txt beside the templates (the contents styles of Layout, Table of Contents), read once; "" when missing.
let tocdef = null;
async function tocdefText() {
  if (tocdef === null) {
    try {
      const r = await fresh("templates/tocdef.txt");
      tocdef = r.ok ? await r.text() : "";
    } catch {
      tocdef = "";
    }
  }
  return tocdef;
}
// The user's templates changed: the lists are read again.
function userTemplatesChanged() {
  templateList = null;
  defaultTemplate = null;
}

// The template list of a dialog and its buttons (make default, hide, show always, region, show hidden), as File,
// New has them in the desktop program; `ids` names the controls. Kept between runs as the desktop program keeps
// them: the default template (DefaultTemplate), the hidden ones (HiddenTemplates, names separated by |) and Show
// Hidden Templates (ShowAllTemplates), and the region (TemplateRegion). Returns the state; `current` is the template
// chosen, null unless exactly one is. The list takes several, which Hide Template and Show Template Always act on
// together; `ready` says whether the rest of the dialog lets OK be pressed.
const NEW_TEMPLATES = { list: 10, default: 11, hide: 12, show: 13, region: 14, showHidden: 15 };
const IMPORT_TEMPLATES = { list: 7, default: 8, hide: 9, show: 10, region: 11, showHidden: 12 };
const REGION_NAMES = [mark("Western Hemisphere"), mark("Europe"), mark("Asia"), mark("Africa"), mark("Pacific"), mark("All Regions/All Languages")];
const DEFAULT_TEMPLATE = "English (UEB) - basic";
// The template for DAISY and NIMAS files, and the default templates it is offered in place of when one is imported.
const DAISY_TEMPLATE = "English (BANA Pre-UEB) - XML (Daisy-NISO-NIMAS)";
const DAISY_FROM = ["English (BANA Pre-UEB) - Literary Format", "English (BANA Pre-UEB Textbook DE) - Textbook Fmt"];
function templateChooser(d, ids, all) {
  const allRegions = core.LanguageList.region_bit(5);
  const region = Number.parseInt(store.get("TemplateRegion") ?? "5", 10);
  const s = {
    hidden: (store.get("HiddenTemplates") ?? "").split("|").filter(Boolean),
    default: store.get("DefaultTemplate") ?? DEFAULT_TEMPLATE,
    showHidden: store.get("ShowAllTemplates") === "yes",
    region: core.LanguageList.region_bit(region >= 0 && region <= 5 ? region : 5),
    chosen: [],
    ready: true,
    get current() {
      return this.chosen.length === 1 ? this.chosen[0] : null;
    },
  };
  const list = d.get(ids.list);
  if (list) list.multiple = true;
  // A template whose table is a listed language's belongs to its regions; any other is listed in every region. Show
  // Hidden Templates shows the hidden ones and those of the other regions.
  const regionsOf = (t) => (languageList ? languageList.template_regions(t.code) : allRegions);
  const listed = () =>
    all.filter((t) => s.showHidden || (!s.hidden.includes(t.name) && (regionsOf(t) & s.region) !== 0)).map((t) => t.name);
  // OK and Make Default need exactly one template. Hide Template and Show Template Always share a place: the second
  // shows when every chosen template is a hidden one.
  s.update = () => {
    d.enable(1, s.current !== null && s.ready);
    d.enable(ids.default, s.current !== null);
    const hidden = s.chosen.length > 0 && s.chosen.every((n) => s.hidden.includes(n));
    d.show(ids.hide, !hidden);
    d.enable(ids.hide, s.chosen.length > 0);
    d.show(ids.show, hidden);
  };
  // Fills the list and chooses `keep`, else the default template; none when neither is listed.
  s.fill = (keep) => {
    const names = listed();
    const chosen = [keep, s.default].find((n) => names.includes(n));
    d.setItems(ids.list, names, names.indexOf(chosen));
    s.chosen = chosen === undefined ? [] : [chosen];
    s.update();
  };
  d.setChecked(ids.showHidden, s.showHidden);
  s.fill(null);
  list?.addEventListener("change", () => {
    s.chosen = [...list.selectedOptions].map((o) => o.value);
    s.update();
  });
  d.get(ids.default)?.addEventListener("click", async () => {
    const name = s.current;
    if (name === null) return;
    if (s.hidden.includes(name)) {
      await message('This template is normally hidden, so it cannot be made the default.  You must first use the "Show Template Always" button.');
      return;
    }
    store.set("DefaultTemplate", name);
    s.default = name;
    s.fill(name);
  });
  d.get(ids.hide)?.addEventListener("click", async () => {
    if (s.current !== null && s.current === s.default) {
      await message("This is the default template.  It cannot be hidden unless you first choose another default.");
      return;
    }
    s.hidden.push(...s.chosen.filter((n) => n !== s.default && !s.hidden.includes(n)));
    store.set("HiddenTemplates", s.hidden.join("|"));
    // The hidden ones leave the list, and the default is chosen; while hidden ones are shown nothing moves.
    if (s.showHidden) s.update();
    else s.fill(null);
    list?.focus();
  });
  d.get(ids.show)?.addEventListener("click", () => {
    s.hidden = s.hidden.filter((n) => !s.chosen.includes(n));
    store.set("HiddenTemplates", s.hidden.join("|"));
    s.update();
    list?.focus();
  });
  d.get(ids.region)?.addEventListener("click", async () => {
    const current = [0, 1, 2, 3, 4, 5].find((i) => core.LanguageList.region_bit(i) === s.region) ?? 5;
    const { result, d: r } = await showDialog(1018, { setup: (r) => r.setItems(7, REGION_NAMES, current) });
    const chosen = r.chosenIn(7, REGION_NAMES);
    if (result === "ok" && chosen !== null) {
      store.set("TemplateRegion", String(chosen));
      s.region = core.LanguageList.region_bit(chosen);
      s.fill(s.current);
    }
  });
  d.get(ids.showHidden)?.addEventListener("change", () => {
    s.showHidden = d.checked(ids.showHidden);
    store.set("ShowAllTemplates", s.showHidden ? "yes" : "no");
    s.fill(s.current);
  });
  return s;
}

// File, New (dialog 1017): print or braille, and the template list with its buttons; the document takes the
// template chosen, as the desktop program's does.
async function fileNew() {
  const all = await templateNames();
  let state = null;
  const { result, d } = await showDialog(1017, {
    setup(d) {
      d.setRadio([7, 8], 0);
      state = templateChooser(d, NEW_TEMPLATES, all);
    },
  });
  if (result !== "ok") return;
  const template = all.find((t) => t.name === state?.current) ?? null;
  await newDocument(d.radio([7, 8]) === 1, template);
}

// A new empty document of a kind, from `template` (its file and name) or the default template.
async function newDocument(braille, template) {
  await addDocument();
  doc.kind = braille ? "braille" : "print";
  doc.name = untitledName(braille);
  doc.file = null;
  doc.ebraille = null;
  doc.saved = false;
  doc.documentFile = false;
  doc.printer = null;
  doc.hyphen = null;
  doc.template = template;
  doc.dirty = false;
  embosserDefaults();
  doc.view = newView(braille);
  setEditorText("");
  core?.editor_load_plain("");
  // A document-file template's setups, text and codes go into the new document, as the desktop program's File, New does.
  const made = templateDocument(template);
  let undefinedSetup = null;
  if (made) {
    undefinedSetup = takeSetups(made);
    if (made.running) {
      const text = core.editor_load(made.running);
      setEditorText(braille ? fromNA(text) : text);
      if (braille) core.editor_convert(editorText());
    }
    made.free();
  }
  showTitle();
  editor.focus();
  applyView();
  if (undefinedSetup) await message(undefinedSetup);
}

// The document takes the embosser setup, the page layout and the Printer Setup page of a document file (its own, or
// the template it is made with). Answers message 2358 when the embosser setup it names is no longer kept (its name
// is then left out; spec 25 10.1).
function takeSetups(d) {
  const braille = doc.kind === "braille";
  const l = d.embosser_layout ? JSON.parse(d.embosser_layout) : null;
  let undefinedSetup = null;
  if (d.embosser) {
    if (loadSetup(d.embosser)) doc.embosser = d.embosser;
    else
      undefinedSetup = tr`This document is set to use paper size "${l ? core.formName(l.layout.form) : ""}" on an undefined embosser ("${d.embosser}").  You must fix this in the "Document: Embosser Settings" dialogue before embossing the document; you should choose an embosser and paper size capable of fitting ${l?.lines ?? doc.lines} lines of ${l?.cells ?? doc.cells} cells to avoid reformatting the document.`;
  }
  // The page layout: cells and lines are taken by a braille document.
  if (l) {
    doc.layout = l.layout;
    // The DoubleSizePrint byte (layout +11), for File, Print's Interline Print box.
    doc.doubleSize = l.double_size ?? 0;
    if (braille) [doc.cells, doc.lines] = [l.cells, l.lines];
    else doc.embPage = [l.cells, l.lines];
  }
  // The Printer Setup page, the Global, Printer Setup page size when the file holds none (spec A16.4 unknown 6). A
  // print document is laid out on it; a braille document keeps it (spec A16.2).
  const [lines, chars] = d.print_page(...globalPrintPage());
  // A page of the file's own; a file with none follows Global, Printer Setup, and is saved with none.
  doc.printPageOwn = d.print_page(0, 0).every((n) => n > 0);
  if (braille) doc.printPage = [lines, chars];
  else [doc.lines, doc.cells] = [lines, chars];
  return undefinedSetup;
}

// The import dialog (1043): the templates, the import filters with the kind found chosen, and the code page (text
// kinds) or braille encoding (braille kinds) to read the file in. Null when cancelled.
async function importDialog(detected) {
  const filters = core
    .import_filters()
    .split("\n")
    .map((l) => {
      const [kind, name, marks = ""] = l.split("\t");
      return { kind, name, marks };
    });
  const names = filters.map((f) => f.name);
  const templates = await templateNames();
  let chooser = null;
  const pages = core.code_pages();
  const encs = await encodings();
  const encodingLabels = encs.map((e) => e.name);
  const codePage = store.get("CodePage") ?? core.default_import_code_page(/^Win/.test(navigator.userAgentData?.platform ?? navigator.platform ?? ""), navigator.language ?? "");
  // The braille encoding last chosen here, else the one braille is shown in.
  const importEncoding = encs.find((e) => e.id === store.get("ImportBrailleEncoding"))?.id ?? encodingNow().id;
  const encodingAt = encs.findIndex((e) => e.id === importEncoding);
  const showFor = (d, name) => {
    const marks = filters.find((f) => f.name === name)?.marks ?? "";
    const [label, items, at] = marks.includes("c")
      ? [tr("Code Page (Character Set):"), pages, pages.indexOf(codePage)]
      : marks.includes("e")
        ? [tr("Braille Encoding:"), encodingLabels, encodingAt]
        : ["", [], -1];
    d.setText(15, label);
    d.setItems(16, items, at >= 0 ? at : null);
    for (const id of [15, 16]) {
      const el = d.get(id);
      if (el) (el.closest(".row") ?? el).hidden = items.length === 0;
    }
    // OK is off while the file is said to be of no kind that can be read.
    chooser.ready = filters.find((f) => f.name === name)?.kind !== "Unsupported";
    chooser.update();
  };
  const { result, d } = await showDialog(1043, {
    setup(d) {
      chooser = templateChooser(d, IMPORT_TEMPLATES, templates);
      // A DAISY or NIMAS file is offered the template made for them when the default is a general BANA one.
      if (detected === "Daisy" && DAISY_FROM.includes(chooser.default)) chooser.fill(DAISY_TEMPLATE);
      const at = filters.findIndex((f) => f.kind === detected);
      d.setItems(14, names, at >= 0 ? at : names.length - 1);
      showFor(d, d.selected(14));
    },
    after(d) {
      d.get(14)?.addEventListener("change", () => showFor(d, d.selected(14)));
    },
  });
  if (result !== "ok") return null;
  const chosen = filters.find((f) => f.name === d.selected(14));
  const kind = chosen?.kind ?? detected;
  const filter = chosen?.name ?? detected;
  const marks = chosen?.marks ?? "";
  const choice = {
    kind,
    filter,
    braille: marks.includes("b"),
    codePage,
    encoding: importEncoding,
    template: templates.find((t) => t.name === chooser?.current) ?? null,
  };
  // What the list held is read before the notice opens; it is kept only once the notice is passed, as the desktop
  // program keeps it.
  const page = marks.includes("c") ? d.selected(16) : null;
  const encodingIndex = marks.includes("e") ? d.chosenIn(16, encodingLabels) : null;
  // Formatted braille read with interpretation may be laid out again: the notice, until it is turned off.
  if (kind === "FormattedBraille" && !braideSettings().preserve && !(await reformatNotice())) return null;
  if (page) {
    choice.codePage = page;
    store.set("CodePage", choice.codePage);
  } else if (encodingIndex !== null) {
    choice.encoding = encs[encodingIndex].id;
    store.set("ImportBrailleEncoding", choice.encoding);
  }
  return choice;
}

// The notice that formatted braille may be reformatted (1054), with its "Do not show this message again" box, kept
// as the desktop program keeps it (Mutable, BrailleReformatWarning: the answer plus one). False when closed without
// OK.
async function reformatNotice() {
  return onceNotice(
    "BrailleReformatWarning",
    tr('BrailleCraft may reformat your braille document. To avoid this, set the "Read formatted braille without interpretation" option in the Global: Formatted Braille Importer dialog.'),
  );
}

// A notice (1054) with its "Do not show this message again" box, kept under Mutable by `key`
// keeps it (the answer plus one). True on OK, or when OK was kept.
async function onceNotice(key, text) {
  const kept = Number(store.get(`Mutable.${key}`));
  if (kept > 0) return kept - 1 === 1;
  const { result, d } = await showDialog(1054, { title: "BrailleCraft", setup: (d) => d.setText(5, tr(text)) });
  const answer = result === "ok" ? 1 : 2;
  if (d.checked(6)) store.set(`Mutable.${key}`, String(answer + 1));
  return answer === 1;
}

// Global, Printer Setup and Global, Embosser Setup first say that their changes do not affect the open document,
// when one is open, and open only on OK.
const GLOBAL_PRINTER_WARNING =
  mark("Changes that you make through Global, Printer Setup will not affect this document.  Use Document, Printer Setup instead to change document settings.");
const GLOBAL_EMBOSSER_WARNING =
  mark("Changes that you make through Global, Embosser Setup will not affect this document.  Use Document, Embosser Setup instead to change document settings.");

// Global, Formatted Braille Importer, kept under fixed names; a value that is missing
// or not understood keeps its default (main page numbers lower right, reference page numbers upper right, no running
// head or foot, 30 lines of 40 cells, formatting not preserved).
const BRAIDE_CORNERS = ["NoPages", "UpperLeft", "UpperRight", "LowerLeft", "LowerRight"];
const BRAIDE_SIDES = ["None", "Odd", "Even", "Both"];
function braideSettings() {
  const get = (key) => store.get(`FormattedBrailleImporter.${key}`);
  const word = (key, list, d) => {
    const i = list.findIndex((w) => w.toLowerCase() === (get(key) ?? "").trim().toLowerCase());
    return i >= 0 ? i : d;
  };
  const num = (key, d) => {
    const n = Number(get(key));
    return Number.isInteger(n) && n > 0 ? n : d;
  };
  return {
    oddMain: word("OddMainPages", BRAIDE_CORNERS, 4),
    evenMain: word("EvenMainPages", BRAIDE_CORNERS, 4),
    oddReference: word("OddReferencePages", BRAIDE_CORNERS, 2),
    evenReference: word("EvenReferencePages", BRAIDE_CORNERS, 2),
    header: word("Header", BRAIDE_SIDES, 0),
    footer: word("Footer", BRAIDE_SIDES, 0),
    lines: num("MaxLen", 30),
    cells: num("MaxWidth", 40),
    preserve: (get("PreserveFormatting") ?? "no").trim().toLowerCase() === "yes",
  };
}
function saveBraideSettings(s) {
  const set = (key, v) => store.set(`FormattedBrailleImporter.${key}`, String(v));
  set("OddMainPages", BRAIDE_CORNERS[s.oddMain]);
  set("EvenMainPages", BRAIDE_CORNERS[s.evenMain]);
  set("OddReferencePages", BRAIDE_CORNERS[s.oddReference]);
  set("EvenReferencePages", BRAIDE_CORNERS[s.evenReference]);
  set("Header", BRAIDE_SIDES[s.header]);
  set("Footer", BRAIDE_SIDES[s.footer]);
  set("MaxLen", s.lines);
  set("MaxWidth", s.cells);
  set("PreserveFormatting", s.preserve ? "yes" : "no");
}

// The document kind an imported file asked for itself (a "(this_is_a_braille_document)" or
// "(this_is_a_print_document)" paragraph, taken out by the import): 1 braille, 0 print, -1 nothing, when the file's
// own kind decides.
function forcedKind(imported, kindBraille) {
  return imported.forced_braille === 1 ? true : imported.forced_braille === 0 ? false : kindBraille;
}

// The Word importer's Unknown Characters setting, which coded text import uses: its list words by position
// ("ignore" 0 marks with "*", "asterisc" 1 writes nothing, "hex" 2 the Unicode value); 0 when it is not kept.
function unknownCharacters() {
  const i = ["ignore", "asterisc", "hex"].indexOf((store.get("Word.UnknownCharacters") ?? "").trim().toLowerCase());
  return i >= 0 ? i : 0;
}

// The file's braille characters in North American braille ASCII, as the formatted braille import's first step reads
// them: each character that is not a control character and that the file's encoding lists becomes the North
// American character of the same cell; any other byte stays as it is.
async function northAmerican(bytes, encodingId) {
  const enc = (await encodings()).find((e) => e.id === encodingId);
  // Unicode braille patterns name their dots themselves; the importer reads them.
  if (!enc || encodingId === "north-american" || core.is_unicode_braille(bytes)) return bytes;
  const cellOf = new Map();
  enc.cells.forEach((chars, p) => {
    for (const c of chars ?? "") if (!cellOf.has(c)) cellOf.set(c, p);
  });
  const na = naCells();
  return bytes.map((b) => {
    if (b < 0x80 && (b < 0x20 || b === 0x7f)) return b;
    const p = cellOf.get(String.fromCharCode(b));
    const c = p === undefined ? undefined : [...(na[p] ?? "")][0];
    return c && c.codePointAt(0) < 0x100 ? c.codePointAt(0) : b;
  });
}

// The print-to-braille table a document made from this template text names, for the Han script's language.
function forwardTableOf(templateSource) {
  try {
    return core.new_document(false, "", templateSource).tables[0] ?? "";
  } catch {
    return "";
  }
}

// The style names a document made from this template text has, for the Word recipe's math steps.
function styleNamesOf(templateSource) {
  try {
    return core.new_document(false, "", templateSource).style_names;
  } catch {
    return [];
  }
}

// Text recognition of a PDF's scanned pages (plan line D10): a worker (ocr-worker.js) with its own module (pkg-ocr,
// bc-web-ocr) and the two model files (models/), started the first time a PDF has scanned pages and kept for the
// session, so the core every visitor downloads does not carry them and the page stays live while pages are read. The
// status line says which page is being read; the words go to the core's import as JSON by page, and a page that could
// not be read carries the reason, which the import's notice says.
let ocrWorker = null;
let ocrFresh = null;
let ocrAsked = 0;
const ocrWaiting = new Map();
async function askOcr(message, transfer = []) {
  await (ocrFresh ??= fresh("ocr-worker.js").catch(() => {}));
  if (!ocrWorker) {
    ocrWorker = new Worker("ocr-worker.js", { type: "module" });
    ocrWorker.onmessage = (event) => {
      const done = ocrWaiting.get(event.data.id);
      ocrWaiting.delete(event.data.id);
      if (event.data.ok) done?.resolve(event.data);
      else done?.reject(new Error(event.data.error));
    };
    ocrWorker.onerror = (event) => {
      for (const done of ocrWaiting.values()) done.reject(new Error(event.message || tr("the text recognition worker stopped")));
      ocrWaiting.clear();
      ocrWorker = null;
    };
  }
  const id = ++ocrAsked;
  return new Promise((resolve, reject) => {
    ocrWaiting.set(id, { resolve, reject });
    ocrWorker.postMessage({ id, ...message }, transfer);
  });
}

// An InDesign file (.indd, .indt) as IDML, which the core reads (plan line D13): by a module of its own (pkg-indesign,
// bc-web-indesign), loaded for the first such file, so the core every visitor downloads does not carry the converter.
let indesign = null;
async function inddToIdml(bytes) {
  sayProgress("Reading the InDesign file...");
  indesign ??= await freshModule("pkg-indesign/bc_web_indesign");
  return indesign.indd_to_idml(bytes);
}

// Says how the reading goes, in the status line and to a screen reader.
function sayProgress(text) {
  statusLine.textContent = tr(text);
  announce(text);
}

// The same for long work of the core, which holds the page while it runs: said, and shown with the wait cursor, before
// it starts. Short work (`size`, in characters or bytes) says nothing.
const LONG_WORK = 200000;
async function sayWork(text, size) {
  if (size < LONG_WORK) return;
  sayProgress(text);
  document.documentElement.classList.add("busy");
  await new Promise((resolve) => setTimeout(resolve, 60));
  // The work follows at once; this runs when it is over.
  setTimeout(() => {
    document.documentElement.classList.remove("busy");
    if (statusLine.textContent === tr(text)) statusLine.textContent = "";
  }, 0);
}

async function loadOcr(text) {
  sayProgress(text);
  await askOcr({ kind: "load" });
}

async function readScannedPages(bytes, pages) {
  if (!pages.length) {
    return "";
  }
  const words = {};
  try {
    await loadOcr("Loading text recognition for the scanned pages...");
  } catch (err) {
    for (const p of pages) {
      words[p] = tr`its module could not be loaded (${String(err.message ?? err)}).`;
    }
    statusLine.textContent = "";
    return JSON.stringify(words);
  }
  for (const [n, p] of pages.entries()) {
    sayProgress(tr`Reading page ${n + 1} of ${pages.length} scanned pages (text recognition)...`);
    try {
      words[p] = JSON.parse((await askOcr({ kind: "read", bytes: bytes.slice(), page: p })).words);
    } catch (err) {
      words[p] = String(err.message ?? err);
    }
  }
  statusLine.textContent = "";
  return JSON.stringify(words);
}

// A file as the import dialog's choice says to read it: { braille, running } (text with codes) or { braille, plain },
// with the template chosen; null after saying why it cannot be read. A PDF becomes print with codes, its styles named
// as the template names them; coded and formatted text, coded and formatted braille and Orbit braille go through the
// import chain of their kind; an unsupported file is refused with its message.
async function readImport(bytes, choice) {
  const template = choice.template;
  await sayWork("Importing the document...", bytes.length);
  if (choice.kind === "Pdf" || choice.kind === "Picture") {
    // The settings first, when Show This Dialog for Each Import is checked; Cancel there cancels the import.
    if (choice.kind === "Pdf" && pdfSettings().ShowAtImport && !(await pdfOptions())) return null;
    try {
      if (choice.kind === "Picture") {
        // A picture is read as a scanned PDF (plan line D14); its decoders are in the text recognition module.
        await loadOcr("Loading text recognition for the picture...");
        bytes = (await askOcr({ kind: "picture", bytes: bytes.slice() })).pdf;
      }
      const options = JSON.stringify(pdfOptionsOf(pdfSettings()));
      const words = await readScannedPages(bytes, JSON.parse(await pdfReader((m) => m.pdf_scanned_pages(bytes, options))));
      await importFiles();
      const source = await textOfTemplate(template);
      const names = styleNamesOf(source).join("\n");
      const got = JSON.parse(await pdfReader((m) => m.import_pdf(bytes, names, options, words)));
      if (got.notice) {
        await messageBox(got.notice);
      }
      const imported = await imports(() => core.import_pdf_text(got.text, JSON.stringify(wordOptions(forwardTableOf(source), styleNamesOf(source))), unknownCharacters()));
      if (imported.errors) await message(imported.errors);
      return { braille: false, running: imported.running, template };
    } catch (err) {
      await message(String(err.message ?? err));
      return null;
    }
  }
  // A Word document (2007 and later, or 6 to 2003) goes through the Word recipe with the Global Word Importer and
  // Import Options settings and the style map the chosen template names; an RTF file through the 6 to 2003 one's.
  if (["Docx", "Word", "Rtf"].includes(choice.kind)) {
    let imported;
    try {
      await importFiles();
      const templateSource = await textOfTemplate(template);
      const map = core.word_map_name(templateSource);
      const options = JSON.stringify(wordOptions(forwardTableOf(templateSource), styleNamesOf(templateSource)));
      const run = { Word: core.import_doc, Rtf: core.import_rtf }[choice.kind] ?? core.import_docx;
      imported = await imports(() => run(bytes, options, map, unknownCharacters()));
    } catch (err) {
      await message(String(err.message ?? err));
      return null;
    }
    if (imported.errors) await message(imported.errors);
    return { braille: forcedKind(imported, false), running: imported.running, template };
  }
  // A Markdown file becomes HTML and goes through the HTML recipe; an HTML or SGML file goes through it as it is; an
  // EPUB book's content documents go through it joined in reading order and a PowerPoint presentation's slides or an
  // InDesign document's stories as HTML;
  // OpenDocument, Excel and DAISY files go through their recipes, and the other spreadsheets (Excel 97-2003 and XLSB,
  // OpenDocument, CSV and TSV) through the Excel recipe's steps. All with the Word importer's hyperlink and
  // unknown-character settings.
  const xmlKinds = ["OpenDocument", "Xlsx", "Xls", "Xlsb", "Ods", "Csv", "Tsv", "Daisy", "Bbx", "MathMl", "AsciiMath", "Mobi", "Fb2", "XmlDoc", "Scribus", "AsciiDoc", "Rst"];
  if (["Markdown", "Sgml", "Epub", "Pptx", "InDesign", "Ebraille", "BbxBraille", ...xmlKinds].includes(choice.kind)) {
    let imported;
    try {
      await importFiles();
      const templateSource = await textOfTemplate(template);
      const options = wordOptions(forwardTableOf(templateSource), styleNamesOf(templateSource));
      if (choice.kind === "InDesign" && bytes[0] !== 0x50) {
        // Not an IDML package (a zip, "PK").
        bytes = await inddToIdml(bytes);
      }
      if (choice.kind === "Ebraille") {
        // An eBraille package is read back as a braille document with the template's style names.
        imported = await imports(() => core.import_ebraille(bytes, JSON.stringify(wordOptions("", styleNamesOf(templateSource)))));
      } else if (choice.kind === "BbxBraille") {
        imported = await imports(() => core.import_bbx_braille(bytes, JSON.stringify(wordOptions("", styleNamesOf(templateSource))), braideArray()));
      } else if (xmlKinds.includes(choice.kind)) {
        imported = await imports(() => core.import_xml(bytes, choice.kind, JSON.stringify(options), unknownCharacters()));
      } else {
        const run = { Sgml: core.import_html, Epub: core.import_epub, Pptx: core.import_pptx, InDesign: core.import_idml }[choice.kind] ?? core.import_markdown;
        imported = await imports(() => run(bytes, JSON.stringify(options), unknownCharacters()));
      }
    } catch (err) {
      await message(String(err.message ?? err));
      return null;
    }
    if (imported.errors) await message(imported.errors);
    // An EPUB book's title, authors and language, or an eBraille file's metadata, for the document's eBraille
    // metadata.
    const metadata = imported.metadata ? JSON.parse(imported.metadata) : null;
    return { braille: forcedKind(imported, choice.kind === "Ebraille" || choice.kind === "BbxBraille"), running: imported.running, template, metadata };
  }
  // A Pages 2009 document goes through its recipe with the Word importer's settings and the style map the chosen
  // template names; a WordPerfect document with the WordPerfect Importer's settings; an HWP and a LaTeX file with the
  // Word importer's hyperlink and Import Options settings.
  if (["Pages", "WordPerfect", "Hangul", "Tex"].includes(choice.kind)) {
    let imported;
    try {
      await importFiles();
      const templateSource = await textOfTemplate(template);
      const options = JSON.stringify(wordOptions(forwardTableOf(templateSource), styleNamesOf(templateSource)));
      if (choice.kind === "Pages") {
        imported = await imports(() => core.import_pages(bytes, options, core.word_map_name(templateSource), unknownCharacters()));
      } else if (choice.kind === "WordPerfect") {
        imported = await imports(() => core.import_wordperfect(bytes, JSON.stringify(wordPerfectOptions()), options));
      } else {
        imported = await imports(() => core.import_xml(bytes, choice.kind, options, unknownCharacters()));
      }
    } catch (err) {
      await message(String(err.message ?? err));
      return null;
    }
    if (imported.errors) await message(imported.errors);
    return { braille: forcedKind(imported, false), running: imported.running, template };
  }
  if (CHAIN_KINDS.includes(choice.kind)) {
    let imported;
    try {
      imported = await importChain(bytes, choice, template);
    } catch (err) {
      await message(String(err.message ?? err));
      return null;
    }
    if (imported.long_page) await message("Page depth exceeded.");
    if (imported.errors) await message(imported.errors);
    // Braille from before UEB becomes print here, with the table of its own code and the template's styles; the
    // document keeps the template's tables, to be translated to UEB with.
    if (imported.back_table) {
      try {
        const e = await engine(await tableFor(imported.back_table));
        if (!e) throw new Error(`no translation table ${imported.back_table} in tables`);
        const file = core.new_document(true, "", await textOfTemplate(choice.template));
        await sayWork("Translating the document...", imported.running.length);
        return { braille: false, running: await translateText(e, core.running_text(imported.running), file, true, ""), template };
      } catch (err) {
        await message(tr`Translation failed: ${err.message ?? err}`);
        return null;
      }
    }
    return { braille: forcedKind(imported, choice.braille), running: imported.running, template };
  }
  await message(importRefusal(choice));
  return null;
}

// The files the import chains read, fetched once.
let importFilesLoaded = false;
async function importFiles() {
  if (!importFilesLoaded) {
    for (const name of core.import_file_names()) core.import_add_file(name, await fetchBytes(`tables/${name}`));
    importFilesLoaded = true;
  }
}

// What `run`, an import of the core's, gives. A Japanese text in kanji needs the dictionary, which is large and so
// fetched only then; the import then runs again.
async function imports(run) {
  const imported = await run();
  const wants = core.import_wants();
  if (!wants) return imported;
  try {
    statusLine.textContent = tr`Loading the Japanese dictionary...`;
    core.import_add_file(wants, await fetchBytes(`tables/${wants}`));
  } catch {
    return imported;
  } finally {
    statusLine.textContent = "";
  }
  return run();
}

// The text of `template` (the import dialog's choice), else the File, New default template's text.
async function textOfTemplate(template) {
  try {
    return template ? await templateFileText(template) : await templateText();
  } catch {
    return templateText();
  }
}

// The Word importer's settings as the Global Word Importer (1036) and Import Options (1037) dialogs last kept them
// (showDialog memory), the defaults where a dialog was never confirmed; the JSON shape of the core's
// Word options.
// The WordPerfect Importer's settings (Global, WordPerfect Importer, 1035) as they were last kept, the defaults where
// the dialog was never confirmed (spec B26 section 5): the indent in hundredths of the chosen unit, as 1200ths of an
// inch.
function wordPerfectOptions() {
  const flag = (key, d) => {
    const v = store.get(`WordPerfect.${key}`);
    return v == null ? d : v.trim().toLowerCase() === "yes";
  };
  const style = ["none", "skipline", "newlinetag", "skipandtag"].indexOf((store.get("WordPerfect.ParagraphStyle") ?? "").trim().toLowerCase());
  let indent = parseInt(store.get("Wordperfect.Indent") ?? "25", 10);
  if (Number.isNaN(indent)) indent = 25;
  if ((store.get("WordPerfect.Units") ?? "").trim().toLowerCase() === "centimeters") indent = Math.trunc((indent * 100) / 254);
  return {
    cbc_courier: flag("CBCForCourier", false),
    preserve_hard_pages: flag("PreserveHardPageBreaks", true),
    compress_skipped: flag("CompressSkippedLines", true),
    mark_print_pages: flag("MarkPrintPageBreaks", false),
    paragraph_style: style >= 0 ? style : 1,
    indent: Math.trunc((indent * 1200 + 50) / 100),
  };
}

function wordOptions(forwardTable = "", styles = []) {
  const kept = (rid) => {
    try {
      return new Map(JSON.parse(store.get(`dialog.${rid}.`) ?? "[]"));
    } catch {
      return new Map();
    }
  };
  const w = kept(1036);
  const i = kept(1037);
  const flag = (m, id, d) => (typeof m.get(id) === "boolean" ? m.get(id) : d);
  const PAGES = ["Ignore", "Internal", "Scanned", "Publishers"];
  const pageItems = [mark("Ignore"), mark("Mark from Word document"), mark("Treat hard page breaks as print page breaks"), mark("Use publishers' <ipp no=#> reference page tags")];
  // In the dialog's order, which is the hyperlink action's (0 URL, 1 text, 2 both, 3 link codes).
  const linkItems = [mark("URLs Only"), mark("Text Only"), mark("Both Text and URLs"), mark("Structured Hyperlinks")];
  const pages = Math.max(0, pageItems.indexOf(w.get(10)));
  const links = linkItems.indexOf(i.get(7));
  const hanLanguage = (store.get("Word.HanScriptLanguage") ?? "").trim().toLowerCase();
  return {
    braille_fonts: flag(w, 11, false),
    cbc: flag(w, 6, false),
    ignore_bold: flag(w, 14, false),
    ignore_italics: flag(w, 15, false),
    ignore_underline: flag(w, 16, false),
    // The defaults (the settings descriptor table): language switches ignored, hard page breaks kept,
    // embedded codes [[*...*]] allowed, print page breaks ignored.
    ignore_lang: flag(w, 17, true),
    hard_pages: flag(w, 7, true),
    skipped_lines: flag(w, 8, false),
    print_pages: PAGES[pages],
    hyperlinks: links >= 0 ? links : 2,
    remove_duplicates: flag(i, 8, true),
    auto_tag_cbc: flag(i, 19, true),
    codes: flag(w, 12, true),
    typeforms: ["S", "1", "2", "3", "4", "5"].map((c) => store.get(`Word.Typeform${c}`) ?? ""),
    add_spaces: flag(i, 20, false),
    remove_dash_spaces: flag(i, 21, false),
    // The Han script: the language by the document's print-to-braille table (HanScriptAuto), else HanScriptLanguage.
    han_auto: (store.get("Word.HanScriptAuto") ?? "yes").trim().toLowerCase() === "yes",
    han_language: Math.max(0, HAN_LANGUAGES.findIndex((w) => w.toLowerCase() === hanLanguage)),
    forward_table: forwardTable,
    styles,
    // Global, PowerPoint Importer: a presentation's speaker notes after each slide.
    slide_notes: speakerNotes(),
  };
}

// The formatted braille importer's settings, as the core takes them.
function braideArray() {
  const s = braideSettings();
  return new Int32Array([s.oddMain, s.evenMain, s.oddReference, s.evenReference, s.header, s.footer, s.lines, s.cells, s.preserve ? 1 : 0]);
}

// A file through the import chain of its kind, the chain's tables fetched once.
async function importChain(bytes, choice, template) {
  await importFiles();
  const source = await textOfTemplate(template);
  const options = JSON.stringify(wordOptions(forwardTableOf(source), styleNamesOf(source)));
  const input = ["FormattedBraille", "PreUebBraille"].includes(choice.kind) ? await northAmerican(bytes, choice.encoding) : bytes;
  return imports(() => core.import_file(input, choice.kind, options, choice.codePage, unknownCharacters(), braideArray()));
}

// ------------------------------------------------------------------ commands

const fileInput = $("file-input");
fileInput.addEventListener("change", async () => {
  const file = fileInput.files[0];
  fileInput.value = "";
  if (file) await openBytes(file.name, new Uint8Array(await file.arrayBuffer()));
});

// File, Open's file types in the desktop dialog's order (commands.rs pick_file): the original's types, then the
// other kinds BrailleCraft imports; the browser adds All Files. Only a browser with a file picker API shows them.
// shortcut: the browser's picker chooses the first type, not All Files as the desktop dialog does; no browser API
// chooses another.
const OPEN_TYPES = [
  [mark("BrailleCraft Files"), [".dxp", ".dxb"]],
  [mark("Formatted Braille Files"), [".brf", ".brl"]],
  [mark("Portable Document Format"), [".pdf"]],
  [mark("Word Documents"), [".doc", ".docx"]],
  [mark("WordPerfect Files"), [".wp", ".wpd", ".wp5", ".wp6"]],
  [mark("HTML Files"), [".htm", ".html"]],
  [mark("DAISY and NIMAS Files"), [".xml"]],
  [mark("LaTeX Files"), [".tex"]],
  [mark("Excel Workbooks"), [".xlsx", ".xls", ".xlsb"]],
  [mark("OpenDocument Spreadsheets"), [".ods"]],
  [mark("CSV and TSV Files"), [".csv", ".tsv", ".tab"]],
  [mark("OpenDocument Text"), [".odt"]],
  [mark("Pages Documents"), [".pages"]],
  [mark("Hangul Documents"), [".hwp"]],
  [mark("PEF Files"), [".pef"]],
  [mark("MusicXML Scores"), [".musicxml", ".mxl", ".xml"]],
  [mark("Markdown Files"), [".md", ".markdown"]],
  [mark("Rich Text Format"), [".rtf"]],
  [mark("EPUB Books"), [".epub"]],
  [mark("PowerPoint Presentations"), [".pptx"]],
  [mark("InDesign Documents"), [".idml", ".indd", ".indt"]],
  [mark("Pictures"), [".png", ".jpg", ".jpeg", ".tif", ".tiff", ".gif", ".bmp"]],
  [mark("eBraille Files"), [".ebrl"]],
  [mark("BrailleBlaster Files"), [".bbx", ".bbz"]],
  [mark("Kindle and FictionBook Files"), [".mobi", ".azw", ".azw3", ".prc", ".fb2", ".fbz"]],
  [mark("MathML and AsciiMath Files"), [".mml", ".mathml", ".asciimath", ".amath"]],
  [mark("TEI and DocBook Files"), [".xml", ".tei", ".docbook", ".dbk"]],
  [mark("Scribus Documents"), [".sla", ".sla.gz"]],
  [mark("AsciiDoc Files"), [".adoc", ".asciidoc"]],
  [mark("reStructuredText Files"), [".rst", ".rest"]],
];

async function pickOpenFile() {
  if (!window.showOpenFilePicker) return fileInput.click();
  let handle;
  try {
    [handle] = await window.showOpenFilePicker({
      types: OPEN_TYPES.map(([description, ext]) => ({ description: tr(description), accept: { "application/octet-stream": ext } })),
    });
  } catch (e) {
    // Cancel ends quietly; a picker the page may not open (no user gesture, a frame) falls back to the file box.
    if (e.name !== "AbortError") fileInput.click();
    return;
  }
  const file = await handle.getFile();
  await openBytes(file.name, new Uint8Array(await file.arrayBuffer()));
}

// A Pages 2009 folder bundle (a .pages folder rather than a zip), read as the desktop program reads one
// (xml_import::pages_bundle): its index.xml, or index.xml.gz inflated; null when it holds neither. `get` gives the
// folder's file of a name, or null.
async function pagesFolderBytes(get) {
  const plain = await get("index.xml");
  if (plain) return new Uint8Array(await plain.arrayBuffer());
  const packed = await get("index.xml.gz");
  if (!packed) return null;
  return new Uint8Array(await new Response(packed.stream().pipeThrough(new DecompressionStream("gzip"))).arrayBuffer());
}

async function openPagesFolder(name, get) {
  const bytes = await pagesFolderBytes(get);
  if (!bytes) return message(tr`The folder ${name} is not a Pages document: it holds no index.xml.`);
  await openBytes(/\.pages$/i.test(name) ? name : `${name}.pages`, bytes);
}

// File, Open Pages Folder (BrailleCraft's own, web only: a browser's file picker cannot choose a folder): the
// browser's folder picker where it has one, else a file box that takes a folder.
const folderInput = document.createElement("input");
folderInput.type = "file";
folderInput.webkitdirectory = true;
folderInput.hidden = true;
document.body.append(folderInput);
folderInput.addEventListener("change", async () => {
  const files = [...folderInput.files];
  folderInput.value = "";
  if (!files.length) return;
  const name = files[0].webkitRelativePath.split("/")[0];
  // Only the folder's own files, not those of folders inside it.
  await openPagesFolder(name, async (n) => files.find((f) => f.webkitRelativePath === `${name}/${n}`) ?? null);
});

async function pickPagesFolder() {
  if (!window.showDirectoryPicker) return folderInput.click();
  let dir;
  try {
    dir = await window.showDirectoryPicker();
  } catch (e) {
    if (e.name !== "AbortError") folderInput.click();
    return;
  }
  await openPagesFolder(dir.name, async (n) => {
    try {
      return await (await dir.getFileHandle(n)).getFile();
    } catch {
      return null;
    }
  });
}

const OPEN_PAGES_FOLDER = 1190;
{
  const items = MENUS[0].items;
  items.splice(items.findIndex((e) => e.id === 1102) + 1, 0, { id: OPEN_PAGES_FOLDER, label: tr("Open Pages &Folder..."), shortcut: "", kind: "normal" });
}

// A file opened as a new document beside those open (File, Open; a recent document; with `recovered`, an autosaved
// document from the recovery wizard, given back what it was).
// Files of finished braille pages: a PEF file, and a MusicXML score, which becomes braille music in the page size of a
// new document by the settings of Global, Music Importer.
const FINISHED = new Set(["Pef", "MusicXml"]);
async function finishedPages(kind, bytes) {
  if (kind === "Pef") return { braille: true, running: core.pef_open(new TextDecoder().decode(bytes)), saved: true };
  const [, cells, lines] = defaultLayout();
  const kept = (key) => store.get(`Music.${key}`) ?? "";
  const [running, notices] = core.music_open(bytes, cells, lines, kept("Score"), kept("Keyboard"), kept("PedalMarks"));
  if (notices) await message(notices);
  return { braille: true, running, saved: true };
}

async function openBytes(name, bytes, recovered = null, choice = null) {
  const file = { name };
  const ext = file.name.split(".").pop().toLowerCase();
  // The file's kind from its name and first bytes, as the desktop program finds it; a file that is not a document
  // file goes through the import dialog. The open document is left as it is until the file has been read.
  const detected = core ? core.detect_file(file.name, bytes) : "";
  let d = null;
  let read = null;
  if (detected === "Document") {
    try {
      d = core.read_document(bytes);
    } catch (err) {
      await message(String(err.message ?? err));
      return;
    }
  } else if (core && FINISHED.has(detected)) {
    // A PEF file or a score opens as a braille document with no import dialog, as in the desktop program.
    try {
      read = await finishedPages(detected, bytes);
    } catch (err) {
      await message(String(err.message ?? err));
      return;
    }
  } else if (core) {
    // A choice given (the help's Emboss) skips the import dialog.
    choice ??= await importDialog(detected);
    if (!choice) return;
    read = await readImport(bytes, choice);
    if (!read) return;
  } else {
    // With no core, any file as text, a braille one by its name.
    read = { braille: /^(brf|brl|bru)$/.test(ext), plain: decodeTextFile(bytes).replaceAll("\f", "\n") };
  }
  // The file opens as a document of its own beside those open.
  await addDocument();
  // A document file opened leaves the recent documents; its bytes are kept to reopen it from there later.
  if (d && !recovered) {
    inRecentList = recent.includes(name);
    recentRemove(name);
    keepRecentBytes(name, bytes);
  }
  embosserDefaults();
  doc.printer = null;
  // The file's own hyphenation; an imported file takes its template's (documentFile).
  doc.hyphen = d ? 2901 + d.hyphenation : null;
  doc.template = null;
  doc.dirty = false;
  if (d) {
    doc.kind = d.braille ? "braille" : "print";
    newPage();
    // The editor takes the file's codes as codes; brackets in its text stay text.
    const text = core.editor_load(d.running);
    setEditorText(d.braille ? fromNA(text) : text);
    if (d.braille) core.editor_convert(editorText());
    // An older table's name becomes that of the table that took its place.
    const older = d.take_newer_tables();
    // The first table's own companions, whatever the file names beside it.
    (await languages())?.settle(d);
    doc.file = d;
    // The document's eBraille metadata, as the file keeps it.
    doc.ebraille = d.ebraille_metadata ? JSON.parse(d.ebraille_metadata) : null;
    doc.saved = true;
    // Read from a document file: File, Save writes it again without asking (spec A15.10).
    doc.documentFile = true;
    // The caret where the document was saved (settings +22, spec 05 section A10), only for a file whose saved view
    // is taken (see below); else the start.
    const at = core.restores_view(inRecentList, d.view_font) ? d.caret : 0;
    editor.setSelectionRange(at, at);
    // The document's own embosser setup, page layout and Printer Setup page, as the file keeps them.
    const undefinedSetup = takeSetups(d);
    if (older) await message(core.older_table_notice());
    if (undefinedSetup) await message(undefinedSetup);
    // A translation table this copy does not have: another is offered.
    await chooseMissingTable();
  } else {
    doc.kind = read.braille ? "braille" : "print";
    newPage();
    if (read.running !== undefined) {
      const text = core.editor_load(read.running);
      setEditorText(read.braille ? fromNA(text) : text);
      if (read.braille) core.editor_convert(editorText());
    } else {
      // A text file holds no codes: all of it is text.
      setEditorText(read.braille ? fromNA(read.plain) : read.plain);
      core?.editor_load_plain(editorText());
    }
    doc.file = null;
    doc.ebraille = read.metadata ?? null;
    doc.saved = read.saved ?? false;
    // An imported file is not a document file: File, Save asks (spec A15.10).
    doc.documentFile = false;
    doc.template = read.template ?? null;
    const made = templateDocument(doc.template);
    if (made) {
      const undefinedSetup = takeSetups(made);
      made.free();
      if (undefinedSetup) await message(undefinedSetup);
    }
    // An imported file is a new document: the caret at its start, as in the desktop program (setting a text
    // field's value leaves the caret at the end).
    editor.setSelectionRange(0, 0);
  }
  doc.name = file.name;
  // A document opens in its kind's default view (Global, Default Views). A document file's saved view (its
  // translated line) is taken only when it is reopened from the recent documents list with a valid view font in it
  // (spec 27 section 9, unknown 6).
  doc.view = newView(doc.kind === "braille");
  if (doc.file && core.restores_view(inRecentList, doc.file.view_font)) {
    doc.view.translated = doc.file.translated_line;
    // Six-key entry is kept in the file for both kinds of document.
    doc.view.six_key = doc.file.six_key;
    doc.view.codes = doc.file.coded_view;
    doc.view.font = VIEW_FONTS[doc.file.font] ?? doc.view.font;
  }
  inRecentList = false;
  if (recovered) {
    // Its document file (Save writes it again), the file it was imported from (Save asks), or untitled; changed.
    doc.name = recovered.kind === "untitled" ? untitled(recovered.braille, recovered.untitled) : recovered.name;
    doc.documentFile = recovered.kind === "saved";
    doc.saved = recovered.kind !== "untitled";
    doc.dirty = true;
  }
  showTitle();
  editor.focus();
  applyView();
  locatorAfterOpen();
  if (d?.holds_music) await musicNotice(false);
}

// File, Translate: a new document made from this one, as the desktop program does: the whole text through the
// document's own rules table with its initial codes and styles; the new document keeps the tables, initial codes,
// styles and page numbering, and a braille one takes 40 cells.
async function translateDocument() {
  if (!core) {
    await message(CORE_MISSING);
    return;
  }
  // A document this page translated is translated again after a question (dialog 1053), until its box is checked with Yes.
  if (doc.translated && store.get("Mutable.AlreadyTranslatedWarning") !== "2") {
    const { result, d } = await showDialog(1053, { closes: [5] });
    if (result !== "5") return;
    if (d.checked(7)) store.set("Mutable.AlreadyTranslatedWarning", "2");
  }
  if (!editorText()) {
    await message("The file that you are trying to translate is empty.");
    return;
  }
  const toBraille = doc.kind === "print";
  // A table this copy does not have: another is offered; without one there is nothing to translate with.
  if ((await chooseMissingTable()) === false) return;
  const { e, file, code } = await documentEngine();
  if (!e) {
    // As the desktop program's engine says it of a table it does not have.
    await message(tr`Translation failed: A translation table could not be read: no translation table ${code} in tables`);
    return;
  }
  let out;
  try {
    await sayWork("Translating the document...", editor.value.length);
    // In running form, so the translation's codes are codes in the new document.
    out = await translateAt(e, storedText(), file, !toBraille, editor.selectionStart);
  } catch (err) {
    await message(tr`Translation failed: ${err.message ?? err}`);
    return;
  }
  const untitled = isUntitled(doc);
  const name = untitled ? untitledName(toBraille) : `${stem()}${toBraille ? ".brf" : ".txt"}`;
  // The translation is a new document beside this one, which is left as it is; it keeps this one's embosser,
  // layout and settings.
  const from = { ...doc };
  await addDocument();
  Object.assign(doc, from, { layout: { ...from.layout }, embPage: [...from.embPage], printPage: from.printPage && [...from.printPage], highlight: null, documentFile: false });
  const text = core.editor_load(out.running);
  doc.file = file.as_kind(toBraille, text);
  doc.kind = toBraille ? "braille" : "print";
  // Its page: the embosser page of a print document, the printer page of a braille one.
  if (toBraille) {
    doc.printPage = [from.lines, from.cells];
    [doc.cells, doc.lines] = from.embPage;
  } else {
    doc.embPage = [from.cells, from.lines];
    [doc.lines, doc.cells] = from.printPage ?? globalPrintPage();
  }
  doc.view = newView(toBraille);
  setEditorText(toBraille ? fromNA(text) : text);
  if (toBraille) core.editor_convert(editorText());
  // The caret where it was in the text.
  editor.setSelectionRange(out.caret, out.caret);
  doc.translated = true;
  doc.name = name;
  doc.saved = false;
  doc.dirty = true;
  showTitle();
  applyView();
  locatorAfterOpen();
}

// ------------------------------------------------------------------ File, Save and Save As

// The document's text as files keep it: braille in North American ASCII braille, whatever encoding it is shown in.
const storedText = () => (doc.kind === "braille" ? toNA(editorText()) : editorText());

// The Save As file types, in a fixed order for each kind of document (spec 04d-B); the first is
// chosen when the dialog opens, every time.
const SAVE_TYPES = {
  braille: [
    [mark("Braille document (*.dxb)"), "dxb", "document"],
    [mark("Braille document, older format (*.dxb)"), "dxb", "older"],
    [mark("Formatted braille (*.brf)"), "brf", "formatted"],
    [mark("Coded braille (*.bru)"), "bru", "coded"],
    [mark("Refreshable braille (*.lbf)"), "lbf", "refreshable"],
    [mark("eBraille (*.ebrl)"), "ebrl", "ebraille"],
    [mark("Portable Embosser Format (*.pef)"), "pef", "pef"],
    [mark("Markdown (*.md)"), "md", "markdown"],
    [mark("PDF (*.pdf)"), "pdf", "pdf"],
    [mark("PDF with interline print (*.pdf)"), "pdf", "pdf-interline"],
    [mark("Word Document (*.docx)"), "docx", "docx-braille"],
    [mark("Pictures of the pages (*.png)"), "png", "png"],
    [mark("Pictures of the pages with interline print (*.png)"), "png", "png-interline"],
    [mark("Tactile pictures (*.svg)"), "svg", "svg"],
  ],
  print: [
    [mark("Print document (*.dxp)"), "dxp", "document"],
    [mark("Print document, older format (*.dxp)"), "dxp", "older"],
    [mark("Formatted text (*.prf)"), "prf", "formatted"],
    [mark("Coded text (*.txt)"), "txt", "coded"],
    [mark("EPUB 3 (*.epub)"), "epub", "ebraille"],
    [mark("SGML/ICADD (*.sgm)"), "sgm", "sgml"],
    [mark("HTML (*.htm)"), "htm", "html"],
    [mark("LaTeX (*.tex)"), "tex", "latex"],
    [mark("HTML with MathJax (*.htm)"), "htm", "mathjax"],
    [mark("Markdown (*.md)"), "md", "markdown"],
    [mark("Word Document (*.docx)"), "docx", "docx"],
    [mark("OpenDocument Text (*.odt)"), "odt", "odt"],
    [mark("Rich Text Format (*.rtf)"), "rtf", "rtf"],
    [mark("PDF (*.pdf)"), "pdf", "pdf"],
    [mark("Pictures of the pages (*.png)"), "png", "png"],
    [mark("Tactile pictures (*.svg)"), "svg", "svg"],
  ],
};

// A small dialog of the web build's own (the desktop program uses the system's file and choice dialogs here):
// labelled rows that `fill` adds to the form, OK and Cancel. Answers whether OK closed it.
// `check`, when there is one, runs at OK: it answers a field and a message to keep the dialog open, or null.
async function ownDialog(title, fill, check) {
  const { dialog, form } = newDialog(title, `own-${title.replace(/\W+/g, "-").toLowerCase()}`);
  fill(form);
  const buttons = document.createElement("div");
  buttons.className = "buttons";
  const ok = document.createElement("button");
  ok.type = "submit";
  ok.className = "default";
  const cancel = document.createElement("button");
  cancel.type = "button";
  for (const [button, label] of [[ok, tr("&OK")], [cancel, tr("&Cancel")]]) {
    button.textContent = plain(label);
    button.dataset.key = mnemonic(label) ?? "";
  }
  cancel.addEventListener("click", () => dialog.close("cancel"));
  buttons.append(ok, cancel);
  form.append(buttons);
  // Alt with the letter a label or button marks, as in the desktop program's dialogs: a check box or button acts on it.
  wireKeys(dialog, () =>
    [...form.querySelectorAll("[data-key]")].map((el) => {
      if (el.type === "checkbox" || el.tagName === "BUTTON") el.dataset.mnemonic = el.dataset.key;
      return [el.dataset.key, el];
    }),
  );
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const wrong = check?.();
    if (!wrong) return dialog.close("ok");
    await message(wrong[1]);
    // The field may be on a page not shown.
    const page = wrong[0].closest("[role=tabpanel]");
    if (page?.hidden) $(page.getAttribute("aria-labelledby")).click();
    wrong[0].focus();
    wrong[0].select?.();
  });
  $("dialogs").append(dialog);
  const closed = closedPromise(dialog);
  dialog.showModal();
  focusFirst(form);
  return (await closed) === "ok";
}

// A field with its label in a row of `form`; a letter marked in the label is the field's with Alt (see ownDialog).
function labelledRow(form, id, labelText, field) {
  const row = document.createElement("div");
  row.className = "row";
  const label = document.createElement("label");
  label.htmlFor = id;
  label.textContent = plain(labelText);
  field.id = id;
  field.dataset.key = mnemonic(labelText) ?? "";
  row.append(label, field);
  form.append(row);
  return field;
}

// The pages of one of the web build's own dialogs (`form`), as the desktop dialog's notebook: a tab per name in a
// tablist, each page a tabpanel; arrows, Home and End move between the tabs, Ctrl+PageDown and Ctrl+PageUp anywhere
// in the dialog (the tabs pattern, as the embosser setup sheet). `shown(i)` runs when page i is shown. Answers the
// pages, to fill.
function ownPages(form, label, names, shown = () => {}) {
  const key = `pages-${label.replace(/\W+/g, "-").toLowerCase()}`;
  const tablist = document.createElement("div");
  tablist.setAttribute("role", "tablist");
  tablist.setAttribute("aria-label", tr(label));
  form.append(tablist);
  const tabs = [];
  const panels = names.map((name, i) => {
    const tab = document.createElement("button");
    tab.type = "button";
    tab.setAttribute("role", "tab");
    tab.id = `${key}-tab-${i}`;
    tab.textContent = name;
    const panel = document.createElement("div");
    panel.setAttribute("role", "tabpanel");
    panel.id = `${key}-page-${i}`;
    panel.className = "page";
    panel.setAttribute("aria-labelledby", tab.id);
    tab.setAttribute("aria-controls", panel.id);
    tab.addEventListener("click", () => show(i));
    tablist.append(tab);
    form.append(panel);
    tabs.push(tab);
    return panel;
  });
  let current = 0;
  function show(i, focus = true) {
    current = i;
    tabs.forEach((t, k) => {
      t.setAttribute("aria-selected", String(k === i));
      t.tabIndex = k === i ? 0 : -1;
      panels[k].hidden = k !== i;
    });
    shown(i);
    if (focus) tabs[i].focus();
  }
  const n = names.length;
  tablist.addEventListener("keydown", (e) => {
    const to = { ArrowRight: current + 1, ArrowLeft: current - 1 + n, Home: 0, End: n - 1 }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    show(to % n);
  });
  form.addEventListener("keydown", (e) => {
    if (e.ctrlKey && (e.key === "PageDown" || e.key === "PageUp")) {
      e.preventDefault();
      show((current + (e.key === "PageDown" ? 1 : n - 1)) % n);
    }
  });
  show(0, false);
  return panels;
}

// A choice from a list, item `selected` chosen (the first unless given; the desktop program's single choice
// dialog): its index, or null.
async function chooseFrom(title, prompt, items, selected = 0) {
  let list;
  const ok = await ownDialog(title, (form) => {
    list = labelledRow(form, "choice-list", prompt, document.createElement("select"));
    list.size = Math.min(10, items.length);
    list.replaceChildren(...items.map(option));
    list.selectedIndex = selected;
  });
  return ok && list.selectedIndex >= 0 ? list.selectedIndex : null;
}

// The document's file: the one it was read from or last saved as, else a new one from the template chosen when it
// was imported or the default template, kept so the styles and page numbering changed in the Document menu stay with
// the document.
async function documentFile() {
  if (!doc.file && doc.template) {
    try {
      const text = await templateFileText(doc.template);
      doc.file = core.new_document(doc.kind === "braille", editorText(), text);
      doc.file.set_template_contents(text, await tocdefText());
    } catch {
      // The template could not be read: the default template, as for a new document.
    }
  }
  if (!doc.file) {
    const text = await templateText();
    doc.file = core.new_document(doc.kind === "braille", editorText(), text);
    doc.file.set_template_contents(text, await tocdefText());
  }
  // A new document takes its template's hyphenation.
  doc.hyphen ??= 2901 + doc.file.hyphenation;
  return doc.file;
}

// Writes the document as a document file (.dxp or .dxb) in format `version` (1, or 0 for the older format), with
// its embosser setup name and layout. In the current format the document then takes that file as its own; a file
// in the older format is a copy only, and the document keeps its earlier file and name (spec A15.10).
async function writeDocument(name, version) {
  const bytes = await documentBytes(version);
  download(name, bytes);
  if (version === 0) return;
  // Save As onto another name: the document file it was goes into the recent documents.
  if (doc.documentFile && doc.name && doc.name !== name) recentAdd(doc.name);
  doc.documentFile = true;
  const before = doc.file;
  doc.file = core.read_document(bytes);
  if (before) doc.file.keep_music(before);
  doc.name = name;
  doc.saved = true;
  doc.dirty = false;
  showTitle();
  // The bytes kept to reopen the file from the recent documents; Save As onto a name takes it out of them.
  keepRecentBytes(name, bytes);
  recentRemove(name);
}

// The document as a document file in format `version` (1, or 0 for the older format): what Save writes and what
// autosave keeps.
async function documentBytes(version) {
  const file = await documentFile();
  // The view saved with the document, and its hyphenation.
  file.set_view(!!doc.view.translated, !!doc.view.six_key, !!doc.view.codes, VIEW_FONTS.indexOf(doc.view.font));
  file.hyphenation = doc.hyphen - 2901;
  // The eBraille metadata, kept in the file's version 2 section.
  file.set_ebraille(doc.ebraille ? JSON.stringify(doc.ebraille) : "");
  const layout = doc.layout.form ? JSON.stringify(doc.layout) : "";
  const [printLines, printChars] = doc.printPage ?? globalPrintPage();
  const bytes = file.save_version(
    storedText(),
    doc.embosser,
    layout,
    doc.cells,
    doc.lines,
    version,
    doc.embPage[0],
    doc.embPage[1],
    editor.selectionStart,
    printLines,
    printChars,
    !!doc.printPageOwn,
  );
  return bytes;
}

// Formatted braille (.brf): the encoding of the file chosen from "12.4 Compatible (CAPS)", the national encodings
// and "Unicode Braille Patterns", the first chosen every time (spec 04d-B (a), (f)). Formatted text (.prf): the code
// page chosen (spec 04d-E). Answers the bytes, or null when cancelled.
async function formattedBytes(braille) {
  if (!braille) {
    const pages = core.code_pages();
    const i = await chooseFrom("Formatted text", tr("Code page of the file:"), pages);
    return i === null ? null : core.formatted_text(editorText(), doc.cells, doc.lines, pages[i]);
  }
  const all = await encodings();
  const na = all.find((e) => e.id === "north-american");
  const i = await chooseFrom("Formatted braille", tr("Braille encoding of the file:"), [tr("12.4 Compatible (CAPS)"), ...all.map((e) => e.name), tr("Unicode Braille Patterns")]);
  if (i === null) return null;
  const first = (enc, p) => [...(enc?.cells[p] ?? "")][0];
  let codes;
  if (i === 0) {
    // North American ASCII braille in capitals; a character outside ASCII is written '#'.
    codes = [...Array(64).keys()].map((p) => {
      const c = (first(na, p) ?? " ").toUpperCase().codePointAt(0);
      return c < 128 ? c : 0x23;
    });
  } else if (i <= all.length) {
    codes = [...Array(64).keys()].map((p) => first(all[i - 1], p)?.codePointAt(0) ?? 0x2800 + p);
  } else {
    codes = [];
  }
  // Each character goes to its cell through the encoding the document is shown in.
  const shownCells = encodingNow().cells.length ? encodingNow().cells : na.cells;
  return core.formatted_braille(editorText(), doc.cells, doc.lines, JSON.stringify(shownCells), Uint32Array.from(codes));
}

// File, Save As: the name and type chosen, then the file written as that type and saved by the browser. A name
// typed with the extension of another type gives the first type with that extension. The dialog is titled
// "Save as:" for File, Save As and "Save:" when File, Save asks (spec A15.10).
async function saveAs(title = tr("Save as:")) {
  const braille = doc.kind === "braille";
  const types = SAVE_TYPES[braille ? "braille" : "print"];
  let nameField;
  let typeField;
  const ok = await ownDialog(title, (form) => {
    nameField = labelledRow(form, "save-name", tr("File name:"), document.createElement("input"));
    nameField.type = "text";
    nameField.value = `${stem()}.${types[0][1]}`;
    typeField = labelledRow(form, "save-type", tr("Save as type:"), document.createElement("select"));
    typeField.replaceChildren(...types.map(([label]) => option(label)));
    typeField.selectedIndex = 0;
    // Choosing a type changes the extension of the name, as file dialogs do.
    typeField.addEventListener("change", () => {
      nameField.value = nameField.value.replace(/(\.[^.\\/]*)?$/, `.${types[typeField.selectedIndex][1]}`);
    });
  });
  if (!ok || !nameField.value.trim()) return;
  let name = nameField.value.trim().split(/[\\/]/).pop();
  const filter = types[typeField.selectedIndex];
  const typed = /\.([^.]+)$/.exec(name)?.[1]?.toLowerCase();
  const type = typed && typed !== filter[1] ? types.find((t) => t[1] === typed) ?? filter : filter;
  if (typed !== type[1]) {
    name = `${name.replace(/\.[^.]*$/, "")}.${type[1]}`;
  }
  // Not over the file of another open document.
  if (docs.some((slot, i) => i !== active && slot.state.documentFile && slot.state.name === name)) {
    await message("A document with that name is currently open.  You must close it, or choose another name.");
    return;
  }
  try {
    let bytes;
    switch (type[2]) {
      case "document":
        return await writeDocument(name, 1);
      case "older":
        return await writeDocument(name, 0);
      case "formatted":
        bytes = await formattedBytes(braille);
        break;
      case "coded":
        bytes = core.coded(
          storedText(),
          await fetchBytes(`tables/rule-scripts/${braille ? "coded-braille" : "coded-text"}.rules`),
          await fetchBytes("tables/rule-scripts/coded-wrap.rules"),
        );
        break;
      case "sgml":
        bytes = core.sgml(
          editorText(),
          await fetchBytes("tables/rule-scripts/sgml-tags.rules"),
          await fetchBytes("tables/rule-scripts/html-italics.rules"),
          await fetchBytes("tables/rule-scripts/coded-wrap.rules"),
        );
        break;
      case "refreshable":
        bytes = (await documentFile()).refreshable(storedText());
        break;
      case "ebraille":
        bytes = await ebraillePackage();
        break;
      case "pef": {
        // The laid-out pages through the shown encoding, the layout's interpoint, the document's name as the title.
        const e = encodingNow();
        const title = stem();
        const now = new Date();
        bytes = core.pef(editorText(), doc.cells, doc.lines, JSON.stringify(e.cells.length ? e.cells : naCells()), !!doc.layout.interpoint, title, `braillecraft-${title}-${Math.floor(now / 1000)}`, now.toISOString().slice(0, 10));
        break;
      }
      case "html":
        bytes = core.html(
          editorText(),
          await fetchBytes("tables/rule-scripts/html-tags.rules"),
          await fetchBytes("tables/rule-scripts/html-italics.rules"),
          await fetchBytes("tables/rule-scripts/html-styles.rules"),
          await fetchBytes("tables/rule-scripts/html-fix.rules"),
        );
        break;
      case "docx":
      case "odt":
      case "rtf":
        bytes = core.docx(
          type[2],
          editorText(),
          await fetchBytes("tables/rule-scripts/html-tags.rules"),
          await fetchBytes("tables/rule-scripts/html-italics.rules"),
          await fetchBytes("tables/rule-scripts/html-styles.rules"),
          await fetchBytes("tables/rule-scripts/html-fix.rules"),
          await fetchBytes("tables/rule-scripts/coded-wrap.rules"),
        );
        break;
      case "pdf":
      case "pdf-interline":
      case "docx-braille":
        bytes = await pageFile(name, type[2]);
        break;
      case "png":
      case "png-interline":
        return downloadFiles(name, await pagePictures(await pageFile(name, type[2] === "png" ? "pdf" : "pdf-interline")));
      case "svg": {
        const drawings = core.tactile_svgs(editorText());
        if (!drawings.length) return await message(core.no_tactile());
        return downloadFiles(name, drawings.map((d) => new TextEncoder().encode(d)));
      }
      case "markdown":
        // Print: the HTML export turned into Markdown. Braille: the pages as Unicode braille in fenced blocks.
        if (braille) {
          const e = encodingNow();
          const shownCells = e.cells.length ? e.cells : naCells();
          bytes = core.markdown_braille(editorText(), doc.cells, doc.lines, JSON.stringify(shownCells));
        } else {
          bytes = core.markdown(
            editorText(),
            await fetchBytes("tables/rule-scripts/html-tags.rules"),
            await fetchBytes("tables/rule-scripts/html-italics.rules"),
            await fetchBytes("tables/rule-scripts/html-styles.rules"),
            await fetchBytes("tables/rule-scripts/html-fix.rules"),
          );
        }
        break;
      default:
        // LaTeX, or HTML with MathJax: the text export table, with the document's styles and the language
        // switches of the table list, and that type's own rule script.
        bytes = core[type[2]](
          editorText(),
          new TextDecoder().decode(await fetchBytes("tables/table-txxtxa-binary-forward.bmt")),
          await fetchBytes(`tables/rule-scripts/${type[2]}.rules`),
          await documentFile(),
          (await languages()) ?? new core.LanguageList(""),
        );
    }
    // The document itself keeps its own file and name. A PDF or Word file's faces are the fetched ones, which may
    // all be embedded: the Print font is always drawn with its Liberation stand-in here, as the help says, so the
    // desktop's message naming a replaced face would come every time and is not shown.
    if (bytes) download(name, bytes);
  } catch (err) {
    await message(String(err.message ?? err));
  }
}

// Save As PDF and Save As Word of a braille document (plan line D9): the pages as File, Print draws them, in its
// faces and point size, drawn by the core (page_file) with font files fetched from fonts/ beside the page: the
// braille fonts of the shown encoding and the Liberation family that stands in for the Print font (Liberation Mono
// for Courier New and any face it has no stand-in for, Liberation Serif for Times New Roman, Liberation Sans for
// Arial), with Liberation Serif for the interline print, and DejaVu Sans and Noto Sans Math where the text has a sign
// these lack. A page cannot read the computer's own fonts.
const PRINT_STAND_INS = { "courier new": "LiberationMono", "times new roman": "LiberationSerif", arial: "LiberationSans" };
async function pageFile(name, kind) {
  await documentFile();
  syncNumbering();
  const braille = doc.kind === "braille";
  const font = doc.view.font;
  const view = font === "print" ? 0 : font === "braille" ? 1 : 2;
  const e = encodingNow();
  const f = settings.fonts;
  const face = view === 0 ? f.print_face : brailleFamily(view === 1 ? "Braille" : "SimBraille");
  const [windowFamily, windowSize] = faceOf(font);
  const interline = kind === "pdf-interline" && braille;
  const files = [];
  if (braille) files.push(`fonts/BrailleCraft-Braille-${e.font_id}.ttf`, `fonts/BrailleCraft-SimBraille-${e.font_id}.ttf`);
  const family = PRINT_STAND_INS[String(f.print_face).toLowerCase()] ?? "LiberationMono";
  if (view === 0) for (const style of ["Regular", "Bold", "Italic", "BoldItalic"]) files.push(`fonts/print/${family}-${style}.ttf`);
  if (interline) files.push("fonts/print/LiberationSerif-Regular.ttf");
  // Signs past the Latin, Greek and Cyrillic letters and the usual punctuation; the codes' own marks are private use.
  if ((view === 0 || interline) && /[^\0-\u052f\u2010-\u2022\u2026\u20ac\u2122\ue000-\uf8ff]/u.test(editorText())) {
    files.push("fonts/print/DejaVuSans.ttf", "fonts/print/NotoSansMath-Regular.ttf");
  }
  const fonts = await Promise.all(files.map(fetchBytes));
  const all = new Uint8Array(fonts.reduce((n, b) => n + b.length, 0));
  let at = 0;
  for (const b of fonts) {
    all.set(b, at);
    at += b.length;
  }
  // The interline print of each laid-out line: its back-translation, as File, Print draws it.
  const lines = [];
  if (interline) {
    const back = await documentEngine(true);
    const pages = JSON.parse(core.page_lines(editorText(), doc.cells, doc.lines, braille, Int32Array.from([])));
    for (const page of pages) {
      const out = [];
      for (const line of page ?? []) {
        let ink = null;
        if (back?.e && line.trim()) {
          try {
            ink = core.running_text(await translateText(back.e, toNA(core.plain_text(line.trimEnd())), back.file, true));
          } catch {
            ink = null;
          }
        }
        out.push(ink);
      }
      lines.push(out);
    }
  }
  const language = (await ebrailleDefaults())[0] ?? "";
  const options = {
    title: stem(),
    view,
    face,
    size: f.print_auto ? 0 : view === 0 ? f.print_output_size : f.braille_output_size,
    line_numbers: braille && settings.lineNumbers,
    number_face: windowFamily.split(",")[0].replace(/"/g, "").trim(),
    number_size: windowSize,
    interline: lines,
    setup: printerSetupOf(false),
    language,
  };
  return core.page_file(editorText(), doc.cells, doc.lines, braille, kind === "docx-braille" ? "docx" : "pdf", JSON.stringify(options), all, Uint32Array.from(fonts.map((b) => b.length)));
}

// Save As PNG (plan line D24): the pages of a PDF drawn as pictures by the text recognition module, in its worker.
async function pagePictures(pdf) {
  const out = [];
  try {
    const { pages } = await askOcr({ kind: "open", bytes: pdf });
    for (let page = 0; page < pages; page += 1) {
      sayProgress(tr`Drawing page ${page + 1} of ${pages}...`);
      out.push((await askOcr({ kind: "draw", page })).png);
    }
  } finally {
    statusLine.textContent = "";
  }
  return out;
}

// The files of one Save As: the file itself when there is one, else a zip file of them, numbered.
function downloadFiles(name, files) {
  if (files.length === 1) return download(name, files[0]);
  const [, stemOf, ext] = /^(.*)\.([^.]*)$/.exec(name);
  const bundle = new core.FileBundle();
  for (const file of files) bundle.add(file);
  download(`${stemOf}.zip`, bundle.zip(stemOf, ext));
  bundle.free();
}

// eBraille and EPUB 3 (spec 23). The package metadata of the open document (Document, eBraille Metadata), with
// the desktop program's field names; the web form shows the same fields as rows (the desktop dialog's pages and
// its language, braille system and attribute dialogs are rows here: one entry per line).
const EBRAILLE_QUALITY_WARNING =
  mark("eBraille exports should be reliably working to produce readable eBraille files, but the quality is not yet reliable. Any sample files sent to the support team will help us to improve the quality.");

function ebrailleMeta() {
  if (!doc.ebraille) {
    doc.ebraille = {
      titles: [], creators: [], producers: [], languages: [], braille_systems: [], date: "", id_type: 2, identifier: "",
      date_copyrighted: "", tactile_graphics: false, complete_transcription: false, publishers: [], education_levels: [],
      description: "", rights: [], source_type: 0, source: "", subjects: [], properties: [], line_attributes: [], edited_xml: null,
    };
  }
  return doc.ebraille;
}

// The document's translation table entry's eBraille language and braille system: [language, system], each null
// when the entry sets none.
async function ebrailleDefaults() {
  const list = await languages();
  if (!list) return [null, null];
  return JSON.parse(list.ebraille_defaults((await documentFile()).tables));
}

// The package bytes: the quality notice first (kept under Mutable, EBrailleQualityWarning until its box is checked;
// Cancel stops the save), then Document, eBraille Metadata (Cancel stops the save), then the core builds the package
// from the document, its styles, its metadata and its translation table's language and braille system.
async function ebraillePackage() {
  if (!(await onceNotice("EBrailleQualityWarning", EBRAILLE_QUALITY_WARNING))) return null;
  if (!(await ebrailleMetadata())) return null;
  const e = encodingNow();
  const cells = e.cells.length ? e.cells : naCells();
  const [language, system] = await ebrailleDefaults();
  return (await documentFile()).ebraille(editorText(), doc.kind === "braille", JSON.stringify(ebrailleMeta()), JSON.stringify(cells), language ?? "", system ?? "", doc.name ?? "");
}

// File, Save eBraille (1107) is a developer build's test save (a file in a test folder named by a setting); the web
// build is not one, so the item does nothing, as in a release build.
async function saveEBraille() {}

// Document, eBraille Metadata (2606): the desktop dialog's Required, Recommended, Additional and XML Preview pages,
// their fields as labelled rows; lists are one entry per line, braille systems as "language grade specialization",
// properties as name=value (the web form's rows in place of the desktop dialog's list and sub-dialogs); the XML
// preview is made from the fields, and kept as edited when Allow editing is on.
async function ebrailleMetadata() {
  const stored = JSON.stringify(ebrailleMeta());
  // The translation table's eBraille language and braille system where the metadata names none.
  const [language, system] = await ebrailleDefaults();
  const m = ebrailleMeta();
  // Metadata kept by a version before this one.
  m.line_attributes ??= [];
  delete m.field_attributes;
  if (!m.languages.some((l) => l.trim()) && language) m.languages = [language];
  if (!m.braille_systems.some((s) => `${s.language}${s.grade}`.trim()) && system) m.braille_systems = [{ language: system, grade: "", specialization: "" }];
  // An empty date shows today's, as the desktop dialog's date pickers do.
  const today = new Date().toISOString().slice(0, 10);
  if (!m.date) m.date = today;
  if (!m.date_copyrighted) m.date_copyrighted = today;
  const fields = {};
  const area = (form, id, label, value) => {
    const t = labelledRow(form, id, label, document.createElement("textarea"));
    t.rows = 3;
    t.value = value;
    return t;
  };
  const input = (form, id, label, value, type = "text") => {
    const i = labelledRow(form, id, label, document.createElement("input"));
    i.type = type;
    if (type === "checkbox") i.checked = value;
    else i.value = value;
    return i;
  };
  const choice = (form, id, label, items, selected) => {
    const s = labelledRow(form, id, label, document.createElement("select"));
    s.replaceChildren(...items.map(option));
    s.selectedIndex = selected;
    return s;
  };
  // Every field read back into a copy of `m`: what OK keeps and what the XML Preview page shows.
  const lines = (t) => t.value.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  const readBack = () => {
    const n = { ...m };
    n.titles = lines(fields.titles);
    n.creators = lines(fields.creators);
    n.producers = lines(fields.producers);
    n.languages = lines(fields.languages);
    n.date = fields.date.value;
    n.id_type = fields.idType.selectedIndex;
    n.identifier = fields.identifier.value;
    n.date_copyrighted = fields.copyrighted.value;
    n.tactile_graphics = fields.tactile.checked;
    n.complete_transcription = fields.complete.checked;
    n.publishers = lines(fields.publishers);
    n.education_levels = lines(fields.education);
    n.description = fields.description.value;
    n.rights = lines(fields.rights);
    n.source_type = fields.sourceType.selectedIndex;
    n.source = fields.source.value;
    n.subjects = lines(fields.subjects);
    n.properties = lines(fields.properties).map((l) => {
      const at = l.indexOf("=");
      const [name, value] = at < 0 ? [l, ""] : [l.slice(0, at), l.slice(at + 1)];
      // A property kept as it was keeps its attributes.
      return m.properties.find((p) => p.name === name && p.value === value) ?? { name, value, attributes: [] };
    });
    n.edited_xml = null;
    return JSON.parse(core.ebraille_typed(JSON.stringify(n), lines(fields.systems), JSON.stringify(m)));
  };
  // A list of names with an Add button, after the field `area` whose lines they become (`lineOf` a name).
  const adder = (form, id, label, names, area, lineOf) => {
    const list = labelledRow(form, id, label, document.createElement("select"));
    list.replaceChildren(...names.map(option));
    const add = document.createElement("button");
    add.type = "button";
    add.textContent = tr("Add");
    add.setAttribute("aria-label", `${tr("Add")}, ${label.replace(/:$/, "")}`);
    list.after(add);
    add.addEventListener("click", async () => {
      const line = lineOf(list.value);
      if (lines(area).includes(line)) return message(tr`You have already added: '${line}'`);
      area.value = [...lines(area), line].join("\n");
      area.dispatchEvent(new Event("input"));
      if (line.endsWith("=")) area.focus();
      else announce(line);
    });
  };
  // The Options... button of a field: the attributes of the line the cursor is on, or of a field with one value. It is
  // greyed while the field is empty.
  const options = (name, control) => {
    const button = document.createElement("button");
    button.type = "button";
    const label = control.parentElement.querySelector("label").textContent.replace(/:$/, "");
    button.textContent = tr("Options...");
    button.setAttribute("aria-label", `${tr("Options...")} ${label}`);
    control.after(button);
    const grey = () => (button.disabled = !control.value.trim());
    control.addEventListener("input", grey);
    grey();
    button.addEventListener("click", async () => {
      Object.assign(m, readBack());
      const many = control.tagName === "TEXTAREA";
      const at = control.selectionStart ?? 0;
      const line = many ? (control.value.slice(0, at).split("\n").pop() + control.value.slice(at).split("\n")[0]).trim() : "";
      if (many && !line) {
        await message("The cursor must be located on a line with text.");
        return control.focus();
      }
      const now = name === "property" ? (m.properties.find((p) => `${p.name}=${p.value}` === line)?.attributes ?? []) : (m.line_attributes.find(([f, l]) => f === name && l === line)?.[2] ?? []);
      const made = await attributesDialog(line || label, name === "identifier" || name === "source", now);
      if (made) {
        if (name === "property") {
          const p = m.properties.find((p) => `${p.name}=${p.value}` === line);
          if (p) p.attributes = made;
        } else {
          m.line_attributes = m.line_attributes.filter(([f, l]) => f !== name || l !== line);
          if (made.length) m.line_attributes.push([name, line, made]);
        }
      }
      control.focus();
    });
  };
  // The attributes of `what`: dir, id and xml:lang (`idOnly`: id alone); one of another name, read from a file, stays.
  async function attributesDialog(what, idOnly, now) {
    const value = (n) => now.find(([name]) => name === n)?.[1] ?? "";
    const got = {};
    const ok = await ownDialog(tr`Attributes for ${what}`, (form) => {
      got.id = input(form, "ebr-attr-id", "id:", value("id"));
      if (idOnly) return;
      got["xml:lang"] = input(form, "ebr-attr-lang", "xml:lang:", value("xml:lang"));
      const dirs = ["", "ltr", "rtl"];
      got.dir = choice(form, "ebr-attr-dir", "dir:", dirs, Math.max(0, dirs.indexOf(value("dir"))));
    });
    if (!ok) return null;
    const made = now.filter(([n]) => !(n in got));
    for (const [n, c] of Object.entries(got)) if (c.value.trim()) made.push([n, c.value.trim()]);
    return made;
  }
  const choices = JSON.parse(core.ebraille_choices());
  // A date that is not a whole one (a year alone, as in many books) is shown as it is: a date field would drop it.
  const dateField = (value) => (!value || /^\d{4}-\d\d-\d\d$/.test(value) ? "date" : "text");
  const fromFields = () => (core ? core.ebraille_xml(JSON.stringify(readBack())) : "");
  const ok = await ownDialog("eBraille Metadata", (form) => {
    // The dialog's four pages, as its notebook has them; the XML Preview is made afresh from the fields each time
    // the page is shown while Allow editing is off.
    const [required, recommended, additional, preview] = ownPages(form, "eBraille Metadata", [tr("Required"), tr("Recommended"), tr("Additional"), tr("XML Preview")], (i) => {
      if (i === 3 && !fields.allow.checked) fields.xml.value = fromFields();
    });
    fields.titles = area(required, "ebr-title", tr("Titles (1 per line):"), m.titles.join("\n"));
    fields.creators = area(required, "ebr-creator", tr("Creators (1 per line):"), m.creators.join("\n"));
    fields.producers = area(required, "ebr-producer", tr("Producers (1 per line):"), m.producers.join("\n"));
    fields.languages = area(required, "ebr-languages", tr("Languages (1 per line):"), m.languages.join("\n"));
    const pick = (list) => (name) => list.find(([n]) => n === name)[1];
    // Codes, not words: no spelling marks.
    fields.languages.spellcheck = false;
    adder(required, "ebr-language-names", tr("Language:"), choices.languages.map(([n]) => n), fields.languages, pick(choices.languages));
    fields.systems = area(required, "ebr-systems", tr("Braille systems (language grade specialization, 1 per line):"), m.braille_systems.map((s) => [s.language, s.grade, s.grade && s.specialization !== "None" ? s.specialization : ""].filter(Boolean).join(" ")).join("\n"));
    fields.systems.spellcheck = false;
    adder(required, "ebr-system-names", tr("Braille system:"), choices.systems.map(([n]) => n), fields.systems, pick(choices.systems));
    fields.date = input(required, "ebr-date", tr("Date:"), m.date, dateField(m.date));
    fields.idType = choice(required, "ebr-idtype", tr("ID type:"), ["ISBN", "DOI", "UUID"], m.id_type);
    fields.identifier = input(required, "ebr-id", tr("Identifier:"), m.identifier);
    fields.copyrighted = input(required, "ebr-copyrighted", tr("Date copyrighted:"), m.date_copyrighted, dateField(m.date_copyrighted));
    fields.tactile = input(required, "ebr-tactile", tr("Tactile Graphics"), m.tactile_graphics, "checkbox");
    fields.complete = input(required, "ebr-complete", tr("Complete Transcription"), m.complete_transcription, "checkbox");
    fields.publishers = area(recommended, "ebr-publisher", tr("Publishers (1 per line):"), m.publishers.join("\n"));
    fields.education = area(recommended, "ebr-education", tr("Education Levels (1 per line):"), m.education_levels.join("\n"));
    fields.description = input(recommended, "ebr-description", tr("Description:"), m.description);
    fields.rights = area(recommended, "ebr-rights", tr("Rights (1 per line):"), m.rights.join("\n"));
    fields.sourceType = choice(recommended, "ebr-sourcetype", tr("Source type:"), ["ISBN", "DOI", "UUID"], m.source_type);
    fields.source = input(recommended, "ebr-source", tr("Source:"), m.source);
    fields.subjects = area(recommended, "ebr-subject", tr("Subjects (1 per line):"), m.subjects.join("\n"));
    fields.properties = area(additional, "ebr-properties", tr("Defined properties (name=value, 1 per line):"), m.properties.map((p) => `${p.name}=${p.value}`).join("\n"));
    adder(additional, "ebr-property-names", tr("Available properties:"), choices.properties, fields.properties, (n) => `${n}=`);
    fields.xml = area(preview, "ebr-xml", tr("XML preview:"), m.edited_xml ?? "");
    fields.xml.rows = 12;
    fields.xml.readOnly = m.edited_xml === null || m.edited_xml === undefined;
    fields.allow = input(preview, "ebr-allow", tr("Allow editing"), !fields.xml.readOnly, "checkbox");
    // Allow editing: the preview becomes editable; off again, it is made afresh from the fields.
    fields.allow.addEventListener("change", () => {
      fields.xml.readOnly = !fields.allow.checked;
      if (!fields.allow.checked) fields.xml.value = fromFields();
    });
    for (const [name, control] of [
      ["title", fields.titles],
      ["creator", fields.creators],
      ["language", fields.languages],
      ["system", fields.systems],
      ["date", fields.date],
      ["identifier", fields.identifier],
      ["publisher", fields.publishers],
      ["description", fields.description],
      ["rights", fields.rights],
      ["source", fields.source],
      ["subject", fields.subjects],
      ["property", fields.properties],
    ]) options(name, control);
  }, () => {
    const [field, text] = core.ebraille_problem(JSON.stringify(readBack()));
    const where = { braille_systems: fields.systems, date_copyrighted: fields.copyrighted };
    return field && [where[field] ?? fields[field], text];
  });
  if (!ok) {
    doc.ebraille = JSON.parse(stored);
    return false;
  }
  const n = readBack();
  // The preview as edited is kept only when Allow editing is on and it differs from what the fields make.
  if (fields.allow.checked && fields.xml.value !== fromFields()) n.edited_xml = fields.xml.value;
  Object.assign(m, n);
  // The document is marked changed only when its metadata changed.
  if (JSON.stringify(m) !== stored) doc.dirty = true;
  return true;
}

// File, Save: a document read from or saved as a document file (.dxp, .dxb) is saved as that file again; any other
// is asked about (Save As).
async function save(asNew) {
  if (!core) {
    download(`${stem()}.txt`, editorText(), "text/plain");
    return;
  }
  // A document read from or saved to a document file in the current format is written again, whatever its
  // extension; any other asks with Save As, titled "Save:" (spec A15.10).
  if (!asNew && doc.documentFile && doc.name) {
    await writeDocument(doc.name, 1);
    return;
  }
  await saveAs(asNew ? tr("Save as:") : tr("Save:"));
}

// ------------------------------------------------------------------ View and Global

function setView(change) {
  change(doc.view);
  applyView();
}

// Message 2634: a view switch or a font the editing area cannot hold one row of; message 2636: the translated line
// turned on in an editing area that would then hold no row.
const TOO_SMALL_FOR_FONT =
  mark("The window is not large enough to use that font.  Make the window larger, or make the font size smaller, and try again.");
const TOO_SMALL_FOR_LINE =
  mark("The window is not large enough for a translated line.  Make the window larger, or make the font size smaller, and try again.");

// The height of one row of the editing area's font.
function rowHeight() {
  const style = getComputedStyle(editorField);
  const line = parseFloat(style.lineHeight);
  return Number.isFinite(line) ? line : parseFloat(style.fontSize) * 1.2;
}

// View, Full-Page, the fonts, Codes and Translated Line (spec 27 section 9): the view changes, and when the editing
// area then holds no whole row the old view comes back with the message (none when `allowed` says the change is
// never refused, as turning the translated line off).
async function fittedView(change, allowed = false, refusal = TOO_SMALL_FOR_FONT) {
  const old = { ...doc.view };
  setView(change);
  if (!core || core.translated_line_allowed(allowed, editor.clientHeight, Math.ceil(rowHeight()), 0)) return;
  doc.view = old;
  applyView();
  await message(refusal);
}

const FONT_FACES = ["print", "braille", "simbraille"];

// Global, Default Views (dialog 1033): the view new documents of each kind take.
async function defaultViews() {
  const v = settings.views;
  let chosen = null;
  await showDialog(1033, {
    setup(d) {
      d.setRadio([7, 8, 9], Math.max(0, FONT_FACES.indexOf(v.translated_font)));
      d.setChecked(10, v.print_full_page);
      d.setChecked(11, v.print_codes);
      d.setChecked(12, v.print_translated);
      d.setRadio([14, 15, 16], Math.max(0, FONT_FACES.indexOf(v.braille_font)));
      d.setChecked(17, v.braille_full_page);
      d.setChecked(18, v.braille_codes);
      d.setChecked(19, v.braille_translated);
      d.setChecked(20, v.six_key);
    },
    onOk(d) {
      chosen = {
        translated_font: FONT_FACES[d.radio([7, 8, 9]) ?? 0],
        print_full_page: d.checked(10),
        print_codes: d.checked(11),
        print_translated: d.checked(12),
        braille_font: FONT_FACES[d.radio([14, 15, 16]) ?? 0],
        braille_full_page: d.checked(17),
        braille_codes: d.checked(18),
        braille_translated: d.checked(19),
        six_key: d.checked(20),
      };
      return true;
    },
  });
  if (!chosen) return;
  settings.views = chosen;
  store.set("views.default", JSON.stringify(chosen));
  applyView();
}

// Another language for the menus, the dialogs and all the page says, from now on.
async function changeInterfaceLanguage(id) {
  store.set(UI_LANGUAGE, id);
  await useInterfaceLanguage(id);
  buildMenus();
  buildReadingToolbar();
  showTitle();
  showStatus();
  refreshMenus();
}

// Global, Internationalization (dialog 1051): the braille encoding documents are shown in. Braille documents keep
// their cells: their text is rewritten in the new encoding's characters; codes keep theirs.
async function internationalization() {
  const all = await encodings();
  const current = settings.encoding;
  // The languages by the names shown: in the language in use, and their own.
  const named = (l) => (tr(l.english) === l.native ? l.native : `${tr(l.english)} (${l.native})`);
  const languages = (await interfaceLanguages()).map((l) => [named(l), l.id]).sort((a, b) => a[0].localeCompare(b[0]));
  const { result, d } = await showDialog(1051, {
    memory: "",
    setup(d) {
      d.setItems(10, all.map((e) => e.name), all.findIndex((e) => e.id === current));
      d.setRadio([11, 12], settings.preferPatterns ? 1 : 0);
      d.setChecked(14, settings.uia);
      d.setRadio([15, 16], settings.accessPatterns ? 1 : 0);
      // How braille is reported is the UI Automation support's.
      const reports = () => [15, 16].forEach((id) => d.enable(id, d.checked(14)));
      reports();
      d.get(14)?.addEventListener("change", reports);
      for (const id of [7, 10]) d.get(id)?.addEventListener("dblclick", () => d.get(id).form?.requestSubmit());
    },
    // Over the dialog memory: the language in use.
    after: (d) => d.setItems(7, languages.map(([name]) => name), languages.findIndex(([, id]) => id === uiLanguage)),
  });
  if (result !== "ok") return;
  const language = languages.find(([name]) => name === d.selected(7))?.[1];
  if (language && language !== uiLanguage) await changeInterfaceLanguage(language);
  settings.uia = d.checked(14);
  store.set("uia", settings.uia ? "1" : "0");
  settings.preferPatterns = d.radio([11, 12]) === 1;
  store.set("PreferBraillePatterns", settings.preferPatterns ? "1" : "0");
  settings.accessPatterns = d.radio([15, 16]) === 1;
  store.set("AccessUseBraillePatterns", settings.accessPatterns ? "1" : "0");
  const chosen = all.find((e) => e.name === d.selected(10));
  if (chosen && chosen.id !== current) {
    // Every open braille document keeps its cells, written in the characters of the encoding chosen.
    const cells = [JSON.stringify(encodingNow().cells), JSON.stringify(chosen.cells)];
    if (core) docs.forEach((slot, i) => {
      if (i !== active && slot.state?.kind === "braille") slot.text = core.editor_change_encoding(slot.id, ...cells);
    });
    if (doc.kind === "braille" && core) {
      const text = core.editor_change_encoding(-1, ...cells);
      settings.encoding = chosen.id;
      currentEncoding = chosen;
      setEditorText(text);
    }
    settings.encoding = chosen.id;
    store.set("encoding", chosen.id);
    currentEncoding = chosen;
  }
  // The field shows the patterns, or the characters, as now chosen.
  reshowEditor();
  applyView();
}

// Global, PDF Importer (XRC dialog 3116, as the desktop program shows it): the
// settings kept under "PDF" with the standard keys and defaults (numbers in thousandths), the fields in the
// dialog's order, on its pages General, Headers, Footers, Fonts and Scraping Setup.
const PDF_DEFAULTS = {
  ShowAtImport: false, PDF_A: true, DetectLedgers: true, FixLeaderDots: true, Script: "", HeaderHeight: 0, FooterHeight: 0,
  HeaderCentimeters: false, HeaderMayBeShorter: false, HeaderText: "", HeaderTextRequired: false,
  FooterCentimeters: false, FooterMayBeShorter: false, FooterText: "", FooterTextRequired: false,
  UseHeaderFontHints: true, RetainBold: true, RetainItalic: true, RetainUnderline: true,
  "PDFMiner.Advanced": true, "PDFMiner.LineOverlap": 500, "PDFMiner.CharMargin": 2000, "PDFMiner.WordMargin": 100, "PDFMiner.LineMargin": 500, "PDFMiner.BoxesFlow": 500,
  "PDFMiner.DetectVertical": false, "PDFMiner.AllTexts": false,
};
function pdfSettings() {
  const s = { ...PDF_DEFAULTS };
  for (const k of Object.keys(PDF_DEFAULTS)) {
    const v = store.get(`PDF.${k}`);
    if (v === null || v === undefined) continue;
    s[k] = typeof PDF_DEFAULTS[k] === "boolean" ? v === "1" || v === "yes" : typeof PDF_DEFAULTS[k] === "number" ? Number(v) : v;
  }
  return s;
}
function savePdfSettings(s) {
  for (const k of Object.keys(PDF_DEFAULTS)) store.set(`PDF.${k}`, typeof s[k] === "boolean" ? (s[k] ? "1" : "0") : String(s[k]));
}
// The Headers or the Footers page beside its height, for the importer: one text on a line.
function pdfBand(s, part) {
  return { shorter: s[`${part}MayBeShorter`], triggers: s[`${part}Text`].split(/\r?\n/).filter((t) => t.trim()), required: s[`${part}TextRequired`] };
}
// A height kept in thousandths of an inch as its page shows it, in centimeters to two places when they are chosen.
const shownHeight = (s, part) => (s[`${part}Centimeters`] ? String(Math.round(s[`${part}Height`] * 0.254) / 100) : shownThousandth(s[`${part}Height`]));
// The importer's options from the settings, as the desktop program makes them (spec 29 3b): heights from
// thousandths of an inch to points, layout numbers from thousandths; without Advanced, no box flow.
function pdfOptionsOf(s) {
  const k = (v) => v / 1000;
  return {
    allow_tagged: s.PDF_A,
    header_height: s.HeaderHeight * 0.072,
    footer_height: s.FooterHeight * 0.072,
    header: pdfBand(s, "Header"),
    footer: pdfBand(s, "Footer"),
    detect_ledgers: s.DetectLedgers,
    fix_leader_dots: s.FixLeaderDots,
    heading_hints: s.UseHeaderFontHints,
    retain_bold: s.RetainBold,
    retain_italic: s.RetainItalic,
    retain_underline: s.RetainUnderline,
    la: {
      line_overlap: k(s["PDFMiner.LineOverlap"]),
      char_margin: k(s["PDFMiner.CharMargin"]),
      line_margin: k(s["PDFMiner.LineMargin"]),
      word_margin: k(s["PDFMiner.WordMargin"]),
      boxes_flow: s["PDFMiner.Advanced"] ? k(s["PDFMiner.BoxesFlow"]) : null,
      detect_vertical: s["PDFMiner.DetectVertical"],
      all_texts: s["PDFMiner.AllTexts"],
    },
  };
}
const shownThousandth = (v) => String(v / 1000);
// Global, PowerPoint Importer (BrailleCraft's own, command 3118, as the desktop program's dialog): whether a
// presentation's speaker notes come in after each slide, kept under "PowerPoint" as SpeakerNotes, "yes" or "no".
function speakerNotes() {
  return (store.get("PowerPoint.SpeakerNotes") ?? "no").trim().toLowerCase() === "yes";
}
async function slideOptions() {
  let notes;
  const ok = await ownDialog("PowerPoint Importer", (form) => {
    // F1 in it opens its help page, as in the desktop program.
    form.closest("dialog").dataset.rid = "3118";
    notes = labelledRow(form, "pptx-notes", tr("Include &speaker notes after each slide"), document.createElement("input"));
    notes.type = "checkbox";
    notes.checked = speakerNotes();
  });
  if (ok) store.set("PowerPoint.SpeakerNotes", notes.checked ? "yes" : "no");
}

// Global, Music Importer (BrailleCraft's own, command 3119, as the desktop program's dialog): how a MusicXML score becomes
// braille music, kept under "Music" as Score ("parts" or "full"), Keyboard ("bars" or "sections") and PedalMarks.
async function musicOptions() {
  let score, keyboard, pedal;
  const group = (form, id, legend, items, second) => {
    const set = document.createElement("fieldset");
    const title = document.createElement("legend");
    title.textContent = plain(legend);
    set.append(title);
    const inputs = items.map((text, i) => {
      const row = document.createElement("div");
      const input = document.createElement("input");
      const label = document.createElement("label");
      input.type = "radio";
      input.name = id;
      input.id = `${id}-${i}`;
      input.checked = (i === 1) === second;
      label.htmlFor = input.id;
      label.textContent = text;
      row.append(input, label);
      set.append(row);
      return input;
    });
    // The group's letter moves to its chosen button.
    (inputs.find((i) => i.checked) ?? inputs[0]).dataset.key = mnemonic(legend) ?? "";
    form.append(set);
    return inputs;
  };
  const kept = (key) => (store.get(`Music.${key}`) ?? "").trim().toLowerCase();
  const ok = await ownDialog("Music Importer", (form) => {
    form.closest("dialog").dataset.rid = "3119";
    score = group(form, "music-score", tr("&Several instruments or voices:"), [tr("Each part by itself"), tr("All parts together, as a score")], kept("Score") === "full");
    keyboard = group(form, "music-keyboard", tr("&Keyboard music:"), [tr("Bar over bar"), tr("Section by section")], kept("Keyboard") === "sections");
    pedal = labelledRow(form, "music-pedal", tr("Include damper &pedal marks"), document.createElement("input"));
    pedal.type = "checkbox";
    pedal.checked = kept("PedalMarks") !== "no";
  });
  if (!ok) return;
  store.set("Music.Score", score[1].checked ? "full" : "parts");
  store.set("Music.Keyboard", keyboard[1].checked ? "sections" : "bars");
  store.set("Music.PedalMarks", pedal.checked ? "yes" : "no");
}

async function pdfOptions() {
  const s = pdfSettings();
  const f = {};
  const input = (form, id, label, value, type = "text") => {
    const i = labelledRow(form, id, label, document.createElement("input"));
    i.type = type;
    if (type === "checkbox") i.checked = value;
    else i.value = value;
    return i;
  };
  const choice = (form, id, label, items, selected) => {
    const sel = labelledRow(form, id, label, document.createElement("select"));
    sel.replaceChildren(...items.map(option));
    sel.selectedIndex = selected;
    return sel;
  };
  const ok = await ownDialog("PDF Importer", (form) => {
    // The dialog's pages, as its notebook has them.
    const [general, headers, footers, fonts, scraping] = ownPages(form, "PDF Importer", [tr("General"), tr("Headers"), tr("Footers"), tr("Fonts"), tr("Scraping Setup")]);
    f.show = input(general, "pdf-show", tr("Show This Dialog for Each Import"), s.ShowAtImport, "checkbox");
    f.pdfa = input(general, "pdf-a", tr("Use PDF/A Markup When Possible"), s.PDF_A, "checkbox");
    f.ledgers = input(general, "pdf-ledgers", tr("Detect Ledger Format When Scraping"), s.DetectLedgers, "checkbox");
    f.leader = input(general, "pdf-leader", tr("Fix Leader Dots"), s.FixLeaderDots, "checkbox");
    // The file picker is a name here (a page has no paths); the reader choice (pdfminer.six, PyPDF) is hidden in
    // the dialog, so it is not shown.
    f.script = input(general, "pdf-script", tr("Custom Python Script:"), s.Script);
    f.header = input(headers, "pdf-header", tr("Header Height:"), shownHeight(s, "Header"));
    const lines = (form, id, label, value) => {
      const t = labelledRow(form, id, label, document.createElement("textarea"));
      t.rows = 4;
      t.value = value;
      return t;
    };
    f.headerUnits = choice(headers, "pdf-header-units", tr("Units:"), ["inches", "centimeters"], s.HeaderCentimeters ? 1 : 0);
    f.headerShorter = input(headers, "pdf-header-max", tr("Header May Be Shorter"), s.HeaderMayBeShorter, "checkbox");
    f.headerText = lines(headers, "pdf-header-triggers", tr("End Header After Any Text Matching:"), s.HeaderText);
    f.headerRequired = input(headers, "pdf-header-required", tr("Page Has No Header if No Text Matches"), s.HeaderTextRequired, "checkbox");
    f.footer = input(footers, "pdf-footer", tr("Footer Height:"), shownHeight(s, "Footer"));
    f.footerUnits = choice(footers, "pdf-footer-units", tr("Units:"), ["inches", "centimeters"], s.FooterCentimeters ? 1 : 0);
    f.footerShorter = input(footers, "pdf-footer-max", tr("Footer May Be Shorter"), s.FooterMayBeShorter, "checkbox");
    f.footerText = lines(footers, "pdf-footer-triggers", tr("Begin Footer With Any Text Matching:"), s.FooterText);
    f.footerRequired = input(footers, "pdf-footer-required", tr("Page Has No Footer if No Text Matches"), s.FooterTextRequired, "checkbox");
    const note = document.createElement("p");
    note.textContent = tr("Note: Use of any of these font options can substantially slow down the PDF importer");
    fonts.append(note);
    f.hints = input(fonts, "pdf-hints", tr("Use Font Hints for Headers"), s.UseHeaderFontHints, "checkbox");
    f.bold = input(fonts, "pdf-bold", tr("Retain Bold"), s.RetainBold, "checkbox");
    f.italic = input(fonts, "pdf-italic", tr("Retain Italic"), s.RetainItalic, "checkbox");
    f.underline = input(fonts, "pdf-underline", tr("Retain Underline"), s.RetainUnderline, "checkbox");
    f.advanced = input(scraping, "pdf-advanced", tr("Advanced Layout Analysis"), s["PDFMiner.Advanced"], "checkbox");
    f.overlap = input(scraping, "pdf-overlap", tr("Line Overlap"), shownThousandth(s["PDFMiner.LineOverlap"]));
    f.charMargin = input(scraping, "pdf-char", tr("Character Margin"), shownThousandth(s["PDFMiner.CharMargin"]));
    f.wordMargin = input(scraping, "pdf-word", tr("Word Margin"), shownThousandth(s["PDFMiner.WordMargin"]));
    f.lineMargin = input(scraping, "pdf-line", tr("Line Margin"), shownThousandth(s["PDFMiner.LineMargin"]));
    f.boxes = input(scraping, "pdf-boxes", tr("Boxes Flow"), shownThousandth(s["PDFMiner.BoxesFlow"]));
    f.vertical = input(scraping, "pdf-vertical", tr("Detect Vertical"), s["PDFMiner.DetectVertical"], "checkbox");
    f.allTexts = input(scraping, "pdf-alltexts", tr("All Texts"), s["PDFMiner.AllTexts"], "checkbox");
  }, () => {
    // The number fields checked as numbers (a number from 0 to its limit), a wrong one shown with the dialog kept.
    const checks = [
      [f.header, tr("Header Height:"), f.headerUnits.selectedIndex === 1 ? 25.4 : 10],
      [f.footer, tr("Footer Height:"), f.footerUnits.selectedIndex === 1 ? 25.4 : 10],
      [f.overlap, tr("Line Overlap"), 1],
      [f.charMargin, tr("Character Margin"), 4],
      [f.wordMargin, tr("Word Margin"), 1],
      [f.lineMargin, tr("Line Margin"), 1],
    ];
    if (f.advanced.checked) checks.push([f.boxes, tr("Boxes Flow"), 1]);
    for (const [field, label, max] of checks) {
      const v = Number(field.value.trim());
      if (field.value.trim() === "" || Number.isNaN(v) || v < 0 || v > max) return [field, tr`${label} must be a number between 0.000000 and ${max.toFixed(6)}`];
    }
    return null;
  });
  if (!ok) return false;
  const num = (field) => Math.round(Number(field.value.trim()) * 1000);
  // A height as typed, in its unit, kept in inches; one not changed stays as it was to the last place.
  const height = (field, units, part) => {
    const cm = units.selectedIndex === 1;
    if (cm === s[`${part}Centimeters`] && field.value === shownHeight(s, part)) return s[`${part}Height`];
    return cm ? Math.round(num(field) / 2.54) : num(field);
  };
  savePdfSettings({
    ...s,
    ShowAtImport: f.show.checked,
    PDF_A: f.pdfa.checked,
    DetectLedgers: f.ledgers.checked,
    FixLeaderDots: f.leader.checked,
    Script: f.script.value,
    HeaderHeight: height(f.header, f.headerUnits, "Header"),
    HeaderCentimeters: f.headerUnits.selectedIndex === 1,
    HeaderMayBeShorter: f.headerShorter.checked,
    HeaderText: f.headerText.value.trimEnd(),
    HeaderTextRequired: f.headerRequired.checked,
    FooterHeight: height(f.footer, f.footerUnits, "Footer"),
    FooterCentimeters: f.footerUnits.selectedIndex === 1,
    FooterMayBeShorter: f.footerShorter.checked,
    FooterText: f.footerText.value.trimEnd(),
    FooterTextRequired: f.footerRequired.checked,
    UseHeaderFontHints: f.hints.checked,
    RetainBold: f.bold.checked,
    RetainItalic: f.italic.checked,
    RetainUnderline: f.underline.checked,
    "PDFMiner.Advanced": f.advanced.checked,
    "PDFMiner.LineOverlap": num(f.overlap),
    "PDFMiner.CharMargin": num(f.charMargin),
    "PDFMiner.WordMargin": num(f.wordMargin),
    "PDFMiner.LineMargin": num(f.lineMargin),
    "PDFMiner.BoxesFlow": f.advanced.checked ? num(f.boxes) : s["PDFMiner.BoxesFlow"],
    "PDFMiner.DetectVertical": f.vertical.checked,
    "PDFMiner.AllTexts": f.allTexts.checked,
  });
  return true;
}

// Global, Python Options (XRC dialog 3110): the custom library path, Include
// Built-In Library, the logging level and the log file, kept under "Python" with the standard keys and
// defaults. BrailleCraft reads PDFs with its own reader and runs no Python, so these have no effect on an import.
const PYTHON_LEVELS = [mark("Critical"), mark("Error"), mark("Warning"), mark("Info"), mark("Debug")];
async function pythonOptions() {
  const s = {
    Lib: store.get("Python.Lib") ?? "",
    IncludeBuiltinLib: (store.get("Python.IncludeBuiltinLib") ?? "yes") !== "no",
    LogLevel: Math.min(4, Number(store.get("Python.LogLevel") ?? 3) || 0),
    LogFile: store.get("Python.LogFile") ?? "",
  };
  const f = {};
  const ok = await ownDialog("Python Options", (form) => {
    f.lib = labelledRow(form, "py-lib", tr("Custom Library Path:"), document.createElement("input"));
    f.lib.value = s.Lib;
    f.builtin = labelledRow(form, "py-builtin", tr("Include Built-In Library"), document.createElement("input"));
    f.builtin.type = "checkbox";
    f.builtin.checked = s.IncludeBuiltinLib;
    f.level = labelledRow(form, "py-level", tr("Logging Level:"), document.createElement("select"));
    f.level.replaceChildren(...PYTHON_LEVELS.map(option));
    f.level.selectedIndex = s.LogLevel;
    f.log = labelledRow(form, "py-log", tr("Logging Destination (Leave Blank for Internal Dialog):"), document.createElement("input"));
    f.log.value = s.LogFile;
  });
  if (!ok) return;
  store.set("Python.Lib", f.lib.value);
  store.set("Python.IncludeBuiltinLib", f.builtin.checked ? "yes" : "no");
  store.set("Python.LogLevel", String(Math.max(0, f.level.selectedIndex)));
  store.set("Python.LogFile", f.log.value);
}

// Global, Fonts (dialog 1049): the print font, the braille fonts' size, printed output sizes and the status line font.
// The fonts the Global, Fonts lists are made from: the system's own where the browser lets the page read them
// (Local Font Access, asked for once), else those of a list of common faces this browser has (each measured against
// the generic faces); the program's own braille fonts are left out by the lists' rules either way.
const COMMON_FACES = ["Arial", "Calibri", "Cambria", "Consolas", "Courier", "Courier New", "DejaVu Sans", "DejaVu Sans Mono", "DejaVu Serif", "Georgia", "Helvetica", "Liberation Mono", "Liberation Sans", "Liberation Serif", "Lucida Console", "Menlo", "Monaco", "Noto Sans", "Noto Serif", "Segoe UI", "Tahoma", "Times New Roman", "Trebuchet MS", "Ubuntu", "Verdana"];
let systemFonts = null;
async function fontNames() {
  if (systemFonts) return systemFonts;
  try {
    const all = await window.queryLocalFonts?.();
    if (all?.length) return (systemFonts = [...new Set(all.map((f) => f.family))]);
  } catch {
    // Not allowed: the common faces below.
  }
  const ctx = document.createElement("canvas").getContext("2d");
  const width = (family) => {
    ctx.font = `24px ${family}`;
    return ctx.measureText("abcdefghijklmnopqrstuvwxyz0123456789").width;
  };
  systemFonts = ctx ? COMMON_FACES.filter((f) => ["monospace", "serif", "sans-serif"].some((g) => width(`"${f}", ${g}`) !== width(g))) : [];
  return systemFonts;
}

async function globalFonts() {
  const f = settings.fonts;
  const names = JSON.stringify(await fontNames());
  // The print font list and the status line font list (bc_core::font_list); a face kept that the system does not
  // list is put first, so the dialog shows what is in use.
  const listOf = (print, kept) => {
    const list = core ? JSON.parse(core.font_list(names, print)) : JSON.parse(names);
    return list.includes(kept) ? list : [kept, ...list];
  };
  const faces = listOf(true, f.print_face);
  const status = listOf(false, f.status_face);
  const { result, d } = await showDialog(1049, {
    setup(d) {
      d.setItems(7, faces, Math.max(0, faces.indexOf(f.print_face)));
      d.setText(9, String(f.print_size));
      d.setText(11, String(f.braille_size));
      // Printed output (spec 24, 2c): auto-determine the point size, or the print font's and the braille fonts' sizes;
      // the two sizes and their labels (13 to 16) are greyed while auto-determine is checked.
      d.setChecked(12, f.print_auto);
      d.setText(14, String(f.print_output_size));
      d.setText(16, String(f.braille_output_size));
      d.setItems(18, status, Math.max(0, status.indexOf(f.status_face)));
      d.setText(20, String(f.status_size));
    },
    after(d) {
      const outputs = () => {
        for (let c = 13; c <= 16; c++) d.enable(c, !d.checked(12));
      };
      d.get(12)?.addEventListener("change", outputs);
      outputs();
    },
    // The checks of the Fonts dialog, in this order: a font chosen in the print font list (none chosen keeps the
    // dialog open with no message), each size 5 to 180 points, a font chosen in the status line list.
    async onOk(d) {
      const PRINT = [mark("The print font point size must not be less than %d."), mark("The print font point size must not be greater than %d.")];
      const BRAILLE = [mark("The braille font point size must not be less than %d."), mark("The braille font point size must not be greater than %d.")];
      const chosen = (list) => (d.get(list)?.selectedIndex ?? -1) >= 0;
      if (!chosen(7)) return false;
      for (const [field, [low, high]] of [[9, PRINT], [11, BRAILLE], [14, PRINT], [16, BRAILLE]]) if (!(await checkRange(d, field, 5, 180, low, high))) return false;
      if (!chosen(18)) return false;
      return checkRange(d, 20, 5, 180, ...PRINT);
    },
  });
  if (result !== "ok") return;
  f.print_auto = d.checked(12);
  f.print_output_size = numberField(d.text(14)) ?? f.print_output_size;
  f.braille_output_size = numberField(d.text(16)) ?? f.braille_output_size;
  f.print_face = d.selected(7) || f.print_face;
  f.print_size = numberField(d.text(9)) ?? f.print_size;
  f.braille_size = numberField(d.text(11)) ?? f.braille_size;
  f.status_size = numberField(d.text(20)) ?? f.status_size;
  f.status_face = d.selected(18) || f.status_face;
  store.set("fonts", JSON.stringify(f));
  applyView();
}

// A number field checked for `min` to `max` (the whole-number rule): the message with the limit, the field
// selected, and false, when it is not a number or out of range.
async function checkRange(d, field, min, max, low, high) {
  const n = numberField(d.text(field));
  const text = n === null ? tr("The number entered is not valid.") : n < min ? tr(low).replace("%d", String(min)) : n > max ? tr(high).replace("%d", String(max)) : null;
  if (text === null) return true;
  await message(text);
  d.get(field)?.focus();
  d.get(field)?.select?.();
  return false;
}

// Global, View Preferences (dialog 1034, spec 24 2d.2): the margin bell position, verbose labels (the status line's
// character field gives the character's Unicode value), line numbers beside a printed braille page, when the Cursor
// Locator shows (a document opened, a switch of view, Shift let go alone), the codes the translated line shows, and
// the six keys of six-key entry; filled from the settings, as the desktop program does.
async function viewPreferences() {
  const { result, d } = await showDialog(1034, {
    setup(d) {
      d.setText(7, String(settings.bellPosition));
      d.setChecked(9, settings.verbose);
      d.setChecked(10, settings.lineNumbers);
      // 13 stands in the same place as 12 and is not shown (dlg.rs, HIDDEN_AT_START).
      d.hide(13);
      d.setChecked(12, settings.locatorOnOpen);
      d.setChecked(14, settings.locatorOnViewSwitch);
      d.setChecked(15, settings.locatorOnShift);
      d.setItems(17, [mark("Hide All"), mark("Hide Idle"), mark("Show All")], settings.lineCodes);
      d.setText(19, settings.sixKeySet);
    },
    // The six-key set, when changed from the one kept, is checked first (bc_core::sixkey): message 2768, the field
    // selected, and the dialog stays open.
    async onOk(d) {
      const keys = d.text(19);
      const problem = keys === settings.sixKeySet || !core ? "" : core.six_key_set_problem(keys);
      if (!problem) return true;
      await message(problem);
      d.get(19)?.focus();
      d.get(19)?.select?.();
      return false;
    },
  });
  if (result !== "ok") return;
  settings.verbose = d.checked(9);
  store.set("verbose", settings.verbose ? "1" : "0");
  settings.lineNumbers = d.checked(10);
  store.set("Display.ShowLineNumbers", settings.lineNumbers ? "yes" : "no");
  // The margin bell position is read as a whole number, with no range check (an entry that is not one keeps 0).
  settings.bellPosition = /^\s*-?\d+\s*$/.test(d.text(7)) ? Number.parseInt(d.text(7), 10) : 0;
  store.set("Display.BellPosition", String(settings.bellPosition));
  settings.locatorOnOpen = d.checked(12);
  settings.locatorOnViewSwitch = d.checked(14);
  settings.locatorOnShift = d.checked(15);
  store.set("Display.CaretLocOnCreate", settings.locatorOnOpen ? "yes" : "no");
  store.set("Display.CaretLocOnViewSwitch", settings.locatorOnViewSwitch ? "yes" : "no");
  store.set("Display.CaretLocOnShift", settings.locatorOnShift ? "yes" : "no");
  const codes = Math.max(0, d.get(17)?.selectedIndex ?? 1);
  if (codes !== settings.lineCodes) lastLine = null;
  settings.lineCodes = codes;
  store.set("Display.TranslatedLineCodes", LINE_CODE_WORDS[codes]);
  showStatus();
  showTranslatedLine();
  const keys = d.text(19);
  settings.sixKeySet = keys.toLowerCase();
  store.set("sixkey.set", settings.sixKeySet);
}

// The message shown about a shortcut code field, or null when it is accepted: empty, longer than 99, or codes
// not properly started or ended (a code started inside a code, ended outside one, or left open).
function shortcutFieldProblem(text) {
  if (text.length === 0) return tr("The shortcut string is empty.");
  if (text.length > 99) return tr("The shortcut string must not be longer than 99 characters.");
  let open = false;
  for (const c of text) {
    if (c === "[") {
      if (open) return tr("Some codes are not properly started or terminated.");
      open = true;
    } else if (c === "]") {
      if (!open) return tr("Some codes are not properly started or terminated.");
      open = false;
    }
  }
  return open ? tr("Some codes are not properly started or terminated.") : null;
}

// Global, Shortcut Preferences (dialog 1022): the codes the editor's shortcut keys insert and the page keys' moves.
async function shortcutPreferences() {
  const s = settings.shortcuts;
  let chosen = null;
  await showDialog(1022, {
    third: true,
    focus: 7,
    setup(d) {
      // The page-navigation radio buttons are kept as soon as one is clicked; Cancel does not take them back.
      for (const [key, ids] of [["page_nav", [19, 20, 21]], ["control_page_nav", [23, 24, 25]]]) {
        ids.forEach((id, k) =>
          d.get(id)?.addEventListener("change", () => {
            settings.shortcuts[key] = k;
            store.set("shortcuts", JSON.stringify(settings.shortcuts));
          }),
        );
      }
      d.setText(7, s.grade0);
      d.setText(9, s.flush_right_leader);
      d.setText(11, s.cbc);
      d.setText(13, s.new_line);
      d.setText(15, s.new_page);
      d.setText(17, s.new_ref_page);
      d.setRadio([19, 20, 21], Math.min(s.page_nav, 2));
      d.setRadio([23, 24, 25], Math.min(s.control_page_nav, 2));
    },
    async onOk(d) {
      // Each code field is checked in order: not empty, at most 99 characters, codes
      // properly started and ended.
      for (const field of [7, 9, 11, 13, 15, 17]) {
        const problem = shortcutFieldProblem(d.text(field));
        if (problem) {
          await message(problem);
          d.get(field)?.focus();
          d.get(field)?.select?.();
          return false;
        }
      }
      chosen = {
        grade0: d.text(7),
        flush_right_leader: d.text(9),
        cbc: d.text(11),
        new_line: d.text(13),
        new_page: d.text(15),
        new_ref_page: d.text(17),
      };
      return true;
    },
  });
  if (!chosen) return;
  // OK takes the six codes; the page-navigation choices were kept as they were clicked.
  settings.shortcuts = { ...settings.shortcuts, ...chosen };
  store.set("shortcuts", JSON.stringify(settings.shortcuts));
}

// ------------------------------------------------------------------ Edit and Layout

// Messages for parts of the program that later build steps bring, as the desktop program gives them.
// ------------------------------------------------------------------ help (spec 38)

// The help is the site's help/ folder: help/index.html shows the contents, index, search and favorite topics beside
// the page, read from the same files as the desktop program's help viewer. It opens in a tab of its own, kept by name
// so each help request reuses it; the page of a command or a dialog comes from the core's help map.
const HELP_HOME = "welcome.htm";

function openHelp(page = HELP_HOME, tab = "contents") {
  const w = window.open(`help/index.html?tab=${tab}#${page}`, "braillecraft-help");
  w?.focus();
}

// The help window's Emboss (B11 item 4): the page read as an HTML file with the default template, translated and
// embossed through the Emboss dialog under the name "HTML Help"; both documents are closed afterwards.
async function embossHelpPage(page) {
  let bytes;
  try {
    const r = await fresh(`help/${page.split("#")[0]}`);
    if (!r.ok) throw new Error(r.statusText);
    bytes = new Uint8Array(await r.arrayBuffer());
  } catch (err) {
    await message(tr`Unable to open file: help/${page}`);
    return;
  }
  const before = docs.length;
  await openBytes("HTML Help", bytes, null, { kind: "Sgml", template: null });
  if (docs.length === before) return;
  const print = docs[active];
  doc.saved = false;
  await translateDocument();
  const braille = docs[active];
  if (braille !== print) {
    doc.name = "HTML Help";
    showTitle();
    await emboss();
    doc.dirty = false;
    await closeDocument();
  }
  const at = docs.indexOf(print);
  if (at >= 0) {
    await bringToFront(at);
    doc.dirty = false;
    await closeDocument();
  }
}

addEventListener("message", (e) => {
  if (e.origin !== location.origin || e.data?.braillecraft !== "help-emboss" || typeof e.data.page !== "string") return;
  // Only a page of the help folder, by its relative path.
  if (/^[a-z]+:|^\/|\.\./i.test(e.data.page)) return;
  embossHelpPage(e.data.page);
});

function helpForCommand(id) {
  openHelp(core ? core.help_page_for_command(id) : HELP_HOME);
}

function helpForDialog(rid) {
  openHelp((core && core.help_page_for_dialog(rid)) || HELP_HOME);
}

// F1 (no Ctrl, Shift, Alt or Command): the page of the menu item that has the focus, else of the dialog open, else
// the help's first page.
document.addEventListener(
  "keydown",
  (e) => {
    if (e.key !== "F1" || e.ctrlKey || e.shiftKey || e.altKey || e.metaKey) return;
    e.preventDefault();
    const item = document.activeElement?.closest?.("[data-id]");
    const dlg = document.activeElement?.closest?.("dialog [data-rid], dialog[data-rid]") ?? [...document.querySelectorAll("dialog[open][data-rid]")].pop();
    if (item && menubar.contains(item)) helpForCommand(Number(item.dataset.id));
    else if (dlg) helpForDialog(Number(dlg.dataset.rid));
    else openHelp();
  },
  true,
);

// Help, Check for Updates: the latest release on GitHub against this build's version, as the desktop program asks;
// the web build has nothing to install (the site it is served from is updated), so a newer release is shown with
// its release page, where the desktop program's installers are.
// The newest release first, pre-releases included (releases/latest leaves pre-releases out).
const LATEST_RELEASE = "https://api.github.com/repos/BlindCraftTeam/braillecraft/releases?per_page=1";
const UPDATE_NO_CONNECTION =
  mark("The automatic update check failed to connect to the BrailleCraft web site.  Please check your internet connection and try again.");

// Whether release `tag` is newer than version `running` (a leading "v" passed over, a pre-release older than its
// release, two pre-releases by their own parts), as the desktop program's update_check::newer.
function versionNewer(tag, running) {
  const key = (v) => {
    const [, main, pre] = /^([^-]*)-?(.*)$/.exec(v.trim().replace(/^v/i, "").split("+")[0]);
    const n = main.split(".").slice(0, 3).map((x) => Number.parseInt(x, 10) || 0);
    while (n.length < 3) n.push(0);
    // The pre-release part's runs of digits, by value, and of other characters.
    return [...n, pre ? 0 : 1, ...(pre.match(/\d+|\D+/g) ?? []).map((x) => (/\d/.test(x) ? Number(x) : x))];
  };
  const [a, b] = [key(tag), key(running)];
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    if (a[i] === b[i]) continue;
    if (a[i] === undefined || b[i] === undefined) return b[i] === undefined;
    return typeof a[i] === typeof b[i] ? a[i] > b[i] : typeof a[i] === "number";
  }
  return false;
}

async function checkForUpdates() {
  const running = core ? core.version() : "";
  let release = null;
  try {
    const r = await fetch(LATEST_RELEASE, { headers: { Accept: "application/vnd.github+json" } });
    if (r.ok) release = (await r.json())[0];
    else if (r.status !== 404) throw new Error(String(r.status));
  } catch {
    message(UPDATE_NO_CONNECTION);
    return;
  }
  const tag = release?.tag_name ?? "";
  if (!tag || (running && !versionNewer(tag, running))) {
    message(tr`You have the latest version of BrailleCraft (${running}).`);
    return;
  }
  const v = tag.replace(/^v/i, "");
  const have = running ? tr` (you have ${running})` : "";
  const text = tr`BrailleCraft ${v} is available${have}.  This web build takes it when the site it is served from is updated.  The download for the desktop program is on the release page, ${release.html_url}.  Open the release page?`;
  if (await messageBox(text, true)) window.open(release.html_url, "_blank", "noopener");
}

// An ordinary image drawn by the browser on white, as the core's ImageDrawing; null when it cannot read the file. An
// SVG is drawn large and without its words, as the desktop program draws it.
async function imageDrawing(bytes) {
  const LONG = 2000;
  let url;
  try {
    let blob = new Blob([bytes]);
    if (/^[^<]*</.test(new TextDecoder().decode(bytes.subarray(0, 200)))) {
      const svg = new DOMParser().parseFromString(new TextDecoder().decode(bytes), "image/svg+xml");
      const root = svg.documentElement;
      if (root.localName === "svg") {
        svg.querySelectorAll("text").forEach((t) => t.remove());
        const box = (root.getAttribute("viewBox") ?? "").trim().split(/[\s,]+/).map(Number);
        const side = (name, at) => {
          const v = root.getAttribute(name);
          return v && !v.includes("%") && parseFloat(v) > 0 ? parseFloat(v) : box.length === 4 && box[at] > 0 ? box[at] : 100;
        };
        const [w, h] = [side("width", 2), side("height", 3)];
        if (box.length !== 4) root.setAttribute("viewBox", `0 0 ${w} ${h}`);
        const scale = LONG / Math.max(w, h);
        root.setAttribute("width", String(w * scale));
        root.setAttribute("height", String(h * scale));
        blob = new Blob([new XMLSerializer().serializeToString(svg)], { type: "image/svg+xml" });
      }
    }
    url = URL.createObjectURL(blob);
    const image = new Image();
    image.src = url;
    await image.decode();
    const shrink = Math.min(1, (2 * LONG) / Math.max(image.naturalWidth, image.naturalHeight));
    const [w, h] = [image.naturalWidth, image.naturalHeight].map((v) => Math.max(1, Math.round(v * shrink)));
    const canvas = Object.assign(document.createElement("canvas"), { width: w, height: h });
    const at = canvas.getContext("2d");
    at.fillStyle = "white";
    at.fillRect(0, 0, w, h);
    at.drawImage(image, 0, 0, w, h);
    return new core.ImageDrawing(new Uint8Array(at.getImageData(0, 0, w, h).data.buffer), w, h);
  } catch {
    return null;
  } finally {
    if (url) URL.revokeObjectURL(url);
  }
}

// The dialog that makes an image into a picture of dots (BrailleCraft's own, plan line D18, as the desktop program's
// image_picture.rs): answers a function from the description to the picture's code, or null.
async function pictureFromImage(bytes) {
  const drawing = await imageDrawing(bytes);
  if (!drawing) {
    await message("This image could not be read.");
    return null;
  }
  const [cells, lines] = doc.kind === "braille" ? [doc.cells, doc.lines] : doc.embPage;
  const model = (doc.embosser ? loadSetup(doc.embosser) : null)?.model ?? "";
  const offered = catalog ? [...catalog.picture_resolutions(model)] : [0, 1, 2];
  let res, width, percent, reverse, size, preview;
  let typed = false;
  const number = (field, most) => {
    const n = numberField(field.value.trim());
    return n !== null && n >= 1 && n <= most ? n : null;
  };
  const show = () => {
    const p = number(percent, 100);
    if (p === null) return;
    const seen = JSON.parse(drawing.preview(p, reverse.checked));
    size.textContent = seen.size;
    preview.value = seen.rows;
    requestAnimationFrame(fit);
  };
  // The largest font that shows all of the picture, once the dialog is on the screen.
  const fit = () => {
    for (let size = 1; size > 0.25; size -= 0.05) {
      preview.style.fontSize = `${size.toFixed(2)}rem`;
      if (preview.scrollWidth <= preview.clientWidth && preview.scrollHeight <= preview.clientHeight) break;
    }
  };
  const redraw = () => {
    const w = number(width, cells);
    if (w === null) return;
    const [p, r] = JSON.parse(drawing.draw(Number(res.value), w, lines));
    if (!typed) [percent.value, reverse.checked] = [String(p), r];
    show();
  };
  const ok = await ownDialog(
    "Picture from Image",
    (form) => {
      // F1 in it opens its help page, as in the desktop program.
      form.closest("dialog").dataset.rid = "2501";
      res = labelledRow(form, "image-res", tr("Dot &resolution:"), document.createElement("select"));
      for (const r of offered) res.append(new Option(`${["2.5", "2.0", "1.6"][r]} mm`, String(r)));
      const text = (id, label, value) => Object.assign(labelledRow(form, id, label, document.createElement("input")), { type: "text", inputMode: "numeric", size: 5, value });
      width = text("image-width", tr("&Width in cells:"), String(cells));
      percent = text("image-percent", tr("Raise dots &darker than (percent):"), "50");
      reverse = Object.assign(labelledRow(form, "image-reverse", tr("Raise the &light parts instead"), document.createElement("input")), { type: "checkbox" });
      size = document.createElement("p");
      size.id = "image-size";
      size.setAttribute("role", "status");
      form.append(size);
      const note = core.image_note(bytes);
      if (note) form.append(Object.assign(document.createElement("p"), { textContent: note }));
      preview = labelledRow(form, "image-preview", tr("&Preview:"), document.createElement("textarea"));
      Object.assign(preview, { readOnly: true, rows: 14, cols: 60, wrap: "off", spellcheck: false });
      preview.setAttribute("aria-describedby", "image-size");
      preview.classList.add("dots");
      res.addEventListener("change", redraw);
      width.addEventListener("input", redraw);
      percent.addEventListener("input", () => {
        typed = true;
        show();
      });
      reverse.addEventListener("change", () => {
        if (!typed) percent.value = String(drawing.threshold(reverse.checked));
        show();
      });
      redraw();
    },
    () => {
      if (number(width, cells) === null) return [width, tr`The width must be a number from 1 to ${cells}.`];
      const p = number(percent, 100);
      if (p === null) return [percent, tr("The percent must be a number from 1 to 100.")];
      const none = JSON.parse(drawing.preview(p, reverse.checked)).message;
      return none ? [percent, none] : null;
    },
  );
  if (!ok) {
    drawing.free();
    return null;
  }
  return (alt) => {
    const code = drawing.code(number(percent, 100), reverse.checked, alt);
    drawing.free();
    return code;
  };
}

// Layout, Picture (spec 39): Add reads a picture file (.brg, .sig, .vim or any text file) into [gd~] codes at the
// caret, and makes one of an ordinary image, each with the description asked for, which the status line gives; Align
// and the dot resolutions change the picture at the caret. The browser's file dialog takes no title of its own.
function addPicture() {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ".bpx,.brg,.sig,.vim,.svg,image/*,*/*";
  input.addEventListener("change", async () => {
    const file = input.files[0];
    if (!file || !core) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    const drawn = core.is_image(bytes) ? await pictureFromImage(bytes) : undefined;
    if (drawn === null) return;
    const read = drawn ? {} : JSON.parse(core.picture_file(file.name, bytes, ""));
    if (read.message) return message(read.message);
    if (editor.selectionStart !== editor.selectionEnd && !(await yesNo("Are you sure you want to delete the selected text and replace it with the picture you've just chosen?"))) return;
    const alt = await askText("Describe the picture for readers who cannot see it:", file.name.replace(/\.[^.]*$/, ""), 1000);
    if (alt === null) return;
    // The caret stays before the picture, where the Align items work on it.
    const at = Math.min(editor.selectionStart, editor.selectionEnd);
    beginStep();
    for (const code of drawn ? [drawn(alt)] : JSON.parse(core.picture_file(file.name, bytes, alt)).codes) insertRunningCode(code);
    endStep();
    editor.setSelectionRange(at, at);
    showStatus();
  });
  input.click();
}

// Puts one code, brackets as the document holds them (0x1C and 0x1F), in place of the selection; the caret goes
// after it.
function insertRunningCode(code) {
  beginStep();
  const at = editor.selectionStart;
  insertText(code);
  core.editor_mark_running(at, code, code);
  endStep();
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

function pictureItem(id) {
  if (!core) return;
  const at = editor.selectionStart;
  const code = core.editor_code_at(at);
  const next = code ? core.picture_command(id, code) : "";
  if (!next) return;
  editor.focus();
  editor.setSelectionRange(at, at + code.length + 2);
  insertRunningCode(next);
  editor.setSelectionRange(at, at);
  showStatus();
}

// Puts `text` in place of the selection as text (pasted, a file's, a sign): brackets in it are text, as typed ones
// are; the caret goes after it.
function insertText(text) {
  editor.focus();
  editor.setRangeText(text, editor.selectionStart, editor.selectionEnd, "end");
  editor.dispatchEvent(new Event("input"));
}

// Puts code text the program writes ("[p]", "[hds2]") in place of the selection, as the editor shows it (a [p] or
// [l] code with the editor's line break after it): its codes are codes. The caret goes after it.
function insertCodes(codes) {
  if (!core) return insertText(codes);
  beginStep();
  const at = editor.selectionStart;
  insertText(core.marked_text(codes));
  core.editor_mark(at, codes);
  endStep();
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

// Puts codes `before` at the start of the selection and `after` at its end, each as its own edit so the selected
// text and its codes are left as they are; the same text stays selected between them (with no selection the caret
// goes between the two).
function wrapSelection(before, after) {
  editor.focus();
  const [from, to, direction] = [editor.selectionStart, editor.selectionEnd, editor.selectionDirection];
  const [b, a] = core ? [core.marked_text(before), core.marked_text(after)] : [before, after];
  beginStep();
  editor.setRangeText(a, to, to, "preserve");
  editor.dispatchEvent(new Event("input"));
  core?.editor_mark(to, after);
  editor.setRangeText(b, from, from, "preserve");
  editor.dispatchEvent(new Event("input"));
  core?.editor_mark(from, before);
  endStep();
  editor.setSelectionRange(from + b.length, to + b.length, direction);
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

// Edit, Undo to Select All, as the text control carries them out.
async function editStandard(id) {
  editor.focus();
  const [from, to] = [editor.selectionStart, editor.selectionEnd];
  switch (id) {
    case 1201:
    case 1202:
      undoStep(id === 1201);
      break;
    case 1203:
    case 1204:
      if (!core || from === to) break;
      try {
        await navigator.clipboard.writeText(core.editor_copy(from, to));
      } catch {
        document.execCommand("copy");
      }
      if (id === 1203) deleteSelection();
      break;
    case 1205:
      try {
        pasteText(await navigator.clipboard.readText());
      } catch {
        await message("The browser did not allow reading the clipboard; use Ctrl+V to paste.");
      }
      break;
    case 1206:
      // With no selection Clear is the Delete key.
      if (core) deleteSelection("forward");
      break;
    case 1207:
      editor.select();
      break;
  }
  showStatus();
}

function toggleHighlight() {
  // On, the selection starts anew at the caret; off, nothing is selected.
  const [caret] = places();
  doc.highlight = doc.highlight === null || doc.highlight === undefined ? caret : null;
  editor.setSelectionRange(caret, caret);
  // The Keys field shows highlighting ("H"), rewritten on this command.
  showStatus();
}

// Edit, Change Case: the text between the codes in the selection goes to capitals, or to small letters when it is
// all capitals already; the codes are left as they are.
// Edit, Change Case, as the desktop program (the core's change_case): the selection or the word at the caret; each
// letter that changes is replaced on its own so the codes stay; the caret goes to the start of the range.
function changeCase() {
  if (!core) return;
  const out = [...core.editor_change_case(editor.selectionStart, editor.selectionEnd)];
  if (!out.length) return;
  const start = out[0];
  for (let k = out.length - 2; k >= 2; k -= 2) {
    const c = String.fromCodePoint(out[k + 1]);
    const at = out[k];
    editor.setRangeText(c, at, at + (editorText().codePointAt(at) > 0xffff ? 2 : 1), "preserve");
  }
  editor.dispatchEvent(new Event("input"));
  editor.setSelectionRange(start, start);
}

// A text file's bytes as text, as the desktop program reads them: UTF-8 when they are valid UTF-8, else Windows
// code page 1252 (curly quotes, dashes, œ and the euro sign in 0x80 to 0x9F).
function decodeTextFile(bytes) {
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    return new TextDecoder("windows-1252").decode(bytes);
  }
}

// Edit, Insert File: a document file with its codes, or any other file through the import dialog, put in at the
// caret; braille is refused in a print document and print in a braille one.
// Gives up the selection, whose text stays, and answers the caret's place.
function toCaret() {
  const at = editor.selectionDirection === "backward" ? editor.selectionStart : editor.selectionEnd;
  editor.setSelectionRange(at, at);
  return at;
}

function insertFile() {
  const input = document.createElement("input");
  input.type = "file";
  input.addEventListener("change", async () => {
    const file = input.files[0];
    if (!file) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    if (!core) {
      insertText(decodeTextFile(bytes));
      return;
    }
    let read;
    if (core.detect_file(file.name, bytes) === "Music") {
      // A music file goes into the document itself, a print or a braille one, with a code for it at the caret.
      if (!(await musicNotice(true))) return;
      const own = await documentFile();
      const at = toCaret();
      insertRunning(own.insert_music(file.name, bytes));
      editor.setSelectionRange(at, at);
      return;
    }
    let from = null;
    // Its styles: a document file's own, an import's template's.
    let styles = [];
    if (core.detect_file(file.name, bytes) === "Document") {
      try {
        from = core.read_document(bytes);
        read = { braille: from.braille, running: from.running };
        styles = JSON.parse(from.styles_json);
      } catch {
        await message("This document cannot be imported into BrailleCraft.  It appears to be in an unsupported file format.");
        return;
      }
    } else if (FINISHED.has(core.detect_file(file.name, bytes))) {
      // A PEF file or a score is inserted as braille with no import dialog, as File, Open opens it (BrailleCraft's
      // addition).
      try {
        read = await finishedPages(core.detect_file(file.name, bytes), bytes);
      } catch (err) {
        await message(String(err.message ?? err));
        return;
      }
    } else {
      const choice = await importDialog(core.detect_file(file.name, bytes));
      if (!choice) return;
      read = await readImport(bytes, choice);
      if (!read) return;
      const source = choice.template ? await templateFileText(choice.template) : await templateText();
      const made = core.new_document(false, "", source);
      styles = JSON.parse(made.styles_json);
      made.free();
    }
    const braille = doc.kind === "braille";
    if (read.braille && !braille) {
      await message("You cannot insert a Braille document into a print document.");
      return;
    }
    if (!read.braille && braille) {
      await message("You cannot insert a print document into a Braille document.");
      return;
    }
    const own = await documentFile();
    beginStep();
    // A selection that ends at the caret stays selected, as the reference leaves it; one that begins at the caret is
    // given up (BrailleCraft's choice, as the desktop program).
    const keptFrom = editor.selectionDirection !== "backward" && editor.selectionStart < editor.selectionEnd ? editor.selectionStart : null;
    const at = toCaret();
    // The styles this document lacks come in with the text, in one undo step.
    const has = JSON.parse(own.styles_json);
    const names = new Set(has.map((s) => s[0].toLowerCase()));
    const more = styles.filter((s) => !names.has(s[0].toLowerCase()));
    if (more.length) {
      holdStyles(own);
      own.styles_json = JSON.stringify([...has, ...more]);
      lastLine = null;
    }
    if (read.running !== undefined) {
      // A document's music comes with it, under new numbers where this document has the same ones.
      insertRunning(from?.holds_music ? own.join_music(from) : read.running);
    } else {
      insertText(braille ? fromNA(read.plain) : read.plain);
    }
    // The caret stays before what was put in.
    editor.setSelectionRange(keptFrom ?? at, at);
    endStep();
  });
  input.click();
}
// Puts running text in at the caret, its codes as codes.
function insertRunning(running) {
  const text = core.running_text(running);
  const shown = doc.kind === "braille" ? fromNA(text) : text;
  beginStep();
  const at = editor.selectionStart;
  insertText(shown);
  core.editor_mark_running(at, running, shown);
  endStep();
}

// Says once a visit that music is not translated: before a music file is put in (`asking`, with Cancel; false when it
// is cancelled), or after a document that holds music has opened.
let musicSaid = false;
async function musicNotice(asking) {
  if (musicSaid) return true;
  musicSaid = asking ? await okCancel(core.music_notice()) : (await message(core.music_notice()), true);
  return musicSaid;
}

// Edit, Goto (dialog 1019), as the desktop program does it: the fields start at the caret's page, line and column;
// page, line and column are checked in the dialog (not a number, below 1, above the page count limit, the lines per
// page or the cells per line), which stays open on a failure; "Use reference page number" (8) greys out 9 to 12 and
// goes to that print page number; a place with no cell asks 1004 and goes to the closest one.
async function gotoPosition() {
  if (!core) return;
  const braille = doc.kind === "braille";
  const text = editorText();
  const lines = Math.max(1, doc.lines);
  const cells = Math.max(1, doc.cells);
  const [page0, line0, column0] = Array.from(core.locate(text, doc.cells, doc.lines, braille, editor.selectionStart));
  const FIELDS = [
    [7, tr("You cannot go to pages with numbers less than 1."), tr("The page number is too great."), 0x7fffffff],
    [10, tr("You cannot go to lines with numbers less than 1."), tr("The line number is too great."), lines],
    [12, tr("You cannot go to columns with numbers less than 1."), tr("The column is too great."), cells],
  ];
  const { result, d } = await showDialog(1019, {
    setup(d) {
      d.setText(7, String(page0));
      d.setText(10, String(line0));
      d.setText(12, String(column0));
      d.setChecked(8, false);
      d.get(8)?.addEventListener("change", () => {
        for (let id = 9; id <= 12; id++) d.enable(id, !d.checked(8));
      });
    },
    async onOk(d) {
      for (const [field, low, high, max] of FIELDS) {
        const n = numberField(d.text(field));
        const problem = n === null ? tr("The number entered is not valid.") : n < 1 ? low : n > max ? high : null;
        if (problem === null) continue;
        await message(problem);
        const el = d.get(field);
        el?.focus();
        el?.select?.();
        return false;
      }
      return true;
    },
  });
  if (result !== "ok") return;
  const [page, line, column, reference] = [numberField(d.text(7)), numberField(d.text(10)), numberField(d.text(12)), d.checked(8)];
  const go = (offset) => goTo(Number(offset), Number(offset));
  if (reference) {
    const at = Number(core.reference_page_position(text, doc.cells, doc.lines, braille, page));
    if (at < 0) await message(tr`Unable to go to reference page ${page}.`);
    else go(at);
    return;
  }
  const exact = Number(core.exact_position(text, doc.cells, doc.lines, braille, page, line, column));
  if (exact >= 0) {
    go(exact);
    return;
  }
  if (!(await yesNo("You cannot go to that location in the document.  Would you like to go to the closest location?"))) return;
  const closest = Number(core.closest_position(text, doc.cells, doc.lines, braille, page, line, column));
  if (closest < 0) await message("Unable to go to closest character.");
  else go(closest);
}

// Edit, Find, Find Again and Replace (bc_core find, spec 32; the desktop program's find and
// replace). The search is kept with the document.
const SEARCH_QUESTIONS = {
  rest: mark("BrailleCraft was unable to find the text within the selected area.  Would you like to search the rest of the document?"),
  start: mark("BrailleCraft has finished searching to the end of the document.  Would you like to continue searching at the beginning?"),
  end: mark("BrailleCraft has finished searching to the beginning of the document.  Would you like to continue searching at the end?"),
};

// One search on the editor's text (core editor_find), its questions asked as they come. Answers the result: its
// spec, and the match with its places when found.
async function runSearch(spec, { begin = false, from = -1, step = 0, all = false } = {}) {
  const forward = editor.selectionDirection !== "backward";
  const caret = forward ? editor.selectionEnd : editor.selectionStart;
  const anchor = forward ? editor.selectionStart : editor.selectionEnd;
  let answers = "";
  for (;;) {
    const out = JSON.parse(core.editor_find(JSON.stringify(spec), begin, anchor, caret, from, step, doc.kind === "print", all, answers));
    if (!out.ask) return out;
    answers += (await yesNo(SEARCH_QUESTIONS[out.ask])) ? "y" : "n";
  }
}

// The search options of Find (case 8, backward 9, whole words 10, radios 12 to 14) and Replace (10, 11, 12, radios
// 14 to 16), filled from `s` and enabled: case only in a print document and not for a style name,
// whole words not for a style name; literal or wildcard enables both, style name disables both.
function searchOptions(d, s, caseId, wholeId, radios) {
  const print = doc.kind === "print";
  d.setChecked(caseId, !!s.match_case);
  d.setChecked(caseId + 1, !!s.backward);
  d.setChecked(wholeId, !!s.whole_words);
  d.setRadio(radios, s.stylename ? 1 : s.wildcard ? 2 : 0);
  d.enable(caseId, print && !s.stylename);
  d.enable(wholeId, !s.stylename);
  radios.forEach((id, k) =>
    d.get(id)?.addEventListener("change", () => {
      const style = k === 1;
      if (!style || print) d.enable(caseId, !style);
      d.enable(wholeId, !style);
    }),
  );
}

// The search the options say for `text` (running text); a `*` before a code's end becomes the wildcard mark when
// wildcards are chosen.
function readSearch(d, text, caseId, wholeId, radios) {
  const r = d.radio(radios) ?? 0;
  return {
    text: r === 2 ? text.replaceAll("*\u001f", "\u001b\u001f") : text,
    match_case: d.checked(caseId),
    backward: d.checked(caseId + 1),
    whole_words: d.checked(wholeId),
    stylename: r === 1,
    wildcard: r === 2,
  };
}

const fieldRefused = async (d, field, problem) => {
  if (!problem) return false;
  await message(problem);
  d.get(field)?.focus();
  d.get(field)?.select?.();
  return true;
};

// The editing area scrolled so the caret is seen, as a browser does only for a key: a place out of sight comes to the
// middle.
function showCaret() {
  const at = editor.selectionDirection === "backward" ? editor.selectionStart : editor.selectionEnd;
  const { x, y, h } = placeOfCharacter(at);
  if (y < editor.scrollTop || y + h > editor.scrollTop + editor.clientHeight) editor.scrollTop = y - (editor.clientHeight - h) / 2;
  if (x < editor.scrollLeft || x + h > editor.scrollLeft + editor.clientWidth) editor.scrollLeft = x - editor.clientWidth / 2;
}
function caretInSight() {
  if (!area.on || area.fresh) return false;
  const y = rowOf(area.at[1]) * rowHeight() - editorField.scrollTop;
  return y >= 0 && y < editorField.clientHeight;
}
// After a key, or a change of font with the caret in sight: the caret is brought in sight by the least scrolling.
function keepCaretSeen() {
  if (!area.on) return;
  showArea();
  const f = editorField;
  const { x, y, h } = placeInField(f.selectionDirection === "backward" ? area.at[0] : area.at[1]);
  if (y < f.scrollTop) f.scrollTop = rowOf(area.at[1]) === 0 ? 0 : y;
  else if (y + h > f.scrollTop + f.clientHeight) f.scrollTop = y + h - f.clientHeight;
  if (x < f.scrollLeft) f.scrollLeft = x - f.clientWidth / 4;
  else if (x + 2 > f.scrollLeft + f.clientWidth) f.scrollLeft = x - (f.clientWidth * 3) / 4;
}
// The text from `from` to `to` selected and shown, with the keyboard in the editing area.
function goTo(from, to) {
  editor.focus();
  editor.setSelectionRange(from, to);
  showCaret();
  showStatus();
  showTranslatedLine();
}

// A match found by Find or Find Again: the caret at its start, past the start code for a style name.
function showFound(out) {
  const at = out.spec.style ? out.after : out.from;
  goTo(at, at);
}

async function find(again) {
  if (!core) return;
  const stored = doc.find ?? {};
  if (again && stored.text) {
    // Find Again: one unit on from the caret (past a hyphen code the text has none of); the state is not kept back.
    const forward = editor.selectionDirection !== "backward";
    const caret = forward ? editor.selectionEnd : editor.selectionStart;
    const out = await runSearch(stored, { from: core.editor_find_again_from(JSON.stringify(stored), caret) });
    if (out.match) showFound(out);
    else await message("The text does not appear again in the document.");
    return;
  }
  const codes = !!doc.view.codes;
  const { result, d } = await showDialog(1020, {
    setup(d) {
      d.setText(7, core.find_running_to_field(stored.text ?? "", codes));
      searchOptions(d, stored, 8, 10, [12, 13, 14]);
      // Six-key entry works in the field to find.
      sixKeyField(d.get(7));
    },
    onOk: async (d) => !(await fieldRefused(d, 7, core.find_field_problem(d.text(7), false))),
  });
  if (result !== "ok") return;
  const s = readSearch(d, core.find_field_to_running(d.text(7)), 8, 10, [12, 13, 14]);
  // A style name searches for the style's start code; one whole style code typed is searched as it is.
  s.style = s.stylename && !core.find_style_code_name(s.text);
  const out = await runSearch(s, { begin: true });
  doc.find = out.spec;
  if (out.match) showFound(out);
  else await message("Text was not found in the document.");
}


// The Replace dialog's texts as running text and whether it is a style search: with style name chosen, a whole style
// code typed is taken as its bare name; a style search when both are names or both are codes.
function replaceTexts(d) {
  let f = core.find_field_to_running(d.text(7));
  let w = core.find_field_to_running(d.text(9));
  const stylename = d.radio([14, 15, 16]) === 1;
  if (stylename) {
    const name = core.find_style_code_name(f);
    if (name) {
      const wn = core.find_style_code_name(w);
      if (!w) f = name;
      else if (wn) [f, w] = [name, wn];
    }
  }
  const style = stylename && !!core.find_style_code_name(f) === !!core.find_style_code_name(w);
  return { f, w, style };
}

async function replace() {
  if (!core) return;
  const stored = doc.replace?.text ? doc.replace : {};
  const storedWith = stored.text ? (doc.replaceWith ?? "") : "";
  const codes = !!doc.view.codes;
  const names = await styleNames();
  let proceed = true;
  const { result, d } = await showDialog(1021, {
    setup(d) {
      d.setText(7, core.find_running_to_field(stored.text ?? "", codes));
      d.setText(9, core.find_running_to_field(storedWith, codes));
      searchOptions(d, stored, 10, 12, [14, 15, 16]);
    },
    async onOk(d) {
      if (await fieldRefused(d, 7, core.find_field_problem(d.text(7), false))) return false;
      if (await fieldRefused(d, 9, core.find_field_problem(d.text(9), true))) return false;
      const { f, w, style } = replaceTexts(d);
      if (!style) return true;
      const known = (n) => names.some((s) => s.toLowerCase() === n.toLowerCase());
      // No stays in the dialog, Yes goes on, Cancel closes it with nothing replaced (the choices are kept).
      const ask = async (name) => {
        const a = await yesNoCancel(tr`There is no style defined with the name "${name}".  Are you sure you want to replace all occurrences of the style "${f}" with "${w}"?`);
        if (a === null) proceed = false;
        return a !== false;
      };
      if (!known(f)) return ask(f);
      if (![...w].every((c) => /[A-Za-z0-9._-]/.test(c)))
        return !(await fieldRefused(d, 9, tr("The style name contains invalid characters.  Style names may only contain letters (uppercase and lowercase), numbers, the period, the hyphen, and the underscore.")));
      if (w && !known(w)) return ask(w);
      return true;
    },
  });
  if (result !== "ok") return;
  const { f, w, style } = replaceTexts(d);
  const s = readSearch(d, f, 10, 12, [14, 15, 16]);
  s.style = style;
  const withText = s.wildcard ? w.replaceAll("*\u001f", "\u001b\u001f") : w;
  doc.replace = s;
  doc.replaceWith = withText;
  if (proceed) await runReplace(s, withText);
}

// The replacing (spec 32 3): each match shown selected with Confirm Replacement (1024): Yes replaces it and goes on,
// No goes on, All replaces it and every later match, Stop ends at it. Then the caret and selection as they were,
// moved by the replacements before them, and the count.
async function runReplace(spec, withText) {
  const braille = doc.kind === "braille";
  const hadSel = editor.selectionStart !== editor.selectionEnd;
  let count = 0;
  let stopped = false;
  const replaceOne = (out) => {
    const r = JSON.parse(core.editor_replace(JSON.stringify(out.spec), JSON.stringify(out.match), withText, braille));
    setEditorText(r.text);
    doc.dirty = true;
    count += 1;
    return r;
  };
  let out = await runSearch(spec, { begin: true });
  if (!out.match) await message("Text was not found in the document.");
  while (out.match) {
    goTo(out.from, out.to);
    const answer = (await showDialog(1024, { closes: [5, 6, 7] })).result;
    // Each single replacement is a step of its own, All one together.
    if (answer === "5" || answer === "7") {
      keepHeld();
      held.places = places();
    }
    if (answer === "5") {
      const r = replaceOne(out);
      out = await runSearch(r.spec, { from: r.caret });
    } else if (answer === "6") {
      out = await runSearch(out.spec, { from: out.match[0], step: out.spec.backward ? -1 : 1 });
    } else if (answer === "7") {
      while (out.match) {
        const r = replaceOne(out);
        out = await runSearch(r.spec, { from: r.caret, all: true });
      }
    } else {
      stopped = true;
      out.spec.caret = out.match[0];
      break;
    }
  }
  const s = out.spec;
  const caret = core.editor_running_place(s.caret);
  if (hadSel && !stopped) {
    const anchor = core.editor_running_place(s.anchor);
    editor.setSelectionRange(Math.min(anchor, caret), Math.max(anchor, caret), anchor <= caret ? "forward" : "backward");
  } else editor.setSelectionRange(caret, caret);
  editor.focus();
  showCaret();
  lastLine = null;
  showStatus();
  showTranslatedLine();
  await replacementsMessage(count);
}

// "%d replacements were made." in the notice 1054, not shown again once its box was checked (Mutable, Replacements:
// the answer plus one).
async function replacementsMessage(count) {
  if (Number(store.get("Mutable.Replacements")) > 0) return;
  const { result, d } = await showDialog(1054, { title: "BrailleCraft", setup: (d) => d.setText(5, tr`${count} replacements were made.`) });
  if (d.checked(6)) store.set("Mutable.Replacements", String((result === "ok" ? 1 : 2) + 1));
}

// ------------------------------------------------------------------ spell check (spec 37)

const SPELL_NOT_READY = mark("The spell checker was not properly initialized.");
const SPELL_END_DOCUMENT = mark("End of document reached.");
const SPELL_END_SELECTION = mark("End of selection reached.");
// The failures are shown in the "Error" box and the end messages in the "Note" box (spec 37 14.7).
let spellerLoaded = null;

// The word list (tables/spelling/en.words), fetched at the first use, and the user dictionary the browser keeps
// (spelling.user, the text of the desktop program's user.words). Answers whether the checker is ready.
function speller() {
  spellerLoaded ??= (async () => {
    try {
      const response = await fresh("tables/spelling/en.words");
      if (!response.ok || !core) return false;
      core.spelling_load(await response.text(), store.get("spelling.user") ?? "");
      return true;
    } catch {
      return false;
    }
  })();
  return spellerLoaded;
}

// The next misspelled word from UTF-16 place `from` up to `to` in the editor: {from, to, text, word} or null.
function nextMisspelling(from, to) {
  const out = core.spelling_next(from, to);
  return out ? JSON.parse(out) : null;
}

// Edit, Find Misspelling (F11): the next misspelled word from the caret selected; else the end message with the
// caret where it was. Print documents only (the menu item is greyed for braille).
async function findMisspelling() {
  if (!core || doc.kind !== "print") return;
  if (!(await speller())) return errorBox(SPELL_NOT_READY);
  const caret = editor.selectionDirection === "backward" ? editor.selectionStart : editor.selectionEnd;
  const f = nextMisspelling(caret, editor.value.length);
  if (f) goTo(f.from, f.to);
  else {
    goTo(caret, caret);
    await noteBox(SPELL_END_DOCUMENT);
  }
}

// Edit, Spell Check (Shift+F11, dialog 1050): the selection, or from the caret to the end, word by word: Ignore
// once, Ignore all (this session), Add to dictionary, Replace (the text typed or a suggestion chosen; a double click
// in the list is OK). The replacements are one undo step; the end message when the check reaches the end; the caret
// and selection put back, moved by the replacements before them.
async function spellCheck() {
  if (!core || doc.kind !== "print") return;
  if (!(await speller())) return errorBox(SPELL_NOT_READY);
  const forward = editor.selectionDirection !== "backward";
  const caret0 = forward ? editor.selectionEnd : editor.selectionStart;
  const anchor0 = forward ? editor.selectionStart : editor.selectionEnd;
  const selected = caret0 !== anchor0;
  let end = selected ? Math.max(caret0, anchor0) : editor.value.length;
  const endMessage = selected ? SPELL_END_SELECTION : SPELL_END_DOCUMENT;
  const replaced = []; // [place, old length, new length]
  let word = nextMisspelling(Math.min(caret0, anchor0), end);
  let done = false;
  const show = (d) => {
    editor.setSelectionRange(word.from, word.to);
    showCaret();
    d.setText(9, word.text);
    d.setItems(18, core.spelling_suggestions(word.word), -1);
    choose(d, 11);
  };
  const choose = (d, id) => {
    d.setRadio([11, 12, 13, 14], id - 11);
    for (let c = 15; c <= 18; c++) d.enable(c, id === 14);
  };
  if (!word) await noteBox(endMessage);
  else {
    const { result } = await showDialog(1050, {
      setup(d) {
        d.setText(7, selected ? tr("highlighted text") : tr("to end of document"));
        for (let id = 11; id <= 14; id++) d.get(id)?.addEventListener("change", () => choose(d, id));
        const list = d.get(18);
        list?.addEventListener("change", () => d.setText(16, d.selected(18) ?? d.text(16)));
        list?.addEventListener("dblclick", () => list.form?.requestSubmit());
        show(d);
      },
      onOk(d) {
        let caret = word.to;
        const action = d.radio([11, 12, 13, 14]) ?? 0;
        if (action === 1 || action === 2) store.set("spelling.user", core.spelling_add(word.text, action === 1));
        if (action === 3) {
          const withText = [...d.text(16)].slice(0, 79).join("");
          editor.setRangeText(withText, word.from, word.to, "end");
          editor.dispatchEvent(new Event("input"));
          replaced.push([word.from, word.to - word.from, withText.length]);
          end += withText.length - (word.to - word.from);
          caret = word.from + withText.length;
        }
        word = nextMisspelling(caret, end);
        if (word) {
          show(d);
          d.get(1)?.focus();
          return false;
        }
        done = true;
        return true;
      },
    });
    if (result === "ok" && done) await noteBox(endMessage);
  }
  const moved = (p) => replaced.reduce((q, [at, old, now]) => (q >= at + old ? q + now - old : q), p);
  const [a, c] = [moved(anchor0), moved(caret0)];
  editor.focus();
  editor.setSelectionRange(Math.min(a, c), Math.max(a, c), a <= c ? "forward" : "backward");
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

// The document's styles: those of its file, else those of the template it was made from.
async function styleNames() {
  return core ? (await documentFile()).style_names : [];
}

// A style dialog's list `list` and Show choice `show` (bc_core::doctext::style_list): the choices in their order with
// "Recommended and In-Use Styles" chosen; the list holds the styles the choice lets through in list order, after
// `lead` (Add Style's "(No Style)"), `want` chosen (case ignored) when listed, else the first item. A change of the
// choice fills the list again, keeping the chosen name when it is still listed. OK is enabled only while the list
// holds an item.
function styleShow(d, file, list, show, lead = null, want = null) {
  if (!core) return;
  d.setItems(show, core.style_show_choices(), core.style_show_default());
  fillStyleList(d, file, list, show, lead, want, true);
  d.get(show)?.addEventListener("change", () => fillStyleList(d, file, list, show, lead, d.selected(list), false));
}
function fillStyleList(d, file, list, show, lead, want, fold) {
  const choice = d.get(show)?.selectedIndex ?? core.style_show_default();
  const items = [...(lead ? [lead] : []), ...file.style_list(Math.max(choice, 0))];
  const at = want === null ? -1 : items.findIndex((n) => (fold ? n.toLowerCase() === want.toLowerCase() : n === want));
  d.setItems(list, items, items.length ? Math.max(at, 0) : -1);
  d.enable(1, items.length > 0);
}

// Layout, Apply Style (dialog 1046): the chosen style's start and end codes around the selection. The dialog opens
// on the style last applied in this document; with no style listed OK is disabled; a double click in the list is OK.
async function applyStyle() {
  if (!core) return;
  const file = await documentFile();
  const { result, d } = await showDialog(1046, {
    setup(d) {
      styleShow(d, file, 7, 9, null, doc.lastApplied || null);
      const list = d.get(7);
      list?.addEventListener("dblclick", () => list.form?.requestSubmit());
    },
  });
  if (result !== "ok" || !d.selected(7)) return;
  doc.lastApplied = d.selected(7);
  applyNamedStyle(d.selected(7));
}

// The style commands (the core's style_apply, spec 31) on the editor: "apply" (a style by name),
// "join-lines", "join-styles", "new-paragraph"; the selection's anchor and the caret are passed, the new text and the
// caret come back. Nothing happens when the core answers nothing (Join with no selection).
function styleCommand(what, name = "") {
  if (!core) return;
  const forward = editor.selectionDirection !== "backward";
  const caret = forward ? editor.selectionEnd : editor.selectionStart;
  const anchor = forward ? editor.selectionStart : editor.selectionEnd;
  const out = core.editor_style_command(what, name, anchor, caret, doc.cells, doc.lines, doc.kind === "braille");
  if (!out) return;
  const { text, caret: at } = JSON.parse(out);
  setEditorText(text);
  editor.setSelectionRange(at, at);
  doc.dirty = true;
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

// The beep (a failure that shows no message), through the browser's audio.
function beep() {
  try {
    const ctx = new AudioContext();
    const tone = ctx.createOscillator();
    tone.frequency.value = 800;
    tone.connect(ctx.destination);
    tone.start();
    tone.stop(ctx.currentTime + 0.1);
  } catch {
    // No audio: nothing to hear.
  }
}

// Layout, Style Level + and - (spec 34): inside a table the caret moves to the next or previous cell of its row;
// else the level code of the paragraph style at the caret, and every run of level codes in the selection, move by
// `step`. A failure beeps.
function styleLevel(step) {
  if (!core) return;
  const forward = editor.selectionDirection !== "backward";
  const caret = forward ? editor.selectionEnd : editor.selectionStart;
  const anchor = forward ? editor.selectionStart : editor.selectionEnd;
  const r = JSON.parse(core.editor_style_level(step, anchor, caret, doc.cells, doc.lines, doc.kind === "braille"));
  if (r.beep) beep();
  if (r.text === undefined) {
    if (r.caret !== undefined) editor.setSelectionRange(r.caret, r.caret);
    return;
  }
  if (!r.changed) return;
  setEditorText(r.text);
  editor.setSelectionRange(Math.min(r.anchor, r.caret), Math.max(r.anchor, r.caret), r.caret < r.anchor ? "backward" : "forward");
  doc.dirty = true;
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

function applyNamedStyle(name) {
  styleCommand("apply", name);
}

// Layout, Apply Last Style: the paragraph style ended last before the caret or the selection start, read from the
// text; nothing happens when there is none.
function applyLastStyle() {
  const name = core.editor_last_paragraph_style(Math.min(editor.selectionStart, editor.selectionEnd));
  if (name) applyNamedStyle(name);
}

// Document, Add Style (dialog 1025): a new style, its codes typed or taken from the style for basis ("(No Style)"
// first, then the styles the Show choice lists; item k takes the style before, in the whole sorted list, the style
// listed at k: bc_core::doctext::basis_style). A name the document has (case ignored) asks 'Replace existing
// "NAME"?': Yes puts the new style in place of the old one, No gives message 2170.
async function addStyle() {
  const file = await documentFile();
  const bypass = store.get("BypassStyleNameValidityCheck") === "1";
  // The field is checked in the dialog; on a refusal the message is shown and the field selected again.
  const refuse = async (d, field, problem) => {
    if (!problem) return true;
    await message(problem);
    d.get(field)?.focus();
    d.get(field)?.select?.();
    return false;
  };
  const { result, d } = await showDialog(1025, {
    setup(d) {
      d.setText(7, "New Style Name");
      styleShow(d, file, 10, 12, tr("(No Style)"));
      // "Style can be nested" starts checked for a name without the period.
      d.setChecked(8, true);
      // Choosing a style for basis puts its codes in the code fields.
      d.get(10)?.addEventListener("change", () => {
        const k = Math.max(d.get(10)?.selectedIndex ?? 0, 0);
        const basis = file.basis_style(k, Math.max(d.get(12)?.selectedIndex ?? 0, 0));
        const codes = basis ? file.style_codes(basis) : "";
        const [b, e] = codes ? JSON.parse(codes) : ["", ""];
        d.setText(14, b);
        d.setText(16, e);
      });
    },
    onOk: (d) => refuse(d, 7, core.style_name_problem(d.text(7), bypass)),
  });
  if (result !== "ok") return;
  // A style that cannot be nested is one whose name ends in a period.
  let name = d.text(7);
  if (!d.checked(8) && !name.endsWith(".")) name += ".";
  // A name the period makes 32 characters long runs into the beginning codes, which Edit Style Codes then shows
  // empty.
  const begin = core.style_name_overruns_codes(name) ? "" : d.text(14);
  // Then Edit Style Codes (1044).
  const codes = await showDialog(1044, {
    setup(e) {
      e.setText(6, tr`Edit codes for style: ${name}`);
      e.setText(9, begin);
      e.setText(11, d.text(16));
    },
    async onOk(e) {
      for (const f of [9, 11]) if (!(await refuse(e, f, core.style_codes_problem(e.text(f))))) return false;
      return true;
    },
  });
  if (codes.result !== "ok") return;
  if (file.has_style(name) && !(await yesNo(tr`Replace existing "${name}"?`))) {
    await message("Unable to add style to style list.");
    return;
  }
  holdStyles(file);
  file.add_style(name, "", codes.d.text(9), codes.d.text(11));
  doc.dirty = true;
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

// Document, Modify Style (dialog 1026): a style's codes; Rename (dialog 1027) renames it, and its codes in the text
// when "everywhere" is checked.
async function modifyStyle() {
  const file = await documentFile();
  if (!file.style_names.length) {
    await message("This document has no styles yet. Use Document, Add Style to create one.");
    return;
  }
  let shownCodes = ["", ""];
  const load = (d) => {
    const codes = file.style_codes(d.selected(8) ?? "");
    if (!codes) return;
    shownCodes = JSON.parse(codes);
    d.setText(12, shownCodes[0]);
    d.setText(14, shownCodes[1]);
    // The code fields come disabled in the dialog resource; with a style chosen they can be edited.
    for (let c = 11; c <= 14; c++) d.enable(c, true);
  };
  const { result, d } = await showDialog(1026, {
    setup(d) {
      styleShow(d, file, 8, 10);
      load(d);
      d.get(8)?.addEventListener("change", () => load(d));
      d.get(8)?.addEventListener("dblclick", () => d.get(8)?.closest("form")?.requestSubmit());
      d.get(6)?.addEventListener("click", async () => {
        const old = d.selected(8);
        if (!old) return;
        const r = await showDialog(1027, {
          setup(r) {
            r.setText(7, old);
            r.setChecked(8, true);
          },
          // Checked in the dialog: an empty name does nothing, a name the document has (in any
          // case) and invalid characters are refused with their messages.
          async onOk(r) {
            const name = [...r.text(7)].slice(0, 31).join("");
            if (!name) return false;
            let problem = null;
            if (file.style_names.some((n) => n.toLowerCase() === name.toLowerCase())) problem = tr`A style named ${name} already exists.`;
            else if (!/^[A-Za-z0-9._-]+$/.test(name))
              problem = tr("The style name contains invalid characters.  Style names may only contain letters (uppercase and lowercase), numbers, the period, the hyphen, and the underscore.");
            if (!problem) return true;
            await message(problem);
            r.get(7)?.focus();
            r.get(7)?.select?.();
            return false;
          },
        });
        const name = r.d.text(7).trim();
        if (r.result !== "ok" || !name) return;
        holdStyles(file);
        file.rename_style(old, name);
        if (r.d.checked(8)) {
          // The style's codes are renamed in the text.
          const [from, to] = [editor.selectionStart, editor.selectionEnd];
          // The style's codes are renamed where codes are; text that only reads like the code is left as it is.
          setEditorText(core.editor_rename_style(old, name));
          editor.setSelectionRange(Math.min(from, editorText().length), Math.min(to, editorText().length));
        }
        doc.dirty = true;
        showStatus();
        // The rename is the dialog's result: Modify Style closes with nothing else changed, as the reference's does.
        d.get(8)?.closest("dialog")?.close("cancel");
      });
    },
    // Codes that cannot be a style's are refused as Add Style refuses them.
    async onOk(d) {
      for (const f of [12, 14]) {
        const problem = core.style_codes_problem(d.text(f));
        if (!problem) continue;
        await message(problem);
        d.get(f)?.focus();
        return false;
      }
      return true;
    },
  });
  if (result !== "ok" || !d.selected(8)) return;
  // Changed codes are asked about first (1002).
  const changed = d.text(12) !== shownCodes[0] || d.text(14) !== shownCodes[1];
  if (changed && !(await yesNo(tr`Are you sure you want to change the codes associated with style "${d.selected(8)}"?`))) return;
  holdStyles(file);
  file.set_style_codes(d.selected(8), d.text(12), d.text(14));
  if (changed) doc.dirty = true;
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

// Document, Delete Style (dialog 1047): a document keeps at least one style (2172), and the style
// chosen leaves the document only after Yes to 1026.
async function deleteStyle() {
  if (!core) return;
  const file = await documentFile();
  const { result, d } = await showDialog(1047, {
    setup(d) {
      styleShow(d, file, 7, 9);
    },
  });
  if (result !== "ok" || !d.selected(7)) return;
  if (file.style_names.length < 2) {
    await message("There must always be at least one style.");
    return;
  }
  if (!(await yesNo(tr`Are you sure you want to remove style "${d.selected(7)}"?`))) return;
  holdStyles(file);
  file.remove_style(d.selected(7));
  doc.dirty = true;
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

// Document, Page Numbering (dialog 1031): braille page numbers on even and on odd pages, print page numbers on even
// and on odd pages, each none, upper left, upper right, lower left or lower right; then the first page number.
async function pageNumbering() {
  const GROUPS = [
    [7, 8, 9, 10, 11],
    [13, 14, 15, 16, 17],
    [19, 20, 21, 22, 23],
    [25, 26, 27, 28, 29],
  ];
  // The first page field is read as its first five characters.
  const WIDTH = 5;
  const file = await documentFile();
  const numbers = [...file.page_numbers];
  // A corner one group has chosen is greyed in its partner group (even braille with even print, odd braille with
  // odd print), redone on every click; None is never greyed.
  const sync = (d) => {
    const chosen = GROUPS.map((g) => d.radio(g) ?? 0);
    const off = JSON.parse(core.page_number_disabled(Uint32Array.from(chosen)));
    GROUPS.forEach((g, k) => g.forEach((id, c) => d.enable(id, !off[k][c])));
  };
  const { result, d } = await showDialog(1031, {
    third: true,
    // Focus starts on the chosen corner of even braille pages.
    focus: GROUPS[0][numbers[0]] ?? GROUPS[0][0],
    setup(d) {
      GROUPS.forEach((g, k) => d.setRadio(g, numbers[k]));
      sync(d);
      for (const id of GROUPS.flat()) d.get(id)?.addEventListener("change", () => sync(d));
      d.setText(31, String(numbers[4]));
      d.get(31)?.select?.();
    },
    onOk: (d) =>
      checkNumber(
        d,
        31,
        tr("The first page to display page numbers must not be less than %d."),
        tr("The first page to display page numbers must not be greater than %d."),
        WIDTH,
      ),
  });
  if (result !== "ok") return;
  const chosen = GROUPS.map((g, k) => d.radio(g) ?? numbers[k]);
  chosen.push(numberField(d.text(31), WIDTH));
  // An accepted OK marks the document changed whether or not a value changed (there are no write-protected
  // documents).
  file.set_page_numbers(Uint32Array.from(chosen));
  doc.dirty = true;
  showStatus();
}

// The rp codes check before the Table of Contents dialog (message 3809): Yes adds [rpsN] and [rpeN] to the three
// heading styles.
async function tocRpCheck(file) {
  const family = file.toc_rp_family();
  if (family < 0) return;
  if (!(await yesNo("This document does not have the rp codes in the header styles needed to generate a table of contents. Choose Yes to have BrailleCraft add them."))) return;
  holdStyles(file);
  file.add_rp_codes(family);
  doc.dirty = true;
  lastLine = null;
}

// Layout, Table of Contents' dialog 1055 (the desktop program's toc_dialog; spec B14.7): OK keeps the style number,
// the Custom values and the TOC:* styles in the document. Answers the style the table is made with (TocStyle as the
// core takes it), or null after Cancel.
let tocdefErrorShown = false;
async function tocDialog(file) {
  const info = JSON.parse(file.toc_dialog(await tocdefText()));
  if (info.error && !tocdefErrorShown) await message(info.error);
  tocdefErrorShown = true;
  const DETAILS = [8, 9, 12, 13, 16, 18, 20, 23, 25, 27, 30, 28, 40, 44, 38, 42];
  const NUMBERS = [[11, "lowest"], [16, "one_left"], [18, "one_runover"], [20, "one_right"], [23, "multi_left"], [25, "multi_increment"], [27, "multi_runover"], [30, "multi_right"]];
  const CHECKS = [[8, "suspend"], [9, "remove_newlines"], [12, "center_top"], [13, "number_top"], [28, "max_runover"]];
  const custom = (d) => info.numbers[Math.max(0, d.get(7)?.selectedIndex ?? info.numbers.length - 1)] < 0;
  const show = (d, k) => {
    const v = info.values[k];
    for (const [id, key] of CHECKS) d.setChecked(id, v[key]);
    for (const [id, key] of NUMBERS) d.setText(id, String(v[key]));
    d.setItems(38, info.guide, Math.max(0, info.guide_chars.indexOf(v.guide)));
    const last = /^Last(\d+)/.exec(v.numpos);
    const n = last ? Number(last[1]) : 0;
    d.setItems(40, info.places, n >= 2 && n <= 7 ? n - 1 : 0);
    d.setItems(42, info.uses, Math.min(1, v.page_numbers));
    d.setText(44, v.end_codes);
    for (const id of DETAILS) d.enable(id, info.numbers[k] < 0);
  };
  const low = tr("The highlighted value must be a number, with a value at least %d.");
  const high = tr("The highlighted value must be a number, with a value at most %d.");
  const refuse = async (d, id, text) => {
    await message(text);
    d.get(id)?.focus();
    d.get(id)?.select?.();
    return false;
  };
  const inRange = async (d, id, min, max) => {
    const n = numberField(d.text(id));
    if (n === null) return refuse(d, id, tr("The number entered is not valid."));
    if (n < min) return refuse(d, id, tr(low).replace("%d", String(min)));
    if (n > max) return refuse(d, id, tr(high).replace("%d", String(max)));
    return true;
  };
  const { result, d } = await showDialog(1055, {
    setup(d) {
      d.setItems(7, info.items, info.selected);
      show(d, info.selected);
      [32, 34, 36].forEach((id, k) => d.setText(id, info.headings[k]));
      d.get(7)?.addEventListener("change", () => show(d, d.get(7).selectedIndex));
    },
    onOk: async (d) => {
      if (custom(d)) {
        for (const [id, min, max] of [[18, 0, 8], [27, 0, 8], [16, 1, 8], [23, 1, 8], [25, 0, 8], [20, 0, 10], [30, 0, 10]]) {
          if (!(await inRange(d, id, min, max))) return false;
        }
        if (d.text(44).length > 98) return refuse(d, 44, tr("The text is too long."));
      }
      for (const id of [32, 34, 36]) if (d.text(id).length > 98) return refuse(d, id, tr("The text is too long."));
      return inRange(d, 11, 1, 99);
    },
  });
  if (result !== "ok") return null;
  const k = Math.max(0, d.get(7)?.selectedIndex ?? info.numbers.length - 1);
  const number = info.numbers[k];
  const own = { ...info.values[info.values.length - 1] };
  for (const [id, key] of CHECKS) own[key] = d.checked(id);
  for (const [id, key] of NUMBERS) own[key] = numberField(d.text(id)) ?? 0;
  own.guide = info.guide_chars[Math.max(0, d.get(38)?.selectedIndex ?? 1)];
  own.page_numbers = Math.max(0, d.get(42)?.selectedIndex ?? 0);
  const place = Math.max(0, d.get(40)?.selectedIndex ?? 0);
  own.numpos = place === 0 ? "Right" : `Last${place + 1}`;
  own.end_codes = d.text(44);
  own.name = "Custom";
  holdStyles(file);
  file.set_toc(number, JSON.stringify(own), [32, 34, 36].map((id) => d.text(id)));
  doc.dirty = true;
  lastLine = null;
  // A named style keeps its values in tocdef; only Include Levels comes from the dialog for this table.
  return number < 0 ? own : { ...info.values[k], lowest: own.lowest };
}

// Layout, Generate Table of Contents (1413; spec B14.5): the rp check, dialog 1055, then the table from the laid-out
// document at the caret, or in place of the one generated before.
async function tableOfContents() {
  if (!core || doc.kind !== "braille") return;
  const file = await documentFile();
  await tocRpCheck(file);
  const style = await tocDialog(file);
  if (!style) return;
  const text = storedText();
  const caret = editor.selectionEnd;
  if (file.toc_asks_inside_style(text, caret) && !(await yesNo("The cursor is inside a style. The table of contents will be inserted above the style."))) return;
  core.set_page_numbering(Uint32Array.from(file.page_numbers));
  const r = JSON.parse(file.table_of_contents(text, caret, JSON.stringify(style), doc.cells, doc.lines));
  if (r.missing) await message("BrailleCraft has no recorded print page numbers for this document, so the table of contents will not include them. If you imported this document from Microsoft Word, then try checking the \"Mark print page breaks\" option.");
  const loaded = core.editor_load(r.running);
  setEditorText(fromNA(loaded));
  core.editor_convert(editorText());
  editor.setSelectionRange(r.caret, r.caret);
  doc.dirty = true;
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

// Document, Create Template (2612, dialog 1028; spec B13.1): the document's settings and styles (and, as chosen, its
// printer and embosser setups and its text) kept in this browser as a template, for this user or shared (the web
// keeps both in the same store, apart by name).
async function createTemplate() {
  if (!core) return;
  const file = await documentFile();
  const names = (await templateNames()).map((t) => t.name);
  let flags = 2;
  const maps = core.word_map_names();
  const kind = (d) => {
    d.show(21, flags === 0x32);
    d.show(22, flags !== 0x32);
  };
  const { result, d } = await showDialog(1028, {
    setup(d) {
      d.setItems(10, names);
      d.setRadio([19, 20], 0);
      d.setChecked(11, true);
      d.setChecked(12, true);
      d.enable(13, editorText().length > 0);
      // The Word style maps (list 17): the document's own map chosen and "use customized" on when it names one.
      const at = maps.findIndex((m) => m.toLowerCase() === file.word_map.toLowerCase());
      d.setItems(17, maps, Math.max(at, 0));
      d.setChecked(15, at >= 0);
      for (const id of [16, 17]) d.enable(id, at >= 0);
      d.get(15)?.addEventListener("change", () => {
        for (const id of [16, 17]) d.enable(id, d.checked(15));
      });
      d.setText(8, tr("Untitled Template"));
      kind(d);
      for (const [id, bit] of [[11, 0x20], [12, 0x10], [13, 0x01]]) {
        d.get(id)?.addEventListener("change", () => {
          flags ^= bit;
          kind(d);
        });
      }
      d.get(10)?.addEventListener("change", () => d.setText(8, d.selected(10) ?? ""));
      d.get(18)?.addEventListener("click", async () => {
        await tocRpCheck(file);
        await tocDialog(file);
      });
    },
    onOk: async (d) => {
      const name = d.text(8);
      const problem = core.template_name_problem(name);
      const invalid = problem.startsWith("The filename is invalid");
      if (problem && !invalid) {
        await message(problem);
        return false;
      }
      if (names.some((n) => n.toLowerCase() === name.toLowerCase()) && !(await yesNo("A template of that name already exists. Would you like to overwrite it?"))) return false;
      if (invalid) {
        await message(problem);
        return false;
      }
      return true;
    },
  });
  if (result !== "ok") return;
  const name = d.text(8);
  const shared = d.radio([19, 20]) === 1;
  // The map is put in the template only; the document's own word:mws is left as it was (B13.1 item 2).
  const map = d.checked(15) ? d.selected(17) ?? "" : "";
  file.hyphenation = doc.hyphen - 2901;
  const bytes = file.template_bytes(storedText(), name, flags, await tocdefText(), map);
  const kept = flags === 0x32 ? new TextDecoder("latin1").decode(bytes) : `b64:${bytesToBase64(bytes)}`;
  const list = store.json("UserTemplates", []).filter((t) => !(t.name === name && !!t.shared === shared));
  list.push({ name, shared });
  store.set(userTemplateKey(name, shared), kept);
  store.set("UserTemplates", JSON.stringify(list));
  if (store.get(userTemplateKey(name, shared)) !== kept) {
    await message("Error writing new template file.");
    await message("Unable to create template.");
    return;
  }
  if (d.checked(14)) store.set("DefaultTemplate", name);
  userTemplatesChanged();
}

// Document, Delete Template (2613, dialog 1048; spec B13.3): one of the templates made in this browser removed after
// its question.
async function deleteTemplate() {
  if (!core) return;
  const list = store.json("UserTemplates", []);
  const names = list.map((t) => t.name);
  if (!names.length) await message("There are no templates to delete.");
  const { result, d } = await showDialog(1048, {
    setup(d) {
      d.setItems(7, names, names.length ? 0 : null);
      d.get(7)?.addEventListener("dblclick", () => d.get(7)?.closest("form")?.requestSubmit?.());
    },
  });
  const k = d.get(7)?.selectedIndex ?? -1;
  if (result !== "ok" || k < 0) return;
  const t = list[k];
  if (core.template_is_default(t.name)) {
    await message("The default templates cannot be removed.");
    return;
  }
  const question = t.shared
    ? tr`The template "${t.name}" is Shared with Others. Are you sure that you want to remove it?`
    : tr`Are you sure that you want to remove the template: "${t.name}"?`;
  if (!(await yesNo(question))) return;
  store.set(userTemplateKey(t.name, t.shared), null);
  store.set("UserTemplates", JSON.stringify(list.filter((_, i) => i !== k)));
  userTemplatesChanged();
}

// Table, Create Table and Table Properties (dialog 1062): the table settings, kept as the dialog's memory; Create
// Table puts the table codes around the selection.
// Table, Create and Table Properties, one command (bc_core table_cmd, spec 33; the desktop
// program's table_command): with the caret in a table it edits that table's start code, else it puts a new table at
// the caret; a selection holding a table start or end code is refused.
async function tableProperties() {
  if (!core) return;
  const forward = editor.selectionDirection !== "backward";
  const caret = forward ? editor.selectionEnd : editor.selectionStart;
  const anchor = forward ? editor.selectionStart : editor.selectionEnd;
  const info = JSON.parse(core.editor_table_info(anchor, caret));
  if (info.refused) {
    await message("You have a selection that spans across a table boundary.  Please place the cursor in a table to set table properties or outside of all tables to create a new table.");
    return;
  }
  const t = info.table;
  let swapChanged = -1;
  const { result, d } = await showDialog(1062, {
    setup(d) {
      d.setItems(7, info.types, info.type_index);
      d.setItems(9, info.swaps, info.swap_index);
      d.setText(11, String(t.rows));
      d.setText(13, String(t.header_rows));
      d.setText(15, String(t.cols));
      d.setText(17, String(t.header_cols));
      d.enable(11, info.create);
      d.enable(15, info.create);
      // Header rows and columns only for a table (not Unrelated Columns, not Matrix).
      const headers = () => {
        const on = (d.get(7)?.selectedIndex ?? 0) > 1;
        d.enable(13, on);
        d.enable(17, on);
      };
      headers();
      d.get(7)?.addEventListener("change", headers);
      // The swap letter changes only when the list is changed; untouched, the table keeps its own.
      d.get(9)?.addEventListener("change", () => (swapChanged = d.get(9).selectedIndex));
    },
  });
  if (result !== "ok") return;
  const typeIndex = d.get(7)?.selectedIndex ?? info.type_index;
  const out = core.editor_table_apply(JSON.stringify(t), Math.max(typeIndex, 0), swapChanged, d.text(11), d.text(13), d.text(15), d.text(17), anchor, caret);
  if (!out) return;
  const r = JSON.parse(out);
  setEditorText(r.text);
  editor.focus();
  if (info.create) editor.setSelectionRange(r.caret, r.caret);
  else editor.setSelectionRange(Math.min(r.anchor, r.caret), Math.max(r.anchor, r.caret), r.anchor <= r.caret ? "forward" : "backward");
  doc.dirty = true;
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

// "Document "name" not saved!  Save changes?": Yes saves (Save), No goes on, Cancel stops. Answers whether to go on.
async function confirmDiscard() {
  if (!doc.dirty) return true;
  const answer = await yesNoCancel(tr`Document "${doc.name}" not saved!  Save changes?`);
  if (answer === null) return false;
  if (answer) {
    await save(false);
    return !doc.dirty;
  }
  return true;
}

// ------------------------------------------------------------------ several documents (plan line B38)

// The active document put aside in its slot: its fields, text, selection and scroll place, and its codes in the
// core; while it is changed, the bytes of its document file, which autosave writes while it is not active.
async function parkActive() {
  if (active < 0) return;
  keepHeld();
  const slot = docs[active];
  slot.bytes = core && doc.dirty ? await documentBytes(1).catch(() => null) : null;
  slot.state = { ...doc };
  slot.text = editorText();
  slot.sel = [editor.selectionStart, editor.selectionEnd];
  slot.scroll = editor.scrollTop;
  core?.editor_park(slot.id);
}

// Document `i`, put aside before, made the active one: its fields, text, place and codes back, its view shown.
function showSlot(i) {
  active = i;
  const slot = docs[i];
  for (const k of Object.keys(doc)) delete doc[k];
  Object.assign(doc, slot.state);
  slot.state = null;
  slot.bytes = null;
  core?.editor_resume(slot.id);
  setEditorText(slot.text);
  editor.setSelectionRange(...slot.sel);
  lastLine = null;
  showNoDocument(false);
  showTitle();
  applyView();
  // The view's font first: the place is counted in its rows.
  editor.scrollTop = slot.scroll;
  announce(docTitle());
}

// A new document's place, as the desktop program opens each document in a tab of its own: the active one put aside
// and a new slot made active, with the fields a new document starts with, which the caller fills.
async function addDocument() {
  await parkActive();
  docs.push(newSlot());
  active = docs.length - 1;
  for (const k of Object.keys(doc)) delete doc[k];
  Object.assign(doc, { kind: "print", name: "", file: null, view: newView(false), ebraille: null, saved: false, documentFile: false, printer: null, hyphen: null, template: null, highlight: null, dirty: false });
  embosserDefaults();
  setEditorText("");
  core?.editor_load_plain("");
  lastLine = null;
  showNoDocument(false);
}

// Document `i` brought to the front (its tab, its item in the View menu, Ctrl+Tab): the editing area takes the
// keyboard, or the tab when `toTab`.
async function bringToFront(i, toTab = false) {
  if (i >= 0 && i < docs.length && i !== active) {
    await parkActive();
    showSlot(i);
  }
  (toTab ? $("doc-tabs").querySelector('[aria-selected="true"]') : editor)?.focus();
}

// Ctrl+Tab and Ctrl+Shift+Tab: the next or the previous document, wrapping.
function switchDocument(forward) {
  const n = docs.length;
  if (n > 1) bringToFront((active + (forward ? 1 : n - 1)) % n);
}

// File, Close (and Ctrl+W, a tab's close button, Delete on a tab): after the save question the document is let go
// of: a document file goes to the front of the recent documents and its autosaved copy goes. The document after it
// in the tabs becomes active (the one before when it was the last), as the desktop program's tab bar chooses; with
// none left the page shows that no document is open.
async function closeDocument() {
  if (active < 0 || !(await confirmDiscard())) return;
  const at = active;
  const slot = docs[at];
  if (doc.documentFile && doc.name) recentAdd(doc.name);
  await autosaveRemove(slot);
  core?.editor_drop(slot.id);
  docs.splice(at, 1);
  active = -1;
  if (docs.length) {
    showSlot(Math.min(at, docs.length - 1));
  } else {
    core?.editor_load_plain("");
    showNoDocument(true);
  }
}

// A tab's close: its document brought to the front first, so the save question is about the document shown.
async function closeAt(i, toTab) {
  await bringToFront(i, toTab);
  await closeDocument();
  if (docs.length) (toTab ? $("doc-tabs").querySelector('[aria-selected="true"]') : editor)?.focus();
  else $("no-document").focus();
}

// File, Exit: each changed document in turn, brought to the front, with its save question (Cancel stops Exit);
// then every document is let go of and the page is closed where the browser allows it; else the browser's tab
// closes BrailleCraft.
async function exitProgram() {
  for (let i = 0; i < docs.length; i++) {
    if (!(i === active ? doc.dirty : docs[i].state.dirty)) continue;
    await bringToFront(i);
    if (!(await confirmDiscard())) return;
  }
  addOpenToRecent();
  for (const [i, slot] of docs.entries()) (i === active ? doc : slot.state).dirty = false;
  await autosaveRemoveAll();
  window.close();
  await message("To leave BrailleCraft, close its browser tab or window.");
}

// The tab bar (an ARIA tablist, the editing area its tab panel): a tab per document, named by the document and the
// active one selected; its close sign closes it with the mouse (Delete or Ctrl+W from the keyboard). The arrow keys,
// Home and End move to a document and bring it to the front; Delete closes it. A tab is moved by dragging it, by
// Ctrl+Shift+Page Up and Page Down as on the desktop, and by Ctrl+Shift with the arrows on the tab, for a browser that
// keeps the first two keys for its own tabs. The View menu's list follows.
let draggedTab = -1;

// The document at place `from` moved to place `to`; the document in front stays in front.
function moveTab(from, to) {
  if (from === to || to < 0 || to >= docs.length) return;
  const front = docs[active];
  docs.splice(to, 0, ...docs.splice(from, 1));
  active = docs.indexOf(front);
  showTabs();
  announce(tr`${docTitle(to === active ? doc : docs[to].state)}, tab ${to + 1} of ${docs.length}`);
}

function showTabs() {
  const bar = $("doc-tabs");
  const hadFocus = bar.contains(document.activeElement);
  bar.replaceChildren(
    ...docs.map((slot, i) => {
      const d = i === active ? doc : slot.state;
      const tab = document.createElement("button");
      tab.type = "button";
      tab.id = `doc-tab-${slot.id}`;
      tab.setAttribute("role", "tab");
      tab.setAttribute("aria-selected", String(i === active));
      tab.setAttribute("aria-controls", "doc-panel");
      tab.setAttribute("aria-keyshortcuts", "Delete Control+Shift+ArrowLeft Control+Shift+ArrowRight");
      tab.tabIndex = i === active ? 0 : -1;
      const name = document.createElement("span");
      name.textContent = docTitle(d);
      tab.title = docTitle(d);
      // The close sign is for the mouse (a tab holds no other control); Delete on the tab is its key.
      const close = document.createElement("span");
      close.className = "tab-close";
      close.textContent = "\u00d7";
      close.title = tr`Close ${docTitle(d)}`;
      close.setAttribute("aria-hidden", "true");
      close.addEventListener("click", (e) => {
        e.stopPropagation();
        closeAt(i, false);
      });
      tab.append(name, close);
      tab.addEventListener("click", () => bringToFront(i));
      // A middle click closes a tab, as on the desktop.
      tab.addEventListener("auxclick", (e) => e.button === 1 && closeAt(i, false));
      // Dragged along the row, it goes to the place of the tab it is let go on.
      tab.draggable = true;
      tab.addEventListener("dragstart", (e) => {
        draggedTab = i;
        e.dataTransfer.effectAllowed = "move";
        e.dataTransfer.setData("text/x-braillecraft-tab", String(i));
      });
      tab.addEventListener("dragend", () => (draggedTab = -1));
      tab.addEventListener("dragover", (e) => {
        if (draggedTab >= 0) e.preventDefault();
      });
      tab.addEventListener("drop", (e) => {
        if (draggedTab < 0) return;
        e.preventDefault();
        e.stopPropagation();
        moveTab(draggedTab, i);
        draggedTab = -1;
      });
      return tab;
    }),
  );
  bar.hidden = docs.length === 0;
  if (active >= 0) $("doc-panel").setAttribute("aria-labelledby", `doc-tab-${docs[active].id}`);
  if (hadFocus) bar.querySelector('[aria-selected="true"]')?.focus();
  // View, the open documents after a separator (items 1312 on), numbered from 1 for the first nine, the active one
  // checked; choosing one brings it to the front.
  const view = menubar.querySelector('[data-id="1310"]')?.closest("[role=menu]");
  if (!view) return;
  const items = docs.map((slot, i) => {
    const title = docTitle(i === active ? doc : slot.state).replaceAll("&", "&&");
    return { id: WINDOW_FIRST + i, label: i < 9 ? `&${i + 1} ${title}` : title, kind: "check" };
  });
  setDynamicItems(view, items.length ? [{ separator: true }, ...items] : [], null, "&View");
  menubar.querySelector(`[data-id="${WINDOW_FIRST + active}"]`)?.setAttribute("aria-checked", "true");
}
// The View menu's document items, as the desktop program numbers them (1312 to 1399).
const WINDOW_FIRST = 1312;
const WINDOW_MAX = 88;

$("doc-tabs").addEventListener("keydown", (e) => {
  const n = docs.length;
  if (e.ctrlKey && e.shiftKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
    e.preventDefault();
    moveTab(active, active + (e.key === "ArrowLeft" ? -1 : 1));
    return;
  }
  const to = { ArrowRight: active + 1, ArrowLeft: active - 1 + n, Home: 0, End: n - 1 }[e.key];
  if (to !== undefined) {
    e.preventDefault();
    bringToFront(to % n, true);
  } else if (e.key === "Delete") {
    e.preventDefault();
    closeAt(active, true);
  }
});

// With no document open (the last one closed): the editing area, tabs and reading toolbar give way to a line saying
// so, the title is the program's, and the commands that need a document are greyed (refreshMenus).
function showNoDocument(on) {
  $("doc-panel").hidden = on;
  $("no-document").hidden = !on;
  $("reading").hidden = on;
  if (!on) return;
  $("doc-title").textContent = document.title = "BrailleCraft";
  statusLine.textContent = "";
  showTabs();
  refreshMenus();
}

// ------------------------------------------------------------------ the Cursor Locator and the margin bell (spec 24 2d.2)

// Where place `at` of the field's text is drawn, its rows being the text's lines: from the left and top of the field
// inside its border, before any scrolling.
function placeInField(at) {
  const cs = getComputedStyle(editorField);
  const ctx = (placeInField.canvas ??= document.createElement("canvas")).getContext("2d");
  const h = rowHeight();
  let x = Number.parseFloat(cs.paddingLeft);
  if (ctx) {
    ctx.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    ctx.letterSpacing = cs.letterSpacing === "normal" ? "0px" : cs.letterSpacing;
    x += ctx.measureText(area.field.slice(area.field.lastIndexOf("\n", at - 1) + 1, at)).width;
  }
  return { x, y: Number.parseFloat(cs.paddingTop) + rowOf(at) * h, h };
}
// The same of a place in the document.
const placeOfCharacter = (at) => placeInField(core.area_place(at));

// Where the caret is drawn in the editing area (CSS pixels from the window's corner) and the height of a line.
function caretRect() {
  const r = editor.getBoundingClientRect();
  const m = placeOfCharacter(editor.selectionStart);
  const h = Math.max(1, Number.parseFloat(getComputedStyle(editorField).lineHeight) || m.h);
  return { x: r.left + editor.clientLeft + m.x - editor.scrollLeft, y: r.top + editor.clientTop + m.y + (m.h - h) / 2 - editor.scrollTop, h };
}

// Over the field: a line between one page and the next, the pictures of the document, and beside a braille document,
// when Global, View Preferences shows them, the number of each page line that holds some of the document, at both
// sides; and the selected text while the keyboard is in a dialog or a menu, where a browser stops showing it. They are
// a picture only (hidden from screen readers; the status line tells the page and line).
let overAsked = false;
// The canvases of the pictures drawn last, by what they show.
let picturesDrawn = new Map();
// The pictures on the field's rows `first` to `last`, each drawn on the lines it takes, as the desktop's formatted view
// draws them. `h` is a row's height and `top` where the field is scrolled to.
function areaPictures(first, last, h, top) {
  const cs = getComputedStyle(editorField);
  const scale = devicePixelRatio || 1;
  const ctx = (areaPictures.canvas ??= document.createElement("canvas")).getContext("2d");
  if (!ctx) return [];
  ctx.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
  const avail = Math.round(doc.cells * ctx.measureText("a").width * scale);
  const row = Math.max(1, Math.round(h * scale));
  const drawn = new Map();
  const out = JSON.parse(core.area_pictures(first, last, row, avail)).map(([line, d]) => {
    const key = [cs.color, cs.fontFamily, avail, JSON.stringify(d)].join();
    let view = picturesDrawn.get(key);
    if (!view || drawn.has(key)) {
      view = document.createElement("canvas");
      view.width = Math.max(avail, d.width ?? 0, 1);
      view.height = Math.max(d.lines * row, 1);
      view.style.width = `${view.width / scale}px`;
      view.style.height = `${d.lines * h}px`;
      drawPicture(view.getContext("2d"), d, 0, 0, row, `${Number.parseFloat(cs.fontSize) * scale}px ${cs.fontFamily}`, cs.color);
    }
    drawn.set(key, view);
    view.style.top = `${line * h - top}px`;
    view.style.left = `${Number.parseFloat(cs.paddingLeft) - editorField.scrollLeft}px`;
    return view;
  });
  picturesDrawn = drawn;
  return out;
}
// The selected text on the field's rows `first` to `last`, a box on each row.
function heldSelection(first, last, h, top) {
  const [from, to] = area.at;
  const f = editorField;
  const out = [];
  let at = from;
  for (let row = rowOf(from); at < to && row <= last; row++) {
    const lineEnd = f.value.indexOf("\n", at);
    const end = Math.min(to, lineEnd < 0 ? f.value.length : lineEnd);
    if (row >= first) {
      const box = document.createElement("div");
      box.className = "held";
      const x = placeInField(at).x;
      box.style.left = `${x - f.scrollLeft}px`;
      box.style.width = `${Math.max(placeInField(end).x - x, 4)}px`;
      box.style.top = `${row * h - top}px`;
      box.style.height = `${h}px`;
      out.push(box);
    }
    at = end + 1;
  }
  return out;
}
function drawOverField() {
  if (overAsked) return;
  overAsked = true;
  requestAnimationFrame(() => {
    overAsked = false;
    const layer = $("over-field");
    const shown = area.on && active >= 0 && !doc.view.codes;
    const numbers = shown && doc.kind === "braille" && settings.lineNumbers;
    $("editor-box").classList.toggle("numbered", numbers);
    const held = area.on && active >= 0 && document.activeElement !== editorField && area.at[0] !== area.at[1];
    layer.hidden = !shown && !held;
    if (layer.hidden) return;
    showArea();
    const f = editorField;
    const h = rowHeight();
    const top = f.scrollTop - Number.parseFloat(getComputedStyle(f).paddingTop);
    const first = Math.max(0, Math.floor(top / h));
    const last = Math.ceil((top + f.clientHeight) / h);
    Object.assign(layer.style, { left: `${f.offsetLeft + f.clientLeft}px`, top: `${f.offsetTop + f.clientTop}px`, width: `${f.clientWidth}px`, height: `${f.clientHeight}px` });
    const drawn = held ? heldSelection(first, last, h, top) : [];
    for (const row of shown ? core.area_page_lines() : []) {
      if (row < first || row > last) continue;
      const line = document.createElement("div");
      line.style.top = `${row * h - top}px`;
      drawn.push(line);
    }
    if (shown) drawn.push(...areaPictures(first, last, h, top));
    const lines = numbers ? core.area_line_numbers(first, last) : [];
    lines.forEach((number, k) => {
      if (!number) return;
      for (const side of ["left", "right"]) {
        const n = document.createElement("span");
        n.textContent = String(number).padStart(2, "0");
        n.style[side] = "0.25rem";
        n.style.top = `${(first + k) * h - top}px`;
        n.style.lineHeight = `${h}px`;
        drawn.push(n);
      }
    });
    layer.replaceChildren(...drawn);
  });
}
for (const event of ["scroll", "focus", "blur"]) editor.addEventListener(event, drawOverField);
new ResizeObserver(drawOverField).observe(editorField);

// The Cursor Locator: around a square one line high at the caret, rectangles from four line heights out closing in
// by half a line height a step, each shown and taken away again, a pause of the caret blink time / 28 between (the
// blink time the desktop program takes when the system gives none, 1200 ms), the border a fifth of a line height.
// It is a picture only (hidden from screen readers). With reduced motion asked for, one rectangle shows briefly.
function showCursorLocator() {
  if (active < 0 || $("doc-panel").hidden) return;
  const { x, y, h } = caretRect();
  const pen = Math.max(h / 5, 1);
  const half = Math.max(h / 2, 1);
  let out = half * 6 + h;
  // One at a time: the caret's place now, not where it stood when an earlier one began.
  for (const earlier of document.querySelectorAll(".cursor-locator")) earlier.remove();
  const box = document.createElement("div");
  box.className = "cursor-locator";
  box.setAttribute("aria-hidden", "true");
  box.style.borderWidth = `${pen}px`;
  const place = (o) => Object.assign(box.style, { left: `${x - o}px`, top: `${y - o}px`, width: `${h + 2 * o}px`, height: `${h + 2 * o}px` });
  document.body.append(box);
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
    place(half);
    setTimeout(() => box.remove(), 600);
    return;
  }
  let shown = false;
  const step = () => {
    if (!box.isConnected) return clearInterval(timer);
    if (shown) {
      box.hidden = true;
      shown = false;
      out -= half;
      if (out < h) {
        clearInterval(timer);
        box.remove();
      }
      return;
    }
    place(out);
    box.hidden = false;
    shown = true;
  };
  const timer = setInterval(step, Math.round(1200 / 28));
  step();
}

// Over a document just opened or translated, when Global, View Preferences asks for it, once the page has drawn it.
function locatorAfterOpen() {
  keepCaretSeen();
  if (settings.locatorOnOpen) requestAnimationFrame(() => requestAnimationFrame(showCursorLocator));
}

// Shift let go with no other key between shows it, when asked for.
let shiftAlone = false;
editor.addEventListener("keydown", (e) => {
  shiftAlone = e.key === "Shift" && !e.repeat ? true : e.key === "Shift" ? shiftAlone : false;
});
editor.addEventListener("keyup", (e) => {
  if (e.key === "Shift" && shiftAlone && settings.locatorOnShift) showCursorLocator();
  if (e.key === "Shift") shiftAlone = false;
});

// The margin bell: after a character typed, a short tone (100 ms at 4000 Hz, as the desktop program builds it) when
// the caret has come to the bell position, that many cells before the end of the line; only in a braille document, not in the coded view, and
// not with a bell position of 0 or less.
let bellAudio = null;
function marginBell() {
  if (settings.bellPosition <= 0 || doc.view.codes || doc.kind !== "braille" || !core) return;
  // The column is counted from 1.
  const [, , column] = core.locate(editorText(), doc.cells, doc.lines, true, editor.selectionStart);
  if (column - 1 !== doc.cells - settings.bellPosition) return;
  try {
    bellAudio ??= new AudioContext();
    const tone = bellAudio.createOscillator();
    tone.frequency.value = 4000;
    tone.connect(bellAudio.destination);
    tone.start();
    tone.stop(bellAudio.currentTime + 0.1);
  } catch {
    // No sound where the browser gives none.
  }
}
editor.addEventListener("input", (e) => {
  if (e.inputType === "insertText") marginBell();
});

// The commands that work with no document open: File, New, Open, Exit and the recent documents, and the Global
// and Help menus.
const NEEDS_NO_DOCUMENT = (id) => [1101, 1102, 1114, OPEN_PAGES_FOLDER].includes(id) || (id >= 1116 && id <= 1120) || (id >= 3101 && id < 3300);

// Layout, Join Lines, Join Styles and New Paragraph, as the desktop program (spec 31).
const joinLines = () => styleCommand("join-lines");
const joinStyles = () => styleCommand("join-styles");
const newParagraph = () => styleCommand("new-paragraph");

// Layout, Page Number (dialog 1042): the page numbering style and number codes.
async function setPageNumber() {
  const { result, d } = await showDialog(1042, {
    setup(d) {
      d.setText(7, "1");
      d.setRadio([9, 10], 0);
    },
    onOk: (d) => checkNumber(d, 7, tr("The page number may not be set lower than %d."), tr("The page number may not be set to be greater than %d.")),
  });
  if (result === "ok") insertCodes(`[${d.radio([9, 10]) === 1 ? "pntr" : "pnta"}][pv${d.number(7)}]`);
}

// Layout, Header and Footer (dialogs 1029, 1030): All Pages, Odd Pages, Even Pages write the
// placement code 3, 1, 2 ([svrhp3]) before the start code, the text and the end code; No Header writes the code
// that discontinues it and greys out the text. The text is checked in the dialog: 1 to 80 characters.
const HEADER = { rid: 1029, start: "[tls]", end: "[tle]", none: "[tld]", placement: "svrhp", empty: mark("The header text is empty"), tooLong: mark("The header text is too long.  It must not be greater than %d characters.") };
const FOOTER = { rid: 1030, start: "[rfs]", end: "[rfe]", none: "[rfd]", placement: "svrfp", empty: mark("The footer text is empty."), tooLong: mark("The footer text is too long.  It must not be greater than %d characters.") };

async function headerFooter(hf) {
  const RADIOS = [9, 10, 11, 12];
  const PLACEMENT = [3, 1, 2, 0];
  const LONGEST = 80;
  const { result, d } = await showDialog(hf.rid, {
    setup(d) {
      d.setRadio(RADIOS, 0);
      // Six-key entry works in the header or footer field.
      sixKeyField(d.get(7));
      RADIOS.forEach((id, k) =>
        d.get(id)?.addEventListener("change", () => {
          d.enable(6, k !== 3);
          d.enable(7, k !== 3);
        }),
      );
    },
    async onOk(d) {
      if (d.radio(RADIOS) === 3) return true;
      const n = [...d.text(7)].length;
      const text = n === 0 ? hf.empty : n > LONGEST ? tr(hf.tooLong).replace("%d", String(LONGEST)) : null;
      if (text === null) return true;
      await message(text);
      d.get(7)?.focus();
      d.get(7)?.select?.();
      return false;
    },
  });
  if (result !== "ok") return;
  // The codes are codes; the header or footer text typed is text.
  const place = PLACEMENT[d.radio(RADIOS) ?? 0];
  if (place === 0) {
    insertCodes(hf.none);
  } else {
    insertCodes(`[${hf.placement}${place}]${hf.start}`);
    insertText(d.text(7));
    insertCodes(hf.end);
  }
}

// Layout, Code List (dialog 1041): the category boxes (All, then Page, Line, Tab, European, Greek
// Letters, CBC, Math, Miscellaneous) choose the codes listed and are kept for the session from OK or a double-click,
// before the parameters are checked; a double-click is OK; parameters with a space are refused in the dialog.
const CODE_BOXES = [9, 10, 11, 12, 13, 14, 15, 16];
let codeListKept = { all: true, mask: 7 };
async function codeList() {
  const list = JSON.parse(core.code_list());
  let shown = [];
  let insert = null;
  const boxes = (d) => ({ all: d.checked(8), mask: CODE_BOXES.reduce((m, b, k) => (d.checked(b) ? m | (1 << k) : m), 0) });
  // A box click refills the list; the code shown in 20 stays until another code is chosen.
  const fill = (d) => {
    const { all, mask } = boxes(d);
    shown = [...core.code_list_shown(all, mask)];
    d.setItems(18, shown.map((i) => list[i][2]), null);
  };
  // OK and a double-click: the boxes are kept first, then the parameters checked (bc_core::menu_codes). With a
  // code chosen, a space in them is refused with the dialog left open; with none chosen the dialog closes first and
  // the parameters alone go in as text.
  const accept = async (d) => {
    codeListKept = boxes(d);
    const chosen = shown[d.get(18)?.selectedIndex ?? -1];
    const outcome = JSON.parse(core.code_list_ok(chosen, d.text(22), settings.shortcuts.flush_right_leader));
    if (outcome.close) insert = outcome.insert;
    if (outcome.message) await message(outcome.message);
    if (!outcome.close) {
      d.get(22)?.focus();
      d.get(22)?.select?.();
    }
    return outcome.close;
  };
  const { result } = await showDialog(1041, {
    third: true,
    // Focus starts in the list.
    focus: 18,
    setup(d) {
      d.setChecked(8, codeListKept.all);
      CODE_BOXES.forEach((b, k) => d.setChecked(b, (codeListKept.mask & (1 << k)) !== 0));
      fill(d);
      d.setText(20, "");
      d.setText(22, "");
      for (const b of [8, ...CODE_BOXES]) d.get(b)?.addEventListener("change", () => fill(d));
      const listBox = d.get(18);
      listBox?.addEventListener("change", () => {
        const chosen = shown[listBox.selectedIndex];
        d.setText(20, chosen === undefined ? "" : core.code_list_chosen(chosen, settings.shortcuts.flush_right_leader));
      });
      listBox?.addEventListener("dblclick", () => listBox.form?.requestSubmit());
      // Help keeps the dialog open.
      d.get(6)?.addEventListener("click", () => helpForDialog(1041));
    },
    onOk: accept,
  });
  if (result !== "ok" || !insert) return;
  const [text, isCode] = insert;
  if (isCode) insertCodes(text);
  else insertText(text);
}

// Document, Hyphen Table: the document's table; a change lays the document out again and, as in the standard
// program, does not mark the document as changed (spec 36 section 12).
function setHyphen(id) {
  doc.hyphen = id;
  refreshMenus();
  syncHyphenation();
}

// Gives the core the active document's hyphenation table (Document, Hyphen Table; French in a print document
// takes Dashes and Hyphens), each table file read once from tables/hyphenation beside the page.
const hyphenTables = new Map();
// The table text the core holds now: it is given again only when the choice changes (the status line refresh calls
// here on every change, and this is what refreshes it after a table is fetched).
let hyphenGiven = null;
async function syncHyphenation() {
  if (!core) return;
  const d = doc;
  const file = core.hyphenation_file((d.hyphen ?? 2902) - 2901, d.kind !== "braille");
  if (!hyphenTables.has(file)) {
    try {
      hyphenTables.set(file, await (await fresh(`tables/hyphenation/${file}.hct`)).text());
    } catch {
      hyphenTables.set(file, "");
    }
  }
  if (d !== doc) return;
  const text = hyphenTables.get(file);
  if (text === hyphenGiven) return;
  hyphenGiven = text;
  core.set_hyphenation(text);
  showStatus();
}

// ------------------------------------------------------------------ Document, Translation and Learning Tables

// The region Document, Translation Tables lists (a region bit, or all); Western Hemisphere at first, kept in the
// browser as the desktop program keeps it.
const region = () => Number(store.get("translation.region") ?? 1) >>> 0;
const LANGUAGE_BASE = 9000;
// Every course of the language gets an item, one id each from 9500 (the ids up to 9999 are free for them).
const COURSE_BASE = 9500;
const COURSE_MAX = 500;

// The menu items the program puts in a submenu at run time: removed, then `entries` put in before `before` (at
// the end when null).
function setDynamicItems(menu, entries, before, menuLabel) {
  menu.querySelectorAll(":scope > li[data-dynamic]").forEach((li) => li.remove());
  for (const entry of entries) {
    const li = itemNode(entry, menuLabel, 2);
    li.dataset.dynamic = "1";
    menu.insertBefore(li, before);
  }
}

// Document, Translation Tables: the region marked, and after the regions the languages listed for it (and the
// document's own), the document's checked. Document, Learning Tables: its language's courses between Uncontracted
// and Fully Contracted, the one in use (or a grade) checked; the submenu is available only when the language has
// learning steps.
async function refreshTableMenus() {
  const list = await languages();
  const regionItem = menubar.querySelector('[data-id="2701"]');
  const learningItem = menubar.querySelector('[data-id="2801"]');
  if (!list || !regionItem || !learningItem) return;
  const r = region();
  // The sixth region item's bit is all regions.
  for (let i = 0; i < 6; i++) {
    menubar.querySelector(`[data-id="${2701 + i}"]`)?.setAttribute("aria-checked", String(core.LanguageList.region_bit(i) === r));
  }
  const file = await documentFile();
  const m = JSON.parse(list.menus(r, file.tables, file.initial_codes));
  const tablesMenu = regionItem.closest("[role=menu]");
  setDynamicItems(
    tablesMenu,
    m.languages.length ? [{ separator: true }, ...m.languages.map(([entry, name]) => ({ id: LANGUAGE_BASE + entry, label: name.replaceAll("&", "&&"), kind: "check" }))] : [],
    null,
    "Translation Tables",
  );
  if (m.active !== null) menubar.querySelector(`[data-id="${LANGUAGE_BASE + m.active}"]`)?.setAttribute("aria-checked", "true");
  const learningMenu = learningItem.closest("[role=menu]");
  const courses = m.courses.slice(0, COURSE_MAX).map((name, i) => ({ id: COURSE_BASE + i, label: `${name.replaceAll("&", "&&")}...`, kind: "check" }));
  // Between Uncontracted and Fully Contracted: put in before Fully Contracted, which the program never removes.
  const fullyContracted = menubar.querySelector('[data-id="2802"]').parentElement;
  setDynamicItems(learningMenu, courses.length ? [{ separator: true }, ...courses, { separator: true }] : [], fullyContracted, "Learning Tables");
  const checked = typeof m.checked === "number" && m.checked < COURSE_MAX ? COURSE_BASE + m.checked : m.checked;
  for (const item of learningMenu.querySelectorAll("[data-id]")) item.setAttribute("aria-checked", String(Number(item.dataset.id) === checked));
  // The Learning Tables item itself is available only when the language has learning steps.
  const parent = learningMenu.parentElement.querySelector(":scope > [role^=menuitem]");
  if (m.hasSteps) parent.removeAttribute("aria-disabled");
  else parent.setAttribute("aria-disabled", "true");
}

// Gives the document `tables` (when given) and initial codes changed by `initial`; the translated line follows.
async function setDocumentTables(tables, initial) {
  const file = await documentFile();
  if (tables) file.set_tables(tables);
  file.set_initial_codes(initial(file.initial_codes));
  doc.dirty = true;
  lastLine = null;
  await refreshTableMenus();
  showTranslatedLine();
}

// Document, Translation Tables, a region: the languages listed are that region's (and the document's own).
async function setRegion(item) {
  store.set("translation.region", String(core.LanguageList.region_bit(item)));
  await refreshTableMenus();
}

// Document, Translation Tables, a language: the document takes that entry's four tables, and every grade code
// leaves its initial codes.
async function chooseLanguage(entry) {
  const list = await languages();
  if (!list) return;
  await setDocumentTables(list.tables(entry), (i) => core.regrade(i, ""));
}

// When the document names a translation table this copy does not have: says which, and asks whether to choose
// another. Yes lists the languages (dialog 1052's list) and the document takes the one chosen, as from Document,
// Translation Tables. Null when no table is missing, else whether the document now has one.
async function chooseMissingTable() {
  const file = await documentFile();
  const which = doc.kind === "braille" ? 2 : 0;
  const code = file.tables[which];
  if (await tableFor(code)) return null;
  const list = await languages();
  if (!list) return null;
  if (!(await yesNo(tr`This document names the translation table ${code}, which BrailleCraft does not have. Do you want to choose another translation table for it?`))) return false;
  const entries = [];
  for (const [i, name] of list.entry_names().entries()) if (await tableFor(list.tables(i)[which])) entries.push([i, name]);
  const { result, d } = await showDialog(1052, {
    title: "Translation Tables",
    third: true,
    focus: 7,
    setup(d) {
      d.setText(6, tr("Choose a translation table:"));
      d.setItems(7, entries.map(([, name]) => name), 0);
    },
  });
  const chosen = entries[Math.max(d.get(7)?.selectedIndex ?? 0, 0)];
  if (result !== "ok" || !chosen) return false;
  await chooseLanguage(chosen[0]);
  return true;
}

// Document, Learning Tables, Uncontracted or Fully Contracted: the document's language gives its four tables back
// (a learning step in use ends), and the grade code in the initial codes changes to `code`.
async function setGrade(code) {
  const list = await languages();
  if (!list) return;
  const file = await documentFile();
  const m = JSON.parse(list.menus(region(), file.tables, file.initial_codes));
  await setDocumentTables(m.active !== null ? list.tables(m.active) : null, (i) => core.regrade(i, code));
}

// Document, Learning Tables, a learning course: dialog 1052 lists its steps ("Choose a contraction level:"), the step
// in use chosen; OK gives the chosen step's table in place of the print-to-braille rules table, the language's
// other three tables staying, and takes every grade code out of the initial codes. A double-click in the list does
// nothing.
async function chooseLearningStep(course) {
  const list = await languages();
  if (!list) return;
  const file = await documentFile();
  const s = list.steps(file.tables, course);
  if (!s) return;
  const steps = JSON.parse(s);
  const { result, d } = await showDialog(1052, {
    third: true,
    focus: 7,
    setup(d) {
      d.setItems(7, steps.names, steps.selected);
    },
  });
  if (result !== "ok") return;
  const i = Math.max(d.get(7)?.selectedIndex ?? 0, 0);
  const tables = [...steps.language];
  tables[0] = steps.tables[i];
  await setDocumentTables(tables, (codes) => core.regrade(codes, ""));
}

// Puts `codes` before every word inside the selection (a place after a space, before its end) and at its start, from the last place back; with no selection at the caret.
function insertEachWord(codes) {
  const [from, to, direction] = [editor.selectionStart, editor.selectionEnd, editor.selectionDirection];
  if (from === to) return insertCodes(codes);
  editor.focus();
  const text = editor.value;
  const places = [];
  for (let p = to - 1; p > from; p--) if (text[p - 1] === " ") places.push(p);
  places.push(from);
  const shown = core.marked_text(codes);
  for (const p of places) {
    editor.setRangeText(shown, p, p, "preserve");
    editor.dispatchEvent(new Event("input"));
    core.editor_mark(p, codes);
  }
  editor.setSelectionRange(from + shown.length, to + shown.length * places.length, direction);
  lastLine = null;
  showStatus();
  showTranslatedLine();
}

// A Layout menu code item: a pair wraps the selection, an each-word item goes at each word of it, and any
// other item, with text selected, first asks whether the selection is to be replaced (No leaves it as it is).
async function insertCode(id) {
  const code = core ? core.menu_code(id) : "";
  if (!code) return id === 1910 ? newParagraph() : undefined;
  const c = JSON.parse(code);
  if (c.pair) return wrapSelection(c.pair[0], c.pair[1]);
  if (c.each_word !== undefined) return insertEachWord(c.each_word);
  const [from, selected] = [editor.selectionStart, editor.selectionStart !== editor.selectionEnd];
  if (selected && !(await yesNo(core.replace_question()))) return;
  // New Paragraph closes and opens the paragraph style it is in.
  if (id === 1910) return newParagraph();
  if (c.text !== undefined) insertCodes(c.text);
  else if (c.setting === "termination_sign") {
    // The signs and the hard space are text; the rest are codes.
    insertText(doc.kind === "braille" ? ",'" : "&@");
  } else if (c.setting === "hard_space") {
    insertText("\u00a0");
  } else {
    const s = settings.shortcuts;
    insertCodes({ grade0: s.grade0, cbc: s.cbc, flush_right_leader: s.flush_right_leader, new_page: s.new_page, new_ref_page: s.new_ref_page }[c.setting] ?? "");
  }
  // In place of a selection, the caret stays before it.
  if (selected) editor.setSelectionRange(from, from);
}

const COMMANDS = {
  1101: fileNew,
  1102: () => pickOpenFile(),
  [OPEN_PAGES_FOLDER]: () => pickPagesFolder(),
  // An autosave pass after Save, and after Save As that leaves the document unchanged.
  1105: async () => {
    await save(false);
    await autosavePass();
  },
  1106: async () => {
    await save(true);
    if (!doc.dirty) await autosavePass();
  },
  1109: translateDocument,
  1111: print,
  1112: emboss,
  1201: () => editStandard(1201),
  1202: () => editStandard(1202),
  1203: () => editStandard(1203),
  1204: () => editStandard(1204),
  1205: () => editStandard(1205),
  1206: () => editStandard(1206),
  1207: () => editStandard(1207),
  1209: toggleHighlight,
  1211: changeCase,
  1213: insertFile,
  1215: gotoPosition,
  1216: () => find(false),
  1217: () => find(true),
  1218: replace,
  1220: () => spellCheck(),
  1221: () => findMisspelling(),
  1401: applyStyle,
  1402: applyLastStyle,
  1403: () => styleLevel(1),
  1404: () => styleLevel(-1),
  1406: joinStyles,
  1407: joinLines,
  1409: setPageNumber,
  1410: () => headerFooter(HEADER),
  1411: () => headerFooter(FOOTER),
  1413: tableOfContents,
  1416: codeList,
  1301: () => fittedView((v) => (v.full_page = !v.full_page)),
  1303: () => fittedView((v) => (v.font = "print")),
  1304: () => fittedView((v) => (v.font = "braille")),
  1305: () => fittedView((v) => (v.font = "simbraille")),
  // Six-key entry in either kind of document.
  1307: () => setView((v) => (v.six_key = !v.six_key)),
  // The Cursor Locator after a switch of view, when Global, View Preferences asks for it.
  1309: async () => {
    const was = doc.view.codes;
    await fittedView((v) => (v.codes = !v.codes));
    if (doc.view.codes !== was && settings.locatorOnViewSwitch) requestAnimationFrame(showCursorLocator);
  },
  1310: () => {
    // Turning the translated line on is refused with message 2636 when the editing area would then hold no row;
    // turning it off never is.
    const on = doc.view.translated;
    fittedView((v) => (v.translated = !v.translated), on, TOO_SMALL_FOR_LINE);
  },
  1103: closeDocument,
  1107: saveEBraille,
  1114: exitProgram,
  1501: () => tableProperties(),
  1503: () => tableProperties(),
  2601: () => embosserSetup(false),
  2602: () => printerSetup(false),
  2604: pageNumbering,
  2701: () => setRegion(0),
  2702: () => setRegion(1),
  2703: () => setRegion(2),
  2704: () => setRegion(3),
  2705: () => setRegion(4),
  2706: () => setRegion(5),
  2801: () => setGrade("[g1l]"),
  2802: () => setGrade("[g2u]"),
  2606: ebrailleMetadata,
  2608: addStyle,
  2609: modifyStyle,
  2610: deleteStyle,
  2612: createTemplate,
  2613: deleteTemplate,
  2901: () => setHyphen(2901),
  2902: () => setHyphen(2902),
  2903: () => setHyphen(2903),
  2904: () => setHyphen(2904),
  2905: () => setHyphen(2905),
  3202: () => openHelp(),
  // Translate Help: the site's own help, whose page offers it in another language through an online translation
  // service (a page cannot tell whether a screen reader runs, so ScreenReader is 0).
  3204: () => window.open("help/index.html?Language=EN&ScreenReader=0", "_blank", "noopener"),
  3205: () => openHelp(HELP_HOME, "favorites"),
  3206: () => openHelp("menus/help/whats-new.htm"),
  3210: () => checkForUpdates(),
  // BrailleCraft's own Global, MCP Server item: a page cannot listen for connections, so the web build has no server.
  3220: () =>
    message(
      "The web build cannot run the MCP server: a web page cannot listen for connections. Use the desktop program (Global, MCP Server, or braillecraft-desktop --control PORT) with braillecraft-cli mcp --connect PORT, or braillecraft-cli mcp on its own.",
    ),
  // With no document open they go straight on, as in the desktop program.
  3101: async () => (active < 0 || (await onceNotice("GlobalEmbosserWarning", GLOBAL_EMBOSSER_WARNING))) && embosserSetup(true),
  3102: async () => (active < 0 || (await onceNotice("GlobalPrinterWarning", GLOBAL_PRINTER_WARNING))) && printerSetup(true),
  3104: () => showDialog(1060, { memory: "", focus: 7, after: fileLocationsEnabling }),
  3105: defaultViews,
  3106: internationalization,
  3107: globalFonts,
  3108: viewPreferences,
  3109: shortcutPreferences,
  3111: notificationSettings,
  3113: () =>
    showDialog(1037, {
      memory: "",
      setup(d) {
        d.setItems(7, [mark("URLs Only"), mark("Text Only"), mark("Both Text and URLs"), mark("Structured Hyperlinks")], 2);
        d.setItems(23, [mark("Mark with asterisk (*)"), mark("Ignore"), mark("Output Unicode value")], 0);
      },
      after: hyperlinkSamples,
    }),
  // The indent (16): a unit typed after the number chooses Centimeters ("c") or Inches ("i" or a double quote).
  3114: () =>
    showDialog(1035, {
      memory: "",
      setup(d) {
        d.get(16)?.addEventListener("input", () => {
          const unit = /[ci"]/i.exec(d.text(16))?.[0].toLowerCase();
          if (unit) d.setRadio([18, 19], unit === "c" ? 1 : 0);
        });
      },
    }),
  3115: () =>
    showDialog(1036, {
      memory: "",
      setup(d) {
        d.setItems(10, [mark("Ignore"), mark("Mark from Word document"), mark("Treat hard page breaks as print page breaks"), mark("Use publishers' <ipp no=#> reference page tags")], 0);
        for (const combo of [20, 23, 26, 29, 32, 35]) {
          d.setItems(combo, TYPEFORM_KINDS, 0);
          d.get(combo)?.addEventListener("change", () => typeformEnabling(d, combo));
        }
      },
    }),
  3110: pythonOptions,
  3116: pdfOptions,
  // Global, Formatted Braille Importer (1045): the settings the formatted braille import reads. The four groups are
  // braille page numbers on even and on odd pages and print page numbers on even and on odd pages of the file; then
  // the running head and foot pages, the lines and cells of the file's pages. With "Read formatted braille without
  // interpretation" checked (formatting preserved) the other controls are disabled.
  3118: slideOptions,
  3119: musicOptions,
  3117: async () => {
    const GROUPS = [[8, 9, 10, 11, 12], [14, 15, 16, 17, 18], [20, 21, 22, 23, 24], [26, 27, 28, 29, 30]];
    const HEADER = [32, 33, 34, 35];
    const FOOTER = [37, 38, 39, 40];
    const s = braideSettings();
    const { result, d } = await showDialog(1045, {
      setup(d) {
        d.setChecked(6, s.preserve);
        [s.evenMain, s.oddMain, s.evenReference, s.oddReference].forEach((v, k) => d.setRadio(GROUPS[k], v));
        d.setRadio(HEADER, s.header);
        d.setRadio(FOOTER, s.footer);
        d.setText(42, String(s.lines));
        d.setText(44, String(s.cells));
      },
      after(d) {
        const apply = () => {
          for (let c = 7; c <= 44; c++) d.enable(c, !d.checked(6));
          // A corner is for the braille or for the print page numbers of the same pages, not for both; None is for all.
          for (const [one, other] of [[0, 2], [2, 0], [1, 3], [3, 1]]) {
            const k = d.radio(GROUPS[other]) ?? 0;
            if (k > 0) d.enable(GROUPS[one][k], false);
          }
        };
        for (const c of [6, ...GROUPS.flat()]) d.get(c)?.addEventListener("change", apply);
        apply();
      },
    });
    if (result !== "ok") return;
    const n = { ...s, preserve: d.checked(6) };
    const corners = GROUPS.map((g, k) => d.radio(g) ?? [s.evenMain, s.oddMain, s.evenReference, s.oddReference][k]);
    [n.evenMain, n.oddMain, n.evenReference, n.oddReference] = corners;
    n.header = d.radio(HEADER) ?? s.header;
    n.footer = d.radio(FOOTER) ?? s.footer;
    // A count that is not a number above 0 keeps the one there was.
    const lines = d.number(42);
    const cells = d.number(44);
    if (lines > 0) n.lines = lines;
    if (cells > 0) n.cells = cells;
    saveBraideSettings(n);
  },
  3211: async () => {
    if (core) await tableFor("");
    await showDialog(1016, {
      setup(d) {
        // The version and the build date as a long date ("October 16, 2026"), as the desktop About box shows them.
        const built = core ? new Date(core.build_epoch() * 1000).toLocaleDateString(uiLanguage === "en" ? "en-US" : uiLanguage, { year: "numeric", month: "long", day: "numeric", timeZone: "UTC" }) : "";
        d.setText(8, core ? tr`Version ${core.version()}   Build Date: ${built}` : mark("Version "));
        d.setText(10, tr`Braille translation: the BrailleCraft engine, ${tableCount ? tr`${tableCount} tables` : tr("no tables found")}`);
      },
    });
  },
};

// Runs a menu command; all it changes in the document is one step of Edit, Undo.
function run(id, menuLabel, itemLabel) {
  closeMenus();
  return oneStep(() => runCommand(id, menuLabel, itemLabel));
}
async function runCommand(id, menuLabel, itemLabel) {
  lastCommand = `${id} (${menuLabel}, ${itemLabel})`;
  // With no document open only the commands that need none run (their items are greyed, and so are the keys).
  if (active < 0 && !NEEDS_NO_DOCUMENT(id)) return;
  if (active >= 0 && doc.view.codes && NOT_IN_CODED_VIEW.includes(id)) return;
  // The Layout menu's code items and the pictures items (ranges, as in the desktop program).
  if (id >= WINDOW_FIRST && id < WINDOW_FIRST + WINDOW_MAX) {
    await bringToFront(id - WINDOW_FIRST);
  } else if (id >= 1701 && id <= 2404) {
    await insertCode(id);
  } else if (id === 2501) {
    addPicture();
  } else if (id >= 2503 && id <= 2511) {
    pictureItem(id);
  } else if (id >= LANGUAGE_BASE && id < LANGUAGE_BASE + 400) {
    await chooseLanguage(id - LANGUAGE_BASE);
  } else if (id >= COURSE_BASE && id < COURSE_BASE + COURSE_MAX) {
    await chooseLearningStep(id - COURSE_BASE);
  } else if (id >= RECENT_FIRST && id < RECENT_FIRST + RECENT_MAX) {
    await openRecent(id - RECENT_FIRST);
  } else if (COMMANDS[id]) {
    await COMMANDS[id]();
  } else {
    // Any other item opens the dialog of the same title (every menu item has a command or such a dialog).
    const rid = dialogFor(menuLabel, itemLabel);
    if (rid) await showDialog(rid);
  }
  // After every command the menus' marks follow the document, as in the desktop program.
  refreshMenus();
  if (!document.querySelector("dialog[open]") && !$("doc-tabs").contains(document.activeElement)) {
    (active < 0 ? $("no-document") : editor).focus();
  }
}

// ------------------------------------------------------------------ the menu bar (WAI-ARIA menubar pattern)

const menubar = $("menubar");
const tops = [];

// On a Mac the Command key does what Ctrl does in the menus' shortcuts, as in the desktop program; Ctrl does too. The
// keys the browser or the system keeps (a new window or tab, hide, minimize, VoiceOver) stay with Ctrl.
const MAC = /^Mac/.test(navigator.userAgentData?.platform ?? navigator.platform);
const commandKey = (shortcut) => MAC && /^ctrl\+/i.test(shortcut) && !/\+([hmntw]|f4|f5)$/i.test(shortcut);

// A label's text with the letter Alt chooses it by underlined.
function labelParts(label) {
  const at = label.search(/(?<!&)&[^&\s]/);
  if (at < 0) return [plain(label)];
  const letter = Object.assign(document.createElement("span"), { className: "mn", textContent: label[at + 1] });
  return [plain(label.slice(0, at)), letter, plain(label.slice(at + 2))];
}

function itemNode(entry, menuLabel, level) {
  const li = document.createElement("li");
  li.setAttribute("role", "none");
  if (entry.separator) {
    li.setAttribute("role", "separator");
    return li;
  }
  const item = document.createElement("div");
  item.tabIndex = -1;
  if (entry.id) item.dataset.id = entry.id;
  const kind = entry.kind === "check" ? "menuitemcheckbox" : entry.kind === "radio" ? "menuitemradio" : "menuitem";
  item.setAttribute("role", kind);
  if (kind !== "menuitem") {
    item.setAttribute("aria-checked", "false");
  }
  const text = document.createElement("span");
  const label = tr(entry.label);
  text.append(...labelParts(label));
  item.append(text);
  item.dataset.mnemonic = mnemonic(label) ?? "";
  li.append(item);
  if (entry.items) {
    item.setAttribute("aria-haspopup", "menu");
    item.setAttribute("aria-expanded", "false");
    li.append(menuNode(entry.items, plain(label), level + 1, plain(label)));
  } else {
    // Option with an arrow moves by words on a Mac.
    if (entry.shortcut && !(MAC && /^Alt\+(Left|Right)$/.test(entry.shortcut))) {
      const s = document.createElement("span");
      s.className = "shortcut";
      const cmd = commandKey(entry.shortcut);
      s.textContent = cmd ? entry.shortcut.replace("Ctrl", "Cmd") : entry.shortcut;
      item.append(s);
      const keys = cmd ? entry.shortcut.replace("Ctrl", "Meta") : entry.shortcut.replace("Ctrl", "Control");
      item.setAttribute("aria-keyshortcuts", keys.replace(/\s/g, "").replace(/\bDel\b/, "Delete"));
    }
    // A greyed item (aria-disabled) does nothing, as a greyed menu item.
    item.addEventListener("click", () => {
      if (item.getAttribute("aria-disabled") !== "true") run(entry.id, menuLabel, entry.label);
    });
  }
  return li;
}

function menuNode(items, menuLabel, level, name) {
  const ul = document.createElement("ul");
  ul.setAttribute("role", "menu");
  ul.setAttribute("aria-label", name);
  ul.hidden = true;
  for (const entry of items) {
    ul.append(itemNode(entry, menuLabel, level));
  }
  return ul;
}

// The menus, in the interface language; again when it has changed.
function buildMenus() {
  menubar.replaceChildren();
  tops.length = 0;
  MENUS.forEach(buildMenu);
}
function buildMenu(m) {
  const li = document.createElement("li");
  li.setAttribute("role", "none");
  const item = document.createElement("div");
  item.setAttribute("role", "menuitem");
  item.setAttribute("aria-haspopup", "menu");
  item.setAttribute("aria-expanded", "false");
  item.tabIndex = tops.length === 0 ? 0 : -1;
  const label = tr(m.label);
  item.dataset.mnemonic = mnemonic(label) ?? "";
  item.append(...labelParts(label));
  li.append(item, menuNode(m.items, m.label, 1, plain(label)));
  menubar.append(li);
  tops.push(item);
  item.addEventListener("click", () => (item.getAttribute("aria-expanded") === "true" ? closeMenus() : openMenu(item, true)));
}
buildMenus();

function submenuOf(item) {
  return item.parentElement.querySelector(":scope > [role=menu]");
}

function itemsOf(menu) {
  return [...menu.querySelectorAll(":scope > li > [role^=menuitem]")];
}

function openMenu(item, focusFirst) {
  const menu = submenuOf(item);
  if (!menu || item.getAttribute("aria-disabled") === "true") {
    return;
  }
  if (tops.includes(item)) {
    closeMenus();
  }
  item.setAttribute("aria-expanded", "true");
  menu.hidden = false;
  keepInWindow(menu);
  if (focusFirst) {
    itemsOf(menu)[0]?.focus();
  }
}

// A menu that would go past the window's right edge (a narrow window, or a page enlarged a lot) is moved to the left.
function keepInWindow(menu) {
  menu.style.marginLeft = "";
  const box = menu.getBoundingClientRect();
  const over = box.right - document.documentElement.clientWidth;
  if (over > 0) menu.style.marginLeft = `${-Math.min(over, box.left)}px`;
}

function closeMenu(item) {
  item.setAttribute("aria-expanded", "false");
  const menu = submenuOf(item);
  if (menu) {
    menu.hidden = true;
    menu.querySelectorAll("[aria-expanded=true]").forEach(closeMenu);
  }
}

function closeMenus() {
  tops.forEach(closeMenu);
}

function moveTop(from, step) {
  const i = (tops.indexOf(from) + step + tops.length) % tops.length;
  tops.forEach((t, k) => (t.tabIndex = k === i ? 0 : -1));
  const wasOpen = from.getAttribute("aria-expanded") === "true";
  closeMenus();
  tops[i].focus();
  if (wasOpen) {
    openMenu(tops[i], true);
  }
}

menubar.addEventListener("keydown", (e) => {
  const item = e.target.closest("[role^=menuitem]");
  if (!item) {
    return;
  }
  const isTop = tops.includes(item);
  const menu = item.closest("[role=menu]");
  const topOf = isTop ? item : tops.find((t) => t.parentElement.contains(item));
  let handled = true;
  if (isTop) {
    if (e.key === "ArrowRight") moveTop(item, 1);
    else if (e.key === "ArrowLeft") moveTop(item, -1);
    else if (e.key === "ArrowDown" || e.key === "Enter" || e.key === " ") openMenu(item, true);
    else if (e.key === "ArrowUp") {
      openMenu(item, false);
      itemsOf(submenuOf(item)).at(-1)?.focus();
    } else if (e.key === "Escape") {
      closeMenus();
      editor.focus();
    } else if (e.key.length === 1) {
      const hit = tops.find((t) => t.dataset.mnemonic === e.key.toUpperCase());
      if (hit) {
        tops.forEach((t) => (t.tabIndex = t === hit ? 0 : -1));
        hit.focus();
        openMenu(hit, true);
      } else handled = false;
    } else handled = false;
  } else {
    const items = itemsOf(menu);
    const i = items.indexOf(item);
    if (e.key === "ArrowDown") items[(i + 1) % items.length].focus();
    else if (e.key === "ArrowUp") items[(i - 1 + items.length) % items.length].focus();
    else if (e.key === "Home") items[0].focus();
    else if (e.key === "End") items.at(-1).focus();
    else if (e.key === "ArrowRight") {
      if (item.getAttribute("aria-haspopup")) openMenu(item, true);
      else moveTop(topOf, 1);
    } else if (e.key === "ArrowLeft") {
      const parent = menu.parentElement.querySelector(":scope > [role^=menuitem]");
      if (parent && !tops.includes(parent)) {
        closeMenu(parent);
        parent.focus();
      } else moveTop(topOf, -1);
    } else if (e.key === "Escape") {
      const parent = menu.parentElement.querySelector(":scope > [role^=menuitem]");
      closeMenu(parent);
      parent.focus();
    } else if (e.key === "Enter" || e.key === " ") {
      if (item.getAttribute("aria-haspopup")) openMenu(item, true);
      else item.click();
    } else if (e.key === "Tab") {
      closeMenus();
      handled = false;
    } else if (e.key.length === 1) {
      const hit = items.find((x) => x.dataset.mnemonic === e.key.toUpperCase());
      if (hit) {
        if (hit.getAttribute("aria-haspopup")) openMenu(hit, true);
        else hit.click();
      } else handled = false;
    } else handled = false;
  }
  if (handled) {
    e.preventDefault();
    e.stopPropagation();
  }
});

document.addEventListener("click", (e) => {
  if (!menubar.contains(e.target)) {
    closeMenus();
  }
});

// F10 moves to the menu bar, as in the desktop program; the shortcuts the browser leaves free run their commands.
const SHORTCUTS = new Map();
for (const m of MENUS) {
  (function collect(items) {
    for (const entry of items) {
      if (entry.items) collect(entry.items);
      else if (entry.shortcut) SHORTCUTS.set(entry.shortcut.toLowerCase().replace(/\bdel\b/, "delete"), [entry.id, m.label, entry.label]);
    }
  })(m.items);
}

document.addEventListener("keydown", (e) => {
  if (document.querySelector("dialog[open]")) {
    return;
  }
  if (e.key === "F10" && !e.ctrlKey && !e.altKey) {
    e.preventDefault();
    const current = tops.find((t) => t.tabIndex === 0) ?? tops[0];
    current.focus();
    return;
  }
  // The documents' keys, as on the desktop: Ctrl+Tab and Ctrl+Shift+Tab the next and previous document, Ctrl+W
  // File, Close. A browser tab keeps those keys for the browser's own tabs; there the tab bar (its arrow keys and
  // Delete) and the list at the end of the View menu do the same.
  if (e.ctrlKey && !e.altKey && !e.metaKey && e.key === "Tab" && !menubar.contains(e.target)) {
    e.preventDefault();
    switchDocument(!e.shiftKey);
    return;
  }
  if (e.ctrlKey && e.shiftKey && !e.altKey && !e.metaKey && /^Page(Up|Down)$/.test(e.key) && active >= 0 && !menubar.contains(e.target)) {
    e.preventDefault();
    moveTab(active, active + (e.key === "PageUp" ? -1 : 1));
    return;
  }
  if (e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && e.key.toLowerCase() === "w" && !menubar.contains(e.target)) {
    e.preventDefault();
    run(1103);
    return;
  }
  const cmd = MAC && e.metaKey && !e.ctrlKey;
  const parts = [];
  if (e.ctrlKey || cmd) parts.push("ctrl");
  if (e.altKey) parts.push("alt");
  if (e.shiftKey) parts.push("shift");
  // Option types another character with a letter or digit, so those keys are known by their place.
  const place = MAC && e.altKey && /^(?:Key|Digit)(.)$/.exec(e.code);
  parts.push((place ? place[1] : e.key).toLowerCase().replace(/^arrow/, ""));
  if (cmd && !commandKey(parts.join("+"))) return;
  const hit = MAC && /^alt\+(left|right)$/.test(parts.join("+")) ? null : SHORTCUTS.get(parts.join("+"));
  // In the editor, the clipboard keys stay the browser's own (the text control's, as on the desktop); Undo and Redo
  // are the page's own (undoStep), taken by the editing area first.
  if (hit && e.target === editorField && hit[0] >= 1201 && hit[0] <= 1207) return;
  if (hit && !menubar.contains(e.target)) {
    e.preventDefault();
    run(...hit);
  }
});

// ------------------------------------------------------------------ recent documents and autosave

// IndexedDB database `name` (its object stores made at first use), opened once; then one transaction on `store` in
// which `act` makes its requests, answering the last request's result once the transaction is complete.
const databases = new Map();
async function inDatabase(name, store, mode, act) {
  if (!databases.has(name)) {
    databases.set(
      name,
      new Promise((resolve, reject) => {
        const r = indexedDB.open(name, 1);
        r.onupgradeneeded = () => r.result.createObjectStore(store);
        r.onsuccess = () => resolve(r.result);
        r.onerror = () => reject(r.error);
      }),
    );
  }
  const db = await databases.get(name);
  return new Promise((resolve, reject) => {
    const tx = db.transaction(store, mode);
    const request = act(tx.objectStore(store));
    tx.oncomplete = () => resolve(request?.result);
    tx.onerror = tx.onabort = () => reject(tx.error);
  });
}

// File, the recent documents (items 1116 to 1120, after Exit and a separator): the last five document files the
// page let go of, newest first, by name, kept as RecentDocs.0 to RecentDocs.4. A browser file has no path to open
// again, so the bytes each was last read or saved with are kept by the browser (IndexedDB "braillecraft", store
// "recent", by name). The list is read only once a page has ended a run (ConfigInUse, set as the page goes away).
const RECENT_FIRST = 1116;
const RECENT_MAX = 5;
const recent = [];
if ((store.get("ConfigInUse") ?? "").trim().toLowerCase() === "yes") {
  for (let i = 0; i < RECENT_MAX; i++) {
    const name = store.get(`RecentDocs.${i}`);
    if (!name) break;
    recent.push(name);
  }
}
const recentStore = (mode, act) => inDatabase("braillecraft", "recent", mode, act);

function keepRecent() {
  for (let i = 0; i < RECENT_MAX; i++) store.set(`RecentDocs.${i}`, recent[i] ?? "");
  const file = menubar.querySelector('[data-id="1114"]')?.closest("[role=menu]");
  const items = recent.map((name, i) => ({ id: RECENT_FIRST + i, label: `${i + 1} ${name}`.replaceAll("&", "&&") }));
  if (file) setDynamicItems(file, items.length ? [{ separator: true }, ...items] : [], null, "&File");
}

// A document file's name put at the front (the last dropped when the list is full), or every entry of it taken out.
function recentAdd(name) {
  if (recent.includes(name)) recent.splice(recent.indexOf(name), 1);
  recent.unshift(name);
  recent.length = Math.min(recent.length, RECENT_MAX);
  keepRecent();
}
function recentRemove(name) {
  for (let i = recent.length - 1; i >= 0; i--) if (recent[i] === name) recent.splice(i, 1);
  keepRecent();
}

// Every open document file, as the page ends.
function addOpenToRecent() {
  for (const [i, slot] of docs.entries()) {
    const d = i === active ? doc : slot.state;
    if (d.documentFile && d.name) recentAdd(d.name);
  }
}

async function keepRecentBytes(name, bytes) {
  try {
    await recentStore("readwrite", (s) => s.put(bytes, name));
  } catch {
    // Kept by name only: opening it from the list then says it cannot be opened.
  }
}

// File, recent document `i`: opened as File, Open opens it. A name whose bytes the browser no longer has gives
// message 2428 and stays listed.
async function openRecent(i) {
  const name = recent[i];
  let bytes = null;
  try {
    bytes = await recentStore("readonly", (s) => s.get(name));
  } catch {
    bytes = null;
  }
  if (bytes) await openBytes(name, bytes);
  else await message(tr`Unable to open file: ${name}`);
}

// The page going away ends the run, as Exit does in the desktop program: each open document file goes to the front
// of the recent documents; the bytes are kept already.
window.addEventListener("pagehide", () => {
  addOpenToRecent();
  store.set("ConfigInUse", "yes");
});

// Autosave, as the desktop program does it (Global, File Locations: AutoSave.Enabled and AutoSave.Time): a timer
// ticks every second and a pass runs once the time has gone by since the last one (the first at the first tick),
// and after File Save, after Save As that leaves the document unchanged, and when the document is given up. The
// browser keeps the documents (IndexedDB "braillecraft-autosave", store "files"): one record per autosave number
// {number, kind (saved, unsaved or untitled), name, braille, untitled number, bytes of the .dxp or .dxb file} and the
// record "index", the numbers the last pass wrote. Autosave runs in the first BrailleCraft page only (a Web Lock),
// so two pages never write the same records.
const WRITE_FAILED = mark("BrailleCraft encountered an error while writing autosave information.  Autosave will be disabled.");
const autosave = { started: false, last: null, failed: false, running: false, kept: [] };
const autosaveStore = (mode, act) => inDatabase("braillecraft-autosave", "files", mode, act);

async function autosaveFailed() {
  if (autosave.failed) return;
  autosave.failed = true;
  await message(WRITE_FAILED);
}

// What a document is to the recovery wizard: its document file, the file it was imported from, or untitled.
function autosaveKind(d) {
  if (d.documentFile) return "saved";
  return isUntitled(d) ? "untitled" : "unsaved";
}

// The numbers in use: every open document's two and those the wizard left for the next page.
const autosaveUsed = () => [...docs.flatMap((slot) => slot.asv), ...autosave.kept];

// The index: the record of each open document that has one, then those kept for the next page.
const autosaveEntries = () => [...docs.map((slot) => slot.asv[0]).filter((n) => n >= 0), ...autosave.kept];

async function autosavePass() {
  if (!autosave.started || autosave.running) return;
  autosave.running = true;
  try {
    // Each changed document is written again every pass under the lowest number not in use; one not changed has
    // its record taken away. A document not active is written from the bytes kept when it was put aside.
    const puts = [];
    const gone = [];
    for (const [i, slot] of docs.entries()) {
      const d = i === active ? doc : slot.state;
      const bytes = d.dirty ? (i === active ? await documentBytes(1) : slot.bytes) : null;
      let record = null;
      if (bytes) {
        slot.asv[1] = slot.asv[0];
        const used = autosaveUsed();
        let n = 0;
        while (used.includes(n)) n += 1;
        slot.asv[0] = n;
        record = { number: n, kind: autosaveKind(d), name: d.name, braille: d.kind === "braille", untitled: Number(/\d+$/.exec(d.name)?.[0] ?? 1), bytes };
        puts.push(record);
      }
      const old = record ? slot.asv[1] : slot.asv[0];
      if (!record) slot.asv[0] = -1;
      slot.asv[1] = -1;
      if (old >= 0) gone.push(old);
    }
    const entries = autosaveEntries();
    await autosaveStore("readwrite", (s) => {
      for (const r of puts) s.put(r, r.number);
      for (const n of gone) s.delete(n);
      if (entries.length) s.put({ entries }, "index");
      else s.delete("index");
    });
  } catch {
    await autosaveFailed();
  } finally {
    autosave.running = false;
  }
}

// A closed document's autosaved copy taken away, and the index written without it.
async function autosaveRemove(slot) {
  if (!autosave.started) return;
  const numbers = slot.asv.filter((n) => n >= 0);
  slot.asv = [-1, -1];
  const entries = autosaveEntries().filter((n) => !numbers.includes(n));
  try {
    await autosaveStore("readwrite", (s) => {
      for (const n of numbers) s.delete(n);
      if (entries.length) s.put({ entries }, "index");
      else s.delete("index");
    });
  } catch {
    await autosaveFailed();
  }
}

// Every autosaved document taken away (Exit), but those the wizard left for the next page (`kept`).
async function autosaveRemoveAll() {
  if (!autosave.started) return;
  for (const slot of docs) slot.asv = [-1, -1];
  try {
    await autosaveStore("readwrite", (s) => {
      const keys = s.getAllKeys();
      keys.onsuccess = () => {
        for (const k of keys.result) if (!autosave.kept.includes(k)) s.delete(k);
        if (autosave.kept.length) s.put({ entries: autosave.kept }, "index");
      };
    });
  } catch {
    await autosaveFailed();
  }
}

function autosaveTick() {
  if ((store.get("AutoSave.Enabled") ?? "yes").trim().toLowerCase() !== "yes") return;
  const seconds = Number(store.get("AutoSave.Time") ?? 300);
  if (autosave.last !== null && Date.now() - autosave.last < seconds * 1000) return;
  autosave.last = Date.now();
  autosavePass();
}

// The Autosave Recovery Wizard (dialog 1061), when the last page left autosaved documents: Open (4) opens every one
// of them, each as a document of its own, as the desktop program opens each in a window of its own (the page's
// empty start document, untouched, gives way to them). Finish (5) asks twice and takes them all away; Exit (6, and
// Escape) asks, keeps them and ends as Exit does. Answers whether autosave starts.
async function recoveryWizard(records) {
  const labels = records.map((r) => (r.kind === "untitled" ? untitled(r.braille, r.untitled) : r.name));
  for (;;) {
    const { result } = await showDialog(1061, { closes: [4, 5, 6], focus: 8, setup: (d) => d.setItems(8, labels, 0) });
    if (result === "4") {
      const blank = docs.length === 1 && !doc.dirty && !doc.saved && !doc.documentFile && editorText() === "" ? docs[0] : null;
      autosave.kept = [];
      // Each record stays its document's autosaved copy, written again (or taken away) as the passes go.
      for (const r of records) {
        const open = docs.length;
        await openBytes(r.name, r.bytes, r);
        if (docs.length > open) docs[active].asv[0] = r.number;
      }
      if (blank && docs.length > 1) {
        core?.editor_drop(blank.id);
        docs.splice(docs.indexOf(blank), 1);
        active = docs.length - 1;
        showTitle();
      }
      return true;
    }
    if (result === "5") {
      if (
        (await yesNo("You have not recovered all autosaved documents.  Are you sure you want to finish the BrailleCraft recovery wizard?")) &&
        (await yesNo("Finishing the recovery wizard before all documents have been processed is not reversible.  The remaining documents cannot later be recovered.  Proceed?"))
      ) {
        await autosaveStore("readwrite", (s) => s.clear());
        return true;
      }
    } else if (await okCancel("BrailleCraft will now exit.  The recovery wizard will be displayed again when BrailleCraft is next launched.")) {
      window.close();
      await message("To leave BrailleCraft, close its browser tab or window.");
      return false;
    }
  }
}

// At page load, once the document area is ready: the wizard when the index names documents, then the timer. Not
// without the core (it reads the documents) or IndexedDB, and not in a second BrailleCraft page.
async function autosaveStart() {
  if (!core || !(await firstPage())) return;
  let records = [];
  try {
    const index = await autosaveStore("readonly", (s) => s.get("index"));
    records = (await Promise.all((index?.entries ?? []).map((n) => autosaveStore("readonly", (s) => s.get(n))))).filter(Boolean);
  } catch {
    return;
  }
  if (records.length && !(await recoveryWizard(records))) return;
  autosave.started = true;
  setInterval(autosaveTick, 1000);
}

// Whether this is the first BrailleCraft page of the browser: it holds a Web Lock for as long as it is open.
function firstPage() {
  if (!navigator.locks) return Promise.resolve(true);
  return new Promise((resolve) => {
    navigator.locks.request("braillecraft-autosave", { ifAvailable: true }, (lock) => {
      resolve(lock !== null);
      return lock ? new Promise(() => {}) : undefined;
    });
  });
}

// ------------------------------------------------------------------ start

showTitle();
showStatus();
applyView();
keepRecent();
// Unlisted bytes from earlier pages go.
recentStore("readwrite", (s) => {
  const keys = s.getAllKeys();
  keys.onsuccess = () => keys.result.filter((k) => !recent.includes(k)).forEach((k) => s.delete(k));
}).catch(() => {});
loadCore().then(async () => {
  await loadEncoding();
  applyView();
  if (core) {
    await embosserSetupAtStart();
    findBrailleKeyboard();
  }
  await autosaveStart();
});

// ------------------------------------------------------------------ reading toolbar

// The reading functions of the screen reader scripts (the translated line, the style and table place, the location,
// the document name and status line, the line position and length, the last word, the table entry, the braille
// keyboard) as buttons after the status line, each answering through a polite live region, so a touch screen reader
// reaches them by swipe; their keyboard shortcuts can be turned off and changed in the Reading Keys dialog and are
// kept in the browser (WCAG 2.2 success criterion 2.1.4). Braille is announced as braille cell names, by the tables
// of the scripts.
const announceOut = $("announce");
function announce(text) {
  announceOut.textContent = "";
  setTimeout(() => {
    announceOut.textContent = tr(text);
  }, 30);
}

const CELL_NA32 = "space;t h e sign;dot 5;number sign;e d sign;s h sign;a n d sign;dot 3;o f sign;w i t h sign;c h sign;i n g sign;dot 6;dots 3 6;dots 4 6;s t sign".split(";");
const CELL_NA48 = "low j;low a;low b;low c;low d;low e;low f;low g;low h;low i;w h sign;dots 5 6;g h sign;f o r sign;a r sign;t h sign;dot 4".split(";");
const CELL_NA91 = "o w sign;o u sign;e r sign;dots 4 5;dots 4 5 6;dot 4;a;b;c;d;e;f;g;h;i;j".split(";");
const CELL_NA107 = "k;l;m;n;o;p;q;r;s;t;u;v;w;x;y;z".split(";");
const CELL_NA123 = "dots 4 6;dots 4 5 6;dot 6;dots 1 2 4 5 6;hard space".split(";");
const CELL_RU1072 = "dot 1;dots 1 2;dots 2 4 5 6;dots 1 2 4 5;dots 1 4 5;dots 1 5;dots 2 4 5;dots 1 3 5 6;dots 2 4;dots 1 2 3 4 6;dots 1 3;dots 1 2 3;dots 1 3 4;dots 1 3 4 5;dots 1 3 5;dots 1 2 3 4".split(";");
const CELL_RU1088 = "dots 1 2 3 5;dots 2 3 4;dots 2 3 4 5;dots 1 3 6;dots 1 2 4;dots 1 2 5;dots 1 4;dots 1 2 3 4 5;dots 1 5 6;dots 1 3 4 6;dots 1 2 3 5 6;dots 2 3 4 6;dots 2 3 4 5 6;dots 2 4 6;dots 1 2 5 6;dots 1 2 4 6;dots 1 6".split(";");
const CELL_UNI = "space;a;low a;b;dot 3;k;low b;l;dot 4;c;i;f;s t sign;m;s;p;dot 5;e;low c;h;low i;o;low f;r;dots 4 5;d;j;g;a r sign;n;t;q;dot 6;c h sign;low e;g h sign;hyphen;u;low h;v;dots 4 6;s h sign;o w sign;e d sign;i n g sign;x;t h e sign;a n d sign;dots 5 6;w h sign;low d;o u sign;low j;z;low g;o f sign;dots 4 5 6;t h sign;w;e r sign;number sign;y;w i t h sign;f o r sign".split(";");

// The spoken name of one braille cell written as `ch` (North American ASCII, Russian or a Unicode braille pattern).
function cellName(ch) {
  if (!ch) return "";
  let v = ch.codePointAt(0);
  if (v === 30 || v === 160) return tr("hard space");
  if (v >= 32 && v < 48) return CELL_NA32[v - 32];
  if (v >= 48 && v <= 64) return CELL_NA48[v - 48];
  if (v >= 65 && v <= 90) v += 32;
  if (v >= 91 && v < 107) return CELL_NA91[v - 91];
  if (v >= 107 && v < 123) return CELL_NA107[v - 107];
  if (v >= 123 && v < 128) return CELL_NA123[v - 123];
  if (v >= 1072 && v < 1088) return CELL_RU1072[v - 1072];
  if (v >= 1088 && v < 1105) return CELL_RU1088[v - 1088];
  if (v >= 0x2800 && v < 0x2840) return CELL_UNI[v - 0x2800];
  return ch;
}

// `text` spoken cell by cell, runs of two or more spaces as a count.
function cellsOf(text) {
  const out = [];
  const chars = [...text];
  let i = 0;
  while (i < chars.length) {
    if (chars[i] === " " && chars[i + 1] === " ") {
      let j = i;
      while (j < chars.length && chars[j] === " ") j++;
      out.push(`${j - i} spaces`);
      i = j;
    } else {
      out.push(cellName(chars[i]));
      i++;
    }
  }
  return out.join(", ");
}

// The status line taken apart (Page, Line and Column are left out in the coded view).
function statusFields() {
  const t = statusLine.textContent;
  // What follows one of the line's words, in the interface language.
  const after = (word, re) => t.match(new RegExp(tr(word).replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + re));
  const field = (word, re) => after(word, re)?.[1] ?? null;
  const row = after("Row", "\\s*(\\d+)/(\\d+)");
  const col = after("Col", "\\s*(\\d+)/(\\d+)");
  const keys = after("Keys:", "(\\d)([Hh+]?)");
  const style = field("Current Style:", "\\s*(.*?)(?:\\s\\s|$)");
  const inTable = Boolean(row && col) || ["Matrix", "Matrix Left Fence", "Matrix Right Fence"].some((w) => t.includes(tr(w)));
  return {
    text: t,
    page: field("Page:", "\\s*(\\S+)"),
    line: field("Line:", "\\s*(\\d+)"),
    column: field("Column:", "\\s*(\\d+)"),
    // In a table, its name: what stands before the row.
    style: (style ?? (inTable ? t.split("  ")[0].replace(new RegExp(` ${tr("Row")} \\d+/\\d+.*$`), "") : "")).trim(),
    row: row ? [Number(row[1]), Number(row[2])] : null,
    col: col ? [Number(col[1]), Number(col[2])] : null,
    inTable,
    coded: t !== "" && !t.includes(tr("Page:")),
    keyboard: Boolean(keys && keys[2] === "+"),
  };
}

let lastReading = { id: null, at: 0 };
function readTwice(id) {
  const now = performance.now();
  const again = lastReading.id === id && now - lastReading.at < 700;
  lastReading = { id, at: now };
  return again;
}

const READING_COMMANDS = [
  {
    id: "translated",
    label: mark("Translated line"),
    key: "Alt+7",
    async run() {
      if (!doc.view.translated) {
        setView((v) => (v.translated = true));
      }
      lastLine = null;
      await showTranslatedLine();
      // The first translation of a document fetches its tables and lands the text a moment later.
      let text = translated.textContent;
      for (let waited = 0; !text.trim() && waited < 3000; waited += 100) {
        await new Promise((r) => setTimeout(r, 100));
        text = translated.textContent;
      }
      if (!text.trim()) announce("blank");
      else if (text === tr("Error message 0")) announce("translation not available");
      else announce(doc.kind === "braille" ? text : cellsOf(text));
    },
  },
  {
    id: "style",
    label: mark("Style"),
    key: "Alt+8",
    run() {
      const s = statusFields();
      if (readTwice("style") && s.inTable && s.row && s.col) announce(tr`Row ${s.row[0]} Column ${s.col[0]}`);
      else announce(s.style || mark("no style"));
    },
  },
  {
    id: "location",
    label: mark("Location"),
    key: "Alt+9",
    run() {
      const s = statusFields();
      if (s.coded) announce("location not available in coded view, press Alt F3 to turn codes off");
      else announce(`P${s.page} L${s.line} C${s.column}`);
    },
  },
  {
    id: "document",
    label: mark("Document and status"),
    key: "Alt+6",
    run() {
      announce(`${$("doc-title").textContent}: ${statusLine.textContent}`);
    },
  },
  {
    id: "position",
    label: mark("Line position"),
    key: "Alt+,",
    run() {
      const s = statusFields();
      const c = caretLine();
      const pos = s.column ? Number(s.column) : c.column;
      const toEnd = c.text.length - pos + 1;
      if (readTwice("position")) announce(tr`${c.text.trimEnd().length - pos} to last nonspace character`);
      else announce(toEnd === 0 ? tr`position ${pos} end of line` : `position ${pos}`);
    },
  },
  {
    id: "length",
    label: mark("Line length"),
    key: "Alt+.",
    run() {
      const s = statusFields();
      if (s.coded) {
        announce("coded view");
        return;
      }
      const c = caretLine();
      if (readTwice("length")) announce(tr`${c.text.length - c.text.trimStart().length} left spaces`);
      else announce(tr`${c.text.length} total characters.`);
    },
  },
  {
    id: "lastWord",
    label: mark("Last word"),
    key: "Alt+End",
    run() {
      const s = statusFields();
      if (s.coded) {
        announce("location not available in coded view, press Alt F3 to turn codes off");
        return;
      }
      const parts = caretLine().text.trimEnd().split(/[ -]/);
      const word = parts[parts.length - 1] ?? "";
      announce(doc.kind === "braille" ? cellsOf(word) : word || "blank");
    },
  },
  {
    id: "tableEntry",
    label: mark("Table entry"),
    key: "Alt+T",
    run() {
      const s = statusFields();
      if (!s.inTable) {
        announce("not in a table");
        return;
      }
      // A braille document's entry is read from the translated line when that is shown, as print.
      const print = doc.kind === "braille" && doc.view.translated && !s.coded && translated.textContent !== tr("Error message 0") ? translated.textContent : "";
      const line = print || caretLine().text;
      const say = (entry) => announce(doc.kind === "braille" && !print ? cellsOf(entry) : entry || "blank");
      let col = s.col ? s.col[0] : 1;
      // The field holds the table's own marks between the entries.
      const entries = line.split(/\[<\]|\[>\]/);
      if (entries.length > 1) {
        say((entries[col - 1] ?? "").replace(/\[[^\]]*\]/g, "").trim());
        return;
      }
      if (s.style === tr("Listed Table")) {
        say(line);
        return;
      }
      // Else the line as the page has it: a linear table's marks, or spaces and the guide dots (dot 5 in cells).
      const dot = doc.kind === "braille" && !print ? cellChar(16).replace(/[^\w\s]/g, "\\$&") : "\\.";
      const parts = line.split(s.style === tr("Linear Table") ? /; |: / : new RegExp(` ?${dot}{2,}|  `)).map((p) => p.trim()).filter((p) => p);
      // The right-hand page of a two-page table counts its columns from the end of the line.
      if (s.style === tr("Two-Page Table") && s.page && "13579".includes(s.page.slice(-1)) && s.col) col = col - s.col[1] - 1;
      say((col > 0 ? parts[col - 1] : parts.at(col)) ?? "");
    },
  },
  {
    id: "keyboard",
    label: mark("Braille keyboard"),
    key: "Alt+C",
    run() {
      announce(statusFields().keyboard ? mark("braille keyboard connected") : mark("braille keyboard not connected"));
    },
  },
];

// The shortcuts as kept: on or off, and each command's key (the defaults where none was changed).
function readingKeysOn() {
  return store.get("reading.enabled") !== "no";
}
function readingKeys() {
  const kept = store.json("reading.keys", {});
  const keys = {};
  // A kept key that is a menu command's (Alt+0, Grade 0, was one's default) gives way to it.
  for (const c of READING_COMMANDS) keys[c.id] = SHORTCUTS.has(kept[c.id]?.toLowerCase()) ? c.key : kept[c.id] ?? c.key;
  return keys;
}

// A key press as the dialog and the kept keys name it: the modifiers, then the key (ArrowDown as Down, a letter in
// upper case); "" for a modifier alone.
function comboOf(e) {
  const key = e.key;
  if (["Alt", "Control", "Shift", "Meta", "AltGraph"].includes(key)) return "";
  const parts = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Meta");
  parts.push(key.length === 1 ? key.toUpperCase() : key.replace(/^Arrow/, ""));
  return parts.join("+");
}

function buildReadingToolbar() {
  const bar = $("reading");
  bar.textContent = "";
  const keys = readingKeys();
  const on = readingKeysOn();
  for (const c of READING_COMMANDS) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = tr(c.label);
    if (on && keys[c.id]) {
      button.setAttribute("aria-keyshortcuts", keys[c.id]);
      button.title = `${tr(c.label)} (${keys[c.id]})`;
    }
    button.addEventListener("click", () => c.run());
    bar.append(button);
  }
  const keysButton = document.createElement("button");
  keysButton.type = "button";
  keysButton.textContent = tr("Reading keys...");
  keysButton.addEventListener("click", () => readingKeysDialog());
  bar.append(keysButton);
  // Web Serial needs the device given once: the braille keyboard's port is asked for here (spec B31).
  if ("serial" in navigator) {
    const cosmo = document.createElement("button");
    cosmo.type = "button";
    cosmo.textContent = tr("Braille keyboard...");
    cosmo.addEventListener("click", () => connectBrailleKeyboard());
    bar.append(cosmo);
  }
}

// The shortcuts, on every key press outside a dialog.
document.addEventListener("keydown", (e) => {
  if (!readingKeysOn() || e.target.closest("dialog")) return;
  const combo = comboOf(e);
  if (!combo || !(e.altKey || e.ctrlKey || e.metaKey)) return;
  const keys = readingKeys();
  const command = READING_COMMANDS.find((c) => keys[c.id] === combo);
  if (!command) return;
  e.preventDefault();
  e.stopPropagation();
  command.run();
});

// Why `combo` cannot be a reading key: a key alone types in the document, and a menu command's key is its own.
function keyProblem(combo) {
  if (!/^(Ctrl|Alt|Meta)\+/.test(combo)) return tr`${combo} needs Ctrl or Alt with it to be a shortcut.`;
  const command = SHORTCUTS.get(combo.toLowerCase());
  return command ? tr`${combo} is the key of a menu command (${plain(tr(command[2]))}); choose another.` : null;
}

// The Reading Keys dialog: the shortcuts on or off, and a field per command that takes the key pressed in it
// (Backspace or Delete clears it); Reset puts the defaults back.
async function readingKeysDialog() {
  const { dialog, form } = newDialog("Reading Keys", "reading-keys");
  const keys = readingKeys();
  const onRow = document.createElement("div");
  onRow.className = "row";
  const onBox = document.createElement("input");
  onBox.type = "checkbox";
  onBox.id = "reading-keys-on";
  onBox.checked = readingKeysOn();
  const onLabel = document.createElement("label");
  onLabel.htmlFor = onBox.id;
  onLabel.textContent = tr("Keyboard shortcuts on");
  onRow.append(onBox, onLabel);
  form.append(onRow);
  const note = document.createElement("p");
  note.id = "reading-keys-note";
  note.textContent = tr("To change a shortcut, move to its field and press the keys you want; Backspace clears it.");
  form.append(note);
  const grid = document.createElement("div");
  grid.className = "keys-table";
  const fields = new Map();
  for (const c of READING_COMMANDS) {
    const label = document.createElement("label");
    label.htmlFor = `reading-key-${c.id}`;
    label.textContent = tr(c.label);
    const field = document.createElement("input");
    field.type = "text";
    field.id = label.htmlFor;
    field.value = keys[c.id] ?? "";
    field.readOnly = true;
    field.setAttribute("aria-describedby", note.id);
    field.addEventListener("keydown", (e) => {
      if (e.key === "Tab") return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Backspace" || e.key === "Delete") {
        field.value = "";
        return;
      }
      if (e.key === "Escape") {
        dialog.close("cancel");
        return;
      }
      const combo = comboOf(e);
      if (combo) field.value = combo;
    });
    grid.append(label, field);
    fields.set(c.id, field);
  }
  form.append(grid);
  const buttons = document.createElement("div");
  buttons.className = "buttons";
  const reset = document.createElement("button");
  reset.type = "button";
  reset.textContent = tr("Reset to defaults");
  reset.addEventListener("click", () => {
    for (const c of READING_COMMANDS) fields.get(c.id).value = c.key;
  });
  const ok = document.createElement("button");
  ok.type = "submit";
  ok.className = "default";
  ok.textContent = tr("OK");
  const cancel = document.createElement("button");
  cancel.type = "button";
  cancel.textContent = tr("Cancel");
  cancel.addEventListener("click", () => dialog.close("cancel"));
  buttons.append(reset, ok, cancel);
  form.append(buttons);
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const chosen = {};
    const seen = new Map();
    for (const c of READING_COMMANDS) {
      const v = fields.get(c.id).value.trim();
      if (v && seen.has(v)) {
        await message(tr`${v} is used by both ${tr(seen.get(v))} and ${tr(c.label)}; change one of them.`);
        fields.get(c.id).focus();
        return;
      }
      const problem = v ? keyProblem(v) : null;
      if (problem) {
        await message(problem);
        fields.get(c.id).focus();
        return;
      }
      if (v) seen.set(v, c.label);
      chosen[c.id] = v;
    }
    store.set("reading.enabled", onBox.checked ? null : "no");
    store.set("reading.keys", JSON.stringify(chosen));
    buildReadingToolbar();
    dialog.close("ok");
  });
  $("dialogs").append(dialog);
  const closed = closedPromise(dialog);
  dialog.showModal();
  onBox.focus();
  await closed;
  editor.focus();
}

buildReadingToolbar();
