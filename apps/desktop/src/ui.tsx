import { type MouseEvent, type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { FileIcon, Icon, type IconName } from "./icons";
import {
  can, DAY, type FileAction, folderNames, formatBytes, formatDate, formatDateTime, isAway, type LapseFile, timeLeft,
  TRASH, useLapse,
} from "./store";

const SPANS = [
  { days: 1, label: "1 day" },
  { days: 7, label: "7 days" },
  { days: 30, label: "30 days" },
  { days: 90, label: "90 days" },
];

/** Every action besides a duration, in the groups that the menu and the details pane both show. */
const ACTIONS: { type: Exclude<FileAction, "keep">; icon: IconName; label: string }[][] = [
  [{ type: "protect", icon: "protected", label: "Never expire" }],
  [
    { type: "dismiss", icon: "later", label: "Not now" },
    { type: "cancel", icon: "cancel", label: "Cancel schedule" },
    { type: "unprotect", icon: "unprotect", label: "Remove protection" },
    { type: "restore", icon: "restore", label: "Restore" },
  ],
  [{ type: "trash", icon: "trash", label: `Move to ${TRASH} now` }],
];

/** What can be done to all of these files together. Without `onPickDate`, picking a date is not offered. */
export function useFileActions(files: LapseFile[], onPickDate?: () => void) {
  const { dispatch } = useLapse();
  const ids = files.map((f) => f.id);
  const groups = ACTIONS.map((group) => group.filter(({ type }) => can(type, files)).map(({ type, icon, label }) => ({
    icon, label, run: () => dispatch({ type, ids, now: Date.now() }),
  })));
  if (onPickDate && can("keep", files)) groups[0]!.unshift({ icon: "date", label: "Pick a date…", run: onPickDate });
  const keep = (days: number) => {
    const now = Date.now();
    dispatch({ type: "keep", ids, until: now + days * DAY, now });
  };
  return { groups: groups.filter((group) => group.length > 0), keep };
}

/** Durations as one segmented control. Choosing one applies it at once; the toast offers Undo. */
export function KeepFor({ files, label }: { files: LapseFile[]; label: string }) {
  const { keep } = useFileActions(files);
  return (
    <div className="segments" role="group" aria-label={label}>
      {SPANS.map(({ days, label: text }) => (
        <button key={days} type="button" onClick={() => keep(days)}>{text}</button>
      ))}
    </div>
  );
}

/** A button that shows only an icon. The label is its accessible name and its tooltip. */
export function IconButton({ icon, label, tip = label, onClick }: {
  icon: IconName;
  label: string;
  /** A shorter tooltip, for when the label also names the file. */
  tip?: string;
  onClick: (e: MouseEvent<HTMLButtonElement>) => void;
}) {
  return (
    <button type="button" className="icon-btn" aria-label={label} title={tip} onClick={onClick}>
      <Icon name={icon} />
    </button>
  );
}

/** The actions for one or more files, at the pointer or under the button that opened it. */
export function FileMenu({ files, x, y, onClose, onPickDate }: {
  files: LapseFile[];
  x: number;
  y: number;
  onClose: () => void;
  onPickDate: () => void;
}) {
  const menu = useRef<HTMLDivElement>(null);
  const opener = useRef<Element | null>(null);
  const { groups, keep } = useFileActions(files, onPickDate);

  useLayoutEffect(() => {
    const el = menu.current!;
    opener.current ??= document.activeElement;
    el.style.left = `${Math.max(8, Math.min(x, innerWidth - el.offsetWidth - 8))}px`;
    el.style.top = `${Math.max(8, Math.min(y, innerHeight - el.offsetHeight - 8))}px`;
    el.querySelector("button")?.focus();
  }, [x, y]);

  const close = () => {
    (opener.current as HTMLElement | null)?.focus();
    onClose();
  };
  const item = (label: string, run: () => void, icon?: IconName) => (
    <button key={label} type="button" role="menuitem" tabIndex={-1} onClick={() => { close(); run(); }}>
      {icon && <Icon name={icon} />}
      {label}
    </button>
  );
  return (
    <div className="menu-layer" onPointerDown={(e) => { if (e.target === e.currentTarget) close(); }}
      onContextMenu={(e) => e.preventDefault()}>
      <div ref={menu} className="file-menu" role="menu"
        aria-label={files.length === 1 ? files[0]!.name : `${files.length} files`}
        onPointerMove={(e) => (e.target as Element).closest<HTMLElement>("[role=menuitem]")?.focus()}
        onKeyDown={(e) => {
          e.stopPropagation();
          const items = [...e.currentTarget.querySelectorAll<HTMLElement>("[role=menuitem]")];
          const at = items.indexOf(document.activeElement as HTMLElement);
          const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: -1 }[e.key];
          if (to !== undefined) items.at(to % items.length)?.focus();
          else if (e.key === "Escape" || e.key === "Tab") close();
          else return;
          e.preventDefault();
        }}>
        {can("keep", files) && (
          <div role="group" aria-label="Keep for">
            <p aria-hidden="true">Keep for</p>
            {SPANS.map(({ days, label }) => item(label, () => keep(days)))}
          </div>
        )}
        {groups.map((group) => (
          <div role="group" key={group[0]!.label}>
            {group.map(({ label, run, icon }) => item(label, run, icon))}
          </div>
        ))}
      </div>
    </div>
  );
}

/** How rows report selection and open the menu. The window owns both. */
export interface ListProps {
  selected: LapseFile[];
  /** The file whose menu is open. */
  menuFor: string | undefined;
  onSelect: (id: string, how: "only" | "toggle" | "range") => void;
  onSelectAll: (ids: string[]) => void;
  onMenu: (file: LapseFile, x: number, y: number) => void;
}

/** What a row shows at its end: the next decision, or where the file stands. */
function RowEnd({ file }: { file: LapseFile }) {
  const { dispatch, now } = useLapse();
  const act = (type: Exclude<FileAction, "keep">) => () => dispatch({ type, ids: [file.id], now: Date.now() });
  switch (file.state) {
    case "new":
    case "review":
      return (
        <div className="decision">
          {file.state === "review" && (
            <IconButton icon="trash" label={`Move ${file.name} to ${TRASH} now`} tip={`Move to ${TRASH} now`}
              onClick={act("trash")} />
          )}
          <KeepFor files={[file]} label={`Keep ${file.name} for`} />
          <IconButton icon="protected" label={`Never expire ${file.name}`} tip="Never expire" onClick={act("protect")} />
        </div>
      );
    case "scheduled":
      return (
        <span className="time-left" data-soon={file.expiresAt! - now <= DAY || undefined}>
          <span>{timeLeft(file.expiresAt!, now)}</span>
          <time className="row-sub" dateTime={new Date(file.expiresAt!).toISOString()}>
            {formatDateTime(file.expiresAt!)}
          </time>
        </span>
      );
    case "protected":
      return (
        <button type="button" className="btn" aria-label={`Remove protection from ${file.name}`}
          onClick={act("unprotect")}>
          Remove protection
        </button>
      );
    case "trashed":
      return <button type="button" className="btn" aria-label={`Restore ${file.name}`} onClick={act("restore")}>Restore</button>;
    case "untracked":
      return <span className="row-sub">Added {formatDate(file.addedAt)}</span>;
    case "missing":
    case "unwatched":
      return null;
  }
}

/** One line in a list. A click shows the file's details; a right-click or the last button shows its actions. */
export function FileRow({ file, list, checkable, sub, end }: {
  file: LapseFile;
  list: ListProps;
  /** Shows a checkbox, where deciding for several files at once is the usual job. */
  checkable?: boolean;
  /** Replaces the folder and size under the name. */
  sub?: ReactNode;
  /** Replaces what the row shows at its end. */
  end?: ReactNode;
}) {
  const selected = list.selected.includes(file);
  return (
    <li className="row" data-selected={selected || undefined} data-menu={list.menuFor === file.id || undefined}
      onContextMenu={(e) => {
        e.preventDefault();
        e.currentTarget.querySelector<HTMLElement>("[data-row]")!.focus();
        list.onMenu(file, e.clientX, e.clientY);
      }}>
      {checkable && (
        <label className="row-check">
          <input type="checkbox" checked={selected} aria-label={`Select ${file.name}`}
            onChange={() => list.onSelect(file.id, "toggle")} />
        </label>
      )}
      <button type="button" className="row-main" data-row={file.id} aria-pressed={selected}
        onClick={(e) => {
          e.currentTarget.focus(); // Safari's engine, which Lapse uses on macOS, does not focus a clicked button.
          list.onSelect(file.id, e.shiftKey ? "range" : e.metaKey || e.ctrlKey ? "toggle" : "only");
        }}>
        <FileIcon name={file.name} />
        <span className="row-text">
          <span className="row-name" title={file.name}>{file.name}</span>
          <span className="row-sub">{sub ?? `${file.folder}, ${formatBytes(file.bytes)}`}</span>
          {file.state === "review" && !sub && (
            <span className="row-sub reason" title={file.reason}><Icon name="warning" />{file.reason}</span>
          )}
        </span>
      </button>
      <div className="row-end">{end ?? <RowEnd file={file} />}</div>
      {!isAway(file) && (
        <IconButton icon="more" label={`More actions for ${file.name}`} tip="More actions" onClick={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          e.currentTarget.focus();
          list.onMenu(file, box.left, box.bottom + 2);
        }} />
      )}
    </li>
  );
}

/** A titled list of files. Shows nothing when there are none. */
export function FileGroup({ name, note, files, list, checkable }: {
  name: string;
  note?: string;
  files: LapseFile[];
  list: ListProps;
  checkable?: boolean;
}) {
  const count = files.filter((f) => list.selected.includes(f)).length;
  const all = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (all.current) all.current.indeterminate = count > 0 && count < files.length;
  });
  if (files.length === 0) return null;
  return (
    <section className="group" aria-label={name}>
      <div className="group-head">
        {checkable && (
          <label className="row-check">
            <input ref={all} type="checkbox" checked={count === files.length} aria-label={`Select all in ${name}`}
              onChange={() => {
                const others = list.selected.filter((f) => !files.includes(f));
                list.onSelectAll([...others, ...(count === files.length ? [] : files)].map((f) => f.id));
              }} />
          </label>
        )}
        <h2>{name}</h2>
      </div>
      {note && <p className="group-note">{note}</p>}
      <ul>
        {files.map((file) => <FileRow key={file.id} file={file} list={list} checkable={checkable} />)}
      </ul>
    </section>
  );
}

/** "Pick a date": applies to all given files. */
export function DateForm({ files, onDone }: { files: LapseFile[]; onDone: () => void }) {
  const { dispatch } = useLapse();
  const [date, setDate] = useState("");
  const until = date ? new Date(date).getTime() : NaN;
  const valid = until > Date.now();
  const errorId = useId();
  return (
    <form className="date-form" onSubmit={(e) => {
      e.preventDefault();
      if (!valid) return;
      dispatch({ type: "keep", ids: files.map((f) => f.id), until, now: Date.now() });
      onDone();
    }}>
      <label>
        Move to {TRASH} on
        <input type="datetime-local" value={date} autoFocus aria-describedby={errorId}
          onChange={(e) => setDate(e.target.value)} />
      </label>
      <span id={errorId} role="status">{date && !valid ? "Pick a time in the future." : ""}</span>
      <div>
        <button type="button" className="btn" onClick={onDone}>Cancel</button>
        <button type="submit" className="btn btn-primary" disabled={!valid}>Set date</button>
      </div>
    </form>
  );
}

/** Says why nothing will expire, and offers the way back. */
export function StatusNotice() {
  const { state, dispatch } = useLapse();
  if (state.watching && !state.paused) return null;
  return (
    <div className="notice">
      <Icon name="pause" />
      <p>
        {state.watching
          ? `Automatic expiration is paused. No file moves to ${TRASH} until you resume.`
          : `Lapse is off. It does not notice new files, and no file moves to ${TRASH}.`}
      </p>
      <button type="button" className="btn" onClick={() =>
        dispatch(state.watching ? { type: "pause", on: false } : { type: "watch", on: true })}>
        {state.watching ? "Resume" : state.folders.length > 1 ? "Start watching" : `Watch ${folderNames(state)}`}
      </button>
    </div>
  );
}

export function Empty({ icon, title, children }: { icon: IconName; title: string; children: ReactNode }) {
  return (
    <div className="empty">
      <Icon name={icon} />
      <h2>{title}</h2>
      <p>{children}</p>
    </div>
  );
}
