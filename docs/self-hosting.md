# Hosting the web version

The web version is a folder of plain files. Any web server can give them out; no program runs on the server and there
is no database. Documents stay in the reader's browser: nothing is uploaded.

## The easy way

Each release has `BrailleCraft-web-VERSION.zip` on its page. Unpack it into a folder your web server gives out. That is
all.

## Three things the server must do

1. **Use https**, or `localhost` for a trial. Browsers give the clipboard, the braille keyboard and embossing over a
   cable only to a page that came over https.
2. **Send `.wasm` files as `application/wasm`.** Most servers do.
3. **Compress.** The tables and the program become much smaller with gzip or brotli.

It can be in a folder of a site, such as `https://example.org/braille/`; the page names its files from where it is.

An example for nginx, inside a `server` block that already has https:

```nginx
location /braille/ {
    root /srv/www;
    gzip on;
    gzip_types application/wasm text/plain text/css application/javascript application/json font/ttf;
    add_header Cache-Control "no-cache";
}
```

`no-cache` lets the browser keep the files but ask each time whether they changed, so readers get an update at once.

## Try it on your own computer

In the unpacked folder:

```bash
python3 -m http.server 8000
```

Then open <http://localhost:8000>. Opening `index.html` as a file does not work, as browsers do not let such a page
load the program.

## Updating

Unpack the new release over the old files, or into a new folder that takes the old one's place, which also clears
files that are gone. The readers' settings and autosaved documents are in their browsers and stay.

## Building it yourself

The "Web build" step in `.github/workflows/build.yml` has every command, and is what makes the release. It needs Rust's
web target and wasm-bindgen, in the version `crates/bc-web/Cargo.toml` names:

```bash
rustup target add wasm32-unknown-unknown
```

```bash
cargo install wasm-bindgen-cli --version 0.2.129 --locked
```

Then, for the program itself:

```bash
cargo build --profile web -p bc-web --target wasm32-unknown-unknown
```

```bash
wasm-bindgen --target web --no-typescript --out-dir site/pkg target/wasm32-unknown-unknown/web/bc_web.wasm
```

That step of the workflow then builds two more parts, for scanned pages and for InDesign files, and copies the page,
fonts, tables, templates, embossers, samples and help into `site`.
