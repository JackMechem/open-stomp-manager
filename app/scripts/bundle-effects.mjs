// The offline copy of the effects library (src-tauri/fx_library.rs): the stable index and its module files, downloaded
// into src-tauri/effects/, which the app's resources include. Runs before `tauri build` (tauri.conf.json
// beforeBuildCommand). Each file must match the index's SHA-256. Without a network, or before the library's stable
// index exists, it leaves an empty copy and the build goes on: the app then needs the network to list the library.
//
//   node scripts/bundle-effects.mjs [--url <stable index URL>]
// STOMP_EFFECTS_BUNDLE_URL also sets the URL; STOMP_EFFECTS_BUNDLE=0 skips the download (an empty copy).

import { createHash } from "node:crypto";
import { mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const DEFAULT_URL = "https://jackmechem.github.io/open-stomp-effects/stable/index.json";
const OUT = join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri", "effects");
const EMPTY = { format: 1, channel: "stable", effects: [] };
const NAME = /^[a-z0-9][a-z0-9._-]*\.osfx$/;
const MAX_MODULE = 64 * 1024;

const arg = process.argv.indexOf("--url");
const url = arg > 0 ? process.argv[arg + 1] : process.env.STOMP_EFFECTS_BUNDLE_URL || DEFAULT_URL;

function clean() {
  mkdirSync(OUT, { recursive: true });
  for (const f of readdirSync(OUT)) rmSync(join(OUT, f), { force: true, recursive: true });
}

function writeIndex(index) {
  writeFileSync(join(OUT, "index.json"), JSON.stringify(index, null, 1) + "\n");
}

async function get(u) {
  const r = await fetch(u, { signal: AbortSignal.timeout(20000) });
  if (!r.ok) throw new Error(`${u}: ${r.status} ${r.statusText}`);
  return Buffer.from(await r.arrayBuffer());
}

async function main() {
  clean();
  if (process.env.STOMP_EFFECTS_BUNDLE === "0") {
    writeIndex(EMPTY);
    console.log("effects library: not bundled (STOMP_EFFECTS_BUNDLE=0)");
    return;
  }
  let index;
  try {
    index = JSON.parse((await get(url)).toString("utf8"));
    if (index.format !== 1 || !Array.isArray(index.effects)) throw new Error(`${url}: not an index this Manager reads`);
  } catch (e) {
    writeIndex(EMPTY);
    console.warn(`effects library: no offline copy bundled (${e.cause?.message ?? e.message})`);
    return;
  }
  const base = new URL(".", url);
  const kept = [];
  for (const e of index.effects) {
    try {
      if (typeof e.file !== "string" || !NAME.test(e.file)) throw new Error(`file name ${e.file}`);
      const fileUrl = typeof e.url === "string" && e.url.startsWith("https://") ? e.url : new URL(e.file, base).href;
      const bytes = await get(fileUrl);
      if (bytes.length > MAX_MODULE) throw new Error(`${e.file}: too big`);
      const sha = createHash("sha256").update(bytes).digest("hex");
      if (sha !== e.sha256) throw new Error(`${e.file}: doesn't match the index's SHA-256`);
      writeFileSync(join(OUT, e.file), bytes);
      kept.push(e);
    } catch (err) {
      // (an index whose files can't all be had: bundle none rather than part of it)
      clean();
      writeIndex(EMPTY);
      console.warn(`effects library: no offline copy bundled (${err.message})`);
      return;
    }
  }
  writeIndex({ ...index, effects: kept });
  console.log(`effects library: ${kept.length} effect${kept.length === 1 ? "" : "s"} bundled from ${url}`);
}

main().catch((e) => {
  // never fail the build over the offline copy
  try {
    clean();
    writeIndex(EMPTY);
  } catch {}
  console.warn(`effects library: no offline copy bundled (${e.message})`);
});
