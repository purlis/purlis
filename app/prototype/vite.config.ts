// PROTOTYPE (#10888), throwaway: never merged. The app's own Vite set-up, plus the invented core.
import { fileURLToPath } from "node:url";
import { defineConfig, type PluginOption, type UserConfig } from "vite";
import app from "../vite.config.ts";
import { handedThemes } from "../.storybook/handed.plugin.ts";
import { swaps } from "./calm/swap.plugin.ts";
import { quietAnswersPlugin } from "./answers.plugin.ts";

const root = fileURLToPath(new URL("..", import.meta.url));

export default defineConfig(async (env) => {
  // As the dev server has it, so a build draws with React's development build too.
  const made = await (app as (e: typeof env) => Promise<UserConfig>)({ ...env, command: "serve" });
  const plugins = (made.plugins ?? []).filter(
    (one) => (one as { name?: string } | null)?.name !== "purlis-third-party-notices",
  );
  // The licences of every crate are a release build's work.
  const noNotices: PluginOption = {
    name: "prototype-no-notices",
    resolveId: (id) => (id === "virtual:purlis-third-party" ? "\0no-notices" : undefined),
    load: (id) =>
      id === "\0no-notices"
        ? "export default { generated: false, packages: [], texts: [] };"
        : undefined,
  };
  // A session's quick build of A, B and C alone: `WHOLE_ONLY=1`. Today's window is then empty.
  const only: PluginOption = {
    name: "prototype-whole-only",
    enforce: "pre",
    resolveId: (id) => (process.env.WHOLE_ONLY && id === "../src/main" ? "\0nothing" : undefined),
    load: (id) => (id === "\0nothing" ? "export {};" : undefined),
  };
  // The second round's tooltips go at once (#10903). Read as each is drawn, so version D alone
  // has it, and `app/src` stays as it is.
  const tips: PluginOption = {
    name: "prototype-tips",
    enforce: "pre",
    transform(code, id) {
      if (!id.split("?")[0].endsWith("/src/ui/tooltip/Tooltip.tsx")) return undefined;
      const now = code.replaceAll("closeDelay={TOOLTIP_CLOSE_DELAY}", "closeDelay={(globalThis as { purlisTipClose?: number }).purlisTipClose ?? TOOLTIP_CLOSE_DELAY}")
        .replaceAll(" delay={TOOLTIP_DELAY}", " delay={(globalThis as { purlisTipOpen?: number }).purlisTipOpen ?? TOOLTIP_DELAY}");
      if (now === code) throw new Error("The tooltip's closing time is no longer where the prototype looks for it");
      return { code: now, map: null };
    },
  };
  return {
    ...made,
    root,
    base: "./",
    // Its own, so a linked `node_modules` is never written to.
    cacheDir: "prototype/.vite",
    plugins: [only, tips, swaps(), ...plugins, noNotices, handedThemes(), quietAnswersPlugin()],
    server: { port: 4788, strictPort: true, fs: { strict: false }, open: "/window.html?v=d" },
    preview: { port: 4788, strictPort: true, open: "/window.html?v=d" },
    build: {
      outDir: "prototype/dist",
      emptyOutDir: true,
      target: "esnext",
      minify: false,
      reportCompressedSize: false,
      chunkSizeWarningLimit: 100_000,
      rollupOptions: { input: { window: `${root}/window.html`, rows: `${root}/rows.html`, notices: `${root}/notices.html`, one: `${root}/notices-one.html` } },
    },
    test: undefined,
  };
});
