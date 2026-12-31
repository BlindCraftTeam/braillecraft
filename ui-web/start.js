// Starts the page. A browser keeps a site's files for a while without asking the server for newer ones, so after an
// update files of two versions could come together, and the core then does not start. The files the page starts with
// are asked for again here (the server answers in a few bytes when nothing changed), then app.js is loaded. A page or
// a style sheet that was kept from an earlier version is loaded again, once.
const text = async (path, cache) => (await fetch(path, { cache })).text();
const AGAIN = "braillecraft.loadedAgain";

async function renewed(path) {
  const kept = await text(path, "force-cache");
  return kept !== (await text(path, "no-cache"));
}

// Whether a page or style sheet kept from an earlier version is to be loaded again: once, not again and again on a
// server that gives a page with something new in it each time.
async function loadAgain() {
  await Promise.all(["app.js", "tables.js"].map((path) => fetch(path, { cache: "no-cache" })));
  const old = (await Promise.all([location.pathname + location.search, "style.css"].map(renewed))).some(Boolean);
  if (!old || sessionStorage.getItem(AGAIN)) {
    sessionStorage.removeItem(AGAIN);
    return false;
  }
  sessionStorage.setItem(AGAIN, "yes");
  return true;
}

// Without an answer from the server the page starts with the files the browser kept.
if (await loadAgain().catch(() => false)) location.reload();
else await import("./app.js");
