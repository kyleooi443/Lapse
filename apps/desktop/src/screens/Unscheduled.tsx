import type { ScreenProps } from "../App";
import { useLapse } from "../store";
import { Empty, FileGroup } from "../ui";

/** Files that Lapse leaves alone: older than Lapse, answered with "Not now", cancelled or restored. */
export function Unscheduled({ files, list }: ScreenProps) {
  const folder = useLapse().state.folder ?? "Downloads";
  if (files.length === 0) {
    return (
      <Empty icon="unscheduled" title="Nothing here">
        Files in {folder} that have no expiration are listed here.
      </Empty>
    );
  }
  return (
    <FileGroup name={folder} note="Lapse leaves these files alone. Pick a time for any that you want gone later."
      files={[...files].sort((a, b) => b.addedAt - a.addedAt)} list={list} checkable />
  );
}
