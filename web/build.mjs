// The Rust side as WebAssembly: dist-wasm/manager.wasm. Needs `rustup target add wasm32-wasip1-threads`.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { chrono } from "./chrono.mjs";
import { tokio } from "./tokio.mjs";

const web = dirname(fileURLToPath(import.meta.url));
chrono(web);
tokio(web);
execFileSync("cargo", ["build", "--release", "--target", "wasm32-wasip1-threads"], { cwd: web, stdio: "inherit" });
const from = join(web, "target/wasm32-wasip1-threads/release/open-stomp-manager-web.wasm");
// it must take the memory host/manager.ts makes, or the page wouldn't start
const module = new WebAssembly.Module(readFileSync(from));
const memory = new WebAssembly.Memory({ initial: 1024, maximum: 16384, shared: true });
const stubs = { env: { memory } };
for (const i of WebAssembly.Module.imports(module)) if (i.kind === "function") (stubs[i.module] ??= {})[i.name] = () => 0;
new WebAssembly.Instance(module, stubs);
mkdirSync(join(web, "dist-wasm"), { recursive: true });
copyFileSync(from, join(web, "dist-wasm/manager.wasm"));
console.log(`dist-wasm/manager.wasm: ${(statSync(from).size / 1e6).toFixed(1)} MB`);
