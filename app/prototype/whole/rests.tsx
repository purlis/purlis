// PROTOTYPE (#10909), throwaway: never merged. A bad day, by two rules.
// Where a chat cannot take words, its prompt's place says what happened, what became of the work and the one next step.
// The terminal keeps its size; its last screen stays where one exists; the state is in the head. No band. A view or a page that has nothing to show says so where its first row would stand, in one shape:
// a sign, a line, one button. Being read is not said before 300 ms; after 10 s the line says that it is slow.
import { useEffect, useLayoutEffect, useState } from "react";
import { CircleAlert, CloudOff, Inbox, TriangleAlert } from "lucide-react";
import { Working } from "../calm/Working";
import { Button } from "../../src/ui/button/Button";
import { get, say, set, toTerminal, type Bad } from "./store";
import { put as putAsks } from "../notices/queue";
import { terms } from "../notices/Term";
import { useAll } from "./ui";

const change = (id: string, to: object) => set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], ...to } } }));
const without = (id: string) => set((s) => { const rest = { ...s.rest }; delete rest[id]; return { rest }; });
type How = "back" | "ended" | "asleep" | "gone" | "offline" | "key" | "turn";
/** Puts the chat of a pane in one of these; `back` and `offline` end by themselves. */
export function restAs(id: string, how: How) {
  const was = get().chats[id];
  // What was said of it before is over.
  set({ result: null });
  if (how === "ended") return change(id, { state: "ended", doing: "Ended at 09:12" });
  if (how === "asleep") return change(id, { state: "hibernated", doing: "Hibernated" });
  const doing = { back: "Coming back", gone: "Its runner is away", offline: "Waiting for the network", key: "Its runner's key changed", turn: "Its last turn was lost" }[how];
  change(id, { doing, ...(how === "gone" || how === "key" ? { state: "cant-tell" } : how === "turn" ? { state: "failed" } : {}) });
  set((s) => ({ rest: { ...s.rest, [id]: how } }));
  if (how === "back" || how === "offline") setTimeout(() => { if (get().rest[id] !== how) return; without(id); change(id, { doing: was.doing, state: was.state }); }, how === "back" ? 4000 : 12_000);
}
const wake = (id: string, says: string) => { without(id); change(id, { state: "idle", doing: "Idle" }); say(says); toTerminal(); };

/** What happened, what became of the work, the one next step. `screen`: its last screen exists, so it stays above.
 *  `warn`: only for a lost turn, a lost conversation or a changed key. No `step`: purlis goes on by itself. */
const SAYS: Record<How, { says: string; work: string; step?: [string, (id: string) => void]; screen?: boolean; warn?: boolean }> = {
  back: { says: "Coming back after the launch.", work: "Its conversation is kept." },
  offline: { says: "No network.", work: "It goes on by itself when there is one.", screen: true },
  ended: { says: "Its task has ended.", work: "Its files and its answer are kept.", step: ["Resume", (id) => wake(id, "Resumed")], screen: true },
  asleep: { says: "Hibernated to free memory.", work: "Its conversation is kept.", step: ["Wake", (id) => wake(id, "Awake")], screen: true },
  gone: { says: "runner-2 has not answered since 11:20.", work: "What the chat wrote is on that runner.", step: ["Try again", (id) => wake(id, "runner-2 answers again")] },
  key: { says: "The key of runner-2 is not the one it had.", work: "Nothing was sent to it.", step: ["Compare the keys", () => putAsks({ settings: "page" })], warn: true },
  turn: { says: "Its last turn was lost when purlis stopped.", work: "What it wrote to files is kept.", step: ["Go on", (id) => wake(id, "Going on")], screen: true, warn: true },
};
/** Where the prompt stood, on the terminal's own rows; at the top left where no last screen exists. The terminal keeps its size. */
export function Resting({ id }: { id: string }) {
  const s = useAll();
  const state = s.chats[id].state;
  const how: How | undefined = s.rest[id] ?? (state === "ended" ? "ended" : state === "hibernated" ? "asleep" : undefined);
  const [spot, setSpot] = useState<{ top: number; left: number } | null>(null);
  const [late, setLate] = useState(false);
  const it = how && SAYS[how];
  useLayoutEffect(() => {
    const term = terms.get(id);
    if (!term || !it) { setSpot(null); setLate(false); return undefined; }
    // It takes no words: they would go nowhere.
    term.options.disableStdin = true;
    const place = () => {
      const grid = term.element?.querySelector(".xterm-screen")?.getBoundingClientRect(), box = term.element?.closest(".n-term-box")?.getBoundingClientRect();
      if (!grid || !box) return;
      const row = it.screen ? term.buffer.active.cursorY + term.buffer.active.baseY - term.buffer.active.viewportY : 0;
      setSpot({ top: grid.top - box.top + (row * grid.height) / term.rows, left: grid.left - box.left });
    };
    place();
    const seen = [term.onResize(place), term.onScroll(place), term.onRender(place)];
    const at = setTimeout(() => setLate(true), 300);
    return () => { seen.forEach((one) => one.dispose()); clearTimeout(at); term.options.disableStdin = false; };
  }, [id, it]);
  if (!it || !spot || (!it.step && !late)) return null;
  const { step } = it;
  return (
    <div className="w-rests" data-screen={it.screen || undefined} data-box={step ? "" : undefined} style={{ insetBlockStart: spot.top, insetInlineStart: spot.left }} role="status">
      {it.warn && <TriangleAlert aria-hidden="true" />}
      <p><b>{it.says}</b> {it.work}</p>
      {step && <Button size="sm" onPress={() => step[1](id)}>{step[0]}</Button>}
    </div>
  );
}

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
