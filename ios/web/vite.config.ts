// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="node" />
/**
 * **The phone page's own build** (#9761): the window's components, stylesheet and theme, from
 * `app/src`, with an entry of its own. It makes plain files that the app bundle holds.
 * `build.sh` links `node_modules` here to `app/node_modules`, so nothing is installed twice.
 */
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwind from "@tailwindcss/vite";
import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";
import { handedThemes } from "../../app/.storybook/handed.plugin.ts";
import { privacyNotice } from "../../app/privacyNotice.plugin.ts";
import { keyedOnClasses } from "../../app/src/ui/partClasses.ts";
import { withTheFamilies } from "../../app/src/ui/stylesheets.ts";

const PARTS_JSX = "@purlis/parts";
const at = (path: string) => fileURLToPath(new URL(path, import.meta.url));

/**
 * `styles.css`'s `@families` line, as `app/vite.config.ts` fills it, and where its utilities are
 * used. Tailwind makes only those it finds in the folder being built, which is this one, so
 * without the second a class the window's components wear (`sr-only`) would not exist here, and
 * what is for a screen reader alone would be drawn.
 */
function families(): Plugin {
  const styles = at("../../app/src/styles.css");
  return {
    name: "purlis-phone-families",
    enforce: "pre",
    transform: (code, id) =>
      id.split("?")[0] === styles
        ? {
            code: `${withTheFamilies(code, at("../../app/src/ui"))}\n@source "./";\n`,
            map: null,
          }
        : undefined,
  };
}

export default defineConfig({
  root: at("."),
  // Relative paths: the page is served from the bundle, under the app's own scheme.
  base: "./",
  plugins: [
    react({ jsxImportSource: PARTS_JSX }),
    families(),
    tailwind(),
    handedThemes(),
    privacyNotice(),
  ],
  resolve: {
    alias: [
      { find: `${PARTS_JSX}/jsx-runtime`, replacement: at("../../app/src/ui/jsx-runtime.ts") },
      {
        find: `${PARTS_JSX}/jsx-dev-runtime`,
        replacement: at("../../app/src/ui/jsx-dev-runtime.ts"),
      },
    ],
    dedupe: ["react", "react-dom"],
  },
  css: { postcss: { plugins: [keyedOnClasses()] } },
  build: { outDir: at("../dist/web"), emptyOutDir: true, target: "safari17" },
});
