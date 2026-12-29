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
  return {
    ...made,
    root,
    base: "./",
    // Its own, so a linked `node_modules` is never written to.
    cacheDir: "prototype/.vite",
    plugins: [only, swaps(), ...plugins, noNotices, handedThemes(), quietAnswersPlugin()],
    server: { port: 4788, strictPort: true, fs: { strict: false }, open: "/window.html?v=a" },
    build: {
      outDir: "prototype/dist",
      emptyOutDir: true,
      target: "esnext",
      minify: false,
      reportCompressedSize: false,
      chunkSizeWarningLimit: 100_000,
      rollupOptions: { input: { window: `${root}/window.html`, rows: `${root}/rows.html` } },
    },
    test: undefined,
  };
});
