// tsc emits only JS/d.ts; the stylesheet is shipped next to them so apps import "@gitext/ui-dom/styles.css".
import { copyFileSync, cpSync, mkdirSync } from "node:fs";
mkdirSync("dist/skins", { recursive: true });
copyFileSync("src/styles.css", "dist/styles.css");
// Skins are @imported by styles.css, so they must sit next to it in the same relative layout
copyFileSync("src/skins/mac.css", "dist/skins/mac.css");
// The skin's glyphs (chevrons, check marks) are real files: the renderer's CSP forbids `data:` images
cpSync("src/skins/glyphs", "dist/skins/glyphs", { recursive: true });
