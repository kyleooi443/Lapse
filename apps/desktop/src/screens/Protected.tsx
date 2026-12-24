import type { ScreenProps } from "../App";
import { Empty, FileGroup } from "../ui";

export function Protected({ files, list }: ScreenProps) {
  if (files.length === 0) {
    return (
      <Empty icon="protected" title="No files are set to never expire">
        Choose “Never expire” on any file and Lapse leaves it alone until you change that here.
      </Empty>
    );
  }
  return <FileGroup name="Lapse never moves these files" files={files} list={list} />;
}
