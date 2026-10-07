# VS Code: open GitExt Browse from the Source Control view

Status: done (uncommitted). Scope: `apps/vscode` (manifest, `gitext.browse` handler, tests).

## Problem

Opening GitExt's Browse panel took the Command Palette (`GitExt: Browse`), the `Ctrl/Cmd+Alt+G B`
keybinding, or the GitExt activity-bar view. The Source Control view had no entry point, while GitLens and
Git Graph each put an icon on every repository there.

## How GitLens / Git Graph do it

VS Code lets an extension add buttons to the Source Control view with menu contribution points in
`package.json`. The button runs an already registered command, and VS Code passes the repository's
`SourceControl` object (with its `rootUri`) as the argument.

- `scm/title`: the Source Control view's title bar. With several repositories open, VS Code also draws this
  menu on **each repository's header row** in the Changes view. Only the `navigation` group shows as icons.
- `scm/repository`: the rows of the **Source Control Repositories** list. Only the `inline` group shows as icons.
- `when: "scmProvider == git"` limits the entry to git repositories.
- The icon is the command's own `icon` (`gitext.browse` has `$(git-branch)`).

## First attempt and why the icon did not show

The first change added only `scm/title` with `group: "navigation@10"`. After installing the `.vsix` and
reloading, no GitExt icon appeared on the repository rows. Reading VS Code 1.140's workbench code
(`workbench.desktop.main.js`) showed two reasons:

1. **The row toolbar collapses icons that do not fit.** Each repository row's toolbar is created with
   `responsiveBehavior: { enabled: true, kind: "all", minItems: 2 }`. Icons that do not fit move into the
   row's `...` menu, starting from the end. GitLens adds four icons (`navigation@-3` to `@0`) and Git adds its
   own, so GitExt at `@10` was last and was the first to collapse.
2. **The Repositories list uses a different menu.** Its rows are drawn from `scm/repository` (inline
   group), not `scm/title`. GitExt contributed nothing there.

## Fix

`apps/vscode/package.json`, `contributes.menus`:

```json
"scm/title": [
  { "command": "gitext.browseRepository", "when": "scmProvider == git", "group": "navigation@-100" }
],
"scm/repository": [
  { "command": "gitext.browseRepository", "when": "scmProvider == git", "group": "inline@-100" }
]
```

- `@-100` sorts GitExt before GitLens's icons, so it is the last to collapse when a row is narrow.
- The buttons run their own command, `gitext.browseRepository` (title **"Git Extensions"**, hidden from the
  Command Palette with `"when": "false"`). A toolbar hover shows the command's title plus its keybinding, and
  a menu entry cannot rename the command it runs: reusing `gitext.browse` showed "Browse (keybinding)".
  The new command has no keybinding, so the hover reads just "Git Extensions". The palette keeps
  "GitExt: Browse".
- The button opens Browse **on the clicked repository**: the command reads the `rootUri` VS Code passes,
  makes that repository active (matching the registry's spelling of the path, ignoring a trailing
  separator), then shows the panel. Code: `src/host/workbench/register-commands.ts`,
  `src/host/extension-host.ts` (`findRepoPath`).

The codicon is used rather than `media/gitext.svg`: VS Code draws a file icon as an image, so that SVG's
`stroke="currentColor"` would not follow the theme.

## Tests

`apps/vscode/test/unit/extension.test.ts`:

- "manifest": `gitext.browseRepository` is in `scm/title` (`navigation@-100`) and `scm/repository`
  (`inline@-100`), both limited to `scmProvider == git`; the command is titled "Git Extensions", has an icon
  and no keybinding.
- "opens Browse on the repository of the Source Control row whose GitExt button was clicked": the command
  with a `{ rootUri }` argument (trailing slash) opens the panel on that repository.

## How to check by hand

1. `cd apps/vscode && pnpm package`, then install `gitext.vsix` (or press F5 for a development host).
2. Reload the window and open the Source Control view (`Ctrl/Cmd+Shift+G`) on a workspace with git repositories.
3. Each repository row shows the GitExt branch icon (hover: "Git Extensions"). Clicking it opens Browse on
   that repository. With one repository, the icon is in the view's title bar.
4. If the row is very narrow, icons still collapse into the row's `...` menu. GitExt is now the last to go.
5. If the icon is still missing, right-click the row's toolbar: VS Code lets users hide single toolbar
   actions, and a hidden "Git Extensions" shows there unchecked.

## Possible follow-ups

- A GitExt-specific icon (a light/dark SVG pair or a contributed icon font) to tell it apart from other
  extensions' branch icons.
