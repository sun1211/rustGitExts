/**
 * Parses `commands.branchTracking()` output: `<refname>\t<upstream>\t<track>` per local branch,
 * where `track` is git's own text — `ahead 2`, `behind 1`, `ahead 2, behind 1`, `gone`, or empty.
 */
import type { BranchTracking } from "../../domain/models/remote.js";

const LOCAL_PREFIX = "refs/heads/";
const REMOTE_PREFIX = "refs/remotes/";

export function parseBranchTracking(text: string): readonly BranchTracking[] {
  const result: BranchTracking[] = [];
  for (const line of text.split("\n")) {
    const [refName, upstreamRef, track] = line.split("\t");
    if (refName === undefined || !refName.startsWith(LOCAL_PREFIX)) {
      continue;
    }
    result.push({
      name: refName.slice(LOCAL_PREFIX.length),
      upstream: toShortUpstream(upstreamRef),
      ahead: readCount(track, "ahead"),
      behind: readCount(track, "behind"),
      isUpstreamGone: track?.trim() === "gone",
    });
  }
  return result;
}

function toShortUpstream(ref: string | undefined): string | undefined {
  if (ref === undefined || ref.length === 0) {
    return undefined;
  }
  // An upstream can also be a local branch (`branch.x.remote = .`), so both prefixes are stripped.
  if (ref.startsWith(REMOTE_PREFIX)) {
    return ref.slice(REMOTE_PREFIX.length);
  }
  if (ref.startsWith(LOCAL_PREFIX)) {
    return ref.slice(LOCAL_PREFIX.length);
  }
  return ref;
}

function readCount(track: string | undefined, word: "ahead" | "behind"): number {
  if (track === undefined) {
    return 0;
  }
  const match = new RegExp(`${word} (\\d+)`).exec(track);
  if (match === null || match[1] === undefined) {
    return 0;
  }
  return Number.parseInt(match[1], 10);
}
