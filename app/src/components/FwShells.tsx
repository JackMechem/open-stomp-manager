// Shells: what draws the pedal's screens. Laid out as the Modules page is (FwEffects.tsx, its styles too). On the Pedal:
// Original, the firmware's own (Experimental) and the installed ones: Use, Settings, Remove. Library: the firmware's own and
// those the Manager comes with (Rust: fw_shell.rs INCLUDED), installed without a file. Others are .osshell files anyone can
// write: their names and texts come from strangers and are only ever shown as text.

import { ArrowCounterClockwiseIcon, ArrowFatLineUpIcon, BooksIcon, CaretRightIcon, HardDriveIcon, LayoutIcon, SlidersHorizontalIcon, TrashIcon, TrayArrowDownIcon } from "@phosphor-icons/react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import { ask } from "../dialogs";
import { fwJob, useFw, type FwShell, type FwShells, type ShellFile, type ShellSetting } from "../fw";
import { listParam, type FwParam } from "../fwParams";
import { openManage } from "../fwManage";
import { noRoom, sizeText } from "../fwModules";
import { activeShell, canRun, inOrder, installedCount, isFull, KNOWN, library, ORIGINAL, shellNote, type LibraryShell } from "../fwShells";
import { fwPedalModel } from "../install";
import BackLink from "./BackLink";
import SideContent, { SideItem, useOnPage } from "./SideContent";
import { FwSettingRow } from "./FwControls";
import { Message, Modal } from "./Modal";
import Slider from "./Slider";
import "./Models.css";
import "./FwEffects.css";
import "./FwShells.css";

interface Picked {
  path: string;
  file: ShellFile;
}

/** What a picked file is, then Install or Cancel. */
function InstallDialog({ path, file, shells, onClose }: Picked & { shells: FwShells; onClose: () => void }) {
  // build 195: models and IRs share the storage too
  const all = useFw((s) => s.room != null);
  const busy = useFw((s) => s.busy != null);
  const same = shells.list.find((s) => !s.factory && s.id === file.id);
  const noSpace = (!same && isFull(shells) ? `the pedal's shell store is full (${installedCount(shells)} of ${shells.most}). Remove a shell first` : null) ?? noRoom(shells.big, file.size, "shell", all);
  const blocked = file.blocked ?? noSpace;
  const pedals = file.models.map((m) => fwPedalModel(`model=${m}`)).filter(Boolean);
  return (
    <Modal title="Install Shell" onClose={onClose} className="fx-install">
      <div className="form">
        <dl className="fx-facts">
          <dt>Name</dt>
          <dd>{file.name || "—"}</dd>
          <dt>ID</dt>
          <dd className="fx-mono">{file.id || "—"}</dd>
          {file.author && (
            <>
              <dt>Author</dt>
              <dd>{file.author}</dd>
            </>
          )}
          <dt>Version</dt>
          <dd>{file.version}</dd>
          <dt>Pedals</dt>
          <dd>{pedals.length ? pedals.join(", ") : "—"}</dd>
          {(file.settings.length > 0 || !file.blocked) && (
            <>
              <dt>Settings</dt>
              <dd>{file.settings.length ? file.settings.join(", ") : "None"}</dd>
            </>
          )}
          <dt>Size</dt>
          <dd>{sizeText(file.size)}</dd>
          <dt>File</dt>
          <dd className="fx-path" title={path}>
            {path.split(/[\\/]/).pop()}
          </dd>
        </dl>
        {blocked ? (
          <Message tone="bad">This file can't be installed: {blocked}.</Message>
        ) : same && same.ver > file.version ? (
          <Message tone="warn">
            The pedal has version {same.ver} of this shell, newer than this file's version {file.version}. Installing replaces it with the older one.
          </Message>
        ) : same ? (
          <Message tone="dim">
            Replaces version {same.ver} on the pedal{same.ver === file.version ? " (the same version)" : ""}. Its settings stay.
          </Message>
        ) : (
          <Message tone="dim">Anyone can write and share a shell. It only draws the screens: it can't change your sound, and if it fails the pedal shows Original.</Message>
        )}
        <footer>
          <button type="button" className="button" onClick={onClose}>
            Cancel
          </button>
          {!file.blocked && noSpace && shells.big != null ? (
            <button
              type="button"
              className="button button-primary"
              onClick={() => {
                onClose();
                openManage({ what: "shell", name: file.name, bytes: file.size, retry: () => fwJob({ type: "shellInstall", path }) });
              }}
            >
              Make Room…
            </button>
          ) : (
            <button
              type="button"
              className="button button-primary"
              disabled={busy || blocked != null}
              onClick={() => {
                fwJob({ type: "shellInstall", path });
                onClose();
              }}
            >
              Install
            </button>
          )}
        </footer>
      </div>
    </Modal>
  );
}

/** A setting as the app's own row for its kind. */
function ShellSettingRow({ s, value, disabled, onChange }: { s: ShellSetting; value: number | null; disabled: boolean; onChange: (v: number) => void }) {
  if (s.kind === "number") {
    // (a range that isn't a whole number of steps still ends at its end)
    const at = (pos: number) => Math.min(s.hi, s.lo + pos * s.step);
    const unit = !s.unit ? "" : s.unit === "%" ? "%" : ` ${s.unit}`;
    return (
      <Slider
        label={s.name}
        value={value == null ? null : Math.ceil((Math.max(s.lo, Math.min(s.hi, value)) - s.lo) / s.step)}
        max={Math.ceil((s.hi - s.lo) / s.step)}
        centred={s.lo === -s.hi}
        format={(pos) => `${at(pos)}${unit}`}
        disabled={disabled}
        onChange={(pos) => onChange(at(pos))}
      />
    );
  }
  const param: FwParam = s.kind === "switch" ? { key: "", label: s.name, lo: 0, hi: 1, fmt: "onoff", step: 1 } : listParam("", s.name, s.labels);
  return <FwSettingRow param={param} value={value} disabled={disabled} onChange={onChange} />;
}

function ShellSettings({ shell, values, busy }: { shell: FwShell; values: Record<string, number>; busy: boolean }) {
  // a change shows at once; what the pedal says then counts
  const [sent, setSent] = useState<Record<string, number>>({});
  useEffect(() => setSent({}), [values]);
  const change = (key: string, value: number) => {
    setSent((s) => ({ ...s, [key]: value }));
    fwJob({ type: "shellSet", num: shell.num, key, value });
  };
  const changed = shell.settings.filter((s) => values[s.key] != null && values[s.key] !== s.def);
  return (
    <div className="settings-group fw-shell-settings">
      {shell.settings.map((s) => (
        <ShellSettingRow key={s.key} s={s} value={sent[s.key] ?? values[s.key] ?? null} disabled={busy} onChange={(v) => change(s.key, v)} />
      ))}
      {shell.settings.length > 0 && (
        <div className="settings-buttons">
          <button className="button button-small" disabled={busy || changed.length === 0} onClick={() => changed.forEach((s) => change(s.key, s.def))}>
            <ArrowCounterClockwiseIcon size={14} /> Reset These Settings
          </button>
        </div>
      )}
    </div>
  );
}

type View = "pedal" | "library";

/** A shell's picture where the Manager has one. */
function Picture({ id, large }: { id: string; large?: boolean }) {
  const src = Object.hasOwn(KNOWN, id) ? KNOWN[id].picture : null;
  if (large) return src ? <img className="fw-shell-picture" src={src} alt="Its Home screen" width={320} height={240} /> : null;
  return (
    <span className="fw-shell-thumb" aria-hidden>
      {src ? <img src={src} alt="" width={64} height={48} /> : <LayoutIcon size={20} />}
    </span>
  );
}

function NameCell({ id, name, sub, note, onOpen }: { id: string; name: string; sub: string; note?: string | null; onOpen: () => void }) {
  return (
    <td className="fx-cell-name">
      <div className="fx-name-row fw-shell-row">
        <Picture id={id} />
        <span className="fx-name-text">
          <button className="fx-name" title={`About ${name}`} onClick={onOpen}>
            {name}
          </button>
          <span className="fx-sub" title={sub}>
            {sub}
          </span>
          {note && <span className="fw-shell-note">{note}</span>}
        </span>
      </div>
    </td>
  );
}

/** Both tabs' table: the same columns, so they don't move when you switch. */
function Table({ children }: { children: React.ReactNode }) {
  return (
    <div className="fx-table-wrap">
      <table className="fx-table fw-shells">
        <colgroup>
          <col />
          <col style={{ width: 90 }} />
          <col style={{ width: 84 }} />
          <col style={{ width: 120 }} />
          <col style={{ width: 210 }} />
          <col style={{ width: 40 }} />
        </colgroup>
        <thead>
          <tr>
            <th scope="col">Shell</th>
            <th scope="col" className="fx-num">
              Version
            </th>
            <th scope="col" className="fx-num">
              Size
            </th>
            <th scope="col">Source</th>
            <th scope="col" className="fx-act">
              <span className="sr-only">Actions</span>
            </th>
            <th className="fx-go" aria-hidden />
          </tr>
        </thead>
        <tbody>{children}</tbody>
      </table>
    </div>
  );
}

const by = (author: string) => (author ? `By ${author}` : "Its author isn't given");

/** Install or Update a Library shell, or that it is on the pedal. */
function LibraryAction({ x, shells, usb, busy, wide }: { x: LibraryShell; shells: FwShells; usb: boolean; busy: boolean; wide?: boolean }) {
  // build 195: models and IRs share the storage too
  const all = useFw((s) => s.room != null);
  if (x.offer === "installed") return <span className="fx-on-pedal">On the Pedal</span>;
  const update = x.offer === "update";
  const why =
    x.restore != null ? null : x.blocked ? `Can't be installed: ${x.blocked}` : !usb ? "Installing a shell needs the USB cable" : !update && isFull(shells) ? "The pedal's shell store is full: remove a shell first" : null;
  const room = x.restore == null && why == null ? noRoom(shells.big, x.size, "shell", all) : null;
  const title = why ?? (room && `It doesn't fit now: ${room}`);
  return (
    <button
      className={`button ${wide ? "" : "button-small"} ${update || wide ? "button-primary" : "button-quiet fx-install"}`}
      disabled={busy || why != null}
      title={title ?? (update ? `Install version ${x.version} in place of version ${x.on?.ver}` : "Install it on the pedal: no file needed")}
      aria-label={`${update ? "Update" : "Install"} ${x.name}`}
      onClick={() => {
        const add = () => fwJob(x.restore != null ? { type: "shellRestore", num: x.restore } : { type: "shellAdd", id: x.id });
        if (room) openManage({ what: "shell", name: x.name, bytes: x.size, retry: add });
        else add();
      }}
    >
      {update ? <ArrowFatLineUpIcon size={14} /> : <TrayArrowDownIcon size={14} />} {update ? `Update to ${x.version}` : "Install"}
    </button>
  );
}

export default function FwShells() {
  const shells = useFw((s) => s.shells);
  if (shells == null) {
    return (
      <div className="fw-page">
        <p className="fw-note">This pedal's firmware has no shells. Update the firmware to use them.</p>
      </div>
    );
  }
  return <ShellsPage shells={shells} />;
}

function ShellsPage({ shells }: { shells: FwShells }) {
  const busy = useFw((s) => s.busy != null);
  const bluetooth = useFw((s) => s.transport === "bluetooth");
  const [picked, setPicked] = useState<Picked | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [view, setView] = useState<View>("pedal");
  // the shell whose page is open, by its ID ("": Original)
  const [opened, setOpened] = useState<string | null>(null);
  const [included, setIncluded] = useState<ShellFile[]>([]);
  // (again with another pedal: which it takes)
  useEffect(() => {
    invoke<ShellFile[]>("fw_shells_included").then(setIncluded, () => {});
  }, [shells.abi, shells.format, shells.max]);
  const back = useCallback(() => setOpened(null), []);
  const onPage = useOnPage();

  const active = activeShell(shells);
  const onPedal = inOrder(shells.list);
  const offers = library(shells, included);
  const updates = offers.filter((x) => x.offer === "update").length;
  const inLibrary = (id: string) => offers.some((x) => x.id === id);

  const remove = async (s: FwShell) => {
    const again = inLibrary(s.id) ? "You can install it again from the Library." : "You need its file to install it again.";
    const text = `${s.num === active ? "The pedal shows Original instead. " : ""}Its settings go back to their defaults. ${again}`;
    if (await ask({ title: `Remove ${s.name}?`, text, yes: "Remove", danger: true, key: "shell-remove" })) fwJob({ type: "shellDelete", num: s.num });
  };
  const pick = async () => {
    setError(null);
    const path = await open({ title: "Install Shell", multiple: false, directory: false, filters: [{ name: "Open Stomp shell", extensions: ["osshell"] }] });
    if (typeof path !== "string") return;
    try {
      setPicked({ path, file: await invoke<ShellFile>("fw_shell_inspect", { path }) });
    } catch (e) {
      setError(`${path.split(/[\\/]/).pop()}: ${String(e).replace(/\.$/, "")}.`);
    }
  };

  /** Use, or that it is in use. */
  const useButton = (name: string, num: number, s: FwShell | null, wide?: boolean) =>
    num === active ? (
      <span className="fw-shell-used">In Use</span>
    ) : s && !canRun(s) ? null : (
      <button className={`button ${wide ? "button-primary" : "button-small"}`} disabled={busy} aria-label={`Use ${name}`} onClick={() => fwJob({ type: "shellUse", num })}>
        {s?.off ? "Use Again" : "Use"}
      </button>
    );
  const rowProps = (id: string) => ({
    onClick: (e: React.MouseEvent) => {
      if (!(e.target as HTMLElement).closest(".fx-act")) setOpened(id);
    },
  });
  const go = (
    <td className="fx-go" aria-hidden>
      <CaretRightIcon size={14} />
    </td>
  );
  const dialog = picked && <InstallDialog {...picked} shells={shells} onClose={() => setPicked(null)} />;

  // the side panel: which list, and its shells
  const pickView = (v: View) => (setView(v), back());
  const listed = view === "pedal" ? [{ id: "", name: "Original", num: ORIGINAL }, ...onPedal] : offers.map((x) => ({ id: x.id, name: x.name, num: null }));
  const side = (
    <SideContent title="Shells">
      <div className="side-list" role="group" aria-label="Which shells">
        <SideItem icon={HardDriveIcon} on={view === "pedal" && opened == null} count={onPedal.length + 1} onClick={() => pickView("pedal")}>
          On the Pedal
        </SideItem>
        <SideItem icon={BooksIcon} on={view === "library" && opened == null} count={offers.length} dot={updates ? `${updates} update${updates > 1 ? "s" : ""}` : undefined} onClick={() => pickView("library")}>
          Library
        </SideItem>
      </div>
      <div className="side-list" role="group" aria-label="Shells">
        <h3 className="side-label">{view === "pedal" ? "On the Pedal" : "Library"}</h3>
        {listed.map((s) => (
          <SideItem key={s.id} on={opened === s.id} count={s.num === active ? "In Use" : undefined} onClick={() => setOpened(s.id)}>
            {s.name}
          </SideItem>
        ))}
      </div>
    </SideContent>
  );

  if (opened != null) {
    const s = onPedal.find((x) => x.id === opened) ?? null;
    const x = offers.find((y) => y.id === opened) ?? null;
    if (opened === "" || s || x) {
      const action = (
        <>
          {x && x.offer !== "installed" && <LibraryAction x={x} shells={shells} usb={!bluetooth} busy={busy} wide />}
          {opened === "" ? useButton("Original", ORIGINAL, null, true) : s && useButton(s.name, s.num, s, true)}
          {s && (
            <button className="button button-danger-quiet" disabled={busy} onClick={() => remove(s)}>
              <TrashIcon size={15} /> Remove from Pedal
            </button>
          )}
        </>
      );
      return (
        <div className="fw-page fx-page">
          {side}
          <ShellPage id={opened} s={s} x={x} inUse={(s?.num ?? (opened === "" ? ORIGINAL : -1)) === active} values={shells.values} busy={busy} action={action} onBack={back} />
        </div>
      );
    }
  }

  return (
    <div className="fw-page fx-page">
      {side}
      <header className="fw-head">
        <div>
          <h2 className="fw-title">Shells</h2>
          <p className="fw-sub">What draws the pedal's screens. The sound and your presets stay the same with any of them.</p>
        </div>
        <div className="fw-actions">
          <button
            className="button"
            disabled={busy || bluetooth}
            title={bluetooth ? "Installing a shell needs the USB cable" : "Pick a .osshell file: you see what it is before it's sent"}
            onClick={pick}
          >
            <TrayArrowDownIcon size={15} /> Install from File…
          </button>
        </div>
      </header>

      {onPage && (
      <div className="fx-views" role="tablist" aria-label="Which shells">
        {(["pedal", "library"] as View[]).map((v) => (
          <button key={v} role="tab" aria-selected={view === v} onClick={() => setView(v)}>
            {v === "pedal" ? "On the Pedal" : "Library"}
            <span className="fx-views-count">{v === "pedal" ? onPedal.length + 1 : offers.length}</span>
            {v === "library" && updates > 0 && <span className="fx-update-dot" title={`${updates} update${updates > 1 ? "s" : ""}`} />}
          </button>
        ))}
      </div>
      )}

      {error && (
        <p className="fw-note fw-error-text" role="alert">
          {error}
        </p>
      )}

      {view === "pedal" ? (
        <Table>
          <tr className="fx-row" aria-current={active === ORIGINAL || undefined} {...rowProps("")}>
            <NameCell id="" name="Original" sub="By Open Stomp" onOpen={() => setOpened("")} />
            <td className="fx-num">—</td>
            <td className="fx-num">—</td>
            <td className="fx-source fx-source-plain">Always there</td>
            <td className="fx-act">
              <div className="fw-shell-actions">
                {useButton("Original", ORIGINAL, null)}
                <span className="fw-shell-nobin" aria-hidden />
              </div>
            </td>
            {go}
          </tr>
          {onPedal.map((s) => (
            <tr key={s.num} className="fx-row" aria-current={s.num === active || undefined} {...rowProps(s.id)}>
              <NameCell id={s.id} name={s.name} sub={by(s.author)} note={shellNote(s)} onOpen={() => setOpened(s.id)} />
              <td className="fx-num">{s.ver}</td>
              <td className="fx-num">{sizeText(s.size)}</td>
              <td className={`fx-source ${s.factory ? "fx-source-plain" : ""}`}>{s.factory ? "Built-in" : "Installed"}</td>
              <td className="fx-act">
                <div className="fw-shell-actions">
                  {s.num === active && s.settings.length > 0 && (
                    <button className="button button-small button-quiet" aria-label={`${s.name} Settings`} onClick={() => setOpened(s.id)}>
                      <SlidersHorizontalIcon size={14} /> Settings
                    </button>
                  )}
                  {useButton(s.name, s.num, s)}
                  <button className="icon-button fx-delete" disabled={busy} title={`Remove ${s.name} from the pedal`} aria-label={`Remove ${s.name}`} onClick={() => remove(s)}>
                    <TrashIcon size={16} />
                  </button>
                </div>
              </td>
              {go}
            </tr>
          ))}
        </Table>
      ) : (
        <Table>
          {offers.map((x) => (
            <tr key={x.id} className="fx-row" {...rowProps(x.id)}>
              <NameCell id={x.id} name={x.name} sub={KNOWN[x.id]?.about ?? by(x.author)} onOpen={() => setOpened(x.id)} />
              <td className="fx-num">{x.version}</td>
              <td className="fx-num">{sizeText(x.size)}</td>
              <td className="fx-source fx-source-plain">{x.restore != null ? "Built-in" : "Open Stomp"}</td>
              <td className="fx-act">
                <LibraryAction x={x} shells={shells} usb={!bluetooth} busy={busy} />
              </td>
              {go}
            </tr>
          ))}
        </Table>
      )}

      <footer className="fx-foot">
        <span>
          {shells.big != null && (shells.big === 0 ? "No room for another shell. " : `Room for a shell of up to ${sizeText(shells.big)}. `)}
          {shells.most > 100
            ? `${installedCount(shells)} installed. Built-in ones take no space.`
            : `Installed shells use ${installedCount(shells)} of ${shells.most} places${isFull(shells) ? " (full): remove one to install another" : ""}. Built-in ones use none.`}
        </span>
        {bluetooth && <span>Installing a shell needs the USB cable.</span>}
      </footer>
      {dialog}
    </div>
  );
}

/** A setting's choices, or its range. */
const choices = (s: ShellSetting) =>
  s.kind === "list" ? s.labels.filter(Boolean).join(", ") : s.kind === "switch" ? "On, Off" : `${s.lo} to ${s.hi}${s.unit ? ` ${s.unit}` : ""}`;

/** One shell's page: its picture, what it is, its settings (to change while it is in use), and its actions. */
function ShellPage({ id, s, x, inUse, values, busy, action, onBack }: {
  id: string;
  s: FwShell | null;
  x: LibraryShell | null;
  inUse: boolean;
  values: Record<string, number>;
  busy: boolean;
  action: React.ReactNode;
  onBack: () => void;
}) {
  // Escape: back to the list (unless a dialog is open over the page)
  useEffect(() => {
    const key = (ev: KeyboardEvent) => ev.key === "Escape" && !document.querySelector(".modal") && onBack();
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [onBack]);
  const original = id === "";
  const name = original ? "Original" : (s?.name ?? x!.name);
  const author = original ? "Open Stomp" : (s?.author ?? x!.author);
  const about = Object.hasOwn(KNOWN, id) ? KNOWN[id].about : null;
  const factory = s?.factory ?? x?.restore != null;
  return (
    <article className="fx-detail">
      <BackLink label="Back to Shells" onClick={onBack} />
      <header className="fx-detail-head">
        <div>
          <h2 className="fx-detail-name">{name}</h2>
          <p className="fx-detail-by">
            {original ? "" : `Version ${s?.ver ?? x!.version}${author ? ", " : ""}`}
            {author && `${original ? "By" : "by"} ${author}`}
          </p>
        </div>
        <div className="fx-detail-action fw-shell-actions">{action}</div>
      </header>
      {s && shellNote(s) && <Message tone="warn">{shellNote(s)}</Message>}
      <div className="fw-shell-about">
        <Picture id={id} large />
        <p className={`fx-detail-text ${about ? "" : "fx-detail-none"}`}>{about ?? "It only draws the screens: it can't change your sound, and if it fails the pedal shows Original."}</p>
      </div>
      <div className="fx-detail-grid">
        <section>
          <h3 className="fx-detail-h">Settings</h3>
          {original ? (
            <p className="fx-detail-none">In Pedal Settings, under Display and Theme Colours.</p>
          ) : s && inUse && s.settings.length ? (
            <ShellSettings key={s.num} shell={s} values={values} busy={busy} />
          ) : s?.settings.length ? (
            <>
              <table className="fx-knobs">
                <tbody>
                  {s.settings.map((k) => (
                    <tr key={k.key}>
                      <th scope="row">{k.name}</th>
                      <td>{choices(k)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              <p className="fx-detail-note">You can change them here while the shell is in use.</p>
            </>
          ) : x?.settings.length ? (
            <p className="fx-knob-names">{x.settings.join(", ")}</p>
          ) : (
            <p className="fx-detail-none">It has no settings.</p>
          )}
        </section>
        {!original && (
          <section>
            <h3 className="fx-detail-h">Details</h3>
            <dl className="fx-facts fx-detail-facts">
              <dt>Source</dt>
              <dd>{factory ? "Built-in: comes with the firmware" : x ? "Open Stomp: comes with the Manager" : "Installed from a file"}</dd>
              <dt>On the pedal</dt>
              <dd>{!s ? "No" : x?.offer === "update" ? `Version ${s.ver}; the Library has version ${x.version}` : "Yes"}</dd>
              <dt>Size</dt>
              <dd>{sizeText(s?.size ?? x!.size)}</dd>
              <dt>ID</dt>
              <dd className="fx-mono">{id}</dd>
            </dl>
          </section>
        )}
      </div>
    </article>
  );
}
