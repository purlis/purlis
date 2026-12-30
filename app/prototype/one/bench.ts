// PROTOTYPE (#10909), throwaway: never merged. The states the press scripts of the three prototypes begin
// from, asked for by the address: `one.html?stop=line&program=diff`, `?stop=hand&waiting=30`,
// `?page=project.sandbox&speed=slow`. A person never needs it; the page's own "Try" is for them.
import { add, clear, fill, make, put } from "../notices/queue";
import type { Program } from "../notices/Term";
import { put as putSettings, type Speed } from "../settings/state";
import { frontOf, get, set, wsOf, type Pane as Tree } from "../whole/store";
import { openSettings } from "./joint";

const asked = new URLSearchParams(location.search);
export const program = asked.has("stop") ? (asked.get("program") as Program | null) ?? undefined : undefined;

/** Three panes for the line, one chat out of sight, and the pane in front: what the scripts ask for. */
export function bench() {
  const chats = Object.values(get().chats).filter((one) => one.project === 0);
  const LINED = chats.filter((one) => one.ws === wsOf(get()) && one.state !== "needs").slice(0, 3).map((one) => one.id);
  const HIDDEN = chats.find((one) => one.ws !== wsOf(get()))?.id;
  if (asked.has("page")) {
    const page = asked.get("page")!;
    openSettings(page);
    putSettings({
      page, speed: (asked.get("speed") ?? "now") as Speed, words: asked.get("words") ?? "", setHere: asked.has("set"),
      pool: asked.get("pool") ?? "build-box", tab: asked.get("tab") ?? "overview", inPool: asked.has("pool"),
    });
  }
  const stop = asked.get("stop");
  if (stop) {
    // The project's own two warnings are answered, so the count is the one asked for.
    putSettings({ expects: "not-now", devops: "allowed" });
    clear();
    if (stop === "line") {
      const [a, b, c] = LINED;
      const now = { ...get().chats };
      for (const id of LINED) now[id] = { ...now[id], state: "working", doing: "Thinking", open: id !== b, held: [] };
      const tree: Tree = { kind: "split", dir: "row", share: 0.62, a: { kind: "chat", id: a }, b: { kind: "split", dir: "column", share: 0.7, a: { kind: "chat", id: b }, b: { kind: "chat", id: c } } };
      set((s) => ({ chats: now, tabs: [{ id: "lined", project: 0, ws: wsOf(s), tree, focus: a }, ...s.tabs], front: { ...s.front, [`0/${wsOf(s)}`]: "lined" }, left: { top: "chats", low: null }, right: { top: "updates", low: null } }));
    } else {
      set({ left: { top: "chats", low: null }, right: { top: "asks", low: null } });
      if (asked.has("card")) add(make(asked.get("card")!, HIDDEN!)); else fill(Number(asked.get("waiting") ?? 5));
    }
    put({ ended: [] });
  }
  return { LINED, HIDDEN, frontOf };
}
