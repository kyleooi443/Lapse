// The window's data and words. The reducer only runs the samples that a browser shows.
// In the app, Rust decides about deadlines, reminders and removal (see backend.ts).
import { createContext, useContext } from "react";

export const DAY = 86_400_000;

export type FileState = "new" | "review" | "scheduled" | "protected" | "untracked" | "trashed" | "missing" | "unwatched";

export interface LapseFile {
  id: string;
  name: string;
  folder: string;
  bytes: number;
  addedAt: number;
  state: FileState;
  /** Why a file is in review, as a sentence for the user. */
  reason?: string;
  scheduledAt?: number;
  expiresAt?: number;
}

export type HistoryType =
  | "scheduled"
  | "protected"
  | "unprotected"
  | "cancelled"
  | "reopened"
  | "trashed"
  | "restored"
  | "missing"
  | "review";

export interface HistoryEntry {
  id: string;
  fileId: string;
  name: string;
  type: HistoryType;
  at: number;
  /** Why the file went to review, as a sentence. */
  reason?: string;
  /** The deadline that was set. */
  expiresAt?: number;
}

export interface WatchedFolder {
  id: string;
  name: string;
  /** Where it is, such as `~/Desktop`. */
  place: string;
  /** Why Lapse cannot look inside, as a sentence. */
  problem?: string;
}

/** Mirrors `Window` in `app.rs`. */
export interface Data {
  files: LapseFile[];
  /** Newest first. */
  history: HistoryEntry[];
  folders: WatchedFolder[];
  /** Whether the system starts Lapse for new files and deadlines. */
  watching: boolean;
  paused: boolean;
  /** Whether a popup asks about each new file. */
  askNew: boolean;
  /** Whether Lapse asks once more before a deadline. */
  remind: boolean;
}

export interface Toast {
  id: number;
  text: string;
  undo?: { before: Data; ids: string[] };
}

export interface State extends Data {
  toast?: Toast;
}

export type FileAction = "keep" | "protect" | "unprotect" | "dismiss" | "cancel" | "trash" | "restore";

/** The states each action may start from. */
const FROM: Record<FileAction, FileState[]> = {
  keep: ["new", "review", "scheduled", "untracked"],
  protect: ["new", "review", "scheduled", "untracked"],
  unprotect: ["protected"],
  dismiss: ["new"],
  cancel: ["scheduled", "review"],
  trash: ["review"],
  restore: ["trashed"],
};

/** True when the action applies to every one of these files. */
export const can = (type: FileAction, files: LapseFile[]) =>
  files.length > 0 && files.every((f) => FROM[type].includes(f.state));

export type Action =
  | { type: "keep"; ids: string[]; until: number; now: number }
  | { type: Exclude<FileAction, "keep">; ids: string[]; now: number }
  | { type: "pause" | "watch" | "askNew" | "remind"; on: boolean }
  | { type: "addFolders" }
  | { type: "removeFolder"; id: string }
  | { type: "undo" }
  | { type: "clearToast"; id: number };

/** Add ?platform=windows or ?platform=mac to the address to preview the other system. */
const preview = typeof location === "undefined" ? null : new URLSearchParams(location.search).get("platform");
export const isWindows = preview
  ? preview === "windows"
  : typeof navigator !== "undefined" && /Win/.test(navigator.userAgent);
export const TRASH = isWindows ? "Recycle Bin" : "Trash";

let nextId = 1000;
export const toastId = () => nextId++;

const list = (names: string[]) => new Intl.ListFormat("en").format(names);

/** The watched folders in a sentence. */
export const folderNames = ({ folders }: Data) =>
  folders.length > 2 ? "your watched folders" : list(folders.map((f) => f.name)) || "Downloads";

/** What the user reads after `names` were added. */
export const saidAdded = (names: string[], { watching }: Data) =>
  watching ? `Lapse asks about files that arrive in ${list(names)} from now on.`
    : `Added ${list(names)}. Lapse is still off.`;

export const saidRemoved = (name: string) =>
  `Lapse does not watch ${name} any more. Its files stay where they are, and their schedules are cancelled.`;

/** What the user reads after an action on `n` files. */
export function said(action: Exclude<Action, { type: "undo" | "clearToast" | "addFolders" | "removeFolder" }>, n: number): string {
  const stay = n === 1 ? "The file stays where it is." : "The files stay where they are.";
  switch (action.type) {
    case "keep":
      return `${n === 1 ? "Scheduled" : `${n} files scheduled`} to move to ${TRASH} on ${formatDateTime(action.until)}.`;
    case "protect":
      return n === 1 ? "This file never expires." : `${n} files never expire.`;
    case "unprotect":
      return `Protection removed. Choose how long to keep ${n === 1 ? "it" : "them"} in To decide.`;
    case "dismiss":
      return `Nothing scheduled. ${stay}`;
    case "cancel":
      return `Schedule cancelled. ${stay}`;
    case "trash":
      return `Moved ${n === 1 ? "" : `${n} files `}to ${TRASH}.`;
    case "restore":
      return n === 1 ? "Restored. It has no expiration now." : `${n} files restored. They have no expiration now.`;
    case "pause":
      return action.on ? "Automatic expiration is paused." : "Automatic expiration is on.";
    case "watch":
      return action.on ? "Lapse is on. It asks about files that arrive from now on." : "Lapse is off. Your files stay where they are.";
    case "remind":
      return action.on ? "Lapse asks once more before each deadline." : "Files move on time without a reminder.";
    case "askNew":
      return action.on ? "Lapse asks about each new file." : "New files wait in To decide.";
  }
}

/** A trip to or from the Trash is not undone here, and a file in review has no future deadline to go back to. */
export const canUndo = (type: FileAction, files: LapseFile[]) =>
  type !== "trash" && type !== "restore" && files.every((f) => f.state !== "review");

/** Where each action leads, and what History calls it. */
const RESULT: Record<FileAction, [state: FileState, log: HistoryType | null]> = {
  keep: ["scheduled", "scheduled"],
  protect: ["protected", "protected"],
  unprotect: ["new", "unprotected"],
  dismiss: ["untracked", null],
  cancel: ["untracked", "cancelled"],
  trash: ["trashed", "trashed"],
  restore: ["untracked", "restored"],
};

export function reducer(state: State, action: Action): State {
  const { toast: _, ...before } = state;
  const toast = (undo?: Toast["undo"], n = 0): Toast =>
    ({ id: toastId(), text: said(action as Parameters<typeof said>[0], n), undo });

  switch (action.type) {
    case "pause":
      return { ...state, paused: action.on, toast: toast() };
    case "watch":
      return { ...state, watching: action.on, toast: toast() };
    case "askNew":
      return { ...state, askNew: action.on };
    case "remind":
      return { ...state, remind: action.on };
    case "addFolders": {
      if (state.folders.some((f) => f.name === "Desktop")) return state;
      const desktop = { id: `d${nextId++}`, name: "Desktop", place: isWindows ? "C:\\Users\\me\\Desktop" : "~/Desktop" };
      return { ...state, folders: [...state.folders, desktop], toast: { id: toastId(), text: saidAdded(["Desktop"], state) } };
    }
    case "removeFolder": {
      const gone = state.folders.find((f) => f.id === action.id);
      if (!gone || state.folders.length === 1) return state;
      const folders = state.folders.filter((f) => f !== gone);
      return { ...state, folders, toast: { id: toastId(), text: saidRemoved(gone.name) } };
    }
    case "undo":
      return state.toast?.undo?.before ?? state;
    case "clearToast":
      return state.toast?.id === action.id ? before : state;
    default: {
      const { type, now } = action;
      if (type === "keep" && action.until <= now) return state;
      const files = state.files.filter((f) => action.ids.includes(f.id) && can(type, [f]));
      if (files.length === 0) return state;
      const [to, log] = RESULT[type];
      const times = type === "keep" ? { scheduledAt: now, expiresAt: action.until } : {};
      const entries = files.flatMap((f): HistoryEntry[] =>
        log ? [{ id: `h${nextId++}`, fileId: f.id, name: f.name, type: log, at: now, expiresAt: times.expiresAt }] : []);
      const ids = files.map((f) => f.id);
      return {
        ...state,
        files: state.files.map((f) => (files.includes(f)
          ? { ...f, state: to, reason: undefined, scheduledAt: undefined, expiresAt: undefined, ...times } : f)),
        history: [...entries, ...state.history],
        toast: toast(canUndo(type, files) ? { before, ids } : undefined, files.length),
      };
    }
  }
}

/** Files that Lapse cannot see now. */
export const isAway = (f: LapseFile) => f.state === "missing" || f.state === "unwatched";

/** The number shown beside "To decide". */
export const needsDecision = (f: LapseFile) => f.state === "new" || f.state === "review";

export function formatDateTime(at: number): string {
  const date = new Date(at);
  const year = date.getFullYear() === new Date().getFullYear() ? undefined : "numeric";
  return date.toLocaleString(undefined, {
    weekday: "short", month: "short", day: "numeric", year, hour: "numeric", minute: "2-digit",
  });
}

export function formatDate(at: number): string {
  return new Date(at).toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
}

export function formatBytes(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let n = bytes;
  let unit = "B";
  for (const u of units) {
    if (n < 1000) break;
    n /= 1000;
    unit = u;
  }
  return `${n < 10 ? n.toFixed(1) : Math.round(n)} ${unit}`;
}

/** "in 5 hours", "in 12 days", or "overdue". */
export function timeLeft(expiresAt: number, now: number): string {
  const ms = expiresAt - now;
  if (ms <= 0) return "overdue";
  const minutes = Math.round(ms / 60_000);
  if (minutes < 60) return `in ${Math.max(1, minutes)} min`;
  const hours = Math.round(ms / 3_600_000);
  if (hours < 48) return `in ${hours} hour${hours === 1 ? "" : "s"}`;
  return `in ${Math.round(ms / DAY)} days`;
}

export function sampleState(now: number): State {
  const file = (
    id: string, name: string, folder: string, bytes: number, addedDays: number, state: FileState,
    keptDays?: number, extra?: Partial<LapseFile>,
  ): LapseFile => {
    const at = now - addedDays * DAY;
    const scheduled = keptDays === undefined ? {} : { scheduledAt: at, expiresAt: at + keptDays * DAY };
    return { id, name, folder, bytes, addedAt: at, state, ...scheduled, ...extra };
  };
  return {
    files: [
      file("f1", "Figma-126.2.dmg", "Downloads", 184e6, 0.01, "new"),
      file("f2", "Midterm-reviewer.pdf", "Downloads", 2.4e6, 0.04, "new"),
      file("f3", "campus-photos.zip", "Downloads", 612e6, 0.2, "new"),
      file("f4", "budget-draft.xlsx", "Downloads", 88e3, 8, "review", 7, {
        reason: "It changed after you chose.",
      }),
      file("f5", "node-v26.13.0.pkg", "Downloads", 91e6, 9, "review", 7, {
        reason: "Its time passed while Lapse could not run.",
      }),
      file("f6", "event-poster-export.png", "Downloads", 14e6, 6.8, "scheduled", 7),
      file("f7", "zoom-recording.mp4", "Downloads", 1.3e9, 0.3, "scheduled", 1),
      file("f8", "lab-worksheet-4.docx", "Downloads", 340e3, 3, "scheduled", 7),
      file("f9", "icons-reference.zip", "Downloads", 48e6, 2, "scheduled", 7),
      file("f10", "blender-test-render.mov", "Downloads", 730e6, 12, "scheduled", 30),
      file("f11", "internship-form.pdf", "Downloads", 210e3, 5, "scheduled", 30),
      file("f12", "dataset-sample.csv", "Downloads", 27e6, 20, "scheduled", 90),
      file("f13", "Enrollment-certificate.pdf", "Downloads", 460e3, 40, "protected"),
      file("f14", "passport-photo.jpg", "Downloads", 3.1e6, 62, "protected"),
      file("f15", "old-installer.dmg", "Downloads", 402e6, 9, "trashed"),
      file("f16", "slides-v1.pptx", "Downloads", 19e6, 33, "trashed"),
      file("f17", "course-outline-2025.pdf", "Downloads", 1.1e6, 140, "untracked"),
      file("f18", "team-photo.png", "Downloads", 6.2e6, 88, "untracked"),
      file("f19", "draft-notes.txt", "Downloads", 4e3, 12, "missing"),
    ],
    history: [
      { id: "h1", fileId: "f5", name: "node-v26.13.0.pkg", type: "review", at: now - 0.3 * DAY, reason: "Its time passed while Lapse could not run." },
      { id: "h2", fileId: "f7", name: "zoom-recording.mp4", type: "scheduled", at: now - 0.3 * DAY, expiresAt: now + 0.7 * DAY },
      { id: "h3", fileId: "f4", name: "budget-draft.xlsx", type: "review", at: now - 1.1 * DAY, reason: "It changed after you chose." },
      { id: "h4", fileId: "f15", name: "old-installer.dmg", type: "trashed", at: now - 2 * DAY },
      { id: "h5", fileId: "f9", name: "icons-reference.zip", type: "scheduled", at: now - 2 * DAY, expiresAt: now + 5 * DAY },
      { id: "h6", fileId: "f16", name: "slides-v1.pptx", type: "trashed", at: now - 3 * DAY },
      { id: "h8", fileId: "f19", name: "draft-notes.txt", type: "missing", at: now - 4 * DAY },
      { id: "h7", fileId: "f14", name: "passport-photo.jpg", type: "protected", at: now - 62 * DAY },
    ],
    folders: [{ id: "d1", name: "Downloads", place: isWindows ? "C:\\Users\\me\\Downloads" : "~/Downloads" }],
    watching: true,
    paused: false,
    askNew: true,
    remind: false,
  };
}

export interface Lapse {
  state: State;
  dispatch: (action: Action) => void;
  now: number;
}

export const LapseContext = createContext<Lapse | null>(null);

export function useLapse(): Lapse {
  const lapse = useContext(LapseContext);
  if (!lapse) throw new Error("LapseContext is missing");
  return lapse;
}
