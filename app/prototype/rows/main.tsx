// PROTOTYPE (#10913), throwaway: never merged. Rows and trees, on one page: `/rows.html`.
// ?view=chats|choices|states|updates|notices|files|many  &theme=…  &state=mark|end  &chevron=hover|always
import "../../.storybook/handed";
import "../../src/styles.css";
import "../calm/calm.css";
import "./rows.css";
import { createRoot } from "react-dom/client";
import { useEffect, useMemo, useRef, useState, type PointerEvent as Pressed, type ReactNode } from "react";
import { CircleAlert, X } from "lucide-react";
import { Button, IconButton } from "../../src/ui/button/Button";
import { List, ListRow } from "../../src/ui/list/List";
import { drawIn, facesLoaded, fetchFacesWith } from "../../src/theme/theme";
import { bar, LOOK_SWITCH } from "../calm/bar";
import { CalmTree, Mark, type CalmTreeProps, type Node } from "../calm/parts";
import { SAID } from "../calm/Shape";
import { isLight, lookOf, setCalm, themeOf } from "../calm/themes";
import * as data from "./data";

const asked = new URLSearchParams(location.search);
const look = lookOf(asked.get("theme"));
const theme = themeOf(look);
const view = asked.get("view") ?? "chats";
const calm = isLight(look) ? "light" : "dark";
const stateAt = asked.get("state") === "end" ? "end" : "mark";
const chevron = asked.get("chevron") === "always" ? "always" : "hover";

/** The real window, cropped to one surface, at its real size. */
function Today({ scene, x, y, width, height }: { scene: string; x: number; y: number; width: number; height: number }) {
  if (asked.get("today") === "off") return null;
  return (
    <section className="stand">
      <h2>Today, {width} px (the real window)</h2>
      <div className="today-frame" style={{ inlineSize: width, blockSize: height }}>
        <iframe title="Today" src={`./window.html?scene=${scene}&look=today&bar=off&theme=${look}`} style={{ insetInlineStart: look === "custom" && x < 200 ? 20 - x : -x, insetBlockStart: -y }} />
      </div>
    </section>
  );
}

function Column({ title, says, count, width, height, children, scrolls = true }: { title: string; says: string; count?: number; width: number; height?: number; children: ReactNode; scrolls?: boolean }) {
  const [scrolled, setScrolled] = useState(false);
  return (
    <section className="stand" style={{ inlineSize: width }}>
      <h2>{says}</h2>
      <div className="column" data-calm={calm} data-contrast={look.endsWith("contrast") ? "more" : undefined} data-own-theme={look === "custom" || undefined} data-scrolled={scrolled || undefined}
        style={height === undefined ? undefined : { flex: "none", blockSize: height }}
        onScrollCapture={(event) => setScrolled((event.target as HTMLElement).scrollTop > 0)}>
        <header>{title}{count !== undefined && <span className="calm-count">{count}</span>}</header>
        {scrolls ? <div className="scroll">{children}</div> : children}
      </div>
    </section>
  );
}

const ACTS = ["Open beside", "Mark as read", "Stop"];

/** A tree with its own folds: every parent open but `folded`. */
function Rows({ nodes, folded = [], ...rest }: { nodes: Node[]; folded?: string[] } & Partial<CalmTreeProps>) {
  const [open, setOpen] = useState(() => new Set(data.parents(nodes).filter((id) => !folded.includes(id))));
  const [own, setOwn] = useState<string>();
  return (
    <CalmTree label="Rows" nodes={nodes} theme={theme} open={open} onFold={setOpen} chosen={own} onOpen={setOwn} stateAt={stateAt} chevron={chevron} acts={ACTS} {...rest} />
  );
}

/** Carrying a chat's row to a pane: the row stays, faded; what it carries follows the pointer. */
function useCarry(nodes: Node[], land: (id: string, side: string) => void) {
  const [carried, setCarried] = useState<Node>();
  const chip = useRef<HTMLDivElement>(null);
  const over = useRef<Element>(undefined);
  const began = (event: Pressed<HTMLElement>) => {
    const row = (event.target as Element).closest<HTMLElement>("[data-row]");
    if (event.button !== 0 || row === null || (event.target as Element).closest("button")) return;
    const node = data.find(nodes, row.dataset.row);
    const from = [event.clientX, event.clientY];
    let lifted = false;
    const move = (to: PointerEvent) => {
      if (!lifted) {
        if (Math.hypot(to.clientX - from[0], to.clientY - from[1]) < 5) return;
        lifted = true;
        row.dataset.lifted = "";
        document.body.dataset.carrying = "";
        setCarried(node);
      }
      // Only a transform moves, and never through React.
      requestAnimationFrame(() => {
        if (chip.current) chip.current.style.transform = `translate(${to.clientX + 10}px, ${to.clientY - 14}px)`;
      });
      const found = [...document.querySelectorAll("[data-land]")].find((one) => {
        const box = one.getBoundingClientRect();
        return to.clientX >= box.left && to.clientX < box.right && to.clientY >= box.top && to.clientY < box.bottom;
      });
      if (found !== over.current) {
        over.current?.removeAttribute("data-over");
        found?.setAttribute("data-over", "");
        over.current = found;
      }
    };
    const end = (drop: boolean) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", stop);
      window.removeEventListener("keydown", key, true);
      const side = over.current?.getAttribute("data-land");
      over.current?.removeAttribute("data-over");
      over.current = undefined;
      delete row.dataset.lifted;
      delete document.body.dataset.carrying;
      setCarried(undefined);
      if (drop && lifted && side && node) land(node.id, side);
    };
    const up = () => end(true);
    const stop = () => end(false);
    const key = (pressed: KeyboardEvent) => {
      if (pressed.key !== "Escape" || !lifted) return;
      pressed.preventDefault();
      pressed.stopPropagation();
      end(false);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", stop);
    window.addEventListener("keydown", key, true);
  };
  const drawn = carried && (
    <div className="carried" ref={chip} data-calm={calm} style={{ transform: "translate(-999px, 0)" }}>
      <Mark who={carried.who ?? "steward"} state={carried.state} theme={theme} />
      <span>{carried.name}</span>
    </div>
  );
  return { began, drawn };
}

function Chats() {
  const [nodes, setNodes] = useState(() => data.chats());
  const [panes, setPanes] = useState<string[]>(["1"]);
  const [front, setFront] = useState("1");
  const [open, setOpen] = useState(() => new Set(data.parents(nodes)));
  const [last, setLast] = useState("Press a row: it opens, and never folds.");
  const read = (id: string) => setNodes((was) => data.change(was, id, { news: false }));
  const opens = (id: string) => {
    setPanes((was) => (was.includes(id) ? was : was.map((one) => (one === front ? id : one))));
    setFront(id);
    read(id);
    setLast(`Opened “${data.find(nodes, id)?.name}”. ${open.size} rows are unfolded, as before.`);
  };
  const beside = (id: string, side: string) => {
    setPanes((was) => {
      const rest = was.filter((one) => one !== id).slice(-1);
      return side === "start" ? [id, ...rest] : [...rest, id];
    });
    setFront(id);
    read(id);
    setLast(`Put “${data.find(nodes, id)?.name}” beside.`);
  };
  const act = (what: string, id: string) => {
    if (what === "Open beside") beside(id, "end");
    else if (what === "Mark as read") read(id);
    else setNodes((was) => data.change(was, id, { state: "ended", fact: undefined }));
  };
  const carry = useCarry(nodes, beside);
  const narrow = useMemo(() => {
    const bare = (list: Node[]): Node[] => list.map((one) => ({ ...one, fact: undefined, under: one.under && bare(one.under) }));
    return bare(nodes);
  }, [nodes]);
  const all = { theme, open, onFold: (to: Set<string>) => { setLast(`${to.size > open.size ? "Unfolded" : "Folded"} one row. Nothing was opened.`); setOpen(to); }, chosen: front, onOpen: opens, stateAt, chevron, acts: ACTS, onAct: act } as const;
  return (
    <div className="bench" onPointerDownCapture={carry.began}>
      <Today scene="unfolded" x={116} y={40} width={201} height={540} />
      <Column title="Chats" says="New, 201 px" width={201}><CalmTree label="Chats, narrow" nodes={narrow} {...all} /></Column>
      <Column title="Chats" says="New, 260 px" width={260}><CalmTree label="Chats" nodes={nodes} {...all} /></Column>
      <section className="stand" style={{ flex: 1, minInlineSize: 260 }}>
        <h2>What a press opens, and where a dragged row lands</h2>
        <div className="panes" data-calm={calm}>
          {panes.map((id) => {
            const node = data.find(nodes, id);
            return node && (
              <article className="pane" key={id}>
                <header>
                  <Mark who={node.who ?? "steward"} state={node.state} theme={theme} />
                  <b>{node.name}</b><span>{node.state && SAID[node.state]}</span>
                </header>
                <pre>{"> " + node.name + "\n\n  Reading src/basket.ts\n  38 passed, 1 failed"}</pre>
              </article>
            );
          })}
          <div style={{ position: "relative", inlineSize: 0 }} />
        </div>
        <p className="bench-note" role="status">{last}</p>
        <p className="bench-note">Keys: ↑ ↓, ← folds, → unfolds and goes into ⋯, Enter opens, typing finds. Esc drops what you carry.</p>
      </section>
      <Landing />
      {carry.drawn}
    </div>
  );
}

/** The two halves a row can be dropped on, laid over the panes. */
function Landing() {
  const [box, setBox] = useState<DOMRect>();
  useEffect(() => {
    const measure = () => setBox(document.querySelector(".panes")?.getBoundingClientRect());
    measure();
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, []);
  if (box === undefined) return null;
  return (
    <div className="land" data-calm={calm} style={{ position: "fixed", inset: "auto", insetInlineStart: box.left, insetBlockStart: box.top, inlineSize: box.width, blockSize: box.height }}>
      <i data-land="start">Open on this side</i>
      <i data-land="end">Open on this side</i>
    </div>
  );
}

function Choices() {
  const nodes = useMemo(() => data.chats(1), []);
  const folded = ["2", "7"];
  return (
    <div className="bench">
      <Column title="Chats" says="A. In the mark, chevron on hover (rule)" width={260}><Rows nodes={nodes} folded={folded} stateAt="mark" chevron="hover" /></Column>
      <Column title="Chats" says="B. In the mark, chevron always" width={260}><Rows nodes={nodes} folded={folded} stateAt="mark" chevron="always" /></Column>
      <Column title="Chats" says="C. At the end, chevron on hover" width={260}><Rows nodes={nodes} folded={folded} stateAt="end" chevron="hover" /></Column>
      <Column title="Chats" says="D. At the end, chevron always" width={260}><Rows nodes={nodes} folded={folded} stateAt="end" chevron="always" /></Column>
    </div>
  );
}

function States() {
  return (
    <div className="bench">
      <Column title="Nine states" says="Nine states, 201 px" width={201} height={330}><Rows nodes={data.nine("a")} /></Column>
      <Column title="Nine states" says="Nine states, 260 px" width={260} height={330}><Rows nodes={data.nine("b")} /></Column>
      <Column title="Long names" says="Long names, 201 px" width={201} height={400}><Rows nodes={data.hard} folded={["h7", "h11"]} /></Column>
      <Column title="Long names" says="The same, 260 px" width={260} height={400}><Rows nodes={data.hard} folded={["h7", "h11"]} /></Column>
      <section className="stand" style={{ inlineSize: 260 }}>
        <h2>What each shape says</h2>
        <div data-calm={calm} style={{ display: "grid", gap: 6 }}>
          {data.nine("c").map((one) => <div key={one.id} style={{ display: "flex", gap: 8, alignItems: "center" }}><Mark who={one.who!} state={one.state} theme={theme} />{one.state && SAID[one.state]}</div>)}
        </div>
      </section>
    </div>
  );
}

/** Rows of 44: what happened, and why. One way on, under the pointer or the keyboard. */
function TwoLines({ title, says, label, lines, wayWidth, width, height, narrow = false }: { title: string; says: string; label: string; lines: data.Line[]; wayWidth: number; width: number; height: number; narrow?: boolean }) {
  const [gone, setGone] = useState<Set<string>>(new Set());
  const [seen, setSeen] = useState<Set<string>>(new Set());
  const [at, setAt] = useState<string>();
  const left = lines.filter((one) => !gone.has(one.id));
  const days = [...new Set(left.map((one) => one.day))];
  const unread = left.filter((one) => one.news && !seen.has(one.id)).length;
  return <Column title={title} says={says} count={unread || undefined} width={width} height={height}>{days.map((day) => (
    <div key={day}>
      <div className="group" style={{ paddingInlineStart: 16 }}>{day}</div>
      <List aria-label={`${label}, ${day}`} onAction={(key) => { setAt(String(key)); setSeen((was) => new Set(was).add(String(key))); }}>
        {left.filter((one) => one.day === day).map((one) => {
          const news = one.news && !seen.has(one.id);
          return (
            <ListRow key={one.id} id={one.id} textValue={`${one.name}, ${one.why}, ${one.at}${news ? ", new" : ""}`} data-two="" data-news={news || undefined} current={at === one.id} data-stacked={(narrow && one.way !== undefined) || undefined} style={{ "--way": `${wayWidth}px` } as React.CSSProperties}>
              {one.who !== undefined ? <Mark who={one.who} state={one.state} theme={theme} /> : <span className="sign" data-wrong={one.wrong || undefined}><CircleAlert aria-hidden="true" /></span>}
              <span className="two"><span>{one.name}</span><span className="why">{one.why}</span></span>
              <span className="at">{one.at}</span>
              <span className="way">
                {one.way !== undefined && <Button size="sm" excludeFromTabOrder onPress={() => setSeen((was) => new Set(was).add(one.id))}>{one.way}</Button>}
                <IconButton size="sm" variant="ghost" excludeFromTabOrder aria-label={`Dismiss ${one.name}`} icon={<X aria-hidden="true" />} onPress={() => setGone((was) => new Set(was).add(one.id))} />
              </span>
            </ListRow>
          );
        })}
      </List>
    </div>
  ))}</Column>;
}

function Updates() {
  return (
    <div className="bench">
      <Today scene="right-updates" x={1137} y={40} width={251} height={540} />
      <TwoLines title="Updates" says="New, 251 px" width={251} height={540} label="Updates" lines={data.updates} wayWidth={28} />
      <TwoLines title="Updates" says="New, 320 px" width={320} height={540} label="Updates, wide" lines={data.updates} wayWidth={28} />
    </div>
  );
}

function Notices() {
  return (
    <div className="bench">
      <Today scene="panel-notices" x={756} y={588} width={632} height={280} />
      <TwoLines title="Notices" says="New, 251 px" width={251} height={400} label="Notices" lines={data.notices} wayWidth={96} narrow />
      <TwoLines title="Notices" says="New, 400 px" width={400} height={400} label="Notices, wide" lines={data.notices} wayWidth={116} />
    </div>
  );
}

function Files() {
  return (
    <div className="bench">
      <Today scene="left-explorer" x={116} y={40} width={201} height={540} />
      <Column title="Explorer" says="New, 201 px, rows of 24" width={201} height={540}><Rows nodes={data.short(data.files)} folded={["design-kit", "parcel-api", "storefront"]} files acts={undefined} /></Column>
      <Column title="Explorer" says="New, 260 px" width={260} height={540}><Rows nodes={data.files} folded={["design-kit", "parcel-api", "storefront"]} files acts={undefined} /></Column>
    </div>
  );
}

function Many() {
  const nodes = useMemo(() => data.many(), []);
  const whole = asked.get("drawn") === "all";
  return (
    <div className="bench">
      <Column title="Chats" count={520} says={`520 chats, ${whole ? "all drawn" : "only those in sight drawn"}`} width={260} scrolls={whole}>
        <Rows nodes={nodes} inPart={!whole} className={whole ? undefined : "many-tree"} />
      </Column>
      <p className="bench-note">Scroll it, hold ↓, type a name. The bar's Drawn switch draws all 520 instead.</p>
    </div>
  );
}

const VIEWS: Record<string, [says: string, draw: () => ReactNode]> = {
  chats: ["Chats: press, fold, drag", Chats], choices: ["Four ways to say state and fold", Choices], states: ["Nine states, long names", States],
  updates: ["Updates", Updates], notices: ["Notices", Notices], files: ["Explorer", Files], many: ["520 chats", Many],
};

fetchFacesWith(async (asset) => {
  const { default: faces } = await import("virtual:purlis-faces");
  const said = faces[asset];
  return said === undefined ? undefined : Uint8Array.from(atob(said), (one) => one.charCodeAt(0)).buffer;
});
drawIn(theme);
// Menus are drawn at the end of the page, so the page is calm too; "Today" is a page of its own.
setCalm(true, look);
await facesLoaded();
const Drawn = (VIEWS[view] ?? VIEWS.chats)[1];
createRoot(document.querySelector("#rows")!).render(<Drawn />);
bar([
  { key: "view", says: "Show", options: Object.entries(VIEWS).map(([key, [says]]) => [key, says] as const) },
  LOOK_SWITCH,
  { key: "state", says: "State", options: [["mark", "in the mark"], ["end", "at the row's end"]] },
  { key: "chevron", says: "Chevron", options: [["hover", "on hover"], ["always", "always"]] },
  ...(view === "many" ? [{ key: "drawn", says: "Drawn", options: [["sight", "in sight"], ["all", "all 520"]] as const }] : []),
]);
