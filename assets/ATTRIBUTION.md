# Attribution of bundled assets (RULES §2.3)

| Asset | Where | Licence | Source |
|---|---|---|---|
| Inter (static instances at weight 400, 500, 600, subset to Latin, Greek, Cyrillic and UI symbols) | `assets/fonts/Inter-*.ttf`, licence text `assets/fonts/OFL-Inter.txt` | SIL Open Font License 1.1 | https://github.com/rsms/inter (instanced from InterVariable 4.1 with fontTools `varLib.instancer`, subset with `fontTools.subset`) |
| Lucide icons (`assets/icons/*.svg`; `git-branch`, `archive`, `panel-left`, `ellipsis`, `table-2`, `folder-down`, `case-sensitive` written to the lucide path data; `show-entire-file` is lucide `expand` and `minus` is lucide `minus`, copied from `icons-mac/ShowEntireFile.svg` and `NumberOfLinesDecrease.svg`) | `assets/icons/`, licence text `assets/icons/LICENSE-lucide.txt` | ISC | https://lucide.dev |
| The project's own tree icons (`assets/icons/{branch-local,branch-remote,tag-horizontal,stash,worktree,folder-submodule,repo-open,chevron-down-thick,chevron-right-thick,diff,file-tree,zoom-in,zoom-out,wrap,whitespace-ignore,file-status-added,file-status-copied,file-status-modified,file-status-removed,file-status-renamed}.svg`), the path data of `apps/desktop/src/renderer/assets/icons-mac/*.svg` and `packages/ui-dom/src/skins/glyphs/chevron-down-thick.svg` with `stroke="black"` changed to `currentColor` | `assets/icons/` | same licence as this repository (they are this repository's own files) | this repository |

The design tokens in `crates/ui-kit/src/theme/design_data.rs` are generated from `docs/design/design-system-artifact-snapshot.html`
(`node tools/gen-design-tokens.mjs`).
