import { type ReactNode, useId } from "react";
import { Icon, type IconName } from "../icons";
import mark from "../mark.svg?raw";
import { isWindows, TRASH, useLapse } from "../store";
import "./places.css";

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="group" aria-label={title}>
      <div className="group-head"><h2>{title}</h2></div>
      <div className="card settings-card">{children}</div>
    </section>
  );
}

function Row({ icon, title, children, end }: {
  icon: IconName;
  title: ReactNode;
  children?: ReactNode;
  /** The control on the right. */
  end?: ReactNode;
}) {
  return (
    <div className="settings-row">
      <Icon name={icon} />
      <div>
        <div>{title}</div>
        {children}
      </div>
      {end}
    </div>
  );
}

function Switch({ icon, label, checked, onChange, children }: {
  icon: IconName;
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <Row icon={icon} title={<label htmlFor={id}>{label}</label>}
      end={<input id={id} type="checkbox" role="switch" checked={checked} aria-describedby={`${id}-help`}
        onChange={(e) => onChange(e.target.checked)} />}>
      <p id={`${id}-help`}>{children}</p>
    </Row>
  );
}

export function SettingsScreen() {
  const { state, dispatch } = useLapse();
  return (
    <div className="settings">
      <Group title="New files">
        <Switch icon="download" label="Ask how long to keep new files" checked={state.askNew}
          onChange={(on) => dispatch({ type: "askNew", on })}>
          When this is off, new files wait quietly in To decide.
        </Switch>
      </Group>

      <Group title="Expiration">
        <Switch icon="bell" label="Remind me before a file expires" checked={state.remind}
          onChange={(on) => dispatch({ type: "remind", on })}>
          When this is off, files move to {TRASH} on time without asking again.
        </Switch>
        <Switch icon="pause" label="Pause automatic expiration" checked={state.paused}
          onChange={(on) => dispatch({ type: "pause", on })}>
          While paused, no file moves to {TRASH} on its own.
        </Switch>
      </Group>

      <Group title="Watched folders">
        {state.folders.map(({ id, name, place, problem }) => (
          <Row key={id} icon={problem ? "warning" : "folder"} title={name} end={state.folders.length > 1 && (
            <button type="button" className="btn" aria-label={`Remove ${name}`} title={`Stop watching ${name}`}
              onClick={() => dispatch({ type: "removeFolder", id })}>
              Remove
            </button>
          )}>
            <p className="folder-place" title={place}>{place}</p>
            {problem && <p>{problem}</p>}
          </Row>
        ))}
        <div className="settings-row folder-actions">
          <button type="button" className="btn" onClick={() => dispatch({ type: "addFolders" })}>Add folders…</button>
          <button type="button" className="btn" onClick={() => dispatch({ type: "watch", on: !state.watching })}>
            {state.watching ? "Stop watching" : "Start watching"}
          </button>
          <p>
            {state.watching ? "Lapse asks about files that arrive in these folders, not in folders inside them."
              : "Lapse is off. Nothing expires."}
          </p>
        </div>
      </Group>

      <Group title="About Lapse">
        <div className="settings-row about">
          {/* Part of the page, because Safari's engine can miss dark mode inside an <img>. */}
          <span aria-hidden="true" dangerouslySetInnerHTML={{ __html: mark }} />
          <div>
            <h3>Lapse</h3>
            <p>Asks how long you need each download, then moves it to {TRASH}.</p>
          </div>
        </div>
        <Row icon="later" title="When Lapse runs">
          <p>
            {isWindows
              ? "A small background watcher looks for new files and deadlines. You do not need to keep this window open."
              : "macOS starts Lapse for a new file or a deadline, and Lapse closes again. You do not need to keep this window open."}{" "}
            If your computer is off or asleep when a file is due, the file waits for you in To decide.
          </p>
        </Row>
        <Row icon="lock" title="Privacy">
          <p>
            Everything stays on this computer. Lapse needs no account and does not send your files or
            their names anywhere.
          </p>
        </Row>
      </Group>
    </div>
  );
}
