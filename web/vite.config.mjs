import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

// (the packages are the desktop app's: ../app/node_modules)
const here = dirname(fileURLToPath(import.meta.url));
const app = join(here, "..", "app");
const react = (await import(createRequire(join(app, "package.json")).resolve("@vitejs/plugin-react"))).default;

const headers = { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "credentialless" };
// the desktop Manager's TONE3000 address: from there the TONE3000 page works without telling TONE3000 another one
const server = { host: "127.0.0.1", port: 47813, strictPort: true, headers };
const callback = {
  name: "tone3000-callback",
  configureServer: (s) => void s.middlewares.use(back),
  configurePreviewServer: (s) => void s.middlewares.use(back),
};
const back = (q, _, next) => {
  if (q.url.startsWith("/callback")) q.url = q.url.replace("/callback", "/tone3000.html");
  next();
};

export default {
  root: here,
  base: "./",
  clearScreen: false,
  plugins: [callback, react()],
  // (what the app's own code shows only here)
  define: { "import.meta.env.VITE_WEB": "true" },
  resolve: {
    alias: [
      { find: /^@tauri-apps\/.*/, replacement: join(here, "host/tauri.ts") },
      { find: /^(react|react-dom|@phosphor-icons\/react)(\/.*)?$/, replacement: join(app, "node_modules") + "/$1$2" },
    ],
  },
  // (a file is read once it is written whole: caught while still empty, it stayed so until the next change)
  server: { ...server, fs: { allow: [join(here, "..")] }, watch: { awaitWriteFinish: { stabilityThreshold: 150, pollInterval: 30 } } },
  preview: server,
  worker: { format: "es" },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
};
