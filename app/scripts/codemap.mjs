// What a firmware build's code space holds, for Pedal Settings › Storage › Firmware: app/src/fwCodeMap.json, from the
// linker's map. After a firmware release: node scripts/codemap.mjs <firmware>/build-N/v7-ui.map N
import { readFileSync, writeFileSync } from "node:fs";

const [file, build] = process.argv.slice(2);
if (!file || !Number(build)) throw new Error("usage: codemap.mjs <v7-ui.map> <build number>");
let map = readFileSync(file, "utf8");
map = map.slice(map.indexOf("Linker script and memory map"));

const CODE = 0x3f000, RES = 0x40000;
const symbol = (n) => parseInt(map.match(new RegExp(`0x([0-9a-f]+)\\s+${n} =`))[1], 16);
const obj = (...l) => new RegExp(`(^|\\()(${l.join("|")})\\.o\\)?$`);
const GROUPS = {
  code: [
    ["Controls, Menus and Presets", obj("main", "presets", "slots", "flash", "power", "adc")],
    ["Screens", obj("ui", "ui_.*", "lcd", "lcd_text", "tuner_ui")],
    ["Sound", /libdsp\.a|\(audio\.o\)/],
    ["USB and Bluetooth", /libusb\.a|usb_descriptors|\(ble\.o\)/],
    ["Effects System", obj("fxstore", "modfx", "fxmods", "shell.*")],
  ],
  resources: [
    ["Menu Text, Settings and Commands", obj("main")],
    ["Experimental Shell (packed)", obj("ui_home_custom.*", "ui_custom.*", "newui.*")],
    ["Built-in Effects (packed)", obj("fxpack")],
    ["Fonts", obj("lcd_text")],
    ["Screens", obj("ui", "tuner_ui")],
  ],
};
const sums = { code: {}, resources: {} };
let section = "";
for (const line of map.split("\n")) {
  section = line.match(/^(\.\w+)(\s|$)/)?.[1] ?? section;
  const m = line.match(/^ (?:\.\S+|COMMON)?\s+0x[0-9a-f]+\s+0x([0-9a-f]+)\s+(\S.*)$/);
  const area = { ".vectors": "code", ".text": "code", ".init_array": "code", ".data": "code", ".res": "resources" }[section];
  if (!m || !area) continue;
  const name = m[2].split("/").pop();
  const group = GROUPS[area].find(([, re]) => re.test(name))?.[0] ?? "Everything Else";
  sums[area][group] = (sums[area][group] ?? 0) + parseInt(m[1], 16);
}
const effects = symbol("__modcode_start");
const used = { code: symbol("__image_end"), resources: Number(map.match(/^\.res\s+0x[0-9a-f]+\s+0x([0-9a-f]+)/m)[1] && parseInt(map.match(/^\.res\s+0x[0-9a-f]+\s+0x([0-9a-f]+)/m)[1], 16)) };
const parts = (a) => {
  const l = Object.entries(sums[a]).filter(([n]) => n !== "Everything Else").sort((x, y) => y[1] - x[1]);
  return [...l, ["Everything Else", used[a] - l.reduce((n, x) => n + x[1], 0)]].filter(([, n]) => n > 0).map(([name, bytes]) => ({ name, bytes }));
};
const out = {
  build: Number(build),
  code: { size: CODE, used: used.code, effects: CODE - effects, parts: parts("code") },
  resources: { size: RES, used: used.resources, parts: parts("resources") },
};
writeFileSync(new URL("../src/fwCodeMap.json", import.meta.url), JSON.stringify(out, null, 2) + "\n");
console.log(JSON.stringify(out, null, 1));
