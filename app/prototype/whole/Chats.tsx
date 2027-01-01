// PROTOTYPE (#10905), throwaway: never merged. Chats: its head in three versions, and the tree.
import { sized } from "../one/still";
import { useWaits } from "../one/waits";
import { hasBoth, isFive, markOf, openFinished, readHere, rowSays } from "./finished";
import { doneByKey } from "./Brought";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Archive, ChevronDown, ListFilter, Plus, Search, X } from "lucide-react";
import { finishedOf } from "../world";
import { CalmTree, type Node } from "../calm/parts";
import { Shape } from "../calm/Shape";
import { Button } from "../../src/ui/button/Button";
import { TextField } from "../../src/ui/field/Field";
import { askFor, closeNow, endAsks, leaves, stopAsks } from "./dialogs";
import { colourOfWs } from "./place";
import { back, clearFinished, frontOf, get, handled, hibernate, openChat, pickChat, panesOf, say, set, split, stopChat, listedIn, openIn, takeHome, tabOf, toTerminal, wsOf, workspacesOf } from "./store";
import { called, type Chat } from "./data";
import { besideIn } from "./pick";
import { openAsks } from "../notices/Hand";
import { q, waited } from "../notices/queue";
import { detailsOfRow } from "./quiet";
import { openPage } from "./pages";
import { way } from "../one/ways";
import { turnOf, turnSays } from "./moves";
import { Icon, More, Pick, useAll, useLook, type Group } from "./ui";

type Only = "needs" | "working" | "news" | "wrong" | null;
const ONLY = { needs: "Needs you", working: "Working", news: "To read", wrong: "Went wrong" } as const;

/** What was unfolded in each workspace, and how far it was scrolled: another one and back is where it was. */
const places = new Map<string, { folds: Set<string> | null; top: number; /** How tall it was: it can stand at its place before its rows are measured. */ tall?: number; /** The chat that was in front when the list stood here last: the same one is not brought into sight again. */ chief?: string }>();
/** The bar at the foot, as in one.css. */
const BAR = 36;
/** The list fades over this much at its foot while more stands below: the row in front stands whole above it. */
const FADE = 36;
/** From here on only the rows in sight are drawn. */
const MANY = 100;

export function Chats({ groups }: { groups: Group[] }) {
  const s = useAll();
  const { theme, choices, two } = useLook();
  const ws = wsOf(s);
  const [asked, setAsked] = useState("");
  const [only, setOnly] = useState<Only>(null);
  const [all, setAll] = useState(false);
  // Longest first, by choice: the order is taken once, so no row jumps while they work.
  const [longest, setLongest] = useState<string[] | null>(null);
  const [finding, setFinding] = useState(false);
  // A line of "While you were away": just these, until "Show all chats".
  const [these, setThese] = useState<{ ids: string[]; says: string } | null>(null);
  const front = frontOf(s);
  const { chats, order, project, size } = s;

  const tab = tabOf(s);
  const asking = two && choices.card === "ask";
  const beside = useMemo(() => (choices.pick === "was" || !tab ? {} : besideIn(tab)), [choices.pick, tab]);
  const every = useMemo(() => {
    const mine = order.map((id) => chats[id]).filter((one) => one !== undefined && one.project === project && (all || listedIn(s, ws, one.id)));
    // Another workspace's chat says which, at the row's end; one on screen in another workspace says that, for a press goes there.
    const placed = (one: Chat, home = ws): Node["place"] => {
      const shown = openIn(s, one.id), away = one.ws !== home;
      if (shown !== undefined && shown !== ws && !all) return { says: away && shown === one.ws ? `in ${one.ws}, open there` : `open in ${shown}`, aloud: `${away ? `in ${one.ws}, ` : ""}open in ${shown}`, colour: colourOfWs(shown) };
      return away ? { says: `in ${one.ws}`, aloud: `in ${one.ws}`, colour: colourOfWs(one.ws) } : undefined;
    };
    const words = asked.trim().toLowerCase();
    if (these && words === "" && only === null) return these.ids.map((id) => chats[id]).filter((one) => one !== undefined)
      .map((one): Node => ({ id: one.id, name: called(one, s.wrote), who: one.who, state: markOf(s, one), news: one.news, beside: beside[one.id], place: placed(one), second: rowSays(s, one) }));
    if (words !== "" || only !== null) {
      // Found rows stand flat, in the tree's order.
      return mine
        .filter((one) => (words === "" || `${one.name} ${one.who}`.toLowerCase().includes(words)) && (only === null || (only === "news" ? one.news : only === "wrong" ? one.state === "failed" || one.state === "stuck" : one.state === only)))
        .sort((a, b) => (only === "working" && longest ? longest.indexOf(a.id) - longest.indexOf(b.id) : 0))
        .map((one): Node => ({
          id: one.id, name: called(one, s.wrote), who: one.who, state: markOf(s, one), news: one.news, beside: beside[one.id], place: only === "working" ? undefined : placed(one),
          second: only !== "working" ? undefined : one.again ? { says: one.doing, again: true } : { says: turnSays(one) ?? one.doing },
        }));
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
      return [...all.filter((two) => !done.includes(two)).map(made), { id: `finished:${one.id}`, name: "Finished", icon: <Archive aria-hidden="true" />, over: true, under: done.map(made) }];
    };
    const home = (one: Chat): string => (one.from !== undefined && here.has(one.from) ? home(chats[one.from]) : one.ws);
    const made = (one: Chat): Node => ({
      id: one.id, name: called(one, s.wrote), who: one.who, state: markOf(s, one), news: one.news, beside: beside[one.id],
      fact: one.open ? "No sandbox" : undefined, under: below(one),
      place: placed(one, all ? home(one) : ws),
      second: one.again && one.state === "working" ? { says: one.doing, again: true } : rowSays(s, one) ?? (s.second[one.id] && { ...s.second[one.id], go: () => say("Settings, Project, Dispatch opens there") }),
    });
    const loose = under.get(undefined) ?? [];
    // What was asked for from outside stands below the list's own, under one heading for each chat that asked.
    const askers = [...new Set(loose.map((one) => one.from).filter((id): id is string => id !== undefined && chats[id] !== undefined))];
    const roots = loose.filter((one) => one.from === undefined || !askers.includes(one.from));
    const headed = askers.map((id): Node => {
      const by = chats[id], closed = !order.includes(id);
      return { id: `for:${id}`, head: true, name: closed ? `asked by ${called(by, s.wrote)} (closed)` : `for ${called(by, s.wrote)}`, place: closed || by.ws === ws ? undefined : { says: `in ${by.ws}`, aloud: `in ${by.ws}`, colour: colourOfWs(by.ws) }, under: loose.filter((one) => one.from === id).map(made) };
    });
    const finished = (two && s.cleared ? [] : finishedOf(project, size)).filter((one) => one.place === ws);
    if (all) return workspacesOf(get()).map((name): Node => ({ id: `ws/${name}`, name, under: roots.filter((one) => one.ws === name).map(made) }));
    if (finished.length === 0) return [...roots.map(made), ...headed];
    return [...roots.map(made), ...headed, {
      id: "finished", name: "Finished", icon: <Archive aria-hidden="true" />, over: true,
      under: finished.map((one): Node => ({ id: `finished/${one.id}`, name: one.name, who: one.persona ?? "steward", state: one.how === "failed" ? "failed" : "ended" })),
    } as Node];
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chats, order, project, size, ws, asked, only, these, all, longest, two, s.cleared, s.tabs, s.looked, s.second, s.wrote, s.fin, beside]);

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
  const place = `${project}/${all ? "" : ws}/${size.workspaces}`;
  const [kept, setKept] = useState<Record<string, Set<string> | null>>(() => ({ [place]: places.get(place)?.folds ?? null }));
  const folds = place in kept ? kept[place] : places.get(place)?.folds ?? null;
  // A heading over more than three is folded at first; what was turned by hand stays so.
  const heads = every.filter((one) => one.head);
  const [turned, setTurned] = useState<Record<string, boolean>>({});
  const headOpen = (one: Node) => turned[`${ws}/${one.id}`] ?? (one.under?.length ?? 0) <= 3;
  const setFolds = (to: Set<string>) => {
    const other = heads.filter((one) => to.has(one.id) !== headOpen(one));
    if (other.length) setTurned((was) => ({ ...was, ...Object.fromEntries(other.map((one) => [`${ws}/${one.id}`, to.has(one.id)])) }));
    places.set(place, { ...places.get(place), folds: to, top: places.get(place)?.top ?? 0 }); setKept((was) => ({ ...was, [place]: to }));
  };
  const headsOpen = heads.filter(headOpen).map((one) => one.id).join();
  const open = useMemo(() => new Set([...(folds ? [...folds].filter((id) => !id.startsWith("for:")) : [...family, `ws/${ws}`]), ...headsOpen.split(",").filter(Boolean)]), [folds, family, ws, headsOpen]);
  useEffect(() => { if (s.unfold) { setFolds(new Set([...open, ...s.unfold])); set({ unfold: null }); } });
  const turn = (id: string) => setFolds(new Set(open.has(id) ? [...open].filter((one) => one !== id) : [...open, id]));

  const act = (what: string, id: string) => {
    if (id.startsWith("finished:")) return turn(id);
    if (id.startsWith("for:")) return what.startsWith("Go to") ? openChat(id.slice(4)) : turn(id);
    if (what === "Open in a new tab") return openChat(id);
    if (what.startsWith("Open in ")) return takeHome(id);
    if (two && id === "finished") return clearFinished();
    if (two && id.startsWith("finished/")) return openPage("note", id.split("/").at(-1)!, "Finished chat, its session record");
    if (id === "finished") return say("Finished chats cleared from the list");
    if (chats[id] === undefined) return undefined;
    if (what === "Done") return hasBoth(s, id) && front === id ? doneByKey(id) : isFive(id) ? readHere(id) : handled(id);
    if (what === "Details") return detailsOfRow(id);
    if (what === "Rename") return way.go(28, { chat: id });
    if (what === "Ask a persona…") return way.go(25, { chat: id });
    if (what === "Hand to…") return askFor({ is: "hand", id });
    if (what === "Open beside") return front !== undefined && split(front, "row", id);
    if (what === "Stop") return stopChat(id);
    if (what === "Stop with everything under it") return stopAsks(id);
    if (what === "Hibernate") return hibernate(id);
    if (endAsks(id)) return askFor({ is: "end", id });
    if (leaves(id)) return askFor({ is: "leave", id });
    closeNow(id);
    return back();
  };

  const withPlace = (id: string, list: string[] | undefined) => id.startsWith("for:") ? [...(order.includes(id.slice(4)) ? ["Go to the chat that asked"] : []), open.has(id) ? "Fold" : "Unfold"]
    : chats[id] !== undefined && chats[id].ws !== ws ? [`Open in ${chats[id].ws}`, ...(list ?? [...(asking ? ["Details"] : []), "Open in a new tab", "Open beside", "Stop", "Hibernate", "Close"])] : list;
  // While the hand is here, a chat that comes in waits outside (attack 45). Only what would be a row: under a fold nothing moves.
  const rows = useMemo(() => { const out: string[] = [], walk = (list: readonly Node[]) => { for (const one of list) { out.push(one.id); if (open.has(one.id) && one.under) walk(one.under); } }; walk(every); return out; }, [every, open]);
  const waits = useWaits(`${place} ${asked} ${only} ${these === null}`, rows), { away } = waits;
  const nodes = useMemo(() => { const keep = (list: readonly Node[]): Node[] => list.filter((one) => !away.has(one.id)).map((one) => (one.under ? { ...one, under: keep(one.under) } : one)); return away.size ? keep(every) : every; }, [every, away]);
  // Every row that is unfolded, drawn or not, and how many wait at it.
  const flat = useMemo(() => {
    const out: { id: string; waits: number }[] = [];
    const count = (list: readonly Node[] = []): number => list.reduce((sum, one) => sum + (one.over ? 0 : Number(one.state === "needs") + count(one.under)), 0);
    const walk = (list: readonly Node[]) => { for (const one of list) { const is = open.has(one.id); out.push({ id: one.id, waits: one.over ? 0 : Number(one.state === "needs") + (is ? 0 : count(one.under)) }); if (is && one.under) walk(one.under); } };
    walk(nodes);
    return out;
  }, [nodes, open]);
  const inPart = flat.length > MANY;
  // What waits out of sight, as one line under the list.
  const scroller = useRef<HTMLDivElement>(null), { box: waitBox } = waits;
  const both = useCallback((el: HTMLDivElement | null) => { scroller.current = el; waitBox(el); }, [waitBox]);
  const scrolls = () => scroller.current && (scroller.current.querySelector<HTMLElement>('[data-in-part] [data-scope="tree"][data-part="body"]') ?? scroller.current);
  const [below, setBelow] = useState(0);
  const lastSeen = () => {
    const box = scroller.current;
    if (!box) return flat.length;
    // Judged against one fixed line, whether the bar shows or not: what depends on a size must not change that size (187).
    const edge = box.getBoundingClientRect().bottom - BAR - 20;
    const seen = new Set([...box.querySelectorAll<HTMLElement>("[data-row]")].filter((row) => row.getBoundingClientRect().top <= edge).map((row) => row.dataset.row));
    let last = flat.length - 1;
    while (last >= 0 && !seen.has(flat[last].id)) last -= 1;
    return last;
  };
  const look = () => { const last = lastSeen(); setBelow(flat.slice(last + 1).reduce((sum, one) => sum + one.waits, 0)); };
  const toBelow = () => {
    const at = flat.findIndex((one, n) => n > lastSeen() && one.waits > 0);
    if (at < 0) return;
    const find = () => scroller.current?.querySelector<HTMLElement>(`[data-row="${CSS.escape(flat[at].id)}"]`);
    const go = () => { const to = find(); to?.scrollIntoView({ block: "center" }); to?.focus({ preventScroll: true }); };
    if (find()) return go();
    const box = scrolls()!;
    box.scrollTop = (at / flat.length) * box.scrollHeight - box.clientHeight / 2;
    setTimeout(go, 60);
  };
  const standing = useRef(false);
  const newest = useRef(look);
  newest.current = look;
  useEffect(() => {
    const at = requestAnimationFrame(() => newest.current());
    return () => cancelAnimationFrame(at);
  }, [flat]);
  useEffect(() => {
    const box = scroller.current;
    if (!box) return undefined;
    const go = () => { const to = scrolls(); if (to && !standing.current) places.set(place, { ...places.get(place), folds: places.get(place)?.folds ?? null, top: to.scrollTop, tall: to.scrollHeight }); newest.current(); };
    const seen = new ResizeObserver(() => newest.current());
    seen.observe(box);
    // Scrolling does not bubble, and with many rows it is the tree that scrolls.
    box.addEventListener("scroll", go, true);
    return () => { seen.disconnect(); box.removeEventListener("scroll", go, true); };
  }, [place]);
  // Asked for from elsewhere: a line of "While you were away".
  useEffect(() => {
    if (s.find === null) return;
    setAsked("");
    setOnly(null);
    setThese(s.find);
    set({ find: null });
  }, [s.find]);
  const clear = () => {
    setThese(null);
    setAsked("");
    setOnly(null);
    setAll(false);
  };
  const chief = frontOf(s);
  // One owner of where the list stands, before the first picture: the kept place, or the chat in front where that is out of sight
  // (attack 39). The tree knows its height only as it is measured, so it is set again in that same frame, never in a later one.
  const stoodIn = useRef<string | null>(null);
  useLayoutEffect(() => {
    const box = scroller.current;
    if (!box) return undefined;
    const kept = stoodIn.current === place ? null : places.get(place)?.top ?? 0, same = kept !== null && chief !== undefined && places.get(place)?.chief === chief;
    stoodIn.current = place;
    standing.current = true;
    // The height it had comes first, held by an element of its own: the tree draws its rows a moment after this, and till then the place was
    // cut to 0. It came right only where the rows were measured before the first picture (252.2).
    const tall = places.get(place)?.tall, on = scrolls(), held = kept && tall && on ? on.appendChild(document.createElement("i")) : null;
    if (held) { held.className = "w-held"; held.style.blockSize = `${tall}px`; }
    const free = () => held?.remove();
    const stand = () => {
      const to = scrolls(); if (!to) return;
      if (kept !== null && Math.abs(to.scrollTop - kept) > 1) to.scrollTop = kept;
      if (same) return;
      const row = chief && box.querySelector<HTMLElement>(`[data-row="${CSS.escape(chief)}"]`), at = chief ? flat.findIndex((one) => one.id === chief) : -1;
      if (!row) { if (at >= 0 && inPart) to.scrollTop = (at / flat.length) * to.scrollHeight - to.clientHeight / 2; return; }
      const own = row.getBoundingClientRect(), its = box.getBoundingClientRect();
      if (own.bottom > its.bottom - BAR - FADE) to.scrollTop += own.bottom - its.bottom + BAR + FADE; else if (own.top < its.top) to.scrollTop -= its.top - own.top;
    };
    stand();
    // Rows that are drawn are told in the same turn, before the picture. An observer of sizes never told: the list's own element has no box.
    const seen = sized(stand), drawn = new MutationObserver(stand), to = scrolls();
    for (const one of [box, to]) if (one) seen.observe(one);
    drawn.observe(box, { childList: true, subtree: true });
    const done = () => { seen.disconnect(); drawn.disconnect(); free(); standing.current = false; const on = scrolls(); if (on) places.set(place, { folds: places.get(place)?.folds ?? null, top: on.scrollTop, tall: on.scrollHeight, chief }); };
    const timer = setTimeout(done, 200);
    return () => { clearTimeout(timer); seen.disconnect(); drawn.disconnect(); free(); standing.current = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chief, place]);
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
    back();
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
  const plus = <Icon aria-label="Start a chat" tooltip="Start a chat, ⌘N" icon={<Plus aria-hidden="true" />} onPress={() => askFor({ is: "start" })} />;
  const showField = finding || asked !== "" || chosen !== "";

  return (
    <>
      <header className="w-head" data-kind={choices.head}>
        {choices.head === "title" && <><h2>Chats</h2>{plus}{more}</>}
        {choices.head === "field" && <>{field}{plus}{more}</>}
        {choices.head === "line" && (showField
          ? <>{field}{waits.says}<Icon aria-label="Close the search" icon={<X aria-hidden="true" />} onPress={() => { clear(); setFinding(false); }} /></>
          : <><h2>Chats</h2>{waits.says}<span className="w-on-hover">{more}</span><Icon aria-label="Find a chat" icon={<Search aria-hidden="true" />} onPress={() => setFinding(true)} />{plus}</>)}
      </header>
      {choices.head === "title" && <div className="w-line">{field}</div>}
      {two && (near || chosen !== "") && picks}
      {only === "working" && nodes.length > 1 && (
        <div className="w-line w-only-these" role="group" aria-label="Their order"><span>{nodes.length} at work</span><Button size="sm" variant="ghost" aria-pressed={longest !== null} onPress={() => setLongest(longest ? null : nodes.map((one) => one.id).sort((a, b) => (turnOf(chats[b])?.min ?? 0) - (turnOf(chats[a])?.min ?? 0)))}>Longest first</Button></div>
      )}
      {these && asked === "" && only === null && (
        <div className="w-line w-only-these" role="group" aria-label="Shown now"><span role="status">{these.says}</span><Button size="sm" variant="ghost" onPress={() => { setThese(null); toTerminal(); }}>Show all chats</Button></div>
      )}
      <div className="w-scroll" ref={both}>
        {nodes.length === 0 ? (
          <div className="w-empty">
            <p>{asked || only ? "No chat matches." : "No chats here yet."}</p>
          </div>
        ) : (
          <CalmTree
            label="Chats" nodes={nodes} theme={theme} open={open} onFold={setFolds} chosen={front}
            onOpen={(id) => {
              if (chats[id] !== undefined) { openFinished(id); return pickChat(id); }
              if (id.startsWith("for:") && order.includes(id.slice(4))) return openChat(id.slice(4));
              return id.startsWith("finished/") ? openPage("note", id.split("/").at(-1)!, "Finished chat, its session record") : turn(id);
            }}
            hand={two} inPart={inPart} key={place}
            waitsFor={(ids) => {
              const first = q().asks.filter((one) => one.chat !== null && ids.includes(one.chat)).sort((a, b) => a.since - b.since)[0];
              return first && { says: waited(first.since).replace(" min", "m").replace(" h", "h"), go: () => openAsks("project", first.chat!) };
            }}
            acts={[...(asking ? ["Details"] : []), "Rename", "Ask a persona…", "Hand to…", "Open in a new tab", "Open beside", "Stop", "Hibernate", "Close"]} onAct={act}
            actsFor={two ? (id) => withPlace(id, id === "finished" ? ["Clear finished"] : id.startsWith("finished:") ? [open.has(id) ? "Fold" : "Unfold"] : id.startsWith("finished/") ? ["Open again"] : parents.has(id) || chats[id]?.news || (chats[id] !== undefined && endAsks(id)) ? [...(chats[id]?.news ? ["Done"] : []), ...(asking ? ["Details"] : []), "Rename", "Ask a persona…", "Hand to…", "Open in a new tab", "Open beside", "Stop", ...(parents.has(id) ? ["Stop with everything under it"] : []), "Hibernate", endAsks(id) ? "End…" : "Close"] : undefined) : undefined}
          />
        )}
      </div>
      {/* Over the list's foot: it takes no room from it, and the list's own end stands free of it. */}
      {below > 0 && (
        <div className="n-below" data-from="chats"><button type="button" onClick={toBelow}>
          <Shape state="needs" alone /><span>{below === 1 ? "1 more waits below" : `${below} more wait below`}</span><ChevronDown aria-hidden="true" />
        </button></div>
      )}
    </>
  );
}
