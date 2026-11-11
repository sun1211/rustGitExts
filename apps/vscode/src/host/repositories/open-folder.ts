/**
 * "Open a git repository" for a folder that may be a parent of many: when the chosen folder is a
 * repository it is opened as before; when it is not but holds repositories in its sub-folders (a projects
 * folder), they are offered in a multi-select instead of failing with "not a git repository". This is the
 * VS Code counterpart of the desktop's "Open repositories" dialog.
 */
import { scanRepositories, type RepositoryScanLimit } from "@gitext/node";
import type { CommandUi } from "../workbench/command-ui.js";
import { discoverRepositories, type DiscoveredRepository } from "./discovery.js";

/** Up to this many found repositories start selected ("import this whole folder"); a bigger folder starts empty. */
export const OPEN_FOLDER_PRESELECT_MAX = 50;

/** What happened to the chosen folder: repositories were opened, none were found, or the user dismissed the pick. */
export type OpenFolderOutcome = "opened" | "not-a-repository" | "cancelled";

/** The registry side of opening: the host decides how repositories are added and which one becomes active. */
export interface OpenFolderTarget {
  /** Adds repositories to the list (opened by hand, so they survive a re-discovery). */
  add(repositories: readonly DiscoveredRepository[]): void;
  activate(path: string): void;
}

/** The part of the UI this flow needs, so a test fakes three methods rather than the whole surface. */
export type OpenFolderUi = Pick<CommandUi, "pickMany" | "error">;

/** Words for the pick's placeholder, with a lower bound when the search stopped early. */
export function describeFound(count: number, truncatedBy: RepositoryScanLimit | undefined): string {
  if (truncatedBy === undefined) {
    return `${count} found`;
  }
  // A search that stopped early only knows a lower bound
  return `at least ${count} found; the search stopped early, so pick a more specific folder to see the rest`;
}

/**
 * Opens `folder` as one repository, or lets the user pick among the repositories inside it.
 * `not-a-repository` means nothing was found and the error has been shown; `cancelled` means the user
 * dismissed the pick (or chose nothing).
 */
export async function openFolderAsRepositories(ui: OpenFolderUi, folder: string, target: OpenFolderTarget): Promise<OpenFolderOutcome> {
  // 1. The folder itself is a repository: the original behaviour, no scan
  const self = (await discoverRepositories([folder], { maxDepth: 0, ignoredFolders: [] }))[0];
  if (self !== undefined) {
    target.add([self]);
    target.activate(self.path);
    return "opened";
  }

  // 2. Otherwise look inside: a repository is listed and not searched further (a nested one is a submodule or a vendored copy)
  const scan = await scanRepositories(folder, { descendIntoRepositories: false });
  if (scan.repositories.length === 0) {
    // Same wording as before the folder scan existed
    ui.error(`GitExt: "${folder}" is not a git repository.`);
    return "not-a-repository";
  }

  // 3. A single repository inside needs no question
  const only = scan.repositories[0];
  if (scan.repositories.length === 1 && only !== undefined && scan.truncatedBy === undefined) {
    target.add([only]);
    target.activate(only.path);
    return "opened";
  }

  // 4. Several: a small folder starts fully selected, a big one starts empty so Open never means "open hundreds"
  const preselect = scan.repositories.length <= OPEN_FOLDER_PRESELECT_MAX;
  const chosen = await ui.pickMany(
    "Open repositories",
    scan.repositories.map((repository) => ({ label: repository.name, description: repository.path, value: repository, picked: preselect })),
    `Select the repositories to open (${describeFound(scan.repositories.length, scan.truncatedBy)})`,
  );
  if (chosen === undefined || chosen.length === 0) {
    return "cancelled";
  }

  // 5. In list order, so the first listed repository is the one that ends up active
  const ordered = scan.repositories.filter((repository) => chosen.some((picked) => picked.path === repository.path));
  target.add(ordered);
  const first = ordered[0];
  if (first !== undefined) {
    target.activate(first.path);
  }
  return "opened";
}
