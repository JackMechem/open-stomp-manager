// Stands in for the @tauri-apps packages the app's code imports (vite.config.ts): commands and events, joining paths,
// and the file dialogs, which are the browser's.

import { expectSave, putFile } from "./fs";
import { on, run } from "./manager";

export const invoke = <T,>(cmd: string, args?: unknown): Promise<T> => run(cmd, args) as Promise<T>;
export async function listen<T>(event: string, f: (e: { payload: T }) => void): Promise<() => void> {
  return on(event, f as (e: { payload: unknown }) => void);
}
export const join = async (...parts: string[]) => parts.join("/").replace(/\/+/g, "/");

interface OpenOptions {
  title?: string;
  multiple?: boolean;
  directory?: boolean;
  filters?: { name: string; extensions: string[] }[];
}

let picks = 0;
/** The browser's file dialog; the files picked are copied to where the Rust side reads them. */
export function open(o: OpenOptions & { multiple: true }): Promise<string[] | null>;
export function open(o: OpenOptions): Promise<string | string[] | null>;
export async function open(o: OpenOptions): Promise<string | string[] | null> {
  const input = document.createElement("input");
  input.type = "file";
  input.multiple = !!o.multiple;
  input.webkitdirectory = !!o.directory;
  const kinds = o.filters?.flatMap((f) => f.extensions) ?? [];
  if (!o.directory && kinds.length && !kinds.includes("*")) input.accept = kinds.map((e) => `.${e}`).join(",");
  const files = await new Promise<File[]>((ok) => {
    input.onchange = () => ok([...(input.files ?? [])]);
    input.oncancel = () => ok([]);
    input.click();
  });
  if (!files.length) return null;
  const root = `/picked/${++picks}`;
  const paths: string[] = [];
  for (const f of files) {
    const path = `${root}/${(o.directory && f.webkitRelativePath) || f.name}`;
    putFile(path, new Uint8Array(await f.arrayBuffer()));
    paths.push(path);
  }
  if (o.directory) return `${root}/${files[0].webkitRelativePath.split("/")[0]}`;
  return o.multiple ? paths : paths[0];
}

/** No question asked: the file is downloaded under this name once it is written. */
export async function save(o: { title?: string; defaultPath?: string; filters?: { name: string; extensions: string[] }[] }): Promise<string | null> {
  const name = o.defaultPath?.split("/").pop() || `open-stomp.${o.filters?.[0]?.extensions[0] ?? "txt"}`;
  const path = `/Downloads/${name}`;
  expectSave(path);
  return path;
}
