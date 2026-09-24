/**
 * Parses `for-each-ref --format=<REF_FORMAT>` output (`formats.ts`): one
 * `<objectId>\t<refname>` line per ref. Original: refs parsing in `GitModule.GetRefs`.
 */
import { tryParseObjectId } from "../../domain/primitives.js";
import { createGitRef, type GitRef } from "../../domain/models/refs.js";

/** Extracts the remote name from `refs/remotes/<remote>/<branch>`, or `""` for a non-remote ref. */
function remoteNameFromCompleteName(completeName: string): string {
  const prefix = "refs/remotes/";
  if (!completeName.startsWith(prefix)) {
    return "";
  }
  const rest = completeName.slice(prefix.length);
  const slashIndex = rest.indexOf("/");
  return slashIndex === -1 ? rest : rest.slice(0, slashIndex);
}

export function parseForEachRefOutput(text: string): readonly GitRef[] {
  const refs: GitRef[] = [];
  for (const line of text.split("\n")) {
    if (line.length === 0) {
      continue;
    }
    const tabIndex = line.indexOf("\t");
    if (tabIndex === -1) {
      continue;
    }
    const objectId = tryParseObjectId(line.slice(0, tabIndex));
    const completeName = line.slice(tabIndex + 1);
    if (objectId === undefined || completeName.length === 0) {
      continue;
    }
    refs.push(createGitRef(objectId, completeName, remoteNameFromCompleteName(completeName)));
  }
  return refs;
}
