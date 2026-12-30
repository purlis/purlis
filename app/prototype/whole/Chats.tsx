// PROTOTYPE (#10905), throwaway: never merged. Chats: its head in three versions, and the tree.
import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, ListFilter, Plus, Search, X } from "lucide-react";
import { finishedOf } from "../world";
import { CalmTree, type Node } from "../calm/parts";
import { Shape } from "../calm/Shape";
import { TextField } from "../../src/ui/field/Field";
import { askFor, endAsks } from "./dialogs";
import { clearFinished, closePane, frontOf, get, handled, hibernate, openChat, panesOf, say, set, split, startChat, stopChat, stopTree, tabOf, toTerminal, wsOf, workspacesOf } from "./store";
import type { Chat } from "./data";
import { besideIn } from "./pick";
import { openAsks } from "../notices/Hand";
import { q, waited } from "../notices/queue";
import { detailsOfRow } from "./quiet";
import { Icon, More, Pick, useAll, useLook, type Group } from "./ui";

type Only = "needs" | "working" | "news" | "wrong" | null;
const ONLY = { needs: "Needs you", working: "Working", news: "To read", wrong: "Went wrong" } as const;

export function Chats({ groups }: { groups: Group[] }) {
  const s = useAll();
  const { theme, choices, two } = useLook();
  const ws = wsOf(s);
  const [asked, setAsked] = useState("");
  const [only, setOnly] = useState<Only>(null);
  const [all, setAll] = useState(false);
  const [finding, setFinding] = useState(false);
  const front = frontOf(s);
  const { chats, order, project, size } = s;

  const tab = tabOf(s);
  const asking = two && choices.card === "ask";
  const beside = useMemo(() => (choices.pick === "was" || !tab ? {} : besideIn(tab)), [choices.pick, tab]);
  const nodes = useMemo(() => {
    const mine = order.map((id) => chats[id]).filter((one) => one !== undefined && one.project === project && (all || one.ws === ws));
    const words = asked.trim().toLowerCase();
    if (words !== "" || only !== null) {
      // Found rows stand flat, in the tree's order.
      return mine
        .filter((one) => (words === "" || `${one.name} ${one.who}`.toLowerCase().includes(words)) && (only === null || (only === "news" ? one.news : only === "wrong" ? one.state === "failed" || one.state === "stuck" : one.state === only)))
        .map((one): Node => ({ id: one.id, name: one.name, who: one.who, state: one.state, news: one.news, beside: beside[one.id], full: asking && one.context >= 75 }));
    }
    const here = new Set(mine.map((one) => one.id));
    const under = new Map<string | undefined, Chat[]>();
    for (const one of mine) {
      const at = one.from !== undefined && here.has(one.from) ? one.from : undefined;
      under.set(at, [...(under.get(at) ?? []), one]);
    }
    // A task's result is its parent's: what ended well folds into one row under it. One that failed stays out
    // until it was looked at, and what stands in a tab stays out too.
    const out = new Set(s.tabs.flatMap((one) => panesOf(one.tree)));
    const over = (one: Chat): boolean => one.from !== undefined && !out.has(one.id) && (one.state === "ended" || (one.state === "failed" && s.looked.includes(one.id))) && (under.get(one.id) ?? []).every(over);
    const below = (one: Chat): Node[] => {
      const all = under.get(one.id) ?? [];
      const done = all.filter(over);
      if (!two || done.length < 2) return all.map(made);
      return [...all.filter((two) => !done.includes(two)).map(made), { id: `finished:${one.id}`, name: "Finished", over: true, under: done.map(made) }];
    };
    const made = (one: Chat): Node => ({
      id: one.id, name: one.name, who: one.who, state: one.state, news: one.news, beside: beside[one.id], full: asking && one.context >= 75,
      fact: one.open ? "No sandbox" : undefined, under: below(one),
      second: s.second[one.id] && { ...s.second[one.id], go: () => say("Settings, Project, Dispatch opens there") },
    });
    const roots = under.get(undefined) ?? [];
    const finished = (two && s.cleared ? [] : finishedOf(project, size)).filter((one) => one.place === ws);
    if (all) return workspacesOf(get()).map((name): Node => ({ id: `ws/${name}`, name, under: roots.filter((one) => one.ws === name).map(made) }));
    if (finished.length === 0) return roots.map(made);
    return [...roots.map(made), {
      id: "finished", name: "Finished", over: true,
      under: finished.map((one): Node => ({ id: `finished/${one.id}`, name: one.name, who: one.persona ?? "steward", state: one.how === "failed" ? "failed" : "ended" })),
    }];
  }, [chats, order, project, size, ws, asked, only, all, two, s.cleared, s.tabs, s.looked, s.second, beside, asking]);

  const parents = useMemo(() => new Set(Object.values(chats).map((one) => one.from)), [chats]);

  // Open at first: the family of the chat in front. The rest say "3 ›".
  const family = useMemo(() => {
    const now = get().chats;
    const top = (one: Chat): Chat => (one.from !== undefined && now[one.from] ? top(now[one.from]) : one);
    const mine = front === undefined ? undefined : now[front];
    if (mine === undefined) return [];
    const root = top(mine).id;
    return Object.values(now).filter((one) => top(one).id === root).map((one) => one.id);
    // Only another place opens another family: a press in the tree never folds anything.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [project, ws]);
  const [folds, setFolds] = useState<Set<string> | null>(null);
  useEffect(() => setFolds(null), [project, ws, all]);
  const open = useMemo(() => folds ?? new Set([...family, `ws/${ws}`]), [folds, family, ws]);
  const turn = (id: string) => setFolds(new Set(open.has(id) ? [...open].filter((one) => one !== id) : [...open, id]));

  const act = (what: string, id: string) => {
    if (id.startsWith("finished:")) return turn(id);
    if (two && id === "finished") return clearFinished();
    if (two && id.startsWith("finished/")) return say("A finished chat would open again");
    if (id === "finished") return say("Finished chats cleared from the list");
    if (chats[id] === undefined) return undefined;
    if (what === "Done") return handled(id);
    if (what === "Details") return detailsOfRow(id);
    if (what === "Open beside") return front !== undefined && split(front, "row", id);
    if (what === "Stop") return stopChat(id);
    if (what === "Stop with everything under it") return stopTree(id);
    if (what === "Hibernate") return hibernate(id);
    if (endAsks(id)) return askFor({ is: "end", id });
    const before = { order: s.order, tabs: s.tabs };
    if (front === id) closePane(id);
    set((now) => ({ order: now.order.filter((one) => one !== id) }));
    say(`Closed: ${chats[id].name}`, before);
    return two ? toTerminal() : undefined;
  };

  // What waits out of sight, as one line at the list's edge.
  const scroller = useRef<HTMLDivElement>(null);
  const [below, setBelow] = useState(0);
  const look = () => setBelow(scroller.current === null ? 0 : waitingBelow(scroller.current).reduce((sum, row) => sum + Number(two ? row.dataset.waits : 1), 0));
  useEffect(() => {
    const at = requestAnimationFrame(look);
    const seen = new ResizeObserver(look);
    if (scroller.current) seen.observe(scroller.current);
    return () => {
      cancelAnimationFrame(at);
      seen.disconnect();
    };
  }, [nodes, open]);

  // Asked for from elsewhere: a line of "While you were away".
  useEffect(() => {
    if (s.find === null) return;
    setAsked("");
    setOnly(s.find.only);
    setAll(true);
    set({ find: null });
  }, [s.find]);
  const clear = () => {
    setAsked("");
    setOnly(null);
    setAll(false);
  };
  const chosen = [all && "every workspace", only && ONLY[only].toLowerCase()].filter(Boolean).join(", ");
  const [near, setNear] = useState(false);
  // While a press is under way nothing under the pointer moves: what it stands on is what it does.
  const pressing = useRef(false);
  useEffect(() => {
    const down = () => { pressing.current = true; };
    const up = () => { pressing.current = false; };
    addEventListener("pointerdown", down, true);
    addEventListener("pointerup", up, true);
    addEventListener("pointercancel", up, true);
    return () => { removeEventListener("pointerdown", down, true); removeEventListener("pointerup", up, true); removeEventListener("pointercancel", up, true); };
  }, []);
  // In the second round the choices are a line of their own, which pushes the list down: the field
  // and they are left together.
  const left = (event: React.FocusEvent<HTMLElement>) => {
    const to = event.relatedTarget;
    if (event.currentTarget.contains(to) || (two && to instanceof Element && to.closest(".w-find, .w-narrowed"))) return;
    const leave = () => {
      setNear(false);
      if (asked === "" && chosen === "") setFinding(false);
    };
    if (two && pressing.current) addEventListener("pointerup", () => setTimeout(leave, 60), { once: true });
    else leave();
  };
  const escape = (event: React.KeyboardEvent) => {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    clear();
    setNear(false);
    setFinding(false);
    if (two) toTerminal();
  };
  const picks = (
    <div className={two ? "w-line w-narrowed" : "w-choices"} role="group" aria-label="Show" onBlur={two ? left : undefined} onKeyDown={two ? escape : undefined}>
      <Pick on={!all} says="This workspace" act={() => setAll(false)} />
      <Pick on={all} says="All" act={() => setAll(true)} />
      <Pick on={only === "needs"} says={ONLY.needs} act={() => setOnly(only === "needs" ? null : "needs")} />
      <Pick on={only === "working"} says={ONLY.working} act={() => setOnly(only === "working" ? null : "working")} />
      {two && <Pick on={only === "news"} says={ONLY.news} act={() => setOnly(only === "news" ? null : "news")} />}
      {two && <Pick on={only === "wrong"} says={ONLY.wrong} act={() => setOnly(only === "wrong" ? null : "wrong")} />}
    </div>
  );
  const field = (
    <div
      className="w-find"
      onFocus={() => setNear(true)}
      onBlur={left}
      onKeyDown={escape}
    >
      <TextField
        aria-label="Find a chat" value={asked} onChange={setAsked} autoFocus={choices.head === "line"}
        placeholder={chosen !== "" ? `Showing ${chosen}` : choices.head === "field" ? "Chats" : "Find a chat"}
        icon={chosen !== "" ? <ListFilter aria-hidden="true" /> : <Search aria-hidden="true" />}
      />
      {near && !two && picks}
    </div>
  );
  const more = (
    <More
      label="More for Chats"
      groups={[
        { rows: [
          { id: "all", says: all ? "Show this workspace only" : "Show every workspace", act: () => setAll(!all) },
          { id: "unfold", says: "Unfold everything", act: () => setFolds(new Set([...Object.keys(chats), ...Object.keys(chats).map((id) => `finished:${id}`), "finished", ...workspacesOf(s).map((one) => `ws/${one}`)])) },
          { id: "fold", says: "Fold everything", act: () => setFolds(new Set()) },
        ] },
        ...groups,
      ]}
    />
  );
  const plus = <Icon aria-label="New chat" icon={<Plus aria-hidden="true" />} onPress={startChat} />;
  const showField = finding || asked !== "" || chosen !== "";

  return (
    <>
      <header className="w-head" data-kind={choices.head}>
        {choices.head === "title" && <><h2>Chats</h2>{plus}{more}</>}
        {choices.head === "field" && <>{field}{plus}{more}</>}
        {choices.head === "line" && (showField
          ? <>{field}<Icon aria-label="Close the search" icon={<X aria-hidden="true" />} onPress={() => { clear(); setFinding(false); }} /></>
          : <><h2>Chats</h2><span className="w-on-hover">{more}</span><Icon aria-label="Find a chat" icon={<Search aria-hidden="true" />} onPress={() => setFinding(true)} />{plus}</>)}
      </header>
      {choices.head === "title" && <div className="w-line">{field}</div>}
      {two && (near || chosen !== "") && picks}
      <div className="w-scroll" ref={scroller} onScroll={look}>
        {nodes.length === 0 ? (
          <div className="w-empty">
            <p>{asked || only ? "No chat matches." : "No chats here yet."}</p>
          </div>
        ) : (
          <CalmTree
            label="Chats" nodes={nodes} theme={theme} open={open} onFold={setFolds} chosen={front}
            onOpen={(id) => {
              if (chats[id] !== undefined) return openChat(id);
              return id.startsWith("finished/") ? say("A finished chat would open again") : turn(id);
            }}
            hand={two}
            waitsFor={(ids) => {
              const first = q().asks.filter((one) => one.chat !== null && ids.includes(one.chat)).sort((a, b) => a.since - b.since)[0];
              return first && { says: waited(first.since).replace(" min", "m").replace(" h", "h"), go: () => openAsks("project", first.chat!) };
            }}
            acts={[...(asking ? ["Details"] : []), "Open beside", "Stop", "Hibernate", "Close"]} onAct={act}
            actsFor={two ? (id) => id === "finished" ? ["Clear finished"] : id.startsWith("finished:") ? [open.has(id) ? "Fold" : "Unfold"] : id.startsWith("finished/") ? ["Open again"] : parents.has(id) || chats[id]?.news ? [...(chats[id]?.news ? ["Done"] : []), ...(asking ? ["Details"] : []), "Open beside", "Stop", ...(parents.has(id) ? ["Stop with everything under it"] : []), "Hibernate", "Close"] : undefined : undefined}
          />
        )}
      </div>
      {/* Under the list, never over a row; there only while one that waits is out of sight. */}
      {below > 0 && (
        <div className="n-below" data-from="chats"><button type="button" onClick={() => waitingBelow(scroller.current!)[0]?.scrollIntoView({ block: "center" })}>
          <Shape state="needs" alone /><span>{below === 1 ? "1 more waits below" : `${below} more wait below`}</span><ChevronDown aria-hidden="true" />
        </button></div>
      )}
    </>
  );
}

/** The rows that wait for you and stand under the list's lower edge. */
function waitingBelow(box: HTMLElement): HTMLElement[] {
  // Measured to where the list ends without the slot, so that the slot never brings itself about.
  const slot = box.parentElement?.querySelector<HTMLElement>(':scope > .n-below');
  const edge = box.getBoundingClientRect().bottom + (slot?.offsetHeight ?? 0) - 20;
  return [...box.querySelectorAll<HTMLElement>('[role="row"]')].filter(
    (row) => row.getBoundingClientRect().top > edge && row.dataset.row?.startsWith("finished") !== true && row.dataset.waits !== undefined && row.dataset.waits !== "0",
  );
}
