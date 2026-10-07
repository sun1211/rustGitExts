/**
 * The `gitext:` URI scheme (V2-03): `gitext:/<file path>?repo=<absolute repo path>&ref=<revision>`.
 * The path keeps the real file name so VS Code picks the right language mode; the query says which
 * repository and revision to read. `ref=empty` is the empty document (the missing side of a diff).
 */
export const GITEXT_SCHEME = "gitext";
export const EMPTY_REF = "empty";

export interface GitextUriParts {
  readonly repo: string;
  readonly ref: string;
  readonly path: string;
}

export function buildGitextQuery(repo: string, ref: string): string {
  return `repo=${encodeURIComponent(repo)}&ref=${encodeURIComponent(ref)}`;
}

/** Parses a `gitext:` URI's path and query; `undefined` when a part is missing (a hand-typed URI). */
export function parseGitextUri(path: string, query: string): GitextUriParts | undefined {
  const params = new URLSearchParams(query);
  const repo = params.get("repo");
  const ref = params.get("ref");
  if (repo === null || ref === null) {
    return undefined;
  }
  return { repo, ref, path: path.startsWith("/") ? path.slice(1) : path };
}
