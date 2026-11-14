// The first integration tests: the extension activates, finds git and the repositories of the workspace, registers exactly the commands and settings the
// manifest declares, and sets every context key the manifest's `when` clauses read. This file runs first.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { EXTENSION_ID, activate, demo, extensionRoot, scripts, until, vscode } from "./helpers.mjs";

const manifest = JSON.parse(readFileSync(join(extensionRoot, "package.json"), "utf8"));

describe("activation", () => {
  it("activates, returns its test API, finds git and both repositories of the workspace, and makes the first the active one", async () => {
    // Scenario: the workspace holds demo-repo and tools/scripts-repo (two folders deep)
    const extension = vscode.extensions.getExtension(EXTENSION_ID);
    assert.ok(extension, "the extension under test is installed");
    const api = await activate();
    assert.equal(extension.isActive, true);
    await until(() => api.browseState() !== undefined, "the first published state");
    assert.deepEqual(api.repositories().map((r) => r.path), [demo, scripts]);
    assert.equal(api.activeRepository(), demo);
    assert.equal(api.browseState().gitFound, true);
    assert.equal(api.browseState().branch, "main");
    assert.equal(api.browseOpen(), false, "Browse opens only when asked for");
  });

  it("registers every command the manifest declares, and no other gitext command", async () => {
    // Scenario: compare the manifest's list with VS Code's registry
    await activate();
    const declared = new Set(manifest.contributes.commands.map((entry) => entry.command));
    // VS Code itself registers `<viewId>.open` (and the like) for every view a manifest contributes
    const viewIds = Object.values(manifest.contributes.views).flatMap((views) => views.map((view) => view.id));
    const registered = new Set((await vscode.commands.getCommands(true)).filter((id) => id.startsWith("gitext.") && !viewIds.some((view) => id.startsWith(`${view}.`))));
    for (const id of declared) assert.ok(registered.has(id), `${id} is declared but not registered`);
    for (const id of registered) assert.ok(declared.has(id), `${id} is registered but not declared`);
  });

  it("declares each setting with the default the code uses, and VS Code reports the same default", async () => {
    // Scenario: ask VS Code for the default of every contributed setting
    await activate();
    const properties = manifest.contributes.configuration.properties;
    const configuration = vscode.workspace.getConfiguration("gitext");
    for (const [key, schema] of Object.entries(properties)) {
      const inspected = configuration.inspect(key.slice("gitext.".length));
      assert.ok(inspected, `${key} is not known to VS Code`);
      assert.deepEqual(inspected.defaultValue, schema.default, `the default of ${key}`);
    }
  });

  it("sets every context key that a `when` clause of the manifest reads", async () => {
    // Scenario: menus, keybindings and welcome views all read `gitext.*` keys; the extension must set each one (a key nobody sets is a menu that never shows)
    const api = await activate();
    const contributes = manifest.contributes;
    const clauses = [
      ...contributes.keybindings.map((k) => k.when),
      ...contributes.viewsWelcome.map((v) => v.when),
      ...Object.values(contributes.menus).flatMap((entries) => entries.map((e) => e.when)),
    ].filter(Boolean);
    // A name on the right of `==` is a value to compare with (the id of a view or a webview panel), not a key: only the keys on the left remain
    const keys = [...new Set(clauses.flatMap((clause) => clause.replace(/([=!]=\s*)['"]?[\w.]+['"]?/g, "$1").match(/gitext\.\w+/g) ?? []))];
    // Some keys are set only once a state is published: wait for it
    await until(() => api.browseState() !== undefined, "the first state");
    const set = Object.keys(api.contextKeys());
    for (const key of keys) assert.ok(set.includes(key), `${key} is read by a when clause but never set (set: ${set.join(", ")})`);
  });
});
