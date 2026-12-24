import type { ScreenProps } from "../App";
import { DAY, type LapseFile, useLapse } from "../store";
import { Empty, FileGroup, StatusNotice } from "../ui";
import "./files.css";

export const matches = (file: LapseFile, query: string) =>
  `${file.name} ${file.folder}`.toLowerCase().includes(query);

const GROUPS = [
  { name: "Expiring soon", within: DAY },
  { name: "This week", within: 7 * DAY },
  { name: "This month", within: 30 * DAY },
  { name: "Later", within: Infinity },
];

/** Sorts by deadline, so overdue files lead the first group. Leaves out empty groups. */
export function groupByDeadline(files: LapseFile[], now: number) {
  const sorted = files
    .filter((f) => f.state === "scheduled" && f.expiresAt !== undefined)
    .sort((a, b) => a.expiresAt! - b.expiresAt!);
  return GROUPS.map(({ name, within }, i) => {
    const after = GROUPS[i - 1]?.within ?? -Infinity;
    return { name, files: sorted.filter((f) => f.expiresAt! - now > after && f.expiresAt! - now <= within) };
  }).filter((group) => group.files.length > 0);
}

export function Scheduled({ files, list }: ScreenProps) {
  const { now } = useLapse();
  return (
    <>
      <StatusNotice />
      {groupByDeadline(files, now).map((group) => <FileGroup key={group.name} {...group} list={list} />)}
      {files.length === 0 && (
        <Empty icon="scheduled" title="Nothing is scheduled">
          Files appear here once you choose how long to keep them. Start in{" "}
          <a className="link" href="#/decide">To decide</a>.
        </Empty>
      )}
    </>
  );
}
