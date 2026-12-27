// PROTOTYPE for #10723. The hiding test in jsdom: `npx vitest run -c prototype-recording/vitest.config.ts`
// from `app/`, after `npx vite build -c vite.config.ts` in this folder (it reads `dist/vocab.json`).
import { fileURLToPath } from "node:url";
import app from "../vite.config.ts";
import { fixedLabels } from "./labels.plugin.ts";

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));

export default async () => {
  const base: any = await (app as any)({ command: "serve", mode: "test" });
  return {
    root: here(".."),
    plugins: [fixedLabels(), ...base.plugins],
    resolve: base.resolve,
    css: base.css,
    server: { fs: { strict: false } },
    test: {
      environment: "jsdom",
      setupFiles: [here("../src/test-setup.ts")],
      include: ["prototype-recording/test/**/*.proto.tsx"],
      testTimeout: 60_000,
      fileParallelism: false,
      env: { ARM: process.env.ARM ?? "", MODE_WORDS: process.env.MODE_WORDS ?? "" },
    },
  };
};
