# Fixtures

What the old app (`$SRC`, `main` @ `89f2a32` of `sun1211/git_extension`) really returned for thousands of inputs. The differential tests replay
the inputs and compare, so the expected values never come from the Rust code. **Do not edit the JSON by hand.**

`$SRC` is frozen, so these files are too. The TypeScript programs that wrote them (`fixtures/*/export.ts`, `tools/gen-tokens.mjs` for `tokens/`)
were removed with the rest of the old project; the last commit that has them is `e07c3fc`: `git show e07c3fc:fixtures/graph/export.ts`.
