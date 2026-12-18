# UI parity status (Rust app vs Electron native pictures)

One row per card of `PLAN.md`. DONE needs: tests written first (red kept), implementation, `cargo xtask parity` verdict, the
evidence picture looked at, break-it run and restored, one commit. Last update: 2026-12-18, macOS arm64, mac-primary.

| Card | Status | Evidence |
|---|---|---|
| UI-K1 tokens, fonts, icons | **DONE** | Commit `541007d`. 18 kit tests (tokens re-read from the snapshot, fonts, icons); the translucent-token bug found later in UI-S5 (see below) is fixed in the same module |
| UI-S5 dashboard (state 001) | **DONE for 001** | `cargo xtask parity`: `001-dashboard-empty size ok, layout ok recall 97 % precision 96 % rows 12/12`. Pixel probes against the Electron picture: card border `(230,234,238)` on all four sides, divider `(230,234,238)` at x=988, button borders at y=147, label/title/hint text rows equal (see below). 1.04 % of pixels differ by more than 24/255 (glyph shapes) |
| UI-S1 browse frame + native toolbar | **DONE for the strip (0,0 1280×52)**; PARTIAL for states 002/003 | Layout suite: all 18 toolbar test ids of `003-…layout.json` within 1 px in the live app (`ui_s1_01`), pills show `demo-repo` / `main` and Commit counts 2 (`ui_s1_02`); 8 unit tests of the pure `slots()` geometry compare every rect with the dump. Pixel probes equal the reference: window bg `(246,248,250)`, hairline y=51, both dividers `(226,231,236)`, Commit fill `(9,105,218)`, Push/search/Fetch-divider borders `(209,217,224)`. 5.00 % of the strip's pixels differ by >24/255 (glyph shapes). `cargo xtask parity` 003: recall 19 %, precision 62 % (the body below the strip is still the classic grid) |
| UI-S2 left panel | NOT STARTED | |
| UI-S3 revision grid + graph | NOT STARTED | |
| UI-S4 lower pane | NOT STARTED | |
| States 002, 003 (browse) | NOT DONE: size ok, layout differs | still the classic browse screen |
| States 004-042 | NOT STARTED: not captured | no screen exists for them |

## UI-S1 detail

Found by looking at real pictures, each fixed with a test (kit unit tests 27, screens 6 + 4 + 2, layout suite 4):

1. The Commit label was dark on the blue button: the text colour was baked in when the galley was laid out. Test
   `the_primary_button_draws_its_label_in_the_ink_of_its_tone`; break-it (bake the colour again) gave `left: #D4_DA_E0_EB right: #40_FE_00_80`, restored with `diff -q`.
2. The Commit badge pill was bright light blue: `Color32::from_white_alpha` premultiplies in linear space (same trap as the divider in UI-S5).
   New `css_color()` for every translucent colour; measured pill `(77,146,228)` = white at alpha 0.275 over the accent; test `the_badge_pill_blends_to_the_reference_colour`.
3. The branch pill and the Commit count were empty: nothing read the status when a repository opened (the classic Refresh button hid it).
   `browse()` now requests `status.refresh` once per session next to `revisions.load` (`browse_requests_history_and_status_once_per_session`).
4. The area below the strip was dark grey (no panel fill with the native frame); it is the window colour now.
5. The e2e demo repository lived in a folder called `repo`, the reference in `demo-repo` (the pill shows it): `TempRepo::in_folder`, `demo()` uses `demo-repo`.
6. Fetch runs `remote.fetch` (native-toolbar spec: "the Fetch button fetches a commit pushed by someone else"); the classic Pull stays `remote.pull`.

Open inside this card's scope (not done, said plainly):

- The repository pill, branch pill, Fetch menu arrow, filter options, settings and "more" open nothing yet: their popovers and dialogs are states 009-033 and P6/P7.
- The sidebar toggle hides nothing yet (the left panel arrives with UI-S2).
- No ahead/behind arrows next to Fetch/Push: the status slice carries no ahead/behind counts.
- The filter field accepts text and the four toggles switch; filtering the grid is not wired.
- The way back to the dashboard was the classic toolbar's button. In the native layout it belongs to the repository pill's popover (a later card), so `walking_skeleton` still runs in classic mode.
- Pill widths follow their text; the padding constants (11 and 8.75) were calibrated so that `demo-repo` and `main` give 135 and 93 px with this font.
- The ✦ is a small solid star icon (no installed font has the glyph); the gear is drawn at 18 px like the reference; text weights look a little heavier than the reference.

## UI-S5 detail

Defects found by comparing real pixels, each with a test written first:

1. **Translucent colours vanished on white** (`--separator`, hover layers, shadows). egui's `Color32::from_rgba_unmultiplied`
   premultiplies in linear space, egui's shader blends `src + dst*(1-a)` on sRGB values, so `rgba(209,217,224,.55)` became
   `(160,166,171,140)` and the divider painted as pure white. Test `a_translucent_token_composites_over_white_like_css`
   (red: `left: [255, 255, 255] right: [230, 232, 233]`; my expected triple was wrong arithmetic, correct is `[230, 234, 238]`).
   The probe afterwards: divider pixel `(230, 234, 238)` in both pictures.
2. **Stray white row** at y=316 across the whole window: the e2e-only `ui.separator()` was drawn even when the harness widgets were
   hidden. It now lives inside `Pump::draw_harness`.
3. **Search field advanced the layout by 22 px instead of 26** (`ui.put` moved the cursor back). Test red `left: 22.0 right: 26.0`.
4. **My own tolerance hid a 2 px error**: the layout test was tightened from 2 to 1 px; it then failed with `dashboard-open y: Rust 150.0, Electron 147.0`
   until the section label got its specified 16 px line box.
5. Card border colour was `separator-strong`; the snapshot's `.card` uses `--separator`. Border sits 1 px outside the inner box (x=30, y=26, x=1249, y=742).
6. The empty-state sentence was raw painter text, invisible to the e2e inspector and assistive technology; it is a labelled widget again.
   The old test asked for `No repositories yet`; the reference picture shows `No repositories yet. Open or clone one to get started.`, the test now asks for that.

Known residual differences (not fixed, by design or by lack of a source):

- Text runs are 2-4 % wider than in the Electron pictures (e.g. `RECENT REPOSITORIES` 152 px vs 144 px). Electron was captured on Linux with an
  unknown fallback face for `-apple-system`; the identity of that face is not in the repository, so the glyph widths cannot be matched.
- Button text looks a little heavier than the reference (weight 500 rendered by egui without gamma-correct text blending).
- The reference buttons have a faint shadow under them (rows 179-181); not drawn yet.
- Light theme only: no dark Electron pictures exist.

## Findings outside the cards (not caused by this work)

On the baseline commit `6d6c73a` (before this session) and on `rust_migrate` alike, `cargo test --workspace --no-fail-fast` on this Mac has
17 failing tests, identical on both (checked by running the same test binaries on a clean worktree of `6d6c73a`):

| Binary | Failing | Observed cause |
|---|---|---|
| `gx-platform` `tests/repo_watch.rs` | 8 | file-watcher events not seen (macOS FSEvents behaviour, not investigated) |
| `gx-platform` `tests/watch.rs` | 3 | same family |
| `gx-feature-status` `tests/status.rs` | 2 | watcher-driven refresh not seen |
| `gx-feature-revisions` `tests/commit_graph.rs` | 2 | graph-cache age tests (`a_graph_just_under_a_day_old_is_still_fresh`, `at_open_a_day_old_graph_gets_a_split_write…`) |
| `gx-feature-remote` `tests/remote.rs` | 1 | `clone_over_http_asks_for_the_password…` (test starts a local HTTP git server; cause not investigated) |
| `gx-feature-commit` `tests/commit.rs` | 1 | `reads_the_template…`: this Mac's `~/.gitconfig` sets `commit.template=/Users/tam/.stCommitMsg`, the test does not isolate the global git config, so "not configured" is false here |

These are P0/P4 mac-primary baseline items (stages board §5); none belongs to a UI card.
