// A copy of tokio (target/tokio) whose waiting threads can be woken. Tokio goes by `target_feature = "atomics"`, which
// stable Rust doesn't tell for wasm32-wasip1-threads: taking it for a target without threads, it slept until its next
// timer instead, and the Bluetooth link (its timer: 1 s) saw everything up to a second late.
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

export function tokio(web) {
  // (the version the desktop app has)
  const VERSION = /name = "tokio"\nversion = "([^"]+)"/.exec(readFileSync(join(web, "..", "Cargo.lock"), "utf8").replaceAll("\r", ""))?.[1];
  const out = join(web, "target", "tokio");
  const mark = join(out, "VERSION");
  if (existsSync(mark) && readFileSync(mark, "utf8") === VERSION) return;
  const src = join(process.env.CARGO_HOME ?? join(homedir(), ".cargo"), "registry", "src");
  const find = () => existsSync(src) && readdirSync(src).map((d) => join(src, d, `tokio-${VERSION}`)).find(existsSync);
  if (!find()) execFileSync("cargo", ["fetch", "--locked"], { cwd: join(web, ".."), stdio: "inherit" });
  const from = find();
  if (!from) throw new Error(`tokio ${VERSION} isn't in cargo's registry`);
  rmSync(out, { recursive: true, force: true });
  cpSync(from, out, { recursive: true });
  const f = join(out, "src/runtime/park.rs");
  const s = readFileSync(f, "utf8");
  // the two arms in park_timeout: wait on the condvar, or sleep
  const re = /(target_family = "wasm",\s*)not\(target_feature = "atomics"\)/g;
  if (s.match(re)?.length !== 2) throw new Error(`tokio ${VERSION}: park_timeout isn't as it was`);
  writeFileSync(f, s.replace(re, "$1not(target_os = \"wasi\")"));
  writeFileSync(mark, VERSION);
}
