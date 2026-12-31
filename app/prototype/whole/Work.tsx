// PROTOTYPE (#10905), throwaway: never merged. The middle of the window: tabs, panes, terminals.
import { sized } from "../one/still";
import { askFor } from "./dialogs";
import { Ring } from "./gauge";
import { placeRows } from "./place";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { ChevronDown, Columns2, Pin, Plus, Rows2, ShieldOff, Square, X } from "lucide-react";
import { Mark } from "../calm/parts";
import { reduced } from "../notices/Act";
import { Shape } from "../calm/Shape";
import { SAID } from "../calm/Shape";
import { Button } from "../../src/ui/button/Button";
import { TabPicture } from "../../src/ui/tabs/Tabs";
import { pictureOf } from "../../src/layoutPicture";
import type { Layout } from "../../src/tabs";
import { bits, screenFor, type Bit } from "./data";
import {
  emptyTab, closePane, closeTab, panesOf, focusPane, frontOf, hibernate, openChat, pinnedFirst, pinTab, say, set, setShare, showTab, split, splitRefused, stopChat, tabOf,
  tabsOf, toTerminal, typeInto, wsOf, type Pane, type Refused, type Tab,
} from "./store";
import { AskCard } from "./views";
import { lay, leastOf, space, type Laid } from "./fold";
import { FoldRail, Held, HeldLines, NoSandbox, StopShape } from "./two";
import { useWide } from "./Shell";
import { Working } from "../calm/Working";
import { details } from "./quiet";
import { Joined, Lead, useTabs } from "./Tabs";
import { actsOf, NewFiles, Page, PageAct, kindOf } from "./pages";
import { groupsOf } from "../one/ways";
import { Broke, rest } from "./rests";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { Handle, Icon, More, useAll, useLook, useSlot } from "./ui";

export function Work() {
  const s = useAll();
  const { choices, two } = useLook();
  const wide = useWide();
  const box = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const look = () => setRoom({ width: box.current!.clientWidth, height: box.current!.clientHeight });
    look();
    const seen = sized(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, []);
  const least = two && room.width > 0 ? leastOf(wide < 1200 ? 60 : 40) : null;
  // What a split is measured against, from a press and from ⌘K alike.
  Object.assign(space, { room, least });
  const tab = tabOf(s);
  const single = tab?.tree.kind === "chat";
  const inHead = choices.buttons === "head";
  const { way, head } = useTabs(tab);
  // Another tab, workspace or project comes in over what stood there; it is all there from the first frame, and has the keyboard.
  const place = `${s.project}/${wsOf(s)}/${tab?.id ?? ""}`, came = useRef(place);
  useLayoutEffect(() => {
    if (came.current === place) return;
    came.current = place;
    // Drawn at once, at full strength: a pane that began at a quarter was a hole for one frame (180).
  }, [place]);
  const inBar = !inHead && (choices.buttons === "bar" || (choices.says === "tab" && single));
  return (
    <main className="w-work" aria-label="Editor">
      <header className="bar w-tabs" data-tips={two ? "below" : undefined}>
        {way === "as" ? <Tabs /> : <Joined actions={head === "none" && tab ? <><OneAct id={tab.focus} /><BellOf id={tab.focus} />{!kindOf(tab.focus) && <Ring id={tab.focus} />}<PaneButtons id={tab.focus} always /></> : undefined} />}
        {inBar && tab && <PaneButtons id={tab.focus} always />}
      </header>
      <div className="w-panes" ref={box} data-single={single || undefined}>
        {s.broke === "split" ? <Broke what="split" /> : tab ? <Tree node={lay(tab.tree, tab.focus, room, least)} tab={tab} inBar={inBar} /> : (
          <div className="w-empty w-start"><p>No chat is open in {wsOf(s)}.</p><Line /><Button variant="primary" onPress={() => askFor({ is: "start" })}>Start a chat</Button></div>
        )}
      </div>
    </main>
  );
}

/** The tree's own line, from the words to the one thing to do. It draws itself once. */
let drawn = false;
function Line() {
  const [now] = useState(() => !drawn && !reduced());
  useEffect(() => { drawn = true; }, []);
  return <svg viewBox="0 0 24 28" aria-hidden="true" data-drawn={now ? "now" : undefined}><path pathLength="1" d="M.5 0V16a6 6 0 0 0 6 6H24" /></svg>;
}

/** A tab's panes as the app's own picture of a split takes them. */
const layoutOf = (tree: Pane): Layout => tree.kind === "chat" ? { kind: "pane", pane: 0 } as unknown as Layout
  : { kind: "split", direction: tree.dir, share: Math.round(tree.share * 1000), children: [layoutOf(tree.a), layoutOf(tree.b)] };

export function Tabs() {
  const s = useAll();
  const { theme, two } = useLook();
  const all = two ? pinnedFirst(tabsOf(s)) : tabsOf(s);
  const front = tabOf(s);
  const box = useRef<HTMLDivElement>(null);
  const [fits, setFits] = useState(3);
  useLayoutEffect(() => {
    const look = () => setFits(Math.max(1, Math.floor((box.current!.clientWidth - 112) / 148)));
    look();
    const seen = sized(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, []);
  // Those that fit, the one in front always among them.
  const at = all.findIndex((one) => one.id === front?.id);
  const shown = all.length <= fits ? all : at < fits ? all.slice(0, fits) : [...all.slice(0, fits - 1), all[at]];
  const rest = all.filter((one) => !shown.includes(one));
  const walk = (event: React.KeyboardEvent) => {
    if (event.key === "Delete" || event.key === "Backspace") return front && closeTab(front.id);
    const to = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (to === undefined) return undefined;
    event.preventDefault();
    showTab(all[(at + to + all.length) % all.length].id);
    requestAnimationFrame(() => box.current?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus());
    return undefined;
  };
  return (
    <div className="w-strip" ref={box}>
      <div role="tablist" aria-label="Chats in tabs" onKeyDown={walk}>
        {shown.map((tab) => {
          const chat = s.chats[tab.focus];
          const on = tab.id === front?.id;
          const picture = two ? pictureOf(layoutOf(tab.tree)) : undefined;
          return (
            <span className="w-tab" role="presentation" key={tab.id} data-on={on || undefined}>
              <button type="button" role="tab" aria-selected={on} tabIndex={on ? 0 : -1} onClick={() => showTab(tab.id)} onAuxClick={(event) => event.button === 1 && closeTab(tab.id)} data-card={two ? tab.focus : undefined} aria-label={`${chat.name}, ${SAID[chat.state]}${two && tab.pinned ? ", pinned" : ""}${picture ? `, split, ${picture.panes} panes` : ""}`}>
                <Mark who={chat.who} state={chat.state} theme={theme} /><span className="w-tab-name">{chat.name}</span>{picture && <TabPicture picture={picture} />}
              </button>
              {/* For the pointer: a tablist holds tabs only, and Delete closes the tab from the keyboard. */}
              {two && tab.pinned ? <span aria-hidden="true" className="w-pin"><Pin /></span> : <span aria-hidden="true" className="w-tab-close"><Icon size="sm" aria-label={`Close ${chat.name}`} excludeFromTabOrder icon={<X aria-hidden="true" />} onPress={() => closeTab(tab.id)} /></span>}
            </span>
          );
        })}
      </div>
      {rest.length > 0 && (
        <More label={`${rest.length} more tabs`} className="w-rest-tabs" icon={<><span>{rest.length} more</span><ChevronDown aria-hidden="true" /></>} groups={[{ rows: rest.map((tab) => ({ id: tab.id, says: s.chats[tab.focus].name, act: () => showTab(tab.id) })) }]} />
      )}
      <Icon aria-label="New tab" tooltip="New tab, ⌘T" icon={<Plus aria-hidden="true" />} onPress={emptyTab} />
    </div>
  );
}

function Tree({ node: laid, tab, inBar }: { node: Laid; tab: Tab; inBar: boolean }) {
  const { pane } = useSlot();
  if (laid.kind === "fold") {
    const rail = <FoldRail laid={laid} />;
    return <div className="w-folds" data-as={laid.as}>{laid.first && rail}<Tree node={laid.kept} tab={tab} inBar={inBar} />{!laid.first && rail}</div>;
  }
  if (laid.kind === "chat" && pane) return pane(laid.id);
  if (laid.kind === "chat") return <PaneBox id={laid.id} tab={tab} inBar={inBar} />;
  const { node } = laid;
  const whole = (box: DOMRect) => (node.dir === "row" ? box.width : box.height);
  return (
    <div className="w-split" data-dir={node.dir} style={{ "--share": laid.share } as CSSProperties}>
      <div className="w-part"><Tree node={laid.a} tab={tab} inBar={inBar} /></div>
      <Handle label="Between two panes" dir={node.dir} at="panes" now={laid.share * 100} onMove={(by, box, from) => setShare(node, from / 100 + by / whole(box))} onReset={() => setShare(node, 0.5)} />
      <div className="w-part"><Tree node={laid.b} tab={tab} inBar={inBar} /></div>
    </div>
  );
}

/** A split says first what goes beside: the chats that are open, then a new one. No room: a press says why. */
function SplitTo({ id, dir, tab }: { id: string; dir: "row" | "column"; tab?: false }) {
  const s = useAll();
  const says = dir === "row" ? "Split to the right" : "Split below";
  const icon = dir === "row" ? <Columns2 aria-hidden="true" /> : <Rows2 aria-hidden="true" />;
  const no = splitRefused(s, id, dir);
  if (no) return <Icon aria-label={says} tooltip={no.why} data-no-room="" excludeFromTabOrder={tab === false} icon={icon} onPress={() => split(id, dir)} />;
  const here = panesOf(tabOf(s)!.tree);
  const open = [...new Set(tabsOf(s).flatMap((one) => panesOf(one.tree)))].filter((one) => !here.includes(one)).slice(0, 9);
  return (
    <More label={says} tab={tab} icon={icon} groups={[
      { title: "Open chats", rows: open.map((one) => ({ id: one, says: s.chats[one].name, act: () => split(id, dir, one) })) },
      { rows: [{ id: "new", says: "New chat", act: () => split(id, dir) }] },
    ]} />
  );
}
/** Stop, the splits, ⋯ and close, for one pane. */
/** The act of a pane that is alone in its tab: Undo of what was just done, else the page's own, else the chat's new files. */
function OneAct({ id }: { id: string }) {
  const { result, toMove } = useAll();
  return (
    <span className="w-one-act">
      <span className="sr-only" role="status">{result?.says}</span>
      {toMove === id ? <Button size="sm" onPress={() => { set({ toMove: null }); rest(id, null); say("The move is cancelled. The chat stays here"); }}>Cancel move</Button> : id.startsWith("page:") ? <PageAct id={id} /> : <NewFiles id={id} front />}
    </span>
  );
}
export function PaneButtons({ id, always }: { id: string; always: boolean }) {
  const s = useAll();
  const chat = s.chats[id];
  const tab = always ? undefined : false;
  const { two } = useLook();
  const pin = tabOf(s);
  return (
    <span className="w-pane-buttons" role="group" aria-label={`Actions for ${chat.name}`}>
      {chat.state === "working"
        ? <Icon aria-label="Interrupt" tooltip={two ? "Ends its turn, keeps the chat" : chat.name} excludeFromTabOrder={tab === false} icon={two ? <StopShape /> : <Square aria-hidden="true" />} onPress={() => stopChat(id)} />
        : !kindOf(id) && <span className="w-no-stop" aria-hidden="true" />}
      <SplitTo id={id} dir="row" tab={tab} />
      <SplitTo id={id} dir="column" tab={tab} />
      <More
        label={`More for ${chat.name}`} tab={tab}
        groups={kindOf(id) ? [
          ...actsOf(id),
          { rows: [{ id: "right", says: "Split to the right", act: () => split(id, "row") }, { id: "below", says: "Split below", act: () => split(id, "column") }] },
          { rows: [{ id: "close", says: "Close the pane", act: () => closePane(id) }, { id: "tab", says: "Move to its own tab", act: () => { closePane(id); openChat(id); } }, ...(pin ? [{ id: "pin", says: pin.pinned ? "Unpin its tab" : "Pin its tab", act: () => pinTab(pin.id) }] : [])] },
        ] : [
          { rows: [{ id: "right", says: "Split to the right", act: () => split(id, "row") }, { id: "below", says: "Split below", act: () => split(id, "column") }] },
          { rows: placeRows(id) },
          { rows: [...(two ? [{ id: "details", says: "Details", act: () => requestAnimationFrame(() => details(id, document.querySelector(".w-tab[data-on] > button") ?? document.querySelector(".w-pane[data-front] .w-who"))) }] : []), { id: "m28", says: "Rename", act: () => groupsOf("tab", { id })[0].rows[0].act() }] },
          { rows: [
            { id: "give", says: "Give it", act: () => undefined, under: [{ rows: [{ id: "hand", says: "Hand to…", act: () => { setTimeout(() => askFor({ is: "hand", id }), 60); } }] }, ...groupsOf("give", { chat: id, name: chat.name })] },
            ...(chat.from !== undefined ? [{ id: "task", says: "Its task", act: () => undefined, under: groupsOf("task", { chat: id, name: chat.name }) }] : []),
            { id: "stops", says: "Stop", act: () => undefined, under: groupsOf("stop", { chat: id, name: chat.name }) },
          ] },
          { rows: [...(two ? [{ id: "close", says: "Close the pane", act: () => closePane(id) }] : []), { id: "sleep", says: "Hibernate", act: () => hibernate(id) }, ...(chat.open ? [] : [{ id: "bare", says: "Restart without the sandbox…", act: () => askFor({ is: "modal", row: 42, name: chat.name, chat: id }) }]), { id: "tab", says: "Move to its own tab", act: () => { closePane(id); openChat(id); } }, ...(two && pin ? [{ id: "pin", says: pin.pinned ? "Unpin its tab" : "Pin its tab", act: () => pinTab(pin.id) }] : [])] },
        ]}
      />
      <Icon aria-label="Close the pane" excludeFromTabOrder={tab === false} icon={<X aria-hidden="true" />} onPress={() => closePane(id)} />
    </span>
  );
}

/** A split that has no room: why, and the way that has. Nothing in view goes away for a new pane. */
export function RefusedSplit({ refused }: { refused: Refused }) {
  const close = () => { set({ refused: null }); toTerminal(); };
  return (
    <div
      className="w-peek w-refused" role="alert" tabIndex={-1} onKeyDown={(event) => { if (event.key === "Escape") { event.stopPropagation(); close(); } }}
      onBlur={(event) => { if (!event.currentTarget.contains(event.relatedTarget)) set({ refused: null }); }}
    >
      <p>{refused.why}</p>
      {refused.offer && <Button size="sm" onPress={() => split(refused.id, refused.offer!, refused.beside)}>{refused.offer === "column" ? "Split below" : "Split to the right"}</Button>}
      <Icon size="sm" aria-label="Close" icon={<X aria-hidden="true" />} onPress={close} />
    </div>
  );
}

const BellOf = ({ id }: { id: string }) => { const s = useAll(); return <Held id={id} open={s.bell === id} turn={() => set({ bell: s.bell === id ? null : id })} />; };

function PaneBox({ id, tab, inBar }: { id: string; tab: Tab; inBar: boolean }) {
  const s = useAll();
  const { theme, choices, two } = useLook();
  const inHead = choices.buttons === "head";
  const asking = two && choices.card === "ask";
  // In the store, since a pane whose tab is its head has its bell up there.
  const holding = s.bell === id;
  const setHolding = (to: boolean) => set({ bell: to ? id : null });
  const { head } = useTabs(tab);
  const chat = s.chats[id];
  const front = frontOf(s) === id;
  const single = tab.tree.kind === "chat";
  const ask = s.asks.find((one) => one.chat === id && one.kind === "reply");
  const [answering, setAnswering] = useState(false);
  const floating = useRef<HTMLDivElement>(null);
  useEffect(() => { if (answering) floating.current?.querySelector<HTMLElement>(".w-answers button, input")?.focus(); }, [answering]);
  const peek = ask !== undefined && !s.peeked.includes(ask.id);
  const result = front ? s.result : null;
  // Another pane's own button acts there, and the pane in front stays.
  // A menu of the pane is drawn outside it, though its events come by here: they do not bring the pane to the front.
  const come = (on: EventTarget, pane: Element) => { if (!pane.contains(on as Element)) return; if (!(two && !front && (on as Element).closest?.(".w-pane-buttons, .w-refused"))) focusPane(id); };
  return (
    <section
      className="w-pane" data-head={head} aria-label={`${chat.name}, ${SAID[chat.state]}`} data-front={front || undefined} data-single={single || undefined} data-told={(two && (chat.held?.length ?? 0) > 0 && !s.heard.includes(id)) || undefined}
      onPointerDownCapture={(event) => come(event.target, event.currentTarget)} onFocusCapture={(event) => come(event.target, event.currentTarget)}
    >
      {head === "none" ? null : inHead ? (
        <header className="w-pane-head" data-tips="below">
          {/* One pane: its tab says who it is, so the head says what it does. */}
          {head === "doing" || (choices.says === "tab" && single)
            ? <span className="w-pane-words w-now">{head === "doing" && chat.state === "working" && <Working alone />}{chat.doing}</span>
            : <>{asking ? <Tooltip tip="Details"><button type="button" className="w-who" aria-label={`Details of ${chat.name}`} tabIndex={front ? 0 : -1} onClick={(event) => details(id, event.currentTarget)}><Lead chat={chat} /></button></Tooltip> : <Mark who={chat.who} state={chat.state} theme={theme} />}<span className="w-pane-words"><span className="w-pane-name" data-card={two ? id : undefined}>{chat.name}</span>{choices.says === "doing" && <span className="w-doing">{chat.doing}</span>}</span></>}
          {two && front && <Held id={id} open={holding} turn={() => setHolding(!holding)} />}
          <span className="w-space" />
          <PaneButtons id={id} always={front} />
        </header>
      ) : !(choices.says === "tab" && single) && (
        <header className="w-pane-head">
          <Mark who={chat.who} state={chat.state} theme={theme} />
          <span className="w-pane-words"><span className="w-pane-name">{chat.name}</span>{choices.says === "doing" && <span className="w-doing">{chat.doing}</span>}</span>
          <span className="w-space" />
          {!inBar && <PaneButtons id={id} always={choices.buttons === "always" || (choices.buttons === "front" && front)} />}
        </header>
      )}
      {kindOf(id) ? <Page id={id} /> : <Terminal id={id} front={front} />}
      {holding && front && <HeldLines id={id} close={() => setHolding(false)} />}
      {s.refused?.id === id && <RefusedSplit refused={s.refused} />}
      {peek && !(holding && front) && s.refused?.id !== id && (
        <div ref={floating} className="w-peek" data-open={answering || undefined} role="group" aria-label="Asked in this chat" onKeyDown={(event) => { if (event.key === "Escape") { setAnswering(false); set({ peeked: [...s.peeked, ask.id] }); if (two) toTerminal(); } }}>
          {answering ? <AskCard ask={ask} inPane /> : <><Shape state="needs" alone /><span>{ask.asks}</span><Button size="sm" onPress={() => setAnswering(true)}>Answer</Button></>}
          {!answering && <Icon size="sm" aria-label="Fold this ask away" icon={<X aria-hidden="true" />} onPress={() => set({ peeked: [...s.peeked, ask.id] })} />}
        </div>
      )}
      <footer className="w-foot">
        {chat.open && <span className="w-open">{two ? <NoSandbox /> : <ShieldOff aria-hidden="true" />}No sandbox</span>}
        {chat.ws !== wsOf(s) && <span>{chat.ws}</span>}
        {result && (
          <span className="w-result" role="status">
            <span>{result.says}</span>
            {result.undo && <Button size="sm" onPress={() => { set({ ...result.undo, result: null }); if (two) toTerminal(); }}>Undo</Button>}
          </span>
        )}
        <span className="w-space" />
        {chat.context >= 75 && <span>Context {chat.context}% full</span>}
      </footer>
    </section>
  );
}

const INK: Record<string, string> = { red: "var(--terminal-ansi-red)", green: "var(--terminal-ansi-green)", yellow: "var(--terminal-ansi-yellow)", cyan: "var(--terminal-ansi-cyan)" };
const Ink = ({ all }: { all: Bit[] }) => all.map((one, at) => /^\u2500{20,}$/.test(one.text) ? <span key={at} className="w-ruled" /> : (
  <span key={at} style={{ color: one.colour ? INK[one.colour] : one.faint ? "var(--terminal-faint)" : undefined, fontWeight: one.bold ? 700 : undefined }}>{one.text}</span>
));
/** A written page that takes typing: Enter makes the chat work for a moment, then end. */
function Terminal({ id, front }: { id: string; front: boolean }) {
  const s = useAll();
  const chat = s.chats[id];
  const box = useRef<HTMLDivElement>(null);
  const said = s.said[id];
  // As it was when it opened: a state that changes writes nothing in a terminal.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const page = useMemo(() => bits(screenFor(chat)), [id]);
  useEffect(() => {
    const down = () => box.current && (box.current.scrollTop = box.current.scrollHeight);
    down();
    const seen = new ResizeObserver(down);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, [id, said, s.typed[id]]);
  return (
    <div
      ref={box} className="xterm w-term" role="textbox" aria-multiline="true" aria-label={`Terminal of ${chat.name}`} tabIndex={0} data-front={front || undefined}
      onKeyDown={(event) => {
        if (event.metaKey || event.ctrlKey || event.altKey) return;
        if (event.key.length !== 1 && event.key !== "Enter" && event.key !== "Backspace") return;
        event.preventDefault();
        typeInto(id, event.key);
      }}
    >
      <pre><Ink all={page} />{said}{s.typed[id]}<i className="w-cursor" /></pre>
    </div>
  );
}
