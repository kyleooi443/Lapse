import type { ScreenProps } from "../App";
import { Icon, type IconName } from "../icons";
import { DAY, formatDate, formatDateTime, type HistoryEntry, type HistoryType, TRASH, useLapse } from "../store";
import { Empty, FileRow } from "../ui";
import "./places.css";

const EVENTS: Record<HistoryType, [icon: IconName, words: string]> = {
  scheduled: ["scheduled", "Scheduled"],
  protected: ["protected", "Set to never expire"],
  unprotected: ["unprotect", "Protection removed"],
  cancelled: ["cancel", "Schedule cancelled"],
  reopened: ["restore", "Schedule removed"],
  missing: ["close", "Moved or deleted outside Lapse"],
  trashed: ["trash", `Moved to ${TRASH}`],
  restored: ["restore", `Restored from ${TRASH}`],
  review: ["warning", "Needs your review"],
};

/** The rest of the sentence, when there is more to say. */
const detail = ({ reason, expiresAt }: HistoryEntry) =>
  reason ?? (expiresAt ? `Moves to ${TRASH} on ${formatDateTime(expiresAt)}.` : "");

const time = (at: number) =>
  new Date(at).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

function dayName(at: number, now: number): string {
  const day = formatDate(at);
  if (day === formatDate(now)) return "Today";
  // Noon avoids landing on the wrong day when the clocks change.
  const yesterday = new Date(now).setHours(12) - DAY;
  return day === formatDate(yesterday) ? "Yesterday" : day;
}

export function History({ files, query, list }: ScreenProps) {
  const { state, dispatch, now } = useLapse();
  const shown = new Map(files.map((f) => [f.id, f]));

  // A file can reach the Trash more than once. Only its latest trip can be undone.
  const restorable = new Set<string>();
  for (const file of state.files) {
    if (file.state !== "trashed") continue;
    const last = state.history.find((e) => e.fileId === file.id && e.type === "trashed");
    if (last) restorable.add(last.id);
  }

  const days = new Map<string, HistoryEntry[]>();
  for (const entry of state.history) {
    if (!shown.has(entry.fileId)) continue;
    const day = dayName(entry.at, now);
    days.set(day, [...(days.get(day) ?? []), entry]);
  }

  if (state.history.length === 0) {
    return (
      <Empty icon="history" title="Nothing has happened yet">
        Every time a file is scheduled, protected, moved or restored, it is listed here.
      </Empty>
    );
  }
  if (days.size === 0) {
    return <Empty icon="search" title={`No history matches “${query}”`}>Try part of a file or folder name.</Empty>;
  }
  return (
    <>
      {restorable.size > 0 && (
        <p className="group-note">
          You can restore a file until the {TRASH} is emptied.
        </p>
      )}
      {[...days].map(([day, entries]) => (
        <section className="group" key={day}>
          <div className="group-head"><h2>{day}</h2></div>
          <ul>
            {entries.map((entry) => {
              const file = shown.get(entry.fileId)!;
              const [icon, words] = EVENTS[entry.type];
              return (
                <FileRow key={entry.id} file={file} list={list}
                  sub={<><Icon name={icon} />{words}. {detail(entry)}</>}
                  end={<>
                    {restorable.has(entry.id) && (
                      <button type="button" className="btn" aria-label={`Restore ${entry.name}`}
                        onClick={() => dispatch({ type: "restore", ids: [file.id], now: Date.now() })}>
                        Restore
                      </button>
                    )}
                    <time className="row-meta" dateTime={new Date(entry.at).toISOString()}>{time(entry.at)}</time>
                  </>} />
              );
            })}
          </ul>
        </section>
      ))}
    </>
  );
}
