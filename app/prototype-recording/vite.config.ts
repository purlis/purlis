// PROTOTYPE for #10723. Throwaway, never merged.
import { fileURLToPath } from "node:url";
import { readFileSync } from "node:fs";
import type { Plugin } from "vite";
import postcss from "postcss";
import app from "../vite.config.ts";
import { handedThemes } from "../.storybook/handed.plugin.ts";
import { fixedLabels } from "./labels.plugin.ts";

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));

/** The closed vocabulary, read off the stylesheet the build made (`src/hide.ts`). */
function vocabulary(): Plugin {
  return {
    name: "prototype-vocabulary",
    generateBundle(_options, bundle) {
      let css = "";
      for (const one of Object.values(bundle))
        if (one.type === "asset" && one.fileName.endsWith(".css")) css += String(one.source) + "\n";
      const themes = JSON.parse(readFileSync(here("../.storybook/built-in-themes.json"), "utf8"));
      for (const theme of Object.values<any>(themes))
        for (const look of Object.values<any>(theme)) css += [look.parts].flat().join("\n") + "\n";
      const classes = new Set<string>();
      const attrs = new Set<string>();
      const vars = new Set<string>();
      const ATTR =
        /\[((?:data|aria)-[-\w]+|disabled|hidden|open|dir)(?:=["']?([-\w:/ ]*)["']?)?\]/g;
      postcss.parse(css).walk((node) => {
        if (node.type === "rule") {
          for (const [, one] of node.selector.matchAll(/\.((?:\\.|[-\w])+)/g))
            classes.add(one.replace(/\\(.)/g, "$1"));
          for (const [, name, value] of node.selector.matchAll(ATTR))
            attrs.add(value === undefined ? name : `${name}=${value}`);
        } else if (node.type === "decl") {
          if (node.prop.startsWith("--")) vars.add(node.prop);
          for (const [one] of node.value.matchAll(/--[-\w]+/g)) vars.add(one);
        }
      });
      this.emitFile({
        type: "asset",
        fileName: "vocab.json",
        source: JSON.stringify({ classes: [...classes], attrs: [...attrs], vars: [...vars] }),
      });
      this.emitFile({ type: "asset", fileName: "all.css", source: css });
    },
  };
}

function noNotices(): Plugin {
  const id = "virtual:purlis-third-party";
  return {
    name: "prototype-no-notices",
    enforce: "pre",
    resolveId: (asked) => (asked === id ? `\0${id}` : undefined),
    load: (one) =>
      one === `\0${id}`
        ? "export default { generated: false, packages: [], texts: [] };"
        : undefined,
  };
}

export default async () => {
  const base: any = await (app as any)({ command: "build", mode: "production" });
  const pages = (process.env.PAGES ?? "app,replay,posthog").split(",");
  return {
    ...base,
    root: here("."),
    publicDir: false,
    test: undefined,
    plugins: [
      noNotices(),
      handedThemes(),
      fixedLabels(),
      ...base.plugins.flat().filter((one: any) => one?.name !== "purlis-third-party-notices"),
      vocabulary(),
    ],
    build: {
      outDir: here(process.env.OUT ?? "dist"),
      emptyOutDir: true,
      rollupOptions: { input: Object.fromEntries(pages.map((one) => [one, here(`${one}.html`)])) },
    },
  };
};
