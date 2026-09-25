/**
 * Parses `git fsck` output lines such as `dangling commit <sha>` / `unreachable blob <sha>` /
 * `missing tree <sha>`; every other line (progress, notices) is ignored. Original: `FormVerify.LostObject`.
 */
export type FsckState = "dangling" | "unreachable" | "missing";
export type FsckObjectType = "commit" | "blob" | "tree" | "tag";

export interface FsckObject {
  readonly state: FsckState;
  readonly type: FsckObjectType;
  readonly objectId: string;
}

const FSCK_LINE = /^(dangling|unreachable|missing) (commit|blob|tree|tag) ([0-9a-f]{40,64})/;

export function parseFsckOutput(text: string): readonly FsckObject[] {
  const found: FsckObject[] = [];
  for (const line of text.split("\n")) {
    const match = FSCK_LINE.exec(line.trim());
    if (match?.[1] !== undefined && match[2] !== undefined && match[3] !== undefined) {
      found.push({ state: match[1] as FsckState, type: match[2] as FsckObjectType, objectId: match[3] });
    }
  }
  return found;
}
