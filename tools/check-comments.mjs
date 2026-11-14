// Enforces convention §7.1 (inline step comments) on every non-generated source file.
//
// Rule: inside a function, every control-flow statement (if / for / while / do / switch / try / throw) and every regex
// literal must carry a comment on the line above it or at the end of its line. `else if` branches and `case` clauses
// belong to the statement that opens them. A run of consecutive one-line statements counts as one step (the first
// needs the comment). Functions of two statements or fewer are exempt from the per-statement rule.
// Density: a function of 5+ statements needs at least ceil(statements / 12) comment lines. Tests are checked too.
//
// Usage: node tools/check-comments.mjs [--update-baseline | --staged | --hook] [files...]
// --staged checks the git index (pre-commit); --hook reads a Claude Code PostToolUse event from stdin.
// Existing debt is listed in tools/comment-baseline.json (file → allowed violation count) and may only shrink.
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const BASELINE = new URL("./comment-baseline.json", import.meta.url);
// Run from the repository root whatever the current directory is (fileURLToPath: `URL.pathname` gives "/C:/…" on Windows)
process.chdir(fileURLToPath(new URL("..", import.meta.url)));
const update = process.argv.includes("--update-baseline");
const explicit = process.argv.slice(2).filter((a) => !a.startsWith("--"));

// Generated, declaration, fixture and lint-fixture files are exempt
const isExempt = (f) => f.includes("/generated/") || f.endsWith(".d.ts") || f.endsWith("default-css.ts") || f.includes("/fixtures/") || f.includes("lint-fixtures");
// Matches the checked source locations: package src/test, app src/test/e2e, and the root tools/*.mjs
const IN_SCOPE = /^(packages\/[^/]+\/(src|test)\/.+\.tsx?|apps\/[^/]+\/(src|test|e2e)\/.+\.tsx?|tools\/[^/]+\.mjs)$/;
const git = (args) => execFileSync("git", args, { encoding: "utf8" }).split("\n").filter((f) => f !== "");

// --hook: Claude Code PostToolUse JSON on stdin → check only the edited file, report on stderr, exit 2 so Claude sees it
let hookFile;
if (process.argv.includes("--hook")) {
  const input = JSON.parse(readFileSync(0, "utf8") || "{}");
  const abs = input.tool_input?.file_path ?? "";
  // Paths outside the repo (or no path at all) are not our business
  const root = process.cwd() + "/";
  hookFile = abs.startsWith(root) ? abs.slice(root.length) : undefined;
  if (hookFile === undefined || !IN_SCOPE.test(hookFile) || isExempt(hookFile)) process.exit(0);
}

let files;
if (hookFile !== undefined) files = [hookFile];
// --staged: pre-commit checks exactly what is about to be committed
else if (process.argv.includes("--staged")) files = git(["diff", "--cached", "--name-only", "--diff-filter=ACMR"]).filter((f) => IN_SCOPE.test(f) && !isExempt(f));
else if (explicit.length > 0) files = explicit;
// A file deleted in the working tree is still listed by the index until it is staged: skip it
else files = git(["ls-files", "--cached", "--others", "--exclude-standard"]).filter((f) => IN_SCOPE.test(f) && !isExempt(f) && existsSync(f));

const baseline = existsSync(BASELINE) ? JSON.parse(readFileSync(BASELINE, "utf8")) : {};
const found = {};

const isFunctionLike = (n) => ts.isFunctionDeclaration(n) || ts.isFunctionExpression(n) || ts.isArrowFunction(n) || ts.isMethodDeclaration(n) || ts.isConstructorDeclaration(n) || ts.isGetAccessor(n);

for (const file of files) {
  const text = readFileSync(file, "utf8");
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true);
  const lines = text.split("\n");
  const lineOf = (pos) => sf.getLineAndCharacterOfPosition(pos).line;
  // A statement is "commented" when the previous non-blank line is a // comment (or a block comment end), or its own line has a trailing //
  const hasComment = (node) => {
    const start = lineOf(node.getStart(sf));
    // The node's own line may carry a trailing comment (checked from the node's first characters onward)
    if (/\/\/|\/\*/.test(lines[start]?.slice(lines[start].indexOf(node.getText(sf).split("\n")[0].slice(0, 10)) ?? 0) ?? "")) return true;
    let i = start - 1;
    // Skip blank lines upward to the nearest non-blank line
    while (i >= 0 && lines[i].trim() === "") i--;
    const prev = lines[i]?.trim() ?? "";
    return prev.startsWith("//") || prev.endsWith("*/");
  };
  const seen = new Set();
  const violations = { push: (v) => { if (!seen.has(v)) { seen.add(v); list.push(v); } } };
  const list = [];
  const visitBody = (block) => {
    const statements = block.statements;
    const trivial = statements.length <= 2;
    let previousKind;
    let previousCovered = false;
    // Check every statement of the block in source order
    for (const st of statements) {
      // A run of one-line statements of the same kind directly after a commented one (a lookup chain) is one step:
      // the first comment covers it. Different kinds of statements never inherit a comment.
      const oneLine = lineOf(st.getStart(sf)) === lineOf(st.getEnd());
      const continuesRun = oneLine && previousCovered && previousKind === st.kind;
      previousKind = st.kind;
      previousCovered = oneLine && (continuesRun || hasComment(st));
      const needs =
        ts.isIfStatement(st) || ts.isForStatement(st) || ts.isForOfStatement(st) || ts.isForInStatement(st) || ts.isWhileStatement(st) ||
        ts.isDoStatement(st) || ts.isSwitchStatement(st) || ts.isTryStatement(st) || ts.isThrowStatement(st);
      // Flag a control-flow statement that has no comment and does not continue a commented run
      if (needs && !trivial && !continuesRun && !hasComment(st)) violations.push(`${file}:${lineOf(st.getStart(sf)) + 1} ${ts.SyntaxKind[st.kind]} without a comment`);
    }
  };
  // Density: a function of 5+ statements needs at least one comment line per 12 statements inside it (steps are numbered)
  const checkDensity = (block, name) => {
    const n = block.statements.length;
    // Tiny functions are exempt from the density rule
    if (n < 5) return;
    const body = lines.slice(lineOf(block.getStart(sf)), lineOf(block.getEnd()) + 1);
    const commentLines = body.filter((l) => l.trim().startsWith("//")).length;
    const need = Math.ceil(n / 12);
    // Too few comment lines for the number of statements
    if (commentLines < need) violations.push(`${file}:${lineOf(block.getStart(sf)) + 1} ${name} has ${n} statements and only ${commentLines} comment lines (need ${need})`);
  };
  // Regex literals must be explained: "// Matches …" within the two lines above or at the end of the line
  const checkRegex = (node) => {
    const line = lineOf(node.getStart(sf));
    // (a group of consecutive regex checks shares one comment: it may sit up to four lines above)
    const near = [lines[line], lines[line - 1], lines[line - 2], lines[line - 3], lines[line - 4]].some((l) => l !== undefined && /\/\//.test(l));
    // A comment above the statement that holds the regex (e.g. a replace chain) explains all of its regexes
    let owner = node;
    // Climb to the statement that owns the regex
    while (owner.parent && !ts.isBlock(owner.parent) && !ts.isSourceFile(owner.parent)) owner = owner.parent;
    // Flag the regex when neither a nearby line nor its owning statement carries a comment
    if (!near && !hasComment(owner)) violations.push(`${file}:${line + 1} regex literal without a comment`);
  };
  const walk = (node, inFunction) => {
    // Every function body is checked for comment density
    if (isFunctionLike(node) && node.body && ts.isBlock(node.body)) checkDensity(node.body, node.name?.getText(sf) ?? "function");
    // Regex literals are only checked inside functions
    if (ts.isRegularExpressionLiteral(node) && inFunction) checkRegex(node);
    // Function bodies are checked statement by statement
    if (isFunctionLike(node) && node.body && ts.isBlock(node.body)) visitBody(node.body);
    else if (inFunction && ts.isBlock(node) && !(node.parent && isFunctionLike(node.parent))) visitBody(node);
    // Case and default clauses are bodies of their own; only long ones are checked
    if (ts.isCaseClause(node) || ts.isDefaultClause(node)) {
      if (node.statements.length > 2) visitBody({ statements: node.statements });
    }
    ts.forEachChild(node, (c) => walk(c, inFunction || isFunctionLike(node)));
  };
  walk(sf, false);
  if (list.length > 0) found[file] = list;
}

if (update) {
  writeFileSync(BASELINE, JSON.stringify(Object.fromEntries(Object.entries(found).map(([f, v]) => [f, v.length]).sort()), null, 2) + "\n");
  console.log(`baseline written: ${Object.keys(found).length} files, ${Object.values(found).reduce((n, v) => n + v.length, 0)} violations`);
  process.exit(0);
}

let failed = 0;
for (const [file, list] of Object.entries(found)) {
  const allowed = baseline[file] ?? 0;
  if (list.length > allowed) {
    failed += list.length - allowed;
    console.error(`${file}: ${list.length} uncommented statements (allowed ${allowed})`);
    for (const v of list.slice(allowed)) console.error(`  ${v}`);
  }
}
const total = Object.values(found).reduce((n, v) => n + v.length, 0);
console.log(`comments: ${total} uncommented control-flow statements in ${Object.keys(found).length} files (baseline ${Object.values(baseline).reduce((n, v) => n + v, 0)})`);
// --hook failures use exit code 2 so Claude Code feeds stderr back to the model
process.exit(failed > 0 ? (hookFile === undefined ? 1 : 2) : 0);
