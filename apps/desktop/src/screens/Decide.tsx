import type { ScreenProps } from "../App";
import { folderNames, useLapse } from "../store";
import { Empty, FileGroup, StatusNotice } from "../ui";
import "./files.css";

export function Decide({ files, list }: ScreenProps) {
  const { state } = useLapse();
  const added = files.filter((f) => f.state === "new").sort((a, b) => b.addedAt - a.addedAt);
  return (
    <>
      <StatusNotice />
      <FileGroup name="Needs review" note="Lapse was not sure about these files, so nothing was removed."
        files={files.filter((f) => f.state === "review")} list={list} checkable />
      <FileGroup name="New files" note="How long do you need each file? If you ignore one, it stays where it is."
        files={added} list={list} checkable />
      {files.length === 0 && (
        <Empty icon="decide" title="Nothing to decide">
          New files in {folderNames(state)} appear here. You can also{" "}
          <a className="link" href="#/scheduled">see what is scheduled</a>.
        </Empty>
      )}
      <p className="older-files">
        Older files are in <a className="link" href="#/unscheduled">Not scheduled</a>.
      </p>
    </>
  );
}
