// Text recognition of a PDF's scanned pages, in a worker so the page stays live while a page is read (plan line D10):
// the module (pkg-ocr, bc-web-ocr, built with WebAssembly SIMD) and the two model files (models/), loaded at the first
// "load" message; then one "read" message for each page, answered with the page's words as JSON. A "picture" message
// gives the PDF of a picture file, which is then read as a scanned one (plan line D14). An "open" message keeps a PDF whose
// pages "draw" messages then give as PNG files (Save As PNG, plan line D24); neither needs the models.
import init, { load, page_count, page_png, picture_to_pdf, read_page } from "./pkg-ocr/bc_web_ocr.js";

let ready = null;
let drawn = null;

async function fetchBytes(path) {
  const response = await fetch(path);
  if (!response.ok) {
    throw new Error(`${path} was not found.`);
  }
  return new Uint8Array(await response.arrayBuffer());
}

self.onmessage = async (event) => {
  const { id, kind } = event.data;
  try {
    if (kind === "load") {
      ready ??= (async () => {
        await init();
        const [detection, recognition] = await Promise.all([fetchBytes("models/text-detection.onnx"), fetchBytes("models/text-recognition.onnx")]);
        load(detection, recognition);
      })();
      await ready;
      self.postMessage({ id, ok: true });
    } else if (kind === "read") {
      self.postMessage({ id, ok: true, words: read_page(event.data.bytes, event.data.page) });
    } else if (kind === "picture") {
      self.postMessage({ id, ok: true, pdf: picture_to_pdf(event.data.bytes) });
    } else if (kind === "open") {
      await init();
      drawn = event.data.bytes;
      self.postMessage({ id, ok: true, pages: page_count(drawn) });
    } else if (kind === "draw") {
      const png = page_png(drawn, event.data.page);
      self.postMessage({ id, ok: true, png }, [png.buffer]);
    }
  } catch (err) {
    if (kind === "load") {
      ready = null;
    }
    self.postMessage({ id, ok: false, error: String(err?.message ?? err) });
  }
};
