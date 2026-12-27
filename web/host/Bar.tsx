// What only the web page needs: the row that connects a pedal (a browser shows its own list of devices, and only after
// a click), and the page's "folders".

import { useEffect, useState, useSyncExternalStore } from "react";
import { DownloadSimpleIcon, TrashIcon, UploadSimpleIcon } from "@phosphor-icons/react";
import { can, links, onDevices, pick, type Pick } from "./devices";
import { download, listFolder, onFiles, putFile, removeTree } from "./fs";
import { open } from "./tauri";
import { getFile } from "./fs";
import { emit, on, onShowFolder } from "./manager";
import "./Bar.css";

/** Picked, and now the Rust side's to open. */
const WAITING = "Opening the connection…";

const CHOICES: { what: Pick; label: string; title: string; there: boolean }[] = [
  { what: "usb", label: "USB", title: "A pedal running Open Stomp, on its USB cable", there: can.serial },
  { what: "bluetooth", label: "Bluetooth", title: "A pedal running Open Stomp, over Bluetooth", there: can.ble || can.midi },
  { what: "stock", label: "SORAN Firmware", title: "A pedal still on SORAN's own firmware, on its USB cable", there: can.midi },
  { what: "update", label: "Update Mode", title: "A pedal in update mode (turned on with both footswitches held), to install firmware", there: can.hid },
];

/** Is the Install page waiting for, or looking at, a pedal in update mode? */
function useUpdateDevice() {
  const [there, set] = useState(false);
  useEffect(() => on("install-device", (e) => set((e.payload as { state?: string } | null)?.state === "one" || (e.payload as { state?: string } | null)?.state === "busy")), []);
  return there;
}

export function ConnectBar() {
  const count = useSyncExternalStore(onDevices, links);
  const update = useUpdateDevice();
  const [note, setNote] = useState<string | null>(null);
  useEffect(() => setNote(null), [count]);
  useEffect(() => {
    if (note !== WAITING) return;
    const t = setTimeout(() => setNote("The pedal hasn't connected. Check that no other program or device is using it, reload this page and try again."), 20000);
    return () => clearTimeout(t);
  }, [note]);
  if (count > 0 || update) return null;
  const go = async (what: Pick) => {
    setNote(null);
    try {
      const got = await pick(what, setNote);
      if (!got) setNote("No pedal was chosen. If yours isn't listed, check its cable and close other programs that use it.");
      else setNote(what === "update" ? "The pedal can be used on the Install page now." : what === "stock" ? "Looking for the pedal…" : WAITING);
    } catch (e) {
      setNote(`That didn't work: ${(e as Error).message}`);
    }
  };
  return (
    <div className="web-bar">
      <strong>Connect a pedal</strong>
      {CHOICES.filter((c) => c.there).map((c) => (
        <button key={c.what} className={`button button-small ${c.what === "usb" ? "button-primary" : ""}`} title={c.title} onClick={() => void go(c.what)}>
          {c.label}
        </button>
      ))}
      <span className="web-bar-note" role="status">
        {note}
      </span>
    </div>
  );
}

const size = (n: number) => (n >= 1 << 20 ? `${(n / (1 << 20)).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);

/** A folder of the desktop app's, as a list: its files are in the browser's storage. */
export function FolderDialog() {
  const [dir, setDir] = useState<string | null>(null);
  const [, again] = useState(0);
  useEffect(() => void onShowFolder(setDir), []);
  useEffect(() => onFiles(() => again((n) => n + 1)), []);
  useEffect(() => {
    if (!dir) return;
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setDir(null);
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [dir]);
  if (!dir) return null;
  const files = listFolder(dir);
  const add = async () => {
    const got = await open({ multiple: true });
    for (const p of got ?? []) putFile(`${dir}/${p.split("/").pop()}`, getFile(p)!);
    emit("web-files", dir);
  };
  return (
    <div className="web-dialog-back" onClick={(e) => e.target === e.currentTarget && setDir(null)}>
      <div className="web-dialog" role="dialog" aria-modal="true" aria-label={dir.slice(1)}>
        <h2>{dir.split("/").pop()}</h2>
        <p>These files are kept in this browser. Clearing the site's data deletes them, so download the ones you want to keep.</p>
        <ul>
          {files.map((f) => (
            <li key={f.path}>
              <span className="web-file">{f.name}</span>
              <span className="web-file-size">{size(f.size)}</span>
              <button className="icon-button" title="Download" aria-label={`Download ${f.name}`} onClick={() => download(f.path)}>
                <DownloadSimpleIcon size={16} />
              </button>
              <button className="icon-button" title="Delete from this browser" aria-label={`Delete ${f.name}`} onClick={() => window.confirm(`Delete ${f.name} from this browser?`) && removeTree(f.path)}>
                <TrashIcon size={16} />
              </button>
            </li>
          ))}
          {!files.length && <li className="web-none">No files yet.</li>}
        </ul>
        <div className="web-dialog-buttons">
          <button className="button" onClick={() => void add()}>
            <UploadSimpleIcon size={16} /> Add Files…
          </button>
          <button className="button button-primary" autoFocus onClick={() => setDir(null)}>
            Close
          </button>
        </div>
      </div>
    </div>
  );
}
