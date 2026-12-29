// PROTOTYPE (#10909), throwaway: never merged. Builds the one page into one file, so a double-click on
// `prototype/dist/one.html` opens it. Each build has a number and a time, which the page's bar says.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin, type UserConfig } from "vite";
import base from "../vite.config.ts";

const root = fileURLToPath(new URL("../..", import.meta.url));
const counted = fileURLToPath(new URL("./build.json", import.meta.url));

const oneFile: Plugin = {
  name: "prototype-one-file",
  enforce: "post",
  generateBundle(_, bundle) {
    const html = bundle["one.html"];
    if (html?.type !== "asset") return;
    let text = String(html.source);
    const scripts: string[] = [];
    const styles: string[] = [];
    for (const [name, one] of Object.entries(bundle)) {
      if (one === html) continue;
      if (one.type === "chunk") scripts.push(one.code.replaceAll("__VITE_PRELOAD__", "[]").replaceAll("</script", "<\\/script").replaceAll("<!--", "<\\!--"));
      else if (name.endsWith(".css")) styles.push(String(one.source).replaceAll("</style", "<\\/style"));
      else continue;
      delete bundle[name];
    }
    if (scripts.length !== 1) this.error(`${scripts.length} scripts, and one file can hold one`);
    text = text.replace(/<script type="module"[^>]*src="[^"]*"[^>]*><\/script>/, "").replace(/<link rel="stylesheet"[^>]*>/g, "");
    text = text.replace("</head>", () => `<style>\n${styles.join("\n")}\n</style>\n</head>`);
    html.source = text.replace("</body>", () => `<script type="module">\n${scripts[0]}\n</script>\n</body>`);
  },
};

export default defineConfig(async (env) => {
  const made = await (base as (e: typeof env) => Promise<UserConfig>)(env);
  const { n } = JSON.parse(readFileSync(counted, "utf8")) as { n: number };
  const next = env.command === "build" ? n + 1 : n;
  if (env.command === "build") writeFileSync(counted, `${JSON.stringify({ n: next })}\n`);
  const at = new Date().toLocaleString("en-GB", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  return {
    ...made,
    cacheDir: "prototype/.vite-one",
    define: { ...made.define, __ONE_BUILD__: JSON.stringify({ n: next, at }) },
    plugins: [...(made.plugins ?? []), oneFile],
    server: { ...made.server, open: "/one.html" },
    build: {
      ...made.build,
      emptyOutDir: false,
      assetsInlineLimit: 100_000_000,
      cssCodeSplit: false,
      modulePreload: false,
      rollupOptions: { input: `${root}/one.html`, output: { inlineDynamicImports: true } },
    },
  };
});
