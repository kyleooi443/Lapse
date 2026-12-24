import { expect, test } from "vitest";
import { fileKind } from "./fileKind";

test.each([
  ["passport-photo.JPG", "image"],
  ["blender-test-render.mov", "video"],
  ["voice-memo.m4a", "audio"],
  ["Midterm-reviewer.pdf", "document"],
  ["dataset-sample.csv", "spreadsheet"],
  ["backup.tar.gz", "archive"],
  ["node-v26.13.0.pkg", "installer"],
  ["setup.msi", "installer"],
  ["notes.unknown", "generic"],
  ["zip", "generic"],
  [".zip", "generic"],
])("%s is shown as %s", (name, kind) => {
  expect(fileKind(name)).toBe(kind);
});
