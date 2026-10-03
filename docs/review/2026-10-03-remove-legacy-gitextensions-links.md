# Review: removal of links and actions pointing at the old Git Extensions project

Date: 2026-10-03 · Scope: whole repo except `docs/researchs/` (the frozen `$ORIG` reference copy)

GitExt started as a rebuild of Git Extensions (WinForms). Several UI entry points still sent users to
that project's website, issue tracker, wiki, docs and donation page. They are removed so the app no
longer promotes or depends on the old project. Everything below was verified with `pnpm check`
(boundaries, typecheck, lint, unit tests); the e2e suite was **not** run.

## How it was scanned

`git ls-files` (minus `docs/` and lockfiles) piped through grep for: `gitextensions`, `git-extensions`,
`git_extension`, `opencollective`, `paypal`, `donate`, `crowdin`, `translat`, `manual`, plus every
`https://github.com/<owner>/` URL.

## Removed

| What | Where it lived | Pointed at |
| --- | --- | --- |
| Help ▸ **User manual** (`app.manual`) | `app-commands.tsx`, `windows-spec.ts`, `mac-spec.ts`, `app-command.ts` | `git-extensions-documentation.readthedocs.org` |
| Help ▸ **Translate** (`app.translate`) | same | `github.com/gitextensions/gitextensions/wiki/Translations` |
| Help ▸ **Report an issue** (`app.reportIssue`) | same | `github.com/gitextensions/gitextensions/issues` |
| Help ▸ **Donate** (`app.donate`) and the whole `DonateDialog` | `misc-dialogs.tsx`, `app-commands.tsx`, `browse/commands.tsx` (`donateDialog`), both menu specs | `opencollective.com/gitextensions` |
| Dashboard **Contribute** block (Develop / Donate / Translate / Issues) and its `openLink` helper | `dashboard.tsx`, `.dashboard-contribute` CSS in `styles.css` | the three URLs above + the `gitextensions/gitextensions` repo |
| Native About panel `website` option | `apps/desktop/src/main/index.ts` (`setAboutPanelOptions`) | `github.com/gitextensions/gitextensions` |
| Four command ids `app.manual`, `app.translate`, `app.donate`, `app.reportIssue` | `packages/core/src/domain/app-command.ts` | n/a |

Help menu after the change: Windows/Linux → Changelog, Check for updates, About. macOS → Keyboard
Shortcuts…, Changelog (About and Check for Updates live in the app menu).

### Tests updated (`apps/desktop/e2e/`)

`app-dialogs`, `dashboard`, `native-dashboard`, `menu-strip`, `native-windows`: dropped the Donate,
Contribute-link and Help-link cases, and the Help menu label list. **Not re-run.**

## Deliberately kept

| Item | Why |
| --- | --- |
| `description` / `NSHumanReadableCopyright` / About copyright text saying "rebuild of Git Extensions" | GPL-3.0 attribution of derived work; not a link or action |
| `changelog-data.ts` "Main window rebuilt after Git Extensions" | History text |
| `docs/` references (`$ORIG`, `docs/researchs/`) | Design/provenance docs, not shipped UI |
| About window "Licenses · Credits" links (`utility/about-page.tsx`) | Licenses → gnu.org GPL text. Credits → `github.com/sun1211/git_extension/graphs/contributors`, a different repo from the old project; **confirm this is the right/your repo** |
| `GitHub issue` external-link pattern (`core/features/external-links/links.ts`) | Generic feature that links `#123` in commit messages to the *opened repo's* tracker |
| Check for updates / `GITEXT_UPDATE_FEED` | Uses GitExt's own feed, never the old project's |
| Icon assets and `gen-mac-icons.mjs` mappings for `Donate`, `Translate`, `Develop`, `GotoManual`, `BugReport` | Unused now but harmless; delete with the icon set cleanup if wanted |
| `docs/design/design-system.html` | Design reference; still shows the old Help menu / Contribute block and should be updated separately |

## Follow-ups

- Update `docs/design/design-system.html` (Dashboard screen's Contribute block, Help menu mock-ups).
- Decide whether GitExt needs its own Help ▸ Report an issue / documentation link once it has a home repo; re-add with that URL in `app-commands.tsx` + the two menu specs.
- Prune now-unused icon files/mappings listed above.
- Run the e2e suite: `pnpm --filter @gitext/desktop test:e2e` (check the script name in `apps/desktop/package.json`).

## Unrelated fixes made in the same pass

- `browse/banners.tsx`: the Refresh banner used `icon="info"`, a name with no icon file (rendered blank and
  broke `test/mac-icons.test.ts`); changed to `information`. Tone left as `info`, as set by the user.
