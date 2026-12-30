// PROTOTYPE, throwaway. Bundles the page into one file that opens with a double click:
//   cd app && node src/poolDraftPrototype/build.mjs   ->  app/src/PoolDraft.prototype.html
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { build } from "vite";
import react from "@vitejs/plugin-react";
import tailwind from "@tailwindcss/vite";
import { handedThemes } from "../../.storybook/handed.plugin.ts";
import { withTheFamilies } from "../ui/stylesheets.ts";
import { keyedOnClasses } from "../ui/partClasses.ts";
import { stopsAtItsEnd } from "../overscroll.ts";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const styles = here("../styles.css");
const result = await build({
  configFile: false,
  root: here("."),
  logLevel: "warn",
  plugins: [
    react({ jsxImportSource: "@purlis/parts" }),
    {
      name: "families",
      enforce: "pre",
      transform: (code, id) =>
        id.split("?")[0] === styles
          ? { code: withTheFamilies(code, here("../ui")), map: null }
          : undefined,
    },
    tailwind(),
    handedThemes(),
  ],
  resolve: {
    alias: [
      { find: "@purlis/parts/jsx-runtime", replacement: here("../ui/jsx-runtime.ts") },
      { find: "@purlis/parts/jsx-dev-runtime", replacement: here("../ui/jsx-dev-runtime.ts") },
    ],
  },
  css: { postcss: { plugins: [keyedOnClasses(), stopsAtItsEnd()] } },
  build: {
    write: false,
    cssCodeSplit: false,
    assetsInlineLimit: 1e9,
    modulePreload: false,
    rollupOptions: { output: { inlineDynamicImports: true } },
  },
});
const output = (Array.isArray(result) ? result[0] : result).output;
const js = output.find((one) => one.type === "chunk").code.replaceAll("</script", "<\\/script");
const css = output
  .filter((one) => one.fileName.endsWith(".css"))
  .map((one) => one.source)
  .join("\n");
const page = readFileSync(here("index.html"), "utf8")
  .replace(
    "  </head>",
    () =>
      `    <!-- Built by app/src/poolDraftPrototype/build.mjs. PROTOTYPE, never merged. -->\n    <style>${css}</style>\n  </head>`,
  )
  .replace(/ *<script type="module".*\n/, () => `    <script type="module">${js}</script>\n`);
writeFileSync(here("../PoolDraft.prototype.html"), page);
console.log(`PoolDraft.prototype.html, ${(page.length / 1e6).toFixed(1)} MB`);
