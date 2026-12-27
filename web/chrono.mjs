// A copy of chrono (target/chrono) whose Local time zone asks the browser: chrono itself takes this target as UTC.
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const VERSION = "0.4.45";
export function chrono(web) {
  const out = join(web, "target", "chrono");
  const mark = join(out, "VERSION");
  if (existsSync(mark) && readFileSync(mark, "utf8") === VERSION) return;
  const src = join(process.env.CARGO_HOME ?? join(homedir(), ".cargo"), "registry", "src");
  const find = () => existsSync(src) && readdirSync(src).map((d) => join(src, d, `chrono-${VERSION}`)).find(existsSync);
  // (the desktop app's lock file has it too)
  if (!find()) execFileSync("cargo", ["fetch", "--locked"], { cwd: join(web, ".."), stdio: "inherit" });
  const from = find();
  if (!from) throw new Error(`chrono ${VERSION} isn't in cargo's registry: does ../Cargo.lock have another version?`);
  rmSync(out, { recursive: true, force: true });
  cpSync(from, out, { recursive: true });
  const f = join(out, "src/offset/local/mod.rs");
  let s = readFileSync(f, "utf8");
  const put = (name, arg, secs) => {
    const re = new RegExp(`(pub\\(super\\) fn ${name}\\(\\s*)_${arg}: &NaiveDateTime,\\s*\\) -> MappedLocalTime<FixedOffset> \\{\\s*MappedLocalTime::Single\\(FixedOffset::east_opt\\(0\\)\\.unwrap\\(\\)\\)`);
    if (!re.test(s)) throw new Error(`chrono ${VERSION}: ${name} isn't where it was`);
    s = s.replace(re, `$1${arg}: &NaiveDateTime,\n    ) -> MappedLocalTime<FixedOffset> {\n        MappedLocalTime::Single(zone(${arg}, ${secs}))`);
  };
  put("offset_from_utc_datetime", "utc_time", 0);
  put("offset_from_local_datetime", "local_time", 1);
  s = s.replace(
    "    use crate::{FixedOffset, MappedLocalTime, NaiveDateTime};\n",
    `    use crate::{FixedOffset, MappedLocalTime, NaiveDateTime};

    #[link(wasm_import_module = "stomp_host")]
    unsafe extern "C" {
        /// Seconds east of UTC at \`secs\` (since 1970; \`local\`: as a clock there shows it).
        fn utc_offset(secs: f64, local: i32) -> i32;
    }
    fn zone(t: &NaiveDateTime, local: i32) -> FixedOffset {
        // SAFETY: plain numbers in and out.
        let s = unsafe { utc_offset(t.and_utc().timestamp() as f64, local) };
        FixedOffset::east_opt(s).unwrap_or_else(|| FixedOffset::east_opt(0).unwrap())
    }
`,
  );
  // (chrono forbids unsafe on targets that don't need it)
  const lib = join(out, "src/lib.rs");
  writeFileSync(lib, readFileSync(lib, "utf8").replace(/#!\[cfg_attr\([^\]]*forbid\(unsafe_code\)\)\]\n?/g, "").replace(/#!\[(deny|forbid)\([a-z_, ]*unsafe[a-z_, ]*\)\]\n?/g, ""));
  writeFileSync(f, s);
  writeFileSync(mark, VERSION);
}
