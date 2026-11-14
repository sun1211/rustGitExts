// The packaged extension (plan V6-01): the VSIX is installed into a clean profile and loaded the way a user's VS Code loads it, then opens a repository and runs a
// command. Proves the production bundles (minified host and webview, the separate iconv bundle, the media files) work as the development build does.
// Opt-in (`--vsix`): packaging runs `pnpm run package`, which is slow and needs `vsce`.
// Restricted Mode itself is not driven here: VS Code trusts a folder opened from the command line in a fresh profile, so it stays on the manual checklist.
import { browseFrame, byId, check, ensureVsix, extensionState, flags, git, openBrowse, repos, rowIds, runCommandId, shot, suite, test, until, untilState } from "../lib/harness.mjs";

if (!flags.vsix) {
  console.log("\ninstalled VSIX\n  skipped (run with --vsix)");
} else {
  await suite("installed VSIX", { vsix: ensureVsix(), trust: false }, async () => {
    await test("the installed extension finds the repositories and answers its test API, with Workspace Trust switched on", async () => {
      // Scenario: a clean profile with only this extension installed
      const state = await extensionState();
      check(state.repositories.map((r) => r.name).join() === "demo-repo,scripts-repo", `repositories: ${state.repositories.map((r) => r.name).join()}`);
      console.log(`   (workspace trusted in this run: ${state.trusted})`);
      check(state.contextKeys["gitext.gitFound"] === true && state.contextKeys["gitext.hasRepo"] === true, JSON.stringify(state.contextKeys));
    });

    await test("Browse opens from the packaged build and draws the history, with the minified webview and the extension's own styles", async () => {
      // Scenario: the production webview bundle under the strict CSP
      const frame = await openBrowse();
      const ids = (await rowIds(frame)).filter((id) => id !== "index" && id !== "worktree");
      check(ids.join() === git(repos().demo, "log", "--topo-order", "--format=%H", "main").split("\n").join(), "the history is not the repository's");
      // The stylesheet is applied: the toolbar has a laid-out box, not the browser's default rendering
      const toolbar = await frame.locator("[role='toolbar']").boundingBox();
      check(toolbar && toolbar.height > 20 && toolbar.height < 80, `the toolbar box is ${JSON.stringify(toolbar)}`);
      await shot("vsix-browse");
    });

    await test("a command runs through the packaged build: fetch from the local remote logs its git call and succeeds", async () => {
      // Scenario: the credential helper and the git runner are part of the bundle
      await runCommandId("gitext.fetch");
      await until(async () => (await extensionState()).log.some((l) => l.includes("fetch") && l.includes("exit 0")), "a successful fetch in the log", 30000);
      await untilState((s) => s.busy === undefined, "the operation to finish");
    });
  });
}
