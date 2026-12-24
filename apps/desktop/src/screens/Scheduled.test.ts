import { expect, test } from "vitest";
import { DAY, type LapseFile } from "../store";
import { groupByDeadline, matches } from "./Scheduled";

const now = 1_800_000_000_000;
const file = (name: string, days: number, state: LapseFile["state"] = "scheduled"): LapseFile => ({
  id: name, name, folder: "Downloads", bytes: 1, addedAt: now, state, scheduledAt: now, expiresAt: now + days * DAY,
});

test("groups by deadline with overdue first and no empty groups", () => {
  const files = [
    file("later", 31), file("month", 30), file("day", 1), file("overdue", -2), file("week", 1.01),
    file("review", 1, "review"),
  ];
  expect(groupByDeadline(files, now).map((g) => [g.name, g.files.map((f) => f.name)])).toEqual([
    ["Expiring soon", ["overdue", "day"]],
    ["This week", ["week"]],
    ["This month", ["month"]],
    ["Later", ["later"]],
  ]);
  expect(groupByDeadline([file("later", 90)], now).map((g) => g.name)).toEqual(["Later"]);
});

test("search covers name and folder", () => {
  expect(matches(file("Report.PDF", 1), "report")).toBe(true);
  expect(matches(file("Report.PDF", 1), "downloads")).toBe(true);
  expect(matches(file("Report.PDF", 1), "exports")).toBe(false);
});
