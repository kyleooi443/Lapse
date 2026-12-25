// Where the window gets its data: the Rust side in the app, samples in a browser.
import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import {
  type Action, canUndo, type Data, reducer, said, saidAdded, saidRemoved, sampleState, type State, type Toast, toastId,
} from "./store";

export type Invoke = <T>(command: string, args?: object) => Promise<T>;

declare global {
  interface Window {
    __TAURI__?: { core: { invoke: Invoke } };
  }
}

/** What an action did. Mirrors `Outcome` in `desk.rs`. */
export interface Outcome {
  changed: string[];
  lockedInTrash?: string | null;
}

export interface Source {
  /** Null until the first read. */
  state: State | null;
  dispatch: (action: Action) => void;
  /** Why there is nothing to show, as a sentence. */
  error?: string;
}

/** Sends one action to the Rust side. Returns what to tell the user. */
export async function perform(invoke: Invoke, state: State, action: Action): Promise<Toast | undefined> {
  const say = (text: string, undo?: Toast["undo"]): Toast => ({ id: toastId(), text, undo });
  switch (action.type) {
    case "undo": {
      const undo = state.toast?.undo;
      if (!undo) return;
      const before = undo.before.files
        .filter((f) => undo.ids.includes(f.id))
        .map(({ id, state, expiresAt }) => ({ id, state, expiresAt }));
      const { changed } = await invoke<Outcome>("undo", { before });
      return changed.length === before.length ? undefined
        : say("Not everything could be undone. Lapse left the other files as they are.");
    }
    case "clearToast":
      return;
    case "pause":
      await invoke("set_paused", { on: action.on });
      return say(said(action, 0));
    case "watch":
      await invoke("set_watching", { on: action.on });
      return say(said(action, 0));
    case "addFolders": {
      const names = await invoke<string[]>("add_folders");
      return names.length > 0 ? say(saidAdded(names, state)) : undefined;
    }
    case "removeFolder": {
      const { id } = action;
      await invoke("remove_folder", { id });
      return say(saidRemoved(state.folders.find((f) => f.id === id)?.name ?? "that folder"));
    }
    case "askNew":
      await invoke("set_ask_new", { on: action.on });
      return;
    case "remind":
      await invoke("set_remind", { on: action.on });
      return;
    default: {
      const { type, ids } = action;
      const { changed, lockedInTrash } = await invoke<Outcome>("act", {
        action: type, ids, until: type === "keep" ? action.until : null,
      });
      if (lockedInTrash) {
        const folder = state.files.find((f) => ids.includes(f.id))?.folder;
        return say(`macOS lets only Finder take files out of Trash. Finder shows the file now: drag it back to ${folder}.`);
      }
      if (changed.length === 0) return say("Nothing changed. The file is different from when this list was made.");
      const { toast: _, ...before } = state;
      const files = state.files.filter((f) => changed.includes(f.id));
      return say(said(action, changed.length), canUndo(type, files) ? { before, ids: changed } : undefined);
    }
  }
}

function useReal(invoke: Invoke): Source {
  const [data, setData] = useState<Data | null>(null);
  const [toast, setToast] = useState<Toast>();
  const [error, setError] = useState<string>();
  const newest = useRef(0);

  const load = useCallback(async () => {
    const turn = ++newest.current;
    try {
      const next = await invoke<Data>("read");
      if (turn !== newest.current) return;
      // The same data keeps the same object, so an idle window does not redraw.
      setData((old) => (JSON.stringify(old) === JSON.stringify(next) ? old : next));
      setError(undefined);
    } catch (e) {
      if (turn === newest.current) setError(String(e));
    }
  }, [invoke]);

  // Lapse also changes files while this window is open, for example from its popup.
  useEffect(() => {
    const refresh = () => { if (document.visibilityState === "visible") void load(); };
    void load(); // Even when covered, or the window would open empty.
    const timer = setInterval(refresh, 5000);
    window.addEventListener("focus", refresh);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", refresh);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [load]);

  const state = data && { ...data, toast };
  const dispatch = (action: Action) => {
    if (!state) return;
    if (action.type === "clearToast") {
      setToast((now) => (now?.id === action.id ? undefined : now));
      return;
    }
    perform(invoke, state, action)
      .catch((e): Toast => ({ id: toastId(), text: String(e) }))
      .then(async (said) => {
        await load();
        setToast(said);
      });
  };
  return { state, dispatch, error };
}

function useSample(): Source {
  const [state, dispatch] = useReducer(reducer, Date.now(), sampleState);
  return { state, dispatch };
}

const invoke = typeof window === "undefined" ? undefined : window.__TAURI__?.core.invoke;
export const isReal = invoke !== undefined;
export const useSource = invoke ? () => useReal(invoke) : useSample;
