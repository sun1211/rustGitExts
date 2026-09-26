#!/usr/bin/env node
// Regenerates design-system.html — the single-file merge of every artboard in this folder — from the
// per-screen *-light.html sources (the *-dark.html files are byte-identical apart from one class, see
// README.md, so only the light variant is a build input), colors.html, branch-colors.html, and the
// shell in _build/template.html + _build/extra-rules.css (the handful of page-specific classes that
// aren't already in theme.css).
//
// Run after editing any screen in this folder: `node build-design-system.mjs`
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const dir = dirname(fileURLToPath(import.meta.url));

// Screens rendered with the shared .app class, in display order. Each maps to "<id>-light.html".
const screens = [
  ["main", "Overview", "Design canvas overview: palette, type scale and the four \"real\" screens at a glance."],
  ["window", "Main window", "Toolbar, filter bar, sidebar, revision grid + graph, details pane, lower tabs."],
  ["diff", "Diff & file tree", "File list with stats/status pills, diff toolbar, hunk headers, gutters, word-level highlights."],
  ["dialogs", "Sheets & warnings", "Form sheet, destructive confirm, progress sheet, popover."],
  ["sidebar-dashboard", "Sidebar states & dashboard", "Sidebar category-toggle footer strip, search field, Worktrees/Submodules sections, empty-section states; the dashboard (recent repositories, create/open/clone, contribute links)."],
  ["settings", "Settings, Hotkeys & Scripts", "Settings nav rail, pages, Hotkeys and Scripts list+editor split."],
  ["commit-remotes", "Commit window & remote dialogs", "Commit window (staged/unstaged lists, diff, message box, actions); Push, Pull, Clone, Manage remotes."],
  ["git-dialogs", "Merge / rebase / reset dialogs", "Merge, Rebase (+ todo editor), Cherry-pick, Revert, Reset, Checkout, Rename, multi-branch Delete, Tag."],
  ["history-blame", "History & blame tools", "File history, Blame, Compare, Reflog, Grep, Choose-commit list, Find-in-list bar, merge-conflict resolver."],
  ["repo-tools", "Repository tools & file tree", "Submodules, Worktrees, Cleanup, Verify, Archive, Stash, Bisect, Patches; the file-tree tab."],
  ["feedback-states", "Diff staging, feedback & states", "Diff line-staging checkboxes, toasts, native alerts, quit guard, error boxes, About/Changelog/Donate, empty and loading states."],
  ["flow-gaps", "Flow gaps vs. current app", "Audited against the shipped app: for each flow that's missing or structured differently from this refresh, a side-by-side \"current app\" vs. \"proposed\" mock."],
  ["missing-flows", "Still-missing flows (punch list)", "The items still open in flow-gaps: destructive confirm dialog, progress-bar sheet, changed-file-tree stats, revision-picker summary card. All shipped; kept as the historical record."],
];

// Reference sheets, in display order (before the screens in the final page).
const reference = [
  ["colors", "Color tokens", "Every `--token` in theme.css, light and dark side by side (live CSS variables, not redrawn)."],
  ["branch-colors", "Branch-family colors (proposed)", "Material-Design-derived palette keyed to branch name prefix, adapted to this app's light/dark tokens. Proposed, not decided — see the note at the end of the section."],
  ["components", "Component gallery", "Every control in every state: buttons, inputs, checkboxes, segmented controls, badges, banners, tooltips, menus, tabs, toasts, spinners/skeletons and more."],
  ["icons", "Icon reference", "The full SVG icon set used across the app."],
  ["templates", "Reusable templates", "The reusable shell each sheet / popover / menu / grid row / ref badge / avatar is built from."],
];

function extractBody(fileName) {
  const html = readFileSync(join(dir, fileName), "utf8");
  const match = html.match(/<body>([\s\S]*)<\/body>/);
  if (!match) throw new Error(`No <body> in ${fileName}`);
  let body = match[1];
  body = body.replace(/<div class="export-banner">[\s\S]*?<\/div>\s*/, "");
  body = body.replace(/<helmet>[\s\S]*?<\/helmet>\s*/, "");
  return body.trim();
}

function section(id, title, desc, body) {
  return `
<section class="doc-section" id="${id}">
  <div class="doc-section-head">
    <h2>${title}</h2>
    <p>${desc}</p>
  </div>
  <div class="stage-scroll">
${body}
  </div>
</section>
`;
}

const all = [
  ...reference.map(([id]) => [id, id === "colors" || id === "branch-colors" ? `${id}.html` : `${id}-light.html`]),
  ...screens.map(([id]) => [id, `${id}-light.html`]),
];

const metaById = new Map([...reference, ...screens].map(([id, title, desc]) => [id, { title, desc }]));

const tocLinks = all.map(([id]) => `<a class="toc-link" href="#${id}">${metaById.get(id).title}</a>`).join("\n      ");
const sectionsHtml = all
  .map(([id, file]) => section(id, metaById.get(id).title, metaById.get(id).desc, extractBody(file)))
  .join("\n");

const template = readFileSync(join(dir, "_build", "template.html"), "utf8");
const extraCss = readFileSync(join(dir, "_build", "extra-rules.css"), "utf8");

const out = template.replace("__TOC__", tocLinks).replace("__SECTIONS__", sectionsHtml).replace("__EXTRA_CSS__", extraCss);

writeFileSync(join(dir, "design-system.html"), out);
console.log(`Wrote design-system.html (${out.length.toLocaleString()} bytes, ${all.length} sections).`);
