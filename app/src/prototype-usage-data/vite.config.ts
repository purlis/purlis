// PROTOTYPE (#10705), never merged. Builds one HTML file that opens offline:
//   cd app && node node_modules/vite/bin/vite.js build -c src/prototype-usage-data/vite.config.ts
// writes app/src/UsageData.prototype.html, with the window's own components, stylesheet, themes
// and fonts inside it. The set-up is ios/web/vite.config.ts's.
/// <reference types="node" />
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwind from "@tailwindcss/vite";
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { handedThemes } from "../../.storybook/handed.plugin.ts";
import { keyedOnClasses } from "../ui/partClasses.ts";
import { withTheFamilies } from "../ui/stylesheets.ts";

const at = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const PARTS_JSX = "@purlis/parts";

function families(): Plugin {
  const styles = at("../styles.css");
  return {
    name: "prototype-families",
    enforce: "pre",
    transform: (code, id) =>
      id.split("?")[0] === styles
        ? { code: `${withTheFamilies(code, at("../ui"))}\n@source "./";\n`, map: null }
        : undefined,
  };
}

/** Everything the build made, in one file: no request leaves the page. */
function oneFile(): Plugin {
  return {
    name: "prototype-one-file",
    enforce: "post",
    writeBundle(_, bundle) {
      const all = Object.values(bundle);
      const text = (end: string) =>
        all
          .filter((one) => one.fileName.endsWith(end))
          .map((one) => (one.type === "chunk" ? one.code : String(one.source)))
          .join("\n");
      const js = text(".js").replaceAll("</script", "<\\/script").replaceAll("<!--", "\\x3C!--");
      const css = text(".css").replaceAll("</style", "<\\/style");
      const html = text(".html")
        .replace(/<script type="module"[^>]*><\/script>/, "")
        .replace(/<link rel="stylesheet"[^>]*>/, () => `<style>${css}</style>`)
        .replace("</body>", () => `<script type="module">${js}</script></body>`);
      writeFileSync(at("../UsageData.prototype.html"), html);
    },
  };
}

export default defineConfig({
  root: at("."),
  base: "./",
  plugins: [
    react({ jsxImportSource: PARTS_JSX }),
    families(),
    tailwind(),
    handedThemes(),
    oneFile(),
  ],
  resolve: {
    alias: [
      { find: `${PARTS_JSX}/jsx-runtime`, replacement: at("../ui/jsx-runtime.ts") },
      { find: `${PARTS_JSX}/jsx-dev-runtime`, replacement: at("../ui/jsx-dev-runtime.ts") },
    ],
    dedupe: ["react", "react-dom"],
  },
  css: { postcss: { plugins: [keyedOnClasses()] } },
  build: {
    outDir: at("./dist"),
    emptyOutDir: true,
    target: "safari17",
    assetsInlineLimit: 100_000_000,
    cssCodeSplit: false,
    modulePreload: false,
    reportCompressedSize: false,
    chunkSizeWarningLimit: 20_000,
    rolldownOptions: { output: { codeSplitting: false } },
  },
});
