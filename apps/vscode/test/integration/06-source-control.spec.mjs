// GitExt and VS Code's Source Control (the built-in Git extension): the setting that opens GitExt's nested repositories there. Its own file, run in its own
// VS Code window: once Git has opened a repository it keeps it open, so a window that already did would make "it was not there before" meaningless.
import assert from "node:assert/strict";
import { activate, scripts, setSetting, until, vscode } from "./helpers.mjs";

describe("Source Control", () => {
  after(async () => {
    for (const key of ["showAllRepositoriesInSourceControl", "repositoryScanMaxDepth"]) await setSetting(`gitext.${key}`, undefined);
  });

  it("[Source Control] gitext.showAllRepositoriesInSourceControl opens the nested repositories in VS Code's Source Control at the next discovery", async () => {
    // Scenario: VS Code's Git detects the folder's first level only; GitExt opens the rest when asked to
    const api = await activate();
    const git = vscode.extensions.getExtension("vscode.git");
    assert.ok(git, "VS Code's built-in Git extension is missing from this run");
    const gitApi = (git.isActive ? git.exports : await git.activate()).getAPI(1);
    const open = () => gitApi.repositories.map((r) => r.rootUri.fsPath);
    assert.ok(!open().includes(scripts), "the nested repository was already in Source Control");
    await setSetting("gitext.showAllRepositoriesInSourceControl", true);
    // The setting is read when discovery runs: a change to a scan setting runs it
    await setSetting("gitext.repositoryScanMaxDepth", 4);
    await until(() => open().includes(scripts), "the nested repository to appear in Source Control", 45_000);
    assert.equal(api.repositories().length, 2, "mirroring changed GitExt's own list");
  });
});
