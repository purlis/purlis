// PROTOTYPE (#10909), throwaway: never merged. Builds `panes.html` into one file that opens by double click.
// The one page's own set-up (`../one/vite.config.ts`) counts its builds, so this one stands apart.
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin, type UserConfig } from "vite";
import base from "../vite.config.ts";

const page = fileURLToPath(new URL("./panes.html", import.meta.url));

const oneFile: Plugin = {
  name: "panes-one-file",
  enforce: "post",
  generateBundle(_, bundle) {
    const html = Object.values(bundle).find((one) => one.fileName.endsWith("panes.html"));
    if (html?.type !== "asset") return;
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
    html.source = String(html.source)
      .replace(/<script type="module"[^>]*src="[^"]*"[^>]*><\/script>/, "").replace(/<link rel="stylesheet"[^>]*>/g, "")
      .replace("</head>", () => `<style>\n${styles.join("\n")}\n</style>\n</head>`)
      .replace("</body>", () => `<script type="module">\n${scripts[0]}\n</script>\n</body>`);
  },
};

export default defineConfig(async (env) => {
  const made = await (base as (e: typeof env) => Promise<UserConfig>)(env);
  const at = new Date().toLocaleString("en-GB", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  return {
    ...made,
    cacheDir: "prototype/.vite-panes",
    define: { ...made.define, __PANES_BUILD__: JSON.stringify(at) },
    plugins: [...(made.plugins ?? []), oneFile],
    build: {
      ...made.build,
      emptyOutDir: false,
      assetsInlineLimit: 100_000_000,
      cssCodeSplit: false,
      modulePreload: false,
      rollupOptions: { input: page, output: { inlineDynamicImports: true } },
    },
  };
});
