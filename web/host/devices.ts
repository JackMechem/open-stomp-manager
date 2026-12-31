// The pedal, through the browser: Web Serial (Open Stomp over USB), WebHID (update mode), Web MIDI (SORAN's firmware)
// and Web Bluetooth. A page only gets at a device once the user has picked it in the browser's own list (`pick`);
// after that the browser remembers USB ones.

import { STREAMS, StreamWriter } from "./shared";

/* The browser's device APIs, as far as they are used here (TypeScript has no types for them). */
interface SerialPortLike extends EventTarget {
  connected?: boolean;
  readable: ReadableStream<Uint8Array> | null;
  writable: WritableStream<Uint8Array> | null;
  getInfo(): { usbVendorId?: number; usbProductId?: number };
  open(o: { baudRate: number; bufferSize: number }): Promise<void>;
  close(): Promise<void>;
  setSignals(s: { dataTerminalReady: boolean; requestToSend: boolean }): Promise<void>;
}
interface HidDevice extends EventTarget {
  vendorId: number;
  productId: number;
  productName: string;
  opened: boolean;
  open(): Promise<void>;
  close(): Promise<void>;
  sendReport(id: number, data: Uint8Array): Promise<void>;
}
interface BleChar extends EventTarget {
  value?: DataView;
  startNotifications(): Promise<unknown>;
  writeValueWithoutResponse(b: Uint8Array): Promise<void>;
}
interface BleDevice extends EventTarget {
  id: string;
  name?: string;
  gatt: { connected: boolean; connect(): Promise<{ getPrimaryService(s: string): Promise<{ getCharacteristic(c: string): Promise<BleChar> }> }>; disconnect(): void };
}
interface Nav {
  serial?: EventTarget & { getPorts(): Promise<SerialPortLike[]>; requestPort(o: unknown): Promise<SerialPortLike> };
  hid?: EventTarget & { getDevices(): Promise<HidDevice[]>; requestDevice(o: unknown): Promise<HidDevice[]> };
  bluetooth?: { requestDevice(o: unknown): Promise<BleDevice>; getDevices?(): Promise<BleDevice[]> };
}
const nav = navigator as unknown as Nav;

/** The Open Stomp firmware's USB ids (fw.rs IDS), and the update loader's (open-stomp-flash dfu.rs). */
const SERIAL_IDS = [
  { usbVendorId: 0x3962, usbProductId: 0x2000 },
  { usbVendorId: 0x1209, usbProductId: 0x0001 },
];
const UPDATE_ID = { vendorId: 0x9527, productId: 0xc157 };
const BLE_MIDI = "03b80e5a-ede8-4b33-a751-6ce34ec4c700";
const BLE_IO = "7772e5db-3868-4112-a1a9-f2669d106bf3";

export const can = { serial: !!nav.serial, hid: !!nav.hid, midi: "requestMIDIAccess" in navigator, ble: !!nav.bluetooth };

// ───────── streams to the Rust side (0 is the page's commands) ─────────

let bufs: SharedArrayBuffer[] = [];
const taken = new Set<number>();
export const useStreams = (s: SharedArrayBuffer[]) => (bufs = s);
function newStream(): [number, StreamWriter] {
  for (let i = 1; i < STREAMS; i++) {
    if (taken.has(i)) continue;
    taken.add(i);
    return [i, new StreamWriter(bufs[i])];
  }
  throw new Error("too many connections");
}
/** (kept a moment: the reader may still be about to see its end) */
const freeStream = (i: number) => void setTimeout(() => taken.delete(i), 3000);

// ───────── what the connect bar shows ─────────

const live = new Set<string>();
const listeners = new Set<() => void>();
export const onDevices = (f: () => void) => (listeners.add(f), () => void listeners.delete(f));
export const connected = () => live.size > 0;
let linkCount = 0;
export const links = () => linkCount;
function mark(what: string, on: boolean) {
  if (on) live.add(what);
  else live.delete(what);
  linkCount = live.size;
  listeners.forEach((f) => f());
}

// ───────── Bluetooth without Web Bluetooth (Firefox) ─────────
// The pedal is a Bluetooth MIDI device: once it is paired with the computer, the system lists it as a MIDI port. The
// Rust side speaks BLE-MIDI packets, so they are turned into MIDI messages here, and back.

/** (the same pedal's USB MIDI port is "Open Stomp custom firmware") */
const isBleMidi = (n: string | null) => /open stomp/i.test(n ?? "") && !/custom firmware/i.test(n ?? "");
const bleMidiOut = () => (can.ble || !midi ? [] : [...midi.outputs.values()].filter((p) => p.state === "connected" && isBleMidi(p.name)));
const bleMidiIn = (name: string | null) => [...(midi?.inputs.values() ?? [])].find((p) => p.state === "connected" && p.name === name) ?? [...(midi?.inputs.values() ?? [])].find((p) => p.state === "connected" && isBleMidi(p.name));
interface BleMidi {
  out: MIDIOutput;
  input: MIDIInput;
  stream: [number, StreamWriter];
  sysex: number[] | null;
}
const bleMidis = new Map<string, BleMidi>();

function dropBleMidi(id: string) {
  const m = bleMidis.get(id);
  if (!m) return;
  bleMidis.delete(id);
  m.input.onmidimessage = null;
  m.stream[1].end();
  freeStream(m.stream[0]);
  mark(`ble ${id}`, false);
}
async function openBleMidi(id: string) {
  const out = bleMidiOut().find((p) => p.id === id);
  const input = out && bleMidiIn(out.name);
  if (!out || !input) throw new Error("the pedal's Bluetooth MIDI port is gone");
  await out.open();
  await input.open();
  const stream = newStream();
  // a message as one BLE-MIDI packet: a header and a timestamp before each status byte
  input.onmidimessage = ({ data: d }) => {
    if (!d?.length) return;
    const whole = d[0] === 0xf0 && d[d.length - 1] === 0xf7;
    stream[1].push(new Uint8Array(whole ? [0x80, 0x80, ...d.subarray(0, -1), 0x80, 0xf7] : [0x80, 0x80, ...d]));
  };
  bleMidis.set(id, { out, input, stream, sysex: null });
  mark(`ble ${id}`, true);
}
/** A BLE-MIDI packet's SysEx, sent once it is whole (the pedal is only ever sent SysEx). */
function writeBleMidi(m: BleMidi, packet: Uint8Array) {
  let stamped = false;
  for (const b of packet.subarray(1)) {
    if (b < 0x80) {
      m.sysex?.push(b);
      stamped = false;
    } else if (!stamped) stamped = true; // a timestamp: the status byte is next
    else {
      stamped = false;
      if (b === 0xf0) m.sysex = [b];
      else if (b === 0xf7 && m.sysex) {
        m.out.send([...m.sysex, b]);
        m.sysex = null;
      }
    }
  }
}
/** Firefox on a Mac: it keeps the MIDI devices it found first, also after one has gone and come back. */
export const FROZEN_MIDI = !can.ble && /Macintosh.*Firefox/.test(navigator.userAgent);
const PAIR_FIRST = `Firefox can only use a Bluetooth pedal that is already connected to the computer as a MIDI device, and there is none. ${
  /mac/i.test(navigator.userAgent)
    ? "Open Audio MIDI Setup, choose Window > Show MIDI Studio, click the Bluetooth button and connect Open Stomp."
    : "Connect it in the computer's Bluetooth settings."
} Then restart Firefox and try again. In Chrome or Edge none of this is needed.`;
const STOCK_FIRST = "Firefox found no MIDI device, or wasn't allowed to use it. Plug in the pedal, restart Firefox, and try again.";

/** MIDIWeb, a browser app for iPhone and iPad: its own window for connecting Bluetooth MIDI devices
 *  (midiweb.app/developers; only from a tap). */
const midiweb = () => (window as { midiweb?: { bluetoothMIDIAvailable?: boolean; openBluetoothMIDI(): boolean } }).midiweb;

async function pairInMidiweb(say: (text: string) => void) {
  // (MIDI first: its permission question would keep the window from opening)
  if (!midi) {
    say("Waiting for permission to use MIDI…");
    await openMidi();
  }
  if (bleMidiOut().length) return;
  if (!midiweb()!.openBluetoothMIDI()) throw new Error("tap Bluetooth once more to open the list of Bluetooth devices");
  say("Connect Open Stomp in the list, then close it.");
  for (const end = Date.now() + 120000; !bleMidiOut().length; ) {
    if (Date.now() > end) {
      const names = [...midi!.outputs.values()].map((o) => o.name).join(", ");
      throw new Error(`the pedal didn't show up as a MIDI device (found: ${names || "none"})`);
    }
    await new Promise((ok) => setTimeout(ok, 500));
  }
}

/** For a click: what a refusal means. Firefox refuses without asking when the computer has no MIDI device at all
 *  (after 3 to 13 seconds), with the same error as when the user says no. */
async function askMidi(say: (text: string) => void, first: string) {
  say("Waiting for the browser's permission…");
  try {
    await openMidi();
  } catch (e) {
    if (can.ble || (e as Error).name !== "SecurityError") throw e;
    throw new Error(`${first} If Firefox did ask and it was refused, allow it this time.`);
  }
}

/** The system's MIDI ports. */
async function openMidi() {
  if (midi) return;
  midi = await navigator.requestMIDIAccess({ sysex: true });
  midi.addEventListener("statechange", () => {
    for (const [id, m] of bleMidis) if (m.out.state !== "connected" || m.input.state !== "connected") dropBleMidi(id);
  });
}

// ───────── picking ─────────

let midi: MIDIAccess | null = null;
interface Ble {
  device: BleDevice;
  /** What the Rust side is told it is called ("Open Stomp" is what it looks for). */
  name: string;
  io: BleChar | null;
  stream: [number, StreamWriter] | null;
  last: Promise<void>;
  tries?: number;
}
const bleDevices = new Map<string, Ble>();

function newBle(device: BleDevice): Ble {
  device.addEventListener("gattserverdisconnected", () => dropBle(device.id));
  return { device, name: device.name || "Open Stomp", io: null, stream: null, last: Promise.resolve() };
}

export const ANDROID = /android/i.test(navigator.userAgent);
const QUICK_TRIES = 12;
class Unheard extends Error {}

/** Chrome on Android can connect and then hear nothing: every answer reaches it and is dropped, so nothing ends.
 *  The pedal asks for a bigger packet size as Chrome does, and Chrome reads the services once for each; Android
 *  replaces its objects the second time, 1 to 4 ms after the first, and Chrome keeps the first ones
 *  (crbug.com/40452041). When its main thread is busy just then it gets the second ones, and all is well. So: a new
 *  toolbar colour and title each frame while the services are read (they take 1.2 s or more): a third to three
 *  quarters of the tries good, against one in ten; the rest are tried again. Few of them: hundreds of titles at once crash Chrome. Returns what stops it. */
function keepChromeBusy(): () => void {
  let meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
  const made = !meta;
  if (!meta) {
    meta = document.createElement("meta");
    meta.name = "theme-color";
    document.head.append(meta);
  }
  const m = meta;
  const [colour, title] = [m.content, document.title];
  let left = 90;
  let frame = 0;
  const next = () => {
    m.content = left % 2 ? "#000000" : "#ffffff";
    document.title = left % 2 ? `${title} ·` : title;
    if (--left > 0) frame = requestAnimationFrame(next);
  };
  const start = setTimeout(next, 900);
  return () => {
    clearTimeout(start);
    cancelAnimationFrame(frame);
    document.title = title;
    if (made) m.remove();
    else m.content = colour;
  };
}

/** Connect, and listen (on Android again, at once, when Chrome hears nothing: keepChromeBusy). */
async function attachBle(d: Ble, say: (text: string) => void = () => {}) {
  for (let i = 1; ; i++) {
    try {
      return await attachOnce(d, say);
    } catch (e) {
      if (!(e instanceof Unheard) || i === QUICK_TRIES) throw e;
      console.info(`Bluetooth: Chrome heard nothing, connecting again (${i})`);
      d.device.gatt.disconnect();
      const was = d.tries;
      await new Promise((ok) => setTimeout(ok, 300));
      if (d.tries !== was) throw new Error("another try took over");
    }
  }
}

/** Connect, and listen: what comes goes to the stream once the Rust side has opened one. */
async function attachOnce(d: Ble, say: (text: string) => void) {
  const mine = (d.tries = (d.tries ?? 0) + 1);
  // (each step has its own time, and says which it was: on Android any of them can take long, or never end)
  const step = async <T>(what: string, ms: number, p: Promise<T>): Promise<T> => {
    say(`${what}…`);
    const t = performance.now();
    const v = await Promise.race([p, later(ms, `no answer in ${ms / 1000} seconds while ${what[0].toLowerCase()}${what.slice(1)}`)]);
    console.info(`Bluetooth: ${what}: ${Math.round(performance.now() - t)} ms`);
    if (d.tries !== mine) throw new Error("another try took over");
    return v;
  };
  const server = await step("Connecting to the pedal", 30000, d.device.gatt.connect());
  const quiet = ANDROID ? keepChromeBusy() : () => {};
  const service = await step("Reading what the pedal offers", 30000, server.getPrimaryService(BLE_MIDI)).finally(quiet);
  const io = await step("Finding its MIDI connection", 15000, service.getCharacteristic(BLE_IO));
  io.addEventListener("characteristicvaluechanged", () => {
    const v = io.value;
    if (v && d.io === io) d.stream?.[1].push(new Uint8Array(v.buffer, v.byteOffset, v.byteLength));
  });
  const on = io.startNotifications();
  if (ANDROID) {
    // (it takes 50 to 70 ms when it works)
    on.catch(() => {});
    const heard = await Promise.race([on.then(() => true), new Promise<boolean>((ok) => setTimeout(() => ok(false), 700))]);
    if (d.tries !== mine) throw new Error("another try took over");
    if (!heard) throw new Unheard("Chrome connected but heard nothing from the pedal");
  } else await step("Turning on its messages", 20000, on);
  d.io = io;
}

/** Whether the pedal runs Open Stomp: it answers the tunnel's sync (fw_ble.rs, F0 7D 4F 53 09 01 F7). */
async function isOpenStomp(io: BleChar): Promise<boolean> {
  let seen = "";
  let found = () => {};
  const answer = new Promise<boolean>((ok) => (found = () => ok(true)));
  const got = () => {
    const v = io.value;
    // (the packets' own bytes, all 80 and up, can come anywhere in it)
    if (v) seen += [...new Uint8Array(v.buffer, v.byteOffset, v.byteLength)].filter((b) => b < 0x80).map((b) => String.fromCharCode(b)).join("");
    if (seen.includes("\x7dOS")) found();
  };
  io.addEventListener("characteristicvaluechanged", got);
  try {
    for (let i = 0; i < 3; i++) {
      await io.writeValueWithoutResponse(new Uint8Array([0x80, 0x80, 0xf0, 0x7d, 0x4f, 0x53, 0x09, 0x01, 0x80, 0xf7]));
      if (await Promise.race([answer, new Promise<boolean>((ok) => setTimeout(() => ok(false), 1500))])) return true;
    }
    return false;
  } finally {
    io.removeEventListener("characteristicvaluechanged", got);
  }
}

/** A pedal just picked: connected to here, so that what goes wrong can be said. Its name isn't gone by when it needn't
 *  be: Android may give none, or one it remembers from SORAN's firmware ("JME STOMPBOX"). */
async function greetBle(device: BleDevice, say: (text: string) => void) {
  const old = bleDevices.get(device.id);
  if (old?.stream) return;
  const d = old ?? newBle(device);
  for (let i = 1; !d.io; i++) {
    try {
      await attachBle(d, (t) => say(i === 1 ? t : `${t} (try ${i})`));
    } catch (e) {
      device.gatt.disconnect();
      d.io = null;
      if (i === 3)
        throw new Error(`${(e as Error).message.replace(/\.$/, "")}. Disconnect the pedal from other phones and computers, switch its Bluetooth off and on, then try again.`);
      await new Promise((ok) => setTimeout(ok, 800)); // (Android's first try often fails)
    }
  }
  say("Connected. Asking the pedal which firmware it runs…");
  if (await isOpenStomp(d.io)) {
    if (!/^open stomp/i.test(d.name) || isStock(d.name)) d.name = "Open Stomp"; // (its own name kept: build 178)
  } else if (!isStock(d.name)) {
    device.gatt.disconnect();
    throw new Error("connected, but the pedal didn't answer. Switch it off and on, then try again.");
  }
  bleDevices.set(device.id, d); // (from here the Rust side sees it)
}
function dropBle(id: string) {
  const d = bleDevices.get(id);
  if (!d) return;
  d.io = null;
  if (d.stream) {
    d.stream[1].end();
    freeStream(d.stream[0]);
    d.stream = null;
  }
  mark(`ble ${id}`, false);
}

export type Pick = "usb" | "bluetooth" | "update" | "stock";
/** From a click: the browser's list of devices. False when none was chosen. */
export async function pick(what: Pick, say: (text: string) => void): Promise<boolean> {
  try {
    if (what === "usb") await nav.serial!.requestPort({ filters: SERIAL_IDS });
    else if (what === "update") return (await nav.hid!.requestDevice({ filters: [UPDATE_ID] })).length > 0;
    else if (what === "stock") await askMidi(say, STOCK_FIRST);
    else if (!can.ble && midiweb()?.bluetoothMIDIAvailable) await pairInMidiweb(say);
    else if (!can.ble) {
      await askMidi(say, PAIR_FIRST);
      if (!bleMidiOut().length) throw new Error(PAIR_FIRST);
    }
    else await greetBle(await nav.bluetooth!.requestDevice({ filters: [{ services: [BLE_MIDI] }], optionalServices: [BLE_MIDI] }), say);
    return true;
  } catch (e) {
    if ((e as Error).name === "NotFoundError" || (e as Error).name === "AbortError") return false;
    throw e;
  }
}

/** What the browser remembers from earlier visits. */
export async function remember() {
  try {
    const p = await navigator.permissions.query({ name: "midi", sysex: true } as unknown as PermissionDescriptor);
    // (Firefox on a Mac lists the MIDI devices once, the first time a page uses MIDI, until it is restarted: not before
    // a click there, so a pedal connected in MIDI Studio by then is in the list)
    if (p.state === "granted" && !FROZEN_MIDI) await openMidi();
  } catch {
    // (asked for when it is needed)
  }
  try {
    for (const d of (await nav.bluetooth?.getDevices?.()) ?? []) bleDevices.set(d.id, newBle(d));
  } catch {
    // (not in this browser)
  }
}

// ───────── the Rust side's questions ─────────

const ids = new Map<object, string>();
let count = 0;
/** One name per device object, as long as the page is open. */
function idOf(o: object, what: string) {
  let n = ids.get(o);
  if (!n) ids.set(o, (n = `${what}${count++ ? ` ${count}` : ""}`));
  return n;
}

const serials = new Map<number, { port: SerialPortLike; writer: WritableStreamDefaultWriter<Uint8Array>; stop: () => Promise<void> }>();
const hids = new Map<number, { device: HidDevice; stop: () => void }>();
const midis = new Map<number, { input: MIDIInput; stop: () => void }>();

const ports = async () => (await nav.serial?.getPorts())?.filter((p) => p.connected !== false) ?? [];
const pedalsInUpdate = async () => (await nav.hid?.getDevices())?.filter((d) => d.vendorId === UPDATE_ID.vendorId && d.productId === UPDATE_ID.productId) ?? [];
/** A USB pedal picked on an earlier visit is plugged in: it is opened without asking. */
export const remembersUsb = async () => (await ports().catch(() => [])).length > 0;
/** A pedal over Bluetooth that was picked before: it is connected to again without asking. */
export const canReturn = () => bleDevices.size > 0 || bleMidiOut().length > 0;
const isStock = (n: string | null) => /JME|SORAN|STOMPBOX/i.test(n ?? "");

const later = (ms: number, why: string) => new Promise<never>((_, no) => setTimeout(() => no(new Error(why)), ms));

/* eslint-disable @typescript-eslint/no-explicit-any */
export const deviceOps: Record<string, (a: any, data: Uint8Array) => Promise<unknown>> = {
  async serial_list() {
    return (await ports()).map((p) => ({ name: idOf(p, "USB"), vid: p.getInfo().usbVendorId, pid: p.getInfo().usbProductId }));
  },
  async serial_open({ name, baud }) {
    const port = (await ports()).find((p) => idOf(p, "USB") === name);
    if (!port) throw new Error("the pedal was unplugged");
    await port.open({ baudRate: baud, bufferSize: 65536 });
    try {
      // (the firmware only sends while DTR is up)
      await port.setSignals({ dataTerminalReady: true, requestToSend: true });
      const [id, out] = newStream();
      const reader = port.readable!.getReader();
      const reading = (async () => {
        try {
          for (;;) {
            const { value, done } = await reader.read();
            if (done) break;
            out.push(value);
          }
        } catch {
          // (unplugged)
        }
        reader.releaseLock();
        out.end();
        mark(`usb ${id}`, false);
      })();
      const writer = port.writable!.getWriter();
      const stop = async () => {
        await reader.cancel().catch(() => {});
        await reading;
        await writer.abort().catch(() => {});
        writer.releaseLock();
        await port.close().catch(() => {});
        freeStream(id);
      };
      serials.set(id, { port, writer, stop });
      mark(`usb ${id}`, true);
      return id;
    } catch (e) {
      await port.close().catch(() => {});
      throw e;
    }
  },
  async serial_write(id: number, data) {
    const s = serials.get(id);
    if (!s) throw new Error("the pedal is not connected");
    await Promise.race([s.writer.write(data), later(5000, "the pedal took nothing for 5 seconds")]);
  },
  async serial_close(id: number) {
    const s = serials.get(id);
    serials.delete(id);
    await s?.stop();
  },

  async hid_list() {
    return (await pedalsInUpdate()).map((d) => ({ name: idOf(d, "Update mode"), vid: d.vendorId, pid: d.productId }));
  },
  async hid_open(name: string) {
    const device = (await pedalsInUpdate()).find((d) => idOf(d, "Update mode") === name);
    if (!device) throw new Error("the pedal was unplugged");
    if (!device.opened) await device.open();
    const [id, out] = newStream();
    const got = (e: Event) => {
      const d = (e as Event & { data: DataView }).data;
      out.push(new Uint8Array(d.buffer, d.byteOffset, d.byteLength));
    };
    const gone = (e: Event) => (e as Event & { device: HidDevice }).device === device && out.end();
    device.addEventListener("inputreport", got);
    nav.hid!.addEventListener("disconnect", gone);
    const stop = () => {
      device.removeEventListener("inputreport", got);
      nav.hid!.removeEventListener("disconnect", gone);
      out.end();
      freeStream(id);
    };
    hids.set(id, { device, stop });
    return id;
  },
  async hid_write(id: number, data) {
    const h = hids.get(id);
    if (!h) throw new Error("the pedal is not connected");
    await h.device.sendReport(data[0], data.slice(1));
  },
  async hid_close(id: number) {
    const h = hids.get(id);
    hids.delete(id);
    h?.stop();
    await h?.device.close().catch(() => {});
  },

  async midi_list(kind: "in" | "out") {
    if (!midi) return [];
    const list = [...(kind === "in" ? midi.inputs : midi.outputs).values()];
    return (list as MIDIPort[]).filter((p) => p.state === "connected").map((p) => ({ id: p.id, name: p.name ?? "" }));
  },
  async midi_in_open(id: string) {
    const input = midi?.inputs.get(id);
    if (!input) throw new Error("the MIDI port is gone");
    const [n, out] = newStream();
    input.onmidimessage = (e) => e.data && out.push(e.data);
    await input.open();
    midis.set(n, {
      input,
      stop: () => {
        input.onmidimessage = null;
        out.end();
        freeStream(n);
      },
    });
    if (isStock(input.name)) mark(`midi ${n}`, true);
    return n;
  },
  async midi_in_close(n: number) {
    const m = midis.get(n);
    midis.delete(n);
    m?.stop();
    mark(`midi ${n}`, false);
    await m?.input.close();
  },
  async midi_out_open(id: string) {
    if (!midi?.outputs.get(id)) throw new Error("the MIDI port is gone");
    await midi.outputs.get(id)!.open();
  },
  async midi_send(id: string, data) {
    const out = midi?.outputs.get(id);
    if (!out || out.state !== "connected") throw new Error("the MIDI port is gone");
    out.send(data);
  },

  async ble_available() {
    return can.ble || can.midi;
  },
  async ble_list() {
    return [
      ...[...bleDevices.values()].map((d) => ({ id: d.device.id, name: d.name, connected: !!d.stream })),
      ...bleMidiOut().map((p) => ({ id: p.id, name: "Open Stomp", connected: bleMidis.has(p.id) })),
    ];
  },
  async ble_connect(id: string) {
    if (!can.ble) return openBleMidi(id);
    const d = bleDevices.get(id);
    if (!d) throw new Error("pick the pedal again");
    const go = (async () => {
      if (!d.io) await attachBle(d);
      d.stream = newStream();
      mark(`ble ${id}`, true);
    })();
    try {
      await Promise.race([go, later(14000, "timed out")]);
    } catch (e) {
      d.tries = (d.tries ?? 0) + 1; // (a try still under way ends)
      d.device.gatt.disconnect();
      dropBle(id);
      throw e;
    }
  },
  async ble_notify(id: string) {
    const s = bleDevices.get(id)?.stream ?? bleMidis.get(id)?.stream;
    if (!s) throw new Error("not connected");
    return s[0];
  },
  /** (the browser doesn't say what size was agreed on: the smallest every link has) */
  async ble_mtu() {
    return 23;
  },
  async ble_write(id: string, data) {
    const m = bleMidis.get(id);
    if (m) return writeBleMidi(m, data);
    const d = bleDevices.get(id);
    if (!d?.io) throw new Error("not connected");
    // (one at a time: the browser refuses a write while another is on its way)
    d.last = d.last.catch(() => {}).then(() => d.io?.writeValueWithoutResponse(data));
    await d.last;
  },
  async ble_disconnect(id: string) {
    bleDevices.get(id)?.device.gatt.disconnect();
    dropBle(id);
    dropBleMidi(id);
  },
};

/** Let go of everything (the page is closing). */
export function letGo() {
  for (const d of bleDevices.values()) d.device.gatt.disconnect();
}
