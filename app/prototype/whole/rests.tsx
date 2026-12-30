// PROTOTYPE (#10909), throwaway: never merged. A bad day, by two rules.
// A pane whose chat does not run says so on its own foot, with the one thing to do: the terminal keeps its size and
// its last screen. A view or a page that has nothing to show says so where its first row would stand, in one shape:
// a sign, a line, one button. Being read is not said before 300 ms; after 10 s the line says that it is slow.
import { useEffect, useState } from "react";
import { CircleAlert, CloudOff, Inbox, ServerOff } from "lucide-react";
import { Working } from "../calm/Working";
import { Shape } from "../calm/Shape";
import { Button } from "../../src/ui/button/Button";
import { get, say, set, toTerminal, type Bad } from "./store";
import { useAll } from "./ui";

const change = (id: string, to: object) => set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], ...to } } }));
const without = (id: string) => set((s) => { const rest = { ...s.rest }; delete rest[id]; return { rest }; });
/** Puts the chat of a pane in one of these; `back` and `offline` end by themselves. */
export function restAs(id: string, how: "back" | "ended" | "asleep" | "gone" | "offline") {
  const was = get().chats[id];
  // What was said of it before is over.
  set({ result: null });
  if (how === "ended") return change(id, { state: "ended", doing: "Done" });
  if (how === "asleep") return change(id, { state: "hibernated", doing: "Hibernated" });
  change(id, { doing: { back: "Coming back", gone: "Its machine is away", offline: "Waiting for the network" }[how], ...(how === "gone" ? { state: "cant-tell" } : {}) });
  set((s) => ({ rest: { ...s.rest, [id]: how } }));
  if (how !== "gone") setTimeout(() => { if (get().rest[id] !== how) return; without(id); change(id, { doing: was.doing, state: was.state }); }, how === "back" ? 4000 : 12_000);
}
const wake = (id: string, says: string) => { without(id); change(id, { state: "idle", doing: "Idle" }); say(says); toTerminal(); };

/** The pane's foot, while its chat does not run. */
export function Resting({ id }: { id: string }) {
  const s = useAll();
  const how = s.rest[id];
  const state = s.chats[id].state;
  if (how === "back") return <span className="w-rests" role="status"><Working alone />Coming back. Its last screen stands above.</span>;
  if (how === "offline") return <span className="w-rests" role="status"><CloudOff aria-hidden="true" />No network. It goes on by itself.</span>;
  if (how === "gone") return <span className="w-rests" role="status"><ServerOff aria-hidden="true" />runner-2 does not answer.<Button size="sm" onPress={() => wake(id, "runner-2 answers again")}>Try again</Button></span>;
  if (state === "ended") return <span className="w-rests"><Shape state="ended" alone />Ended.<Button size="sm" onPress={() => wake(id, "Resumed")}>Resume</Button></span>;
  if (state === "hibernated") return <span className="w-rests"><Shape state="hibernated" alone />Asleep, to save memory.<Button size="sm" onPress={() => wake(id, "Awake")}>Wake</Button></span>;
  return null;
}
export const rests = (id: string) => { const s = get(); return s.rest[id] !== undefined || ["ended", "hibernated"].includes(s.chats[id]?.state); };

const WORDS: Record<string, { name: string; empty: string; add: string }> = {
  memory: { name: "memory", empty: "No memory yet. What a chat learns stands here.", add: "Add a memory" },
  repos: { name: "repos", empty: "No repo yet. Chats need one to change code.", add: "Add a repo" },
  page: { name: "the page", empty: "Nothing in this file.", add: "Edit" },
};
/** In place of a view's rows, or of a page. */
export function Nothing({ of, bad }: { of: keyof typeof WORDS; bad: Bad }) {
  const [, again] = useState(0);
  const age = Date.now() - bad.at;
  useEffect(() => {
    if (bad.how !== "reading") return undefined;
    const all = [300, 10_000].filter((at) => at > age).map((at) => setTimeout(() => again((n) => n + 1), at - age + 10));
    return () => all.forEach(clearTimeout);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bad]);
  const { name, empty, add } = WORDS[of];
  const go = () => set({ bad: null });
  if (bad.how === "reading") return age < 300 ? null : (
    <div className="w-nothing" role="status" data-after={Date.now() - bad.at}><Working alone /><p>{age < 10_000 ? `Reading ${name}…` : `Still reading ${name}. It is slower than usual.`}</p>{age >= 10_000 && <Button size="sm" onPress={go}>Try again</Button>}</div>
  );
  if (bad.how === "empty") return <div className="w-nothing"><Inbox aria-hidden="true" /><p>{empty}</p><Button size="sm" onPress={go}>{add}</Button></div>;
  if (bad.how === "offline") return <div className="w-nothing" role="status"><CloudOff aria-hidden="true" /><p>No network. purlis tries again by itself.</p><Button size="sm" onPress={go}>Try now</Button></div>;
  return <div className="w-nothing" data-wrong="" role="alert"><CircleAlert aria-hidden="true" /><p>{`Could not read ${name}: a file is not valid.`}</p><Button size="sm" onPress={go}>Try again</Button></div>;
}
