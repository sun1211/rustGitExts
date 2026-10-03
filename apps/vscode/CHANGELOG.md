# Changelog

## 0.1.0

First preview.

- **Browse** panel (single view, as in the design): repository and branch pills, filter field, Fetch / Push / Commit with counters, Refresh, filter options and Settings.
- Revision grid with the commit graph, ref badges (HEAD, branch families, remotes, tags), avatars, author, date and id; "Uncommitted changes" row; virtualized, paged history.
- Bottom split: commit message and metadata on the left, changed files (List or Tree) on the right. Clicking a file opens VS Code's own diff editor.
- Fetch, pull (merge or rebase with auto-stash), push (publish new branches, force-with-lease with confirmation), commit and amend, checkout, create branch or tag, cherry-pick, revert, reset (hard reset confirmed), merge, continue/abort of an operation in progress.
- Git credential prompts through VS Code input boxes, with remembered answers in Secret Storage; works without Node on `PATH`.
- Native `gitext:` documents for diffs, status bar, Repositories view, multi-root and nested repositories.
