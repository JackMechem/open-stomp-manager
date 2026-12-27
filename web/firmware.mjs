// Copies of the newest stable and beta firmware releases for the page (public/firmware): GitHub doesn't let a web page
// download a release's files. The Manager checks each file's SHA-256 as on the desktop. GITHUB_TOKEN is used if set.
import { createHash } from "node:crypto";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const out = join(dirname(fileURLToPath(import.meta.url)), "public/firmware");
const get = async (url, api) => {
  const r = await fetch(url, { headers: api && process.env.GITHUB_TOKEN ? { authorization: `Bearer ${process.env.GITHUB_TOKEN}` } : {} });
  if (!r.ok) throw new Error(`${url}: ${r.status}`);
  return Buffer.from(await r.arrayBuffer());
};
const list = JSON.parse(await get("https://api.github.com/repos/JackMechem/open-stomp-firmware/releases?per_page=30", true)).filter((r) => !r.draft);
// (GitHub lists the newest first)
const chosen = [list.find((r) => !r.prerelease), list.find((r) => r.prerelease)].filter(Boolean);
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
for (const r of chosen) {
  const version = r.tag_name.replace(/^v/, "");
  const want = r.assets.filter((a) => [`open-stomp-${version}.json`, `open-stomp-${version}.bin`, `open-stomp-${version}.bin.sha256`].includes(a.name));
  const files = new Map();
  for (const a of want) files.set(a.name, await get(a.browser_download_url));
  const manifest = files.get(`open-stomp-${version}.json`);
  const bin = files.get(`open-stomp-${version}.bin`);
  if (!bin) throw new Error(`${r.tag_name} has no update file`);
  const sha = manifest && JSON.parse(manifest).sha256;
  if (sha && createHash("sha256").update(bin).digest("hex") !== sha) throw new Error(`${r.tag_name}: the file doesn't match its manifest`);
  for (const [name, b] of files) writeFileSync(join(out, name), b);
  console.log(r.tag_name, [...files.keys()].join(", "));
}
const keep = ({ tag_name, name, body, html_url, draft, prerelease, published_at, created_at, assets }) => ({
  tag_name, name, body, html_url, draft, prerelease, published_at, created_at,
  assets: assets.map(({ name, size, browser_download_url }) => ({ name, size, browser_download_url })),
});
writeFileSync(join(out, "releases.json"), JSON.stringify(chosen.map(keep)));
