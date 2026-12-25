import { useEffect, useRef } from "react";
import { fileKind, KIND_NAMES } from "../fileKind";
import { FileIcon, Icon } from "../icons";
import { can, type Data, formatBytes, formatDate, type LapseFile, timeLeft, TRASH, useLapse } from "../store";
import { DateForm, IconButton, KeepFor, useFileActions } from "../ui";
import "./files.css";

const exactTime = (at: number) =>
  new Date(at).toLocaleString(undefined, { dateStyle: "full", timeStyle: "short" });

/** Where the file stands: a short heading and a sentence. */
function status(file: LapseFile, now: number, { paused, watching }: Data): [heading: string, sentence: string] {
  switch (file.state) {
    case "new":
      return ["Waiting for your decision", "Nothing is scheduled."];
    case "review":
      return ["Needs review", `${file.reason ?? "Lapse was not sure about this file."} Nothing was removed.`];
    case "scheduled":
      if (!watching) return ["Lapse is off", "This file stays until you turn Lapse on again."];
      if (paused) return ["Paused", "Automatic expiration is paused, so this file stays until you resume."];
      if (file.expiresAt! <= now) return ["Overdue", "Its deadline has passed. Nothing was removed yet."];
      return [`Expires ${timeLeft(file.expiresAt!, now)}`, `Moves to ${TRASH} on ${exactTime(file.expiresAt!)}.`];
    case "protected":
      return ["Never expires", "Lapse will not move this file."];
    case "untracked":
      return ["Nothing scheduled", "The file stays where it is."];
    case "trashed":
      return [`In ${TRASH}`, `You can restore it until ${TRASH} is emptied.`];
    case "missing":
      return ["Not in the folder any more", "Something other than Lapse moved or deleted it."];
    case "unwatched":
      return ["Not watched any more", `Lapse leaves ${file.folder} alone. You can add the folder again in Settings.`];
  }
}

function OneFile({ file }: { file: LapseFile }) {
  const { state, now } = useLapse();
  const [heading, sentence] = status(file, now, state);
  const { scheduledAt, expiresAt } = file;
  return (
    <>
      <header className="details-file">
        <FileIcon name={file.name} />
        <h2>{file.name}</h2>
        <p>{KIND_NAMES[fileKind(file.name)]}, {formatBytes(file.bytes)}</p>
      </header>
      <section className="card status" data-review={file.state === "review" || undefined}>
        <h3>{file.state === "review" && <Icon name="warning" />}{heading}</h3>
        {file.state === "scheduled" && scheduledAt !== undefined && expiresAt !== undefined && (
          <div className="elapsed" aria-hidden="true">
            <div><i style={{ width: `${Math.min(100, ((now - scheduledAt) / (expiresAt - scheduledAt)) * 100)}%` }} /></div>
            <span>{formatDate(scheduledAt)}</span>
            <span>{formatDate(expiresAt)}</span>
          </div>
        )}
        <p>{sentence}</p>
      </section>
    </>
  );
}

/** The inspector: one file, or several files that are decided together. */
export function Details({ files, picking, onPick, onClose }: {
  files: LapseFile[];
  /** Whether the date form is open. */
  picking: boolean;
  onPick: (picking: boolean) => void;
  onClose: () => void;
}) {
  const panel = useRef<HTMLElement>(null);
  const { groups } = useFileActions(files, picking ? undefined : () => onPick(true));
  const file = files.length === 1 ? files[0]! : null;
  const label = file ? `Details for ${file.name}` : `${files.length} files selected`;

  // Opening leaves focus in the list so arrow keys keep working. An action inside the panel can
  // remove its own button, though; focus then stays with the panel instead of being lost.
  const usedPanel = useRef(false);
  const states = files.map((f) => f.state).join();
  useEffect(() => {
    if (usedPanel.current && document.activeElement === document.body) panel.current?.focus();
  }, [states, picking]);

  return (
    <aside ref={panel} className="details" tabIndex={-1} aria-label={label}
      onFocus={() => { usedPanel.current = true; }}>
      <IconButton icon="close" label="Close details" onClick={onClose} />
      {file ? <OneFile file={file} /> : (
        <header className="details-file">
          <div className="stack">{files.slice(0, 3).map((f) => <FileIcon key={f.id} name={f.name} />)}</div>
          <h2>{label}</h2>
          <p>{formatBytes(files.reduce((sum, f) => sum + f.bytes, 0))} in total</p>
        </header>
      )}

      {can("keep", files) && (
        <section>
          <div className="keep-head"><h3>Keep for</h3><p>Counts from now</p></div>
          <KeepFor files={files} label={file ? `Keep ${file.name} for` : `Keep ${files.length} files for`} />
          {picking && <DateForm files={files} onDone={() => onPick(false)} />}
        </section>
      )}
      {groups.map((group) => (
        <div className="card actions" key={group[0]!.label}>
          {group.map(({ icon, label: text, run }) => (
            <button type="button" key={text} onClick={run}><Icon name={icon} />{text}</button>
          ))}
        </div>
      ))}
      {groups.length === 0 && !file && <p>These files have no action in common. Select fewer files.</p>}

      {file && (
        <dl>
          <div><dt>{file.state === "trashed" || file.state === "missing" ? "Was in" : "Folder"}</dt><dd>{file.folder}</dd></div>
          <div><dt>Added</dt><dd>{formatDate(file.addedAt)}</dd></div>
          {file.state === "review" && file.expiresAt !== undefined && (
            <div><dt>Was due</dt><dd>{exactTime(file.expiresAt)}</dd></div>
          )}
        </dl>
      )}
    </aside>
  );
}
