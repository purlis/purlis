// PROTOTYPE (#10913), throwaway: never merged. Puts a prototype's part in the place of one of the
// app's, in the prototype's build only, so nothing under `app/src` changes.
import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";

/** The app's module, by the end of its path, and what stands in for it. Add yours here. */
const SWAPS: Record<string, string> = {
  "/src/ui/chat-mark/ChatMark.tsx": "./ChatMark.tsx",
};

export function swaps(): Plugin {
  const names = Object.keys(SWAPS).map((end) => end.split("/").pop()!.replace(/\.tsx?$/, ""));
  return {
    name: "prototype-swaps",
    enforce: "pre",
    async resolveId(asked, importer) {
      if (importer === undefined || importer.includes("/prototype/") || !asked.startsWith(".")) return undefined;
      if (!names.includes(asked.split("/").pop()!.replace(/\.tsx?$/, ""))) return undefined;
      const found = await this.resolve(asked, importer, { skipSelf: true });
      const swap = Object.entries(SWAPS).find(([end]) => found?.id.split("?")[0].endsWith(end));
      return swap === undefined ? undefined : fileURLToPath(new URL(swap[1], import.meta.url));
    },
  };
}
