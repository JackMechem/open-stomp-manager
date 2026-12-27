# The Manager in the browser

The same Rust sources and the same interface as the desktop app, as a web page.

- `app/` compiles `../app/src-tauri/src/main.rs` to WebAssembly (`wasm32-wasip1-threads`).
- `shims/` stands in for the crates that need a computer (tauri, serialport, hidapi, midir, btleplug, reqwest): each
  has only what the Manager uses, and asks the page through `webhost`.
- `host/` is the page's side: threads and system calls (`worker.ts`), files (`fs.ts`, kept in the browser), the pedal
  (`devices.ts`), audio (`audio.ts`), and the row that connects a pedal (`Bar.tsx`).

Build it (once: `rustup target add wasm32-wasip1-threads`, and `pnpm install` in `../app`):

    node firmware.mjs     # copies of the newest firmware releases, which GitHub won't give to a page
    npm run build         # dist/
    npm run preview       # http://127.0.0.1:47813

open-stomp-site's build publishes it from this repository's main branch at <https://open-stomp.dev/app/>.

It needs Chrome, Edge or another Chromium browser: Firefox and Safari have no Web Serial for this. `public/sw.js` adds
the headers that shared memory needs, where the server can't. Its page for TONE3000 (`tone3000.html`) has to be one of
the redirect addresses in the Manager's TONE3000 settings.
