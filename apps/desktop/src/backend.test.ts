import { expect, test } from "vitest";
import { type Invoke, type Outcome, perform } from "./backend";
import { type Action, DAY, type FileState, sampleState, type State } from "./store";

const now = Date.UTC(2026, 11, 24, 10);
const start = sampleState(now);
const idOf = (state: FileState) => start.files.find((f) => f.state === state)!.id;

/** Answers every call with `outcome` and records what was sent. */
async function send(action: Action, outcome: Partial<Outcome> = {}, state: State = start) {
  const calls: [string, unknown][] = [];
  const invoke = (async (command: string, args: unknown) => {
    calls.push([command, args]);
    return { changed: [], ...outcome };
  }) as Invoke;
  return { toast: await perform(invoke, state, action), calls };
}

test("a deadline is sent as a time, never as a path", async () => {
  const ids = [idOf("new")];
  const { calls, toast } = await send({ type: "keep", ids, until: now + DAY, now }, { changed: ids });
  expect(calls).toEqual([["act", { action: "keep", ids, until: now + DAY }]]);
  expect(toast?.text).toMatch(/^Scheduled to move to/);
});

test("undo sends back what the changed files were, and only those", async () => {
  const [scheduled, fresh] = [idOf("scheduled"), idOf("new")];
  const { toast } = await send({ type: "protect", ids: [scheduled, fresh], now }, { changed: [scheduled] });
  const { calls } = await send({ type: "undo" }, { changed: [scheduled] }, { ...start, toast });
  const { expiresAt } = start.files.find((f) => f.id === scheduled)!;
  expect(calls).toEqual([["undo", { before: [{ id: scheduled, state: "scheduled", expiresAt }] }]]);
});

test("a file that was in review offers no undo, because its old deadline has passed", async () => {
  const ids = [idOf("review")];
  const { toast } = await send({ type: "protect", ids, now }, { changed: ids });
  expect(toast).toBeDefined();
  expect(toast?.undo).toBeUndefined();
});

test("a refused action does not claim success", async () => {
  const { toast } = await send({ type: "trash", ids: [idOf("review")], now });
  expect(toast?.text).toMatch(/^Nothing changed/);
});

test("a file that only Finder can restore says what to do", async () => {
  const { toast } = await send({ type: "restore", ids: [idOf("trashed")], now }, { lockedInTrash: "/trash/a.png" });
  expect(toast?.text).toMatch(/drag it back to Downloads/);
});

test("an undo that did not reach every file says so", async () => {
  const ids = [idOf("new")];
  const { toast } = await send({ type: "protect", ids, now }, { changed: ids });
  expect((await send({ type: "undo" }, { changed: [] }, { ...start, toast })).toast?.text).toMatch(/^Not everything/);
});

test("reminders are off until the user turns them on", async () => {
  expect(start.remind).toBe(false);
  expect((await send({ type: "remind", on: true })).calls).toEqual([["set_remind", { on: true }]]);
});

test("the page never names the folder that it adds", async () => {
  const calls: [string, unknown][] = [];
  const pick = (names: string[]) => (async (command: string, args: unknown) => {
    calls.push([command, args]);
    return names;
  }) as Invoke;
  expect((await perform(pick(["Desktop", "Notes"]), start, { type: "addFolders" }))?.text).toMatch(/Desktop and Notes/);
  expect(calls).toEqual([["add_folders", undefined]]);
  expect(await perform(pick([]), start, { type: "addFolders" })).toBeUndefined();
  expect((await perform(pick(["Desktop"]), { ...start, watching: false }, { type: "addFolders" }))?.text).toMatch(/still off/);
});

test("a removed folder says what happens to its files", async () => {
  const id = start.folders[0]!.id;
  const { calls, toast } = await send({ type: "removeFolder", id });
  expect(calls).toEqual([["remove_folder", { id }]]);
  expect(toast?.text).toMatch(/not watch Downloads.*stay where they are.*cancelled/);
});
