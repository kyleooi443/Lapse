export type FileKind =
  | "image" | "video" | "audio" | "document" | "spreadsheet" | "archive" | "installer" | "generic";

const EXTENSIONS: Record<Exclude<FileKind, "generic">, string> = {
  image: "png jpg jpeg gif webp heic svg bmp tif tiff avif ico psd",
  video: "mp4 mov m4v mkv avi webm wmv",
  audio: "mp3 m4a wav aac flac ogg wma aiff",
  document: "pdf doc docx odt pages rtf txt md ppt pptx odp key epub",
  spreadsheet: "xls xlsx csv tsv ods numbers",
  archive: "zip rar 7z tar gz tgz bz2 xz",
  installer: "dmg pkg iso exe msi msix appx",
};

const KINDS = new Map(Object.entries(EXTENSIONS).flatMap(([kind, list]) =>
  list.split(" ").map((extension) => [extension, kind as FileKind] as const)));

export const KIND_NAMES: Record<FileKind, string> = {
  image: "Image",
  video: "Video",
  audio: "Audio",
  document: "Document",
  spreadsheet: "Spreadsheet",
  archive: "Archive",
  installer: "Installer",
  generic: "File",
};

/** The kind of a file, from its extension. A name that is only an extension, such as ".zip", has none. */
export function fileKind(name: string): FileKind {
  const dot = name.lastIndexOf(".");
  return (dot > 0 && KINDS.get(name.slice(dot + 1).toLowerCase())) || "generic";
}
