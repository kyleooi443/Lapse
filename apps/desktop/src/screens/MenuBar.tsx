import { FileIcon, Icon } from "../icons";
import { needsDecision, timeLeft, useLapse } from "../store";
import "./places.css";

export function MenuBar() {
  const { state, dispatch, now } = useLapse();
  const waiting = state.files.filter(needsDecision).length;
  const next = state.files
    .filter((f) => f.state === "scheduled")
    .sort((a, b) => a.expiresAt! - b.expiresAt!)
    .slice(0, 4);
  return (
    <main className="menu">
      <h1>Lapse</h1>
      <a className="menu-waiting" href="#/decide" data-waiting={waiting > 0 || undefined}>
        <Icon name="decide" />
        {waiting === 0 ? "Nothing needs a decision"
          : waiting === 1 ? "1 file needs a decision" : `${waiting} files need a decision`}
      </a>

      <section>
        <h2>Next to expire</h2>
        {next.length === 0 ? (
          <p>No files are scheduled.</p>
        ) : (
          <ul>
            {next.map((file) => (
              <li key={file.id}>
                <FileIcon name={file.name} />
                <span className="row-name">{file.name}</span>
                <span className="row-meta">{timeLeft(file.expiresAt!, now)}</span>
              </li>
            ))}
          </ul>
        )}
        <a href="#/scheduled">See all scheduled files</a>
      </section>

      <footer>
        <p role="status">{state.paused ? "Expiration is paused." : "Expiration is on."}</p>
        <button type="button" className="btn" onClick={() => dispatch({ type: "pause", on: !state.paused })}>
          {state.paused ? "Resume" : "Pause"}
        </button>
      </footer>
    </main>
  );
}
