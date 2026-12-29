// PROTOTYPE (#10906), throwaway: never merged. Builds one page into one file, so a double-click on
// `prototype/dist/settings.html` opens it: a browser loads no module beside a page of `file://`.
// `PAGE=settings` (the default) or `PAGE=today`, which is the window as it ships, for the frame.
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin, type UserConfig } from "vite";
import base from "../vite.config.ts";

const root = fileURLToPath(new URL("../..", import.meta.url));
const page = process.env.PAGE ?? "settings";

const oneFile: Plugin = {
  name: "prototype-one-file",
  enforce: "post",
  generateBundle(_, bundle) {
    const html = bundle[`${page}.html`];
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
    text = text.replace("</body>", () => `<script type="module">\n${scripts[0]}\n</script>\n</body>`);
    html.source = text;
  },
};

export default defineConfig(async (env) => {
  const made = await (base as (e: typeof env) => Promise<UserConfig>)(env);
  return {
    ...made,
    cacheDir: `prototype/.vite-${page}`,
    plugins: [...(made.plugins ?? []), oneFile],
    build: {
      ...made.build,
      emptyOutDir: false,
      assetsInlineLimit: 100_000_000,
      cssCodeSplit: false,
      modulePreload: false,
      rollupOptions: { input: `${root}/${page}.html`, output: { inlineDynamicImports: true } },
    },
  };
});
