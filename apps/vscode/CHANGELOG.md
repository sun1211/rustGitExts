# Changelog

## 1.2.0:

- **A quiet window gives its memory back:** the active repository used to keep an open `git log` (one `git` process, about 22 MB here and more on a large repository) and its search index (up to 20,000 commits) for as long as the window stayed open, and every extension in the window shares that host. When the Browse panel sends no request, the `git log` is now stopped after 5 minutes and the search index is dropped after 15. In a 20-minute idle test on a 50,000-commit repository, the host's heap fell from 57 MB to 30 MB and the `git` process count from one to none. The file watcher keeps running, so changes made in a terminal still show up on their own.
- **Repositories you switched away from no longer keep their search index:** every repository that was ever active kept its index (up to 20,000 commits) until the window closed. A repository you leave now drops it after 5 minutes, unless you switch back first, so going back and forth still costs no rebuild.
- **What it costs:** the first page of history after the release takes about 0.3 s (0.14 s before) and the first search after 15 idle minutes about 0.7 s (0.07 s before), because git reopens the log (the rows the grid had loaded are forgotten too, so that page is sent whole, not as a change) and the index is rebuilt. Anything after that is as fast as before: history pages, details, searches and repository switches measured the same with the panel in use.

## 1.1.3:

- **One search box:** the filter field in the Browse toolbar (**Filter commits, files…**) now carries every search option, like the VS Code search box: **Aa** match case, **ab** whole word, **.\*** regular expression and **✦** Smart. Hover a button for what it does; the toggles are remembered with the panel.
- **Smart search lives in that field:** it no longer has a panel with its own box. Switch **✦** on (or use `GitExt: Search Commits`, `Ctrl/Cmd+Alt+G /`, or **Smart search** in the find bar, which switch it on and put the cursor in the field) and the same text is searched by keywords and by meaning, with the ranked hits listed above the grid. The grid is not filtered while Smart is on, and typing does not read the history again. The arrow keys and Enter in the field move through the hits and jump to one; Escape empties the field. Smart search follows the branches the grid shows, so the separate **Semantic** and **All branches** toggles are gone, and **Match case** and **Whole word** make it literal (no matches by meaning). **.\*** is greyed out while Smart is on, because Smart search does not use regular expressions; its tooltip says so.
- **The filter now ignores case and reads your text literally:** it used to match case-sensitively and treat the text as a regular expression, so `Fix` did not find `fix`, and a stray `[` or `\` made git refuse the filter. Both are now off by default; turn on **Aa** for an exact-case match and **.\*** to type a regular expression. When git cannot compile one, the error above the grid now says to check the regular expression or turn **.\*** off.

## 1.1.1:

- **No separate GitExt icon in the activity bar:** the Repositories list now sits in the **Source Control** view as **GitExt Repositories**, below Changes and Graph. It has the same rows, the same Browse and Refresh buttons and the same "git was not found" and "no repository" messages as before. **Browse** is still one click away from the Source Control toolbar, the Command Palette and `Ctrl/Cmd+Alt+G B`.
- **Terminal button next to Refresh:** a terminal icon right after the Refresh icon, in the Browse toolbar and in the **GitExt Repositories** title bar, opens a terminal in the root folder of the active repository (the same as `GitExt: Open in Terminal`).
- **Fix: scan settings now apply at once:** changing `gitext.repositoryScanMaxDepth` or `gitext.repositoryScanIgnoredFolders` did not update the repository list until the next time repositories were searched (a workspace folder change or a reload). The list now updates as soon as the setting changes.
- **Fix: no error after closing Browse:** a reply that arrived after the Browse tab was closed raised "Webview is disposed" in the GitExt host. The reply is now dropped quietly.

## 1.1.0:

- **Much less work for each change:** a saved file now costs about one `git status` (it was seven git processes with the panel closed and ten with it hidden; 1.2 now in both cases). A hidden panel gets no messages at all (10 per ten saves before). Nothing runs on a timer while nothing changes: the two-second polling timers are gone (30 ticks a minute before, 0 now).
- **Changes made in a terminal show up on their own:** a `git fetch`, a branch with a nested name such as `feature/x`, and `git stash` now appear without pressing Refresh. GitExt watches the git directory for changes, where it used to poll it every two seconds and miss those. When the VS Code window gets focus it checks once more for anything the operating system did not report (one `git status`, at most every five seconds).
- **Build output no longer causes refreshes:** writes under folders git ignores (`dist/`, `build/`, `target/`, `.venv/`) are skipped. A build that creates such a folder after the repository was opened is skipped from about two seconds in.
- **Faster start on macOS and on big repositories:** when GitExt finds git itself (no `gitext.git.path` set), it starts the real binary instead of the Xcode shim (about 3.5 ms instead of 9.9 ms per process), and git's commit-graph is written after the first page of history is shown and then kept current in small steps, so long sessions stay fast.
- **Source Control mirroring is off by default and capped:** `gitext.showAllRepositoriesInSourceControl` (added in 1.0.9) now defaults to **off**. Opening every listed repository in VS Code's Source Control made VS Code's own Git watch each of them and run `git status` on each, which slowed a workspace with many repositories. With the setting on, GitExt opens at most 10 (the active one first, then the ones you opened by hand, then by name), never opens the same repository twice in a session, and the GitExt output channel says how many were left out. The Repositories view and the repository picker still list every repository.

- **Smart Search:** a new panel above the commit grid (`GitExt: Search Commits`, `Ctrl/Cmd+Alt+G /`, or **Smart search** in the find bar) that ranks commits by keywords (BM25, with half-typed words expanded), by meaning (built-in offline semantic matching) and by an exact commit id or branch/tag name, then fuses the rankings. Toggles for **Match case**, **Whole word**, **Semantic** and **All branches**; operators `author:` `committer:` `path:` `since:` `until:`, `"phrases"` and `-exclusions`. Each result shows which signals found it, with rank and score in the tooltip. Picking a result jumps the grid to the commit. The existing find bar and filter are unchanged. Searches are read-only.
- **Parent folders of many repositories:** **Open a git repository** now accepts a folder that is not a repository itself but holds some. The repositories inside it are offered in a multi-select (all selected for up to 50, none for a bigger folder) instead of "not a git repository".
- **Deeper repository search:** the workspace is now searched five folder levels deep (it was one), so clones kept in `<workspace>/<org>/<team>/<repo>` show up in the Repositories view. The depth setting now goes up to 12, and the default ignore list covers build output and caches as well as `node_modules`. A repository that itself carries an ignored name (`build`, `vendor`) is still found.
- **Honest limits:** a very large folder is searched within a time and size budget, and when the search stops early the GitExt output channel says so instead of silently listing fewer repositories.

## 1.0.9:
- **Fix long list repo** 


## 1.0.7:
- **Improve Search Functionality** 

## 1.0.6

- **Open File button in the diff editor:** when a commit's changed file is open in VS Code's diff editor, the title bar now has an **Open File** button that jumps to that file in the working tree, where it can be edited. It also shows for a file opened at a revision. If the commit deleted the file, or it is no longer in the working tree, a short message explains why nothing opened.

## 1.0.5

- **Relative dates stay current:** "11 minutes ago" in the history now moves forward on Refresh, even when the refresh returns the same commits.

## 1.0.4

Faster history loading and graph drawing on large repositories.

- **Streamed history:** commits are read from one open `git log` and paged in as you scroll, instead of restarting git for every page.
- **Incremental pages and graph:** only rows that changed are sent to the panel, and the graph is laid out for the new page rather than the whole history.
- **Smoother panel:** rows and graph cells are reused between pages, so scrolling a long history re-renders less.
- **Fixes:** Refresh no longer fails when a base revision is missing, and a row you just clicked is no longer replaced by the automatic selection.

## 1.0.3

Faster start-up and smoother scrolling. No change to features or behavior.

- **Smaller start-up bundle:** the extension host's main bundle shrank from 736 KB to 236 KB, and loading it is about 25% faster. The text-encoding library (`iconv-lite`, two thirds of the old bundle) now sits in its own file, `dist/host/iconv.cjs`, and is loaded only for a repository that uses a non-UTF-8 log or commit encoding.
- **Native UTF-8 decoding:** git output in UTF-8, which is nearly every repository, is decoded without the library and without an extra buffer copy. Output is identical, including byte-order marks and invalid bytes. Other encodings (Shift-JIS, Latin-1, GBK, ...) behave as before.
- **Smoother scrolling:** the revision grid no longer re-renders every visible row and its graph on every scroll event, only when the first visible row changes. The rows shown at each position are the same.

## 1.0.2

- Documentation: the README screenshots are now loaded from a public images repository, so they show in the extension's Details tab.

## 1.0.1

### Browse panel

- One **Browse** panel (`GitExt: Browse`, `Ctrl/Cmd+Alt+G B`): repository and branch pills, a commit filter, **Fetch** (with Pull in its menu), **Push**, **Commit** and **Stash** with change counters, Refresh, filter options and Settings.
- **Revision grid** with the commit graph, ref badges (HEAD, branches, remotes, tags), avatars, author, date and id, an "Uncommitted changes" row, and virtualized, paged history. Graph lines run continuously across rows, and the active branch keeps its colors while other branches fade. Column and graph widths can be resized.
- **Jumps to HEAD** when the repository opens, after a branch switch, checkout, reset or commit (also from a terminal), and on Refresh. HEAD is loaded even when it sits beyond the first page.
- **Commit details** at the bottom: message and metadata on the left, **changed files** (List or Tree) on the right, with a draggable splitter between them. The pane opens on the first click of a commit; Close hides it until the next click. Clicking a file opens VS Code's own diff editor. Selecting two commits compares them, and merge commits can be viewed against each parent.
- **Filtering**: the field searches message, author, committer or diff content (picked from the funnel menu). The field's hint names what it matches and the funnel is highlighted while any filter is active. Branch scope, reflog and first-parent options sit in the branch pill; the advanced filter covers dates, limit, path and hiding merges.

### Git actions

- Fetch, pull (merge, or rebase with auto-stash), push (publishes new branches; force-with-lease only, after confirmation), commit and amend, stash.
- Checkout, create branch or tag, cherry-pick, revert, reset (hard reset is confirmed), merge, and continue or abort of an operation in progress. Right-click a commit for these.
- Git credential prompts go through VS Code input boxes, with remembered answers in Secret Storage. Works without Node on `PATH`.

### VS Code integration

- A **Git Extensions** button in the Source Control view: on each repository row, in the Repositories list and in the title bar. It opens Browse on that repository.
- Activity-bar **GitExt** view listing repositories, a status bar item for the active repository and branch (with an extra item while a merge or rebase is running), native `gitext:` documents for diffs, multi-root workspaces and nested repositories.
- Runs only in trusted workspaces, because git hooks and configuration can execute code.
