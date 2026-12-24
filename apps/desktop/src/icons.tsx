import { fileKind, type FileKind } from "./fileKind";

const CALENDAR = "M4.3 3.2h7.4a2 2 0 0 1 2 2v6.5a2 2 0 0 1-2 2H4.3a2 2 0 0 1-2-2V5.2a2 2 0 0 1 2-2zM2.3 6.6h11.4M5.3 1.9v2.3M10.7 1.9v2.3";
const SHIELD = "M8 1.8c1.5 1.1 3.2 1.6 5 1.7v4.1c0 3.2-2 5.4-5 6.6-3-1.2-5-3.4-5-6.6V3.5c1.8-.1 3.5-.6 5-1.7z";

/** Drawn as lines on a 16 px grid. `solid` is filled instead. */
const ICONS = {
  decide: { line: "M2 9.2 3.9 4.1A1.6 1.6 0 0 1 5.4 3h5.2a1.6 1.6 0 0 1 1.5 1.1L14 9.2v2.3a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5zM2 9.2h3.3c.3 0 .5.2.6.5a2.2 2.2 0 0 0 4.2 0c.1-.3.3-.5.6-.5H14" },
  scheduled: { line: CALENDAR, solid: "M6.3 8.3a3.4 3.4 0 0 1 3.4 3.4H7.6a.6.6 0 0 1-.6-.6z" },
  date: { line: CALENDAR },
  unscheduled: { line: `${CALENDAR}M6 10.2h4` },
  protected: { line: `${SHIELD}M5.7 8.1l1.6 1.6 3-3.3` },
  history: { line: "M2.4 8a5.6 5.6 0 1 0 1.7-4L2.6 5.4M2.5 2.6v2.9h2.9M8 5v3.2l2.1 1.3" },
  settings: { line: "M6.73 3.42L6.97 1.99L9.03 1.99L9.27 3.42L10.34 3.87L11.52 3.02L12.98 4.48L12.13 5.66L12.58 6.73L14.01 6.97L14.01 9.03L12.58 9.27L12.13 10.34L12.98 11.52L11.52 12.98L10.34 12.13L9.27 12.58L9.03 14.01L6.97 14.01L6.73 12.58L5.66 12.13L4.48 12.98L3.02 11.52L3.87 10.34L3.42 9.27L1.99 9.03L1.99 6.97L3.42 6.73L3.87 5.66L3.02 4.48L4.48 3.02L5.66 3.87zM8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4" },
  search: { line: "M6.9 2.5a4.4 4.4 0 1 0 0 8.8 4.4 4.4 0 0 0 0-8.8M10.2 10.2l3.4 3.4" },
  more: { solid: "M3.2 6.8a1.2 1.2 0 1 0 0 2.4 1.2 1.2 0 0 0 0-2.4M8 6.8a1.2 1.2 0 1 0 0 2.4 1.2 1.2 0 0 0 0-2.4M12.8 6.8a1.2 1.2 0 1 0 0 2.4 1.2 1.2 0 0 0 0-2.4" },
  close: { line: "M4.2 4.2l7.6 7.6M11.8 4.2l-7.6 7.6" },
  trash: { line: "M2.8 4.3h10.4M6 4.2v-.8a1.2 1.2 0 0 1 1.2-1.2h1.6A1.2 1.2 0 0 1 10 3.4v.8M4 4.3l.5 7.9a1.6 1.6 0 0 0 1.6 1.5h3.8a1.6 1.6 0 0 0 1.6-1.5l.5-7.9M6.7 7v3.9M9.3 7v3.9" },
  restore: { line: "M5.6 2.9 2.6 5.9l3 3M2.9 5.9h6.6a3.6 3.6 0 0 1 0 7.2H6.2" },
  cancel: { line: `${CALENDAR}M6.5 8.7l3 3M9.5 8.7l-3 3` },
  unprotect: { line: `${SHIELD}M2 2l12 12` },
  later: { line: "M8 2.2a5.8 5.8 0 1 0 0 11.6A5.8 5.8 0 0 0 8 2.2M8 4.9V8l2.2 1.4" },
  folder: { line: "M2 5a1.6 1.6 0 0 1 1.6-1.6h2.5c.4 0 .8.2 1.1.5l.8.9h4.4A1.6 1.6 0 0 1 14 6.4v5a1.6 1.6 0 0 1-1.6 1.6H3.6A1.6 1.6 0 0 1 2 11.4zM2 7.4h12" },
  bell: { line: "M3 11.1c1-.9 1.5-1.9 1.5-4.1a3.5 3.5 0 0 1 7 0c0 2.2.5 3.2 1.5 4.1zM6.6 13.4a1.6 1.6 0 0 0 2.8 0" },
  pause: { solid: "M4.9 3.4h1.4a.6.6 0 0 1 .6.6v8a.6.6 0 0 1-.6.6H4.9a.6.6 0 0 1-.6-.6V4a.6.6 0 0 1 .6-.6M9.7 3.4h1.4a.6.6 0 0 1 .6.6v8a.6.6 0 0 1-.6.6H9.7a.6.6 0 0 1-.6-.6V4a.6.6 0 0 1 .6-.6" },
  play: { solid: "M5.2 3.6v8.8a.6.6 0 0 0 .9.5l7.1-4.4a.6.6 0 0 0 0-1L6.1 3.1a.6.6 0 0 0-.9.5z" },
  download: { line: "M8 2.4v7.4M4.9 6.9 8 10l3.1-3.1M2.6 11v1.2a1.5 1.5 0 0 0 1.5 1.5h7.8a1.5 1.5 0 0 0 1.5-1.5V11" },
  lock: { line: "M4.6 7.1h6.8a1.4 1.4 0 0 1 1.4 1.4v3.8a1.4 1.4 0 0 1-1.4 1.4H4.6a1.4 1.4 0 0 1-1.4-1.4V8.5a1.4 1.4 0 0 1 1.4-1.4zM5.3 7V5a2.7 2.7 0 0 1 5.4 0v2" },
  warning: { line: "M6.9 3.1 2 11.7a1.3 1.3 0 0 0 1.1 1.9h9.8a1.3 1.3 0 0 0 1.1-1.9L9.1 3.1a1.3 1.3 0 0 0-2.2 0zM8 6.3v2.9", solid: "M8 10.6a.8.8 0 1 0 0 1.6.8.8 0 0 0 0-1.6" },
} satisfies Record<string, { line?: string; solid?: string }>;

export type IconName = keyof typeof ICONS;

/** Always hidden from screen readers: the text or label beside it carries the meaning. */
export function Icon({ name }: { name: IconName }) {
  const { line, solid }: { line?: string; solid?: string } = ICONS[name];
  return (
    <svg className="icon" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
      {line && <path d={line} />}
      {solid && <path className="solid" d={solid} />}
    </svg>
  );
}

/** The page from the Lapse logo. Its corner is a separate, lighter piece. */
const PAGE = {
  body: "M9 3h9v6.5a1.5 1.5 0 0 0 1.5 1.5H26v15a3 3 0 0 1-3 3H9a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3z",
  light: "M20 3a6 6 0 0 1 6 6h-5.2a.8.8 0 0 1-.8-.8z",
};
const FRAME = { body: "M6 6h20a3 3 0 0 1 3 3v14a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V9a3 3 0 0 1 3-3z" };

/** Solid shapes on a 32 px grid. `line` and `solid` are the picture on top, in the background color. */
const FILES: Record<FileKind, { body: string; light?: string; line?: string; solid?: string }> = {
  image: { ...FRAME, solid: "M6.3 21.8l5.6-6.5a1 1 0 0 1 1.5 0l4.3 5 2.1-2.1a1 1 0 0 1 1.4 0l4.5 3.7a.7.7 0 0 1-.4 1.2H6.8a.7.7 0 0 1-.5-1.3M21.8 9.6a2.2 2.2 0 1 0 0 4.4 2.2 2.2 0 0 0 0-4.4" },
  video: { ...FRAME, solid: "M5.4 9h2.4v2.6H5.4zM5.4 14.7h2.4v2.6H5.4zM5.4 20.4h2.4V23H5.4zM24.2 9h2.4v2.6h-2.4zM24.2 14.7h2.4v2.6h-2.4zM24.2 20.4h2.4V23h-2.4zM13 11.9v8.2a.8.8 0 0 0 1.2.7l6.6-4.1a.8.8 0 0 0 0-1.4l-6.6-4.1a.8.8 0 0 0-1.2.7z" },
  audio: { ...PAGE, line: "M14 23.3v-7.9l7-1.6v7.9", solid: "M12.1 21.2a2.2 2.2 0 1 0 0 4.4 2.2 2.2 0 0 0 0-4.4M19.1 19.6a2.2 2.2 0 1 0 0 4.4 2.2 2.2 0 0 0 0-4.4" },
  document: { ...PAGE, line: "M10.5 15.5h11M10.5 19.7h11M10.5 23.9h6.5" },
  spreadsheet: { ...PAGE, solid: "M9.5 14.2h5.8v3H9.5zM16.8 14.2h5.7v3h-5.7zM9.5 18.7h5.8v3H9.5zM16.8 18.7h5.7v3h-5.7zM9.5 23.2h5.8v3H9.5zM16.8 23.2h5.7v3h-5.7z" },
  archive: { ...PAGE, solid: "M10 3h2.6v2.6H10zM12.6 5.6h2.6v2.6h-2.6zM10 8.2h2.6v2.6H10zM12.6 10.8h2.6v2.6h-2.6zM10 13.4h2.6V16H10zM10.8 17.6h3.6a.8.8 0 0 1 .8.8v5.8a.8.8 0 0 1-.8.8h-3.6a.8.8 0 0 1-.8-.8v-5.8a.8.8 0 0 1 .8-.8" },
  installer: {
    body: "M9 4h14a4 4 0 0 1 4 4v11.5H5V8a4 4 0 0 1 4-4z",
    light: "M5 21.5h22V24a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4z",
    line: "M16 7.8v7.6M12.4 12l3.6 3.6 3.6-3.6",
  },
  generic: PAGE,
};

/** The kind of a file as a picture. The details pane says the kind in words. */
export function FileIcon({ name }: { name: string }) {
  const { body, light, line, solid } = FILES[fileKind(name)];
  return (
    <svg className="file-icon" viewBox="0 0 32 32" width="28" height="28" aria-hidden="true">
      <path d={body} />
      {light && <path className="light" d={light} />}
      {line && <path className="line" d={line} />}
      {solid && <path className="solid" d={solid} />}
    </svg>
  );
}
