# Attribution of bundled assets (RULES §2.3)

| Asset | Where | Licence | Source |
|---|---|---|---|
| Inter (static instances at weight 400, 500, 600, subset to Latin, Greek, Cyrillic and UI symbols) | `assets/fonts/Inter-*.ttf`, licence text `assets/fonts/OFL-Inter.txt` | SIL Open Font License 1.1 | https://github.com/rsms/inter (instanced from InterVariable 4.1 with fontTools `varLib.instancer`, subset with `fontTools.subset`) |
| Lucide icons (`assets/icons/*.svg`; `git-branch`, `archive`, `panel-left`, `ellipsis`, `table-2`, `folder-down`, `case-sensitive` written to the lucide path data) | `assets/icons/`, licence text `assets/icons/LICENSE-lucide.txt` | ISC | https://lucide.dev |

The design tokens in `crates/ui-kit/src/theme/design_data.rs` are generated from `docs/design/design-system-artifact-snapshot.html`
(`node tools/gen-design-tokens.mjs`).
