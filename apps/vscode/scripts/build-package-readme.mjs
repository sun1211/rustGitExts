/**
 * Writes `dist/README.package.md`: the README with its `screenshot/*.png` images inlined as `data:` URIs.
 * VS Code's Details tab only loads `https:` and `data:` images (not relative paths), and the repository is
 * private, so GitHub URLs cannot serve them. `README.md` itself keeps plain relative links for GitHub.
 */
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const readme = readFileSync(join(root, "README.md"), "utf8");

// Only `![alt](screenshot/name.png)`; any other link is left alone
const inlined = readme.replace(/!\[([^\]]*)\]\((screenshot\/[\w.-]+\.png)\)/g, (_match, alt, path) => {
  const data = readFileSync(join(root, path)).toString("base64");
  return `![${alt}](data:image/png;base64,${data})`;
});

mkdirSync(join(root, "dist"), { recursive: true });
writeFileSync(join(root, "dist/README.package.md"), inlined);
console.log(`dist/README.package.md: ${(inlined.length / 1024).toFixed(0)} KiB`);
