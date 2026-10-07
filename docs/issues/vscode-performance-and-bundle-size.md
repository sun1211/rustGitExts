# VS Code extension: performance and bundle size

Status: done, shipped in 1.0.3 (branch `perf/vscode-bundle-and-render`). Scope: `apps/vscode`. Nothing in `packages/` or
`apps/desktop` changed.

## Measured first

| Bundle | Before | After |
|---|---|---|
| `dist/host/extension.cjs` (loaded at startup) | 736 KB | **236 KB** |
| `dist/host/iconv.cjs` (loaded only for a non-UTF-8 repository) | (inside the host bundle) | 483 KB |
| `dist/webview/index.js` | 249 KB | 249 KB |
| `dist/webview/index.css` | 45 KB | 45 KB |

`.vsix` size is unchanged (the same code ships); what shrank is what the extension host loads at startup.
Module load of the host bundle (stubbed `vscode`, median of 5 cold runs): 12.8 ms to 9.3 ms.

Bundle breakdown (esbuild metafile): `iconv-lite` was **481 KB of the 736 KB** host bundle; `zod` 60 KB and the
shared packages 96 KB are used on every call. In the webview, `react-dom` (127 KB) is the floor and the app's
own code is 74 KB.

## Changes

1. **UTF-8 fast path, `iconv-lite` loaded on demand** (`src/host/composition/text-codec.ts`).
   Every git call decoded its output through `iconv-lite`, though almost all repositories use UTF-8. UTF-8 is
   now decoded and encoded natively; any other encoding (`i18n.logOutputEncoding`, Shift-JIS, Latin-1...) loads
   `iconv.cjs` the first time it is needed and behaves as before. The fast path matches `iconv-lite`'s
   output: a leading BOM is dropped, invalid bytes become U+FFFD, no BOM is written when encoding.
   - `esbuild.mjs`: a second host entry (`src/host/composition/iconv-entry.ts` to `dist/host/iconv.cjs`) and a
     small plugin keeping `require("./iconv.cjs")` a runtime require; `.vscodeignore` ships the file.
   - `iconv-lite` is now a direct devDependency of `apps/vscode` (`pnpm-lock.yaml` updated to match), no longer
     reached only through `@gitext/node`.
   - It also removes a buffer copy per git call (a view over the same bytes instead of `Buffer.from(copy)`).
2. **Scrolling re-rendered every visible row on every scroll event** (`RevisionGrid.tsx`). The scroll position
   state is now kept at row granularity, which is all `visibleRange` reads, so React skips the re-render
   (rows plus a graph SVG each) for the ~31 of 32 events that stay inside one row. The rendered rows are
   identical; a new test checks the window follows the scroll with mid-row positions.

## Tests that guard the old behavior

- `test/unit/text-codec.test.ts` (28 tests): the new codec against `iconvTextCodec` for every UTF-8 spelling
  (`utf-8`, `UTF8`, `utf_8`...), BOM, invalid bytes, empty input, a view into a larger buffer, encoding without
  BOM, and `iso-8859-1`, `windows-1252`, `shift_jis`, `gbk`, `euc-kr` still going through `iconv-lite`.
- The built `dist/host/iconv.cjs` was loaded and round-tripped Shift-JIS from Node.
- Full suite: 341 tests pass; typecheck, ESLint, `check:isolation` clean.

## Looked at and left alone

- **Dead CSS:** about 16 KB of `index.css` (145 of 326 class names) has no reference in `src`, but some class
  names are built at runtime (`btn-${kind}`, badge classes), so pruning by search could drop live rules for a
  saving of roughly 3 KB compressed. Not worth the risk.
- **Screenshots as JPEG:** about 20% smaller at quality 82 with visibly softer text. Kept PNG (and the README
  now loads them from a public images repo anyway).
- **Git calls:** `getRevisions` already runs its branch, refs and log reads in parallel, the watcher debounces
  repository events, and the askpass temp files/server are only created for network commands.
- **Webview re-fetch on repository change** reloads the current page; paging, HEAD location and the working-tree
  counters are already separate and token-gated.

## How to re-measure

```
cd apps/vscode && pnpm build        # esbuild prints each bundle's size
```
