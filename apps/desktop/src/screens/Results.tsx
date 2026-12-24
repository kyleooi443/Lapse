import type { ScreenProps } from "../App";
import { needsDecision, TRASH, type LapseFile } from "../store";
import { Empty, FileGroup } from "../ui";

const GROUPS: [name: string, holds: (f: LapseFile) => boolean][] = [
  ["To decide", needsDecision],
  ["Scheduled", (f) => f.state === "scheduled"],
  ["Never expire", (f) => f.state === "protected"],
  ["Not scheduled", (f) => f.state === "untracked"],
  [`In ${TRASH}`, (f) => f.state === "trashed"],
];

/** Search covers every file, so nobody has to know where a file is before looking for it. */
export function Results({ files, query, list }: ScreenProps) {
  if (files.length === 0) {
    return (
      <Empty icon="search" title={`No files match “${query}”`}>
        Try another file or folder name, or press Escape to clear the search.
      </Empty>
    );
  }
  return GROUPS.map(([name, holds]) => (
    <FileGroup key={name} name={name} files={files.filter(holds)} list={list} />
  ));
}
