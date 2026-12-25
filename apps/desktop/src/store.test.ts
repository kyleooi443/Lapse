import { expect, test } from "vitest";
import { type Action, can, DAY, type FileState, folderNames, reducer, sampleState, type State } from "./store";

const now = Date.UTC(2026, 11, 24, 10);
const start = sampleState(now);

const fileIn = (state: State, wanted: FileState) => state.files.find((f) => f.state === wanted)!;
const byId = (state: State, id: string) => state.files.find((f) => f.id === id)!;

test("dismissing a new file schedules nothing", () => {
  const { id } = fileIn(start, "new");
  const next = byId(reducer(start, { type: "dismiss", ids: [id], now }), id);
  expect(next.state).toBe("untracked");
  expect(next.expiresAt).toBeUndefined();
});

test("a chosen date becomes the exact deadline", () => {
  const { id } = fileIn(start, "new");
  const next = byId(reducer(start, { type: "keep", ids: [id], until: now + 7 * DAY, now }), id);
  expect(next).toMatchObject({ state: "scheduled", expiresAt: now + 7 * DAY });
});

test.each([now, now - 1])("a deadline that is not in the future is refused", (until) => {
  const { id } = fileIn(start, "new");
  expect(reducer(start, { type: "keep", ids: [id], until, now })).toBe(start);
});

test.each<FileState>(["new", "scheduled", "protected", "trashed"])(
  "a %s file cannot be moved to Trash by hand",
  (state) => {
    expect(reducer(start, { type: "trash", ids: [fileIn(start, state).id], now })).toBe(start);
  },
);

test("a file in review can be moved to Trash by hand", () => {
  const { id } = fileIn(start, "review");
  expect(byId(reducer(start, { type: "trash", ids: [id], now }), id).state).toBe("trashed");
});

test("never expire clears the deadline", () => {
  const { id } = fileIn(start, "scheduled");
  const next = byId(reducer(start, { type: "protect", ids: [id], now }), id);
  expect(next.state).toBe("protected");
  expect(next.expiresAt).toBeUndefined();
});

test("a protected file cannot be scheduled until protection is removed", () => {
  const { id } = fileIn(start, "protected");
  expect(reducer(start, { type: "keep", ids: [id], until: now + DAY, now })).toBe(start);
});

test("a restored file has no deadline", () => {
  const { id } = fileIn(start, "review");
  const trashed = reducer(start, { type: "trash", ids: [id], now });
  const next = byId(reducer(trashed, { type: "restore", ids: [id], now }), id);
  expect(next.state).toBe("untracked");
  expect(next.expiresAt).toBeUndefined();
});

test("undo brings back the previous state", () => {
  const actions: Action[] = [
    { type: "keep", ids: [fileIn(start, "new").id], until: now + DAY, now },
    { type: "protect", ids: [fileIn(start, "scheduled").id], now },
    { type: "cancel", ids: [fileIn(start, "scheduled").id], now },
  ];
  for (const action of actions) {
    const changed = reducer(start, action);
    expect(changed).not.toEqual(start);
    expect(reducer(changed, { type: "undo" })).toEqual(start);
  }
});

test("pausing changes no file", () => {
  const next = reducer(start, { type: "pause", on: true });
  expect(next.paused).toBe(true);
  expect(next.files).toEqual(start.files);
});

test("several files are decided at once and undone at once", () => {
  const ids = start.files.filter((f) => f.state === "new" || f.state === "untracked").map((f) => f.id);
  const next = reducer(start, { type: "keep", ids, until: now + 7 * DAY, now });
  for (const id of ids) expect(byId(next, id)).toMatchObject({ state: "scheduled", expiresAt: now + 7 * DAY });
  expect(next.history.length).toBe(start.history.length + ids.length);
  expect(next.toast?.text).toMatch(/^5 files scheduled/);
  expect(reducer(next, { type: "undo" })).toEqual(start);
});

test("deciding for several files leaves out those the action does not apply to", () => {
  const fresh = fileIn(start, "new");
  const review = fileIn(start, "review");
  const next = reducer(start, { type: "trash", ids: [fresh.id, review.id], now });
  expect(byId(next, fresh.id)).toEqual(fresh);
  expect(byId(next, review.id).state).toBe("trashed");
  expect(next.toast?.text).toMatch(/^Moved to/);
});

test("an action is offered only when it applies to every selected file", () => {
  const [fresh, review] = [fileIn(start, "new"), fileIn(start, "review")];
  expect(can("keep", [fresh, review])).toBe(true);
  expect(can("trash", [review])).toBe(true);
  expect(can("trash", [fresh, review])).toBe(false);
  expect(can("keep", [])).toBe(false);
});

test("the watched folders read well in a sentence", () => {
  const named = (...names: string[]) =>
    folderNames({ ...start, folders: names.map((name) => ({ id: name, name, place: name })) });
  expect(named()).toBe("Downloads");
  expect(named("Desktop")).toBe("Desktop");
  expect(named("Downloads", "Desktop")).toBe("Downloads and Desktop");
  expect(named("a", "b", "c")).toBe("your watched folders");
});
