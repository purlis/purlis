// PROTOTYPE (#10909), throwaway: never merged. The work area for any pane. A chat that lives is the one page's own
// `Pane`; a thing and a chat at rest stand in `Box`, whose head is one: what it is, one fact, one act, and more.
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { Columns2, Rows2, X } from "lucide-react";
import { LeaveQuestion } from "../../src/UnsavedWorkQuestion";
import { Button } from "../../src/ui/button/Button";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { SAID } from "../calm/Shape";
import { Pane } from "../notices/Panes";
import { Term } from "../notices/Term";
import { lay, space, type Laid } from "../whole/fold";
import { details } from "../whole/quiet";
import { closePane, focusPane, frontOf, hibernate, openChat, panesOf, say, set, setShare, split, splitRefused, startChat, tabOf, tabsOf, toTerminal } from "../whole/store";
import { FoldRail, NoSandbox } from "../whole/two";
import { Handle, Icon, Look, More, useAll, useLook } from "../whole/ui";
import { RefusedSplit } from "../whole/Work";
import { Page, save } from "./Pages";
import { Broke, Resting } from "./Rest";
import { close, Lead, shut, Strip } from "./Strip";
import { factOf, kindOf, put, rest, SAID_KIND, unsaved, useMine } from "./world";

/** The least a pane of this page has: 320 px, as it was asked for. The window's own is 40 columns. */
const LEAST = { width: 316, height: 170 };

export function Work() {
  const s = useAll();
  const m = useMine();
  const box = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const look = () => setRoom({ width: box.current!.clientWidth, height: box.current!.clientHeight });
    look();
    const seen = new ResizeObserver(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, []);
  const least = room.width > 0 ? LEAST : null;
  Object.assign(space, { room, least });
  const tab = tabOf(s);
  useEffect(() => {
    // ⌘S saves the file in front, and the browser's own dialog stays away.
    const down = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== "s") return;
      event.preventDefault();
      if (frontOf(s) && unsaved(frontOf(s)!)) save();
    };
    addEventListener("keydown", down);
    return () => removeEventListener("keydown", down);
  });
  const leaving = m.leaving === null ? undefined : s.tabs.find((one) => one.id === m.leaving);
  const leave = (saved: boolean) => { put((was) => ({ leaving: null, ...(saved ? { saved: was.text } : { text: was.saved, changed: false }) })); shut(leaving!); };
  return (
    <main className="w-work" aria-label="Editor">
      <header className="bar w-tabs" data-tips="below"><Strip /></header>
      <div className="w-panes" ref={box} data-single={tab?.tree.kind === "chat" || undefined}>
        {m.broke === "split" ? <Broke what="split" /> : tab ? <Tree laid={lay(tab.tree, tab.focus, room, least)} /> : <div className="w-pane" data-front=""><Page kind="empty" /></div>}
      </div>
      {leaving && <LeaveQuestion names={["keep.ts"]} moved={m.changed} busy={false} onKeep={() => put({ leaving: null })} onDiscard={() => leave(false)} onSave={() => leave(true)} />}
    </main>
  );
}

const PROGRAM = new Map<string, "talk" | "fresh">();
const programOf = (id: string) => { if (!PROGRAM.has(id)) PROGRAM.set(id, id.includes("new") ? "fresh" : "talk"); return PROGRAM.get(id)!; };
/** Decided: each head says the name and what it does, alone as in a split. `useTabs` gives that for tabs "as". */
function Living({ id }: { id: string }) {
  const look = useLook();
  return <Look.Provider value={{ ...look, choices: { ...look.choices, tabs: "as" } }}><Pane id={id} program={programOf(id)} /></Look.Provider>;
}
function Tree({ laid }: { laid: Laid }) {
  const m = useMine();
  if (laid.kind === "fold") return <div className="w-folds" data-as={laid.as}>{laid.first && <FoldRail laid={laid} />}<Tree laid={laid.kept} />{!laid.first && <FoldRail laid={laid} />}</div>;
  if (laid.kind === "chat") return kindOf(laid.id) || m.rest[laid.id] || m.toMove === laid.id ? <Box key={laid.id} id={laid.id} /> : <Living key={laid.id} id={laid.id} />;
  const { node } = laid;
  return (
    <div className="w-split" data-dir={node.dir} style={{ "--share": laid.share } as CSSProperties}>
      <div className="w-part"><Tree laid={laid.a} /></div>
      <Handle label="Between two panes" dir={node.dir} at="panes" now={laid.share * 100} onMove={(by, box) => setShare(node, laid.share + by / (node.dir === "row" ? box.width : box.height))} onReset={() => setShare(node, 0.5)} />
      <div className="w-part"><Tree laid={laid.b} /></div>
    </div>
  );
}

/** One head for all that is no living chat: its lead, its name over one fact, one act, and the pane's buttons. What
 *  you just did stands where the fact stood for 8 s, with Undo beside it: no pane needs a foot. */
function Box({ id }: { id: string }) {
  const s = useAll();
  const m = useMine();
  const { theme } = useLook();
  const chat = s.chats[id];
  const kind = kindOf(id);
  const front = frontOf(s) === id;
  const how = m.rest[id]?.how;
  const result = front ? s.result : null;
  const fact = kind ? factOf(id, m) : chat.doing;
  const come = (on: EventTarget) => { if ((on as Element).closest?.(`[data-pane="${id}"]`) && !(!front && (on as Element).closest?.(".w-pane-buttons"))) focusPane(id); };
  return (
    <section
      className="w-pane p-pane" data-pane={id} data-front={front || undefined} data-kind={kind} data-rest={how} tabIndex={-1}
      aria-label={`${chat.name}, ${kind ? SAID_KIND[kind] : how ? chat.doing.toLowerCase() : SAID[chat.state]}`} onPointerDownCapture={(event) => come(event.target)} onFocusCapture={(event) => come(event.target)}
    >
      <header className="w-pane-head p-head" data-tips="below">
        {kind ? <Lead id={id} /> : <Tooltip tip="Details"><button type="button" className="w-who" aria-label={`Details of ${chat.name}`} tabIndex={front ? 0 : -1} onClick={(event) => details(id, event.currentTarget)}><Lead id={id} /></button></Tooltip>}
        <span className="w-pane-words"><span className="w-pane-name">{chat.name}</span>
          <span className="w-doing p-fact" role={result ? "status" : undefined}>{result ? result.says : <>{kind === undefined && chat.open && <><NoSandbox />No sandbox, </>}{kind === undefined && chat.open ? fact.replace(/^./, (one) => one.toLowerCase()) : fact}</>}</span></span>
        <span className="w-space" />
        {result?.undo && <Button size="sm" onPress={() => { set({ ...result.undo, result: null }); toTerminal(); }}>Undo</Button>}
        {front && <OneAct id={id} />}
        <Buttons id={id} front={front} />
      </header>
      {how ? <Resting id={id} how={how} /> : kind && kind !== "shell" ? <Page kind={kind} /> : <div className="n-term-box"><Term id={id} name={chat.name} program={kind ? "shell" : "talk"} theme={theme} front={front} /></div>}
      {s.refused?.id === id && <RefusedSplit refused={s.refused} />}
    </section>
  );
}
/** The one act a head has, only while there is something to do. */
function OneAct({ id }: { id: string }) {
  const m = useMine();
  const kind = kindOf(id);
  const act: [string, () => void] | undefined = kind === "file" && m.changed ? ["Compare", () => say("The file on disk stands beside your edit there")]
    : unsaved(id, m) ? ["Save", save]
    : kind === "browser" && m.driving ? ["Done", () => put({ driving: false })]
    : kind === "shell" && m.byHand ? ["Open as chat", () => { put({ byHand: false }); startChat(); }]
    : m.toMove === id ? ["Cancel move", () => { put({ toMove: null }); rest(id, null); say("The move is cancelled. The chat stays here"); }] : undefined;
  return act ? <Button size="sm" onPress={act[1]}>{act[0]}</Button> : null;
}
function Buttons({ id, front }: { id: string; front: boolean }) {
  const s = useAll();
  const chat = s.chats[id];
  const kind = kindOf(id);
  const tab = front ? undefined : false;
  const here = panesOf(tabOf(s)!.tree);
  const open = [...new Set(tabsOf(s).flatMap((one) => panesOf(one.tree)))].filter((one) => !here.includes(one)).slice(0, 9);
  const to = (dir: "row" | "column", says: string, icon: ReactNode) => {
    const no = splitRefused(s, id, dir);
    if (no) return <Icon aria-label={says} tooltip={no.why} data-no-room="" excludeFromTabOrder={tab === false} icon={icon} onPress={() => split(id, dir)} />;
    return <More label={says} tab={tab} icon={icon} groups={[{ title: "Open now", rows: open.map((one) => ({ id: one, says: s.chats[one].name, act: () => split(id, dir, one) })) }, { rows: [{ id: "new", says: "New chat", act: () => split(id, dir) }] }]} />;
  };
  const end = () => { const whole = tabOf(s)!; if (unsaved(id) || here.length === 1) close(whole); else { closePane(id); if (kind) set((now) => ({ result: now.result && { ...now.result, says: `Closed ${chat.name}` } })); } };
  return (
    <span className="w-pane-buttons" role="group" aria-label={`Actions for ${chat.name}`}>
      {to("row", "Split to the right", <Columns2 aria-hidden="true" />)}
      {to("column", "Split below", <Rows2 aria-hidden="true" />)}
      <More label={`More for ${chat.name}`} tab={tab} groups={[
        { rows: [{ id: "right", says: "Split to the right", act: () => split(id, "row") }, { id: "below", says: "Split below", act: () => split(id, "column") }] },
        { rows: kind === "file" ? [{ id: "path", says: "Copy its path", act: () => say("Copied src/basket/keep.ts") }, { id: "editor", says: "Open in your editor", act: () => say("Your editor opens it") }]
          : kind === undefined ? [{ id: "details", says: "Details", act: () => requestAnimationFrame(() => details(id, document.querySelector(`[data-pane="${id}"] .w-who`))) }, ...(m_rest(id) ? [] : [{ id: "sleep", says: "Hibernate", act: () => hibernate(id) }])] : [] },
        { rows: [{ id: "close", says: "Close the pane", act: end }, ...(here.length > 1 ? [{ id: "tab", says: "Move to its own tab", act: () => { closePane(id); openChat(id); } }] : [])] },
      ]} />
      <Icon aria-label="Close the pane" excludeFromTabOrder={tab === false} icon={<X aria-hidden="true" />} onPress={end} />
    </span>
  );
}
const m_rest = (id: string) => document.querySelector(`[data-pane="${id}"]`)?.getAttribute("data-rest") != null;
