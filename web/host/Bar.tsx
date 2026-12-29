// The page's "folders".

import { useEffect, useState } from "react";
import { DownloadSimpleIcon, TrashIcon, UploadSimpleIcon } from "@phosphor-icons/react";
import { download, listFolder, onFiles, putFile, removeTree } from "./fs";
import { open } from "./tauri";
import { getFile } from "./fs";
import { emit, onShowFolder } from "./manager";
import "./Bar.css";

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
