import { useEffect, useRef, useState } from "react";
import { useSource } from "./backend";
import { Icon } from "./icons";
import { Decide } from "./screens/Decide";
import { Details } from "./screens/Details";
import { History } from "./screens/History";
import { MenuBar } from "./screens/MenuBar";
import { Protected } from "./screens/Protected";
import { Results } from "./screens/Results";
import { matches, Scheduled } from "./screens/Scheduled";
import { SettingsScreen } from "./screens/Settings";
import { Unscheduled } from "./screens/Unscheduled";
import { type FileState, isAway, isWindows, type Lapse, LapseContext, type LapseFile } from "./store";
import { Empty, FileMenu, IconButton, type ListProps } from "./ui";

export interface ScreenProps {
  /** The files that belong here and match the search. */
  files: LapseFile[];
  /** Lowercase search text. Empty when not searching. */
  query: string;
  list: ListProps;
}

/** Every file that can still be found. */
const ALL: FileState[] = ["new", "review", "scheduled", "protected", "untracked", "trashed"];

const PLACES: {
  id: "decide" | "scheduled" | "protected" | "unscheduled" | "history" | "settings";
  name: string;
  Screen: (props: ScreenProps) => React.ReactNode;
  holds: FileState[];
  counted?: boolean;
}[] = [
  { id: "decide", name: "To decide", Screen: Decide, holds: ["new", "review"], counted: true },
  { id: "scheduled", name: "Scheduled", Screen: Scheduled, holds: ["scheduled"], counted: true },
  { id: "protected", name: "Never expire", Screen: Protected, holds: ["protected"] },
  { id: "unscheduled", name: "Not scheduled", Screen: Unscheduled, holds: ["untracked"] },
  { id: "history", name: "History", Screen: History, holds: [...ALL, "missing", "unwatched"] },
  { id: "settings", name: "Settings", Screen: SettingsScreen, holds: [] },
];

const routeFromHash = () => location.hash.replace(/^#\/?/, "") || "decide";
const mod = isWindows ? "Ctrl+" : "⌘";
const rows = () => [...document.querySelectorAll<HTMLElement>("[data-row]")];

export function App() {
  const { state, dispatch, error } = useSource();
  if (error) {
    return <main className="content"><Empty icon="warning" title="Lapse cannot show your files">{error}</Empty></main>;
  }
  return state && <Main state={state} dispatch={dispatch} />;
}

function Main({ state, dispatch }: Omit<Lapse, "now">) {
  const [now, setNow] = useState(Date.now);
  const [route, setRoute] = useState(routeFromHash);
  const [query, setQuery] = useState("");
  const [selection, setSelection] = useState<string[]>([]);
  const [picking, setPicking] = useState(false);
  const [menu, setMenu] = useState<{ files: LapseFile[]; x: number; y: number } | null>(null);
  const search = useRef<HTMLInputElement>(null);
  const content = useRef<HTMLDivElement>(null);
  /** Where a range selection starts. */
  const anchor = useRef("");
  const lastRow = useRef(-1);

  const place = PLACES.find((p) => p.id === route) ?? PLACES[0]!;
  const text = query.trim().toLowerCase();
  // History is searched in place. Everywhere else a search covers every file, wherever it is.
  const everywhere = text !== "" && place.id !== "history";
  const files = state.files.filter((f) => (everywhere ? ALL : place.holds).includes(f.state) && matches(f, text));
  // Only files on screen count as selected, so no action can reach a file that is hidden.
  const selected = files.filter((f) => selection.includes(f.id));
  const Screen = everywhere ? Results : place.Screen;

  const select = (ids: string[]) => {
    setSelection(ids);
    setPicking(false);
  };
  const list: ListProps = {
    selected,
    menuFor: menu?.files[0]?.id,
    onSelectAll: select,
    onSelect: (id, how) => {
      const ids = selected.map((f) => f.id);
      if (how === "range") {
        const order = rows().map((row) => row.dataset.row!);
        const [from, to] = [order.indexOf(anchor.current), order.indexOf(id)].sort((a, b) => a - b);
        select(from === -1 ? [id] : order.slice(from, to! + 1));
        return;
      }
      anchor.current = id;
      if (how === "only") select([id]);
      else select(ids.includes(id) ? ids.filter((other) => other !== id) : [...ids, id]);
    },
    // Nothing can be done to a file that is gone or no longer watched, so it has no menu.
    onMenu: (file, x, y) => !isAway(file) && setMenu({ files: selected.includes(file) ? selected : [file], x, y }),
  };
  const closeDetails = () => {
    document.querySelector<HTMLElement>(".row[data-selected] [data-row]")?.focus();
    select([]);
  };

  // A time chosen just now must not look further away than it is.
  useEffect(() => setNow(Date.now()), [state.files]);

  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 30_000);
    const onHash = () => {
      setRoute(routeFromHash());
      setSelection([]);
      setPicking(false);
      setQuery("");
      setMenu(null);
      lastRow.current = -1;
    };
    window.addEventListener("hashchange", onHash);
    return () => {
      clearInterval(timer);
      window.removeEventListener("hashchange", onHash);
    };
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const command = e.metaKey || e.ctrlKey;
      const target = PLACES[Number(e.key) - 1];
      const typing = document.activeElement?.matches("input:not([type=checkbox])");
      if (command && target) {
        e.preventDefault();
        location.hash = `/${target.id}`;
      } else if (command && e.key === "f") {
        e.preventDefault();
        search.current?.focus();
      } else if (command && e.key === "a" && !typing) {
        e.preventDefault();
        select(files.map((f) => f.id));
      } else if (command && !e.shiftKey && e.key === "z" && !typing) {
        e.preventDefault();
        dispatch({ type: "undo" });
      } else if (e.key === "Escape") {
        if (selected.length > 0) closeDetails();
        else setQuery("");
      } else if (e.key === "ArrowRight" && document.activeElement?.matches("[data-row]")) {
        document.querySelector<HTMLElement>(".details button")?.focus();
      } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        const all = rows();
        const at = all.findIndex((row) => row.closest(".row")!.contains(document.activeElement));
        if (at === -1 && document.activeElement !== search.current) return;
        const next = all[at + (e.key === "ArrowDown" ? 1 : -1)];
        if (!next) return;
        e.preventDefault();
        // From one checkbox to the next, so ticking several files keeps the ones already ticked.
        const box = document.activeElement?.matches(".row-check input") && next.closest(".row")!.querySelector("input");
        if (box) return box.focus();
        next.focus();
        // Shift adds to the selection. Otherwise open details follow the arrow keys.
        if (e.shiftKey) {
          if (selected.length === 0 && at !== -1) anchor.current = all[at]!.dataset.row!;
          list.onSelect(next.dataset.row!, "range");
        } else if (selected.length > 0) list.onSelect(next.dataset.row!, "only");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // A decided file leaves the list and takes keyboard focus with it, so pass focus to the next one.
  useEffect(() => {
    if (lastRow.current < 0 || document.activeElement !== document.body) return;
    const all = rows();
    (all[Math.min(lastRow.current, all.length - 1)] ?? content.current)?.focus();
  }, [state.files, selected.length]);

  const toast = state.toast;
  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => dispatch({ type: "clearToast", id: toast.id }), 8000);
    return () => clearTimeout(timer);
  }, [toast]);

  const context = { state, dispatch, now };

  if (route === "menu") {
    return (
      <LapseContext value={context}>
        <MenuBar />
      </LapseContext>
    );
  }

  return (
    <LapseContext value={context}>
      <div className="app" data-details={selected.length > 0 || undefined} data-many={selected.length > 1 || undefined}>
        <nav className="sidebar" aria-label="Lapse">
          <p className="sidebar-head">Lapse</p>
          <ul>
            {PLACES.map((p, i) => {
              const count = p.counted ? state.files.filter((f) => p.holds.includes(f.state)).length : 0;
              return (
                <li key={p.id}>
                  <a href={`#/${p.id}`} aria-current={p === place && !everywhere ? "page" : undefined}
                    title={`${p.name} (${mod}${i + 1})`} onClick={() => setQuery("")}>
                    <Icon name={p.id} />
                    <span className="place-name">{p.name}</span>
                    {count > 0 && <span className="count">{count}</span>}
                  </a>
                </li>
              );
            })}
          </ul>
          <div className="sidebar-foot">
            <p>{!state.watching ? "Lapse is off" : state.paused ? "Expiration is paused" : "Expiration is on"}</p>
            {state.watching && (
              <IconButton icon={state.paused ? "play" : "pause"}
                label={state.paused ? "Resume automatic expiration" : "Pause automatic expiration"}
                onClick={() => dispatch({ type: "pause", on: !state.paused })} />
            )}
          </div>
        </nav>

        <main>
          <header className="toolbar">
            <h1>{everywhere ? "Search results" : place.name}</h1>
            {place.id !== "settings" && (
              <label className="search">
                <Icon name="search" />
                <input ref={search} type="search" value={query} onChange={(e) => setQuery(e.target.value)}
                  placeholder={place.id === "history" ? "Search history" : "Search all files"}
                  aria-label={place.id === "history" ? "Search history" : "Search all files"}
                  title={`Search (${mod}F)`} />
              </label>
            )}
          </header>
          <div className="content" key={place.id} ref={content} tabIndex={-1} onFocus={(e) => {
            lastRow.current = rows().findIndex((row) => row.closest(".row")!.contains(e.target));
          }}>
            <Screen files={files} query={text} list={list} />
          </div>
        </main>

        {selected.length > 0 && (
          <Details files={selected} picking={picking} onPick={setPicking} onClose={closeDetails} />
        )}

        {menu && (
          <FileMenu {...menu} onClose={() => setMenu(null)} onPickDate={() => {
            select(menu.files.map((f) => f.id));
            setPicking(true);
          }} />
        )}

        <div className="toast-area" role="status">
          {toast && (
            <div className="toast">
              <span>{toast.text}</span>
              {toast.undo && <button type="button" onClick={() => dispatch({ type: "undo" })}>Undo</button>}
            </div>
          )}
        </div>
      </div>
    </LapseContext>
  );
}
