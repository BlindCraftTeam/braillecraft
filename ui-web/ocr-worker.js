// Text recognition of a PDF's scanned pages, in a worker so the page stays live while a page is read (plan line D10):
// the module (pkg-ocr, bc-web-ocr, built with WebAssembly SIMD) and the two model files (models/), loaded at the first
// "load" message; then one "read" message for each page, answered with the page's words as JSON.
import init, { load, read_page } from "./pkg-ocr/bc_web_ocr.js";

let ready = null;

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
    }
  } catch (err) {
    if (kind === "load") {
      ready = null;
    }
    self.postMessage({ id, ok: false, error: String(err?.message ?? err) });
  }
};
