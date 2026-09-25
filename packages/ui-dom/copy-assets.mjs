// tsc emits only JS/d.ts; the stylesheet is shipped next to them so apps import "@gitext/ui-dom/styles.css".
import { copyFileSync, mkdirSync } from "node:fs";
mkdirSync("dist", { recursive: true });
copyFileSync("src/styles.css", "dist/styles.css");
