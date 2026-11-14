// Visual baselines (plan V6-03): the Browse panel in VS Code's Dark, Light and High Contrast themes, with the details pane open and with the filter's empty state.
// Baselines are per platform (UI text depends on the system font) in test/e2e/visual/<platform>/; `--update-baselines` rewrites them (look at the images before
// committing). Opt-in (`--visual`): pixel comparisons depend on the machine, so they are not part of the default run.
import { byId, click, closeAllEditors, flags, git, openBrowse, repos, rowOf, setUserSettings, suite, test, until, visual, wideLayout } from "../lib/harness.mjs";

/**
 * Hides the Date column (right-click the header, uncheck Date): "10 months ago" changes with the calendar, and a baseline that holds it would go stale.
 * The choice is remembered by the panel's settings, so a column that is already gone is left alone.
 */
async function hideDateColumn(frame) {
  if ((await byId(frame, "header-date").count()) === 0) return;
  await click(byId(frame, "header-date"), { button: "right" });
  await click(byId(frame, "column-chooser").getByText("Date", { exact: true }));
  await until(async () => (await byId(frame, "header-date").count()) === 0, "the Date column to go");
  // The chooser stays open, and its backdrop (a click on it closes the chooser; Escape does not) would take the next click
  await click(frame.locator(".vsc-popover-scrim"));
  await until(async () => (await byId(frame, "column-chooser").count()) === 0, "the column chooser to close");
}

/** The three VS Code themes under test, with a short name for the baseline files and the theme the webview must report. */
const THEMES = [["dark", "Default Dark Modern", "dark"], ["light", "Default Light Modern", "light"], ["hc", "Default High Contrast", "dark"]];

if (!flags.visual) {
  console.log("\nvisual baselines\n  skipped (run with --visual, or --update-baselines to write them)");
} else {
  // UTC: the details pane prints the commit's time in the machine's time zone, and a baseline must read the same everywhere
  await suite("visual baselines", { env: { TZ: "UTC" } }, async () => {
    await test("setup: the editor has the whole window", async () => { await wideLayout(1400, 900); }, { setup: true });

    for (const [name, colorTheme, expected] of THEMES) {
      await test(`visual: Browse with the history, and with a commit's details, in the ${name} theme`, async () => {
        // Scenario: set the VS Code theme (applied live), then compare the panel's frame with its baseline
        await setUserSettings({ "workbench.colorTheme": colorTheme });
        const frame = await openBrowse();
        await until(async () => (await frame.evaluate(() => document.documentElement.dataset.theme)) === expected, `the ${expected} theme`);
        await hideDateColumn(frame);
        await visual(`browse-${name}`, frame);
        const auth = git(repos().demo, "log", "--all", "--format=%H", "--grep=^Add auth module").split("\n")[0];
        await click(rowOf(frame, auth));
        await byId(frame, "details-panel").waitFor();
        await visual(`browse-details-${name}`, frame);
        await closeAllEditors();
      });
    }

    await test("visual: the empty state of a filter that matches nothing, dark", async () => {
      // Scenario: the screen a person meets after a typo in the filter
      await setUserSettings({ "workbench.colorTheme": "Default Dark Modern" });
      const frame = await openBrowse();
      await hideDateColumn(frame);
      await byId(frame, "toolbar-search").fill("zzz-nothing-matches");
      await byId(frame, "grid-filter-empty").waitFor();
      await visual("browse-filter-empty-dark", frame);
      await closeAllEditors();
    });
  });
}
