// PROTOTYPE (#10905), throwaway: never merged. The window round the work: title bar, rail, both
// sides and the status bar, with the keys that move between them.
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { ChevronDown, CircleStop, Ellipsis, Hand, House, Play, Plus, RotateCcw } from "lucide-react";
import { COLOURS, PROJECTS, WORKSPACES } from "../world";
import { Button } from "../../src/ui/button/Button";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { hueIn, type Theme } from "../../src/theme/theme";
import { tinted } from "../calm/themes";
import { asksOf, ends, projectsOf, pressView, running, say, set, showAsks, showSave, stopAll, workspacesOf, wsOf, type Side, type S } from "./store";
import { Palette } from "./Palette";
import { ViewIn, viewOf, VIEWS } from "./views";
import { Work } from "./Work";
import { ChatCards, handSays, HandTip } from "./two";
import { pickOf, useAway } from "./pick";
import { Details, useNames } from "./quiet";
import { End, Parts } from "./ends";
import { useStops, useWindowKeys } from "../one/keys";
import { Handle, Icon, More, nine, upTo99, useAll, useLook, useSlot } from "./ui";

/** Under this height a column shows one view at a time. */
const LOW_FROM = 700;
const FIRST: Record<Side, (choices: { rail: string }) => number> = {
  left: ({ rail }) => (rail === "tiles" ? 201 : 240),
  right: ({ rail }) => (rail === "tiles" ? 276 : 280),
};
/** The second round's: narrower as the window is, down to today's own widths at 1024, and wider
 *  from 1600, where the names of chats take what the panes do not need. */
const firstOf = (side: Side, wide: number) => wide >= 2200 ? 360 : side === "left" ? (wide < 1400 ? 200 : wide < 1600 ? 240 : 280) : wide < 1200 ? 178 : wide < 1400 ? 251 : 280;
/** The work keeps this much; the bars and the gaps beside it take the rest of what no side has. */
const WORK = 480, BARS = 108;
/** Both sides as they are drawn: one that was dragged wide gives way down to its first width, the right one before the left. */
function widthsOf(s: S, wide: number): Record<Side, number> {
  const out = (side: Side) => (s.shut[side] ? 0 : s.wide[side] || firstOf(side, wide));
  const to = { left: out("left"), right: out("right") };
  let lack = WORK + BARS + to.left + to.right - wide;
  for (const side of ["right", "left"] as const) {
    const give = Math.max(0, Math.min(lack, to[side] - firstOf(side, wide)));
    to[side] -= give; lack -= give;
  }
  return to;
}
export function useWide() {
  const [wide, setWide] = useState(innerWidth);
  useEffect(() => {
    const look = () => setWide(innerWidth);
    addEventListener("resize", look);
    return () => removeEventListener("resize", look);
  }, []);
  return wide;
}

/** Within 25 degrees of "needs you", "failed" or "stuck". The workspace's own dot keeps its colour. */
const likeAState = (theme: Theme, colour: string) => {
  const hue = hueIn(theme, colour);
  return hue !== undefined && (["needs-you.base", "state.failed", "state.unreadable"] as const).some((one) => {
    const its = hueIn(theme, String(theme.values[one]));
    return its !== undefined && Math.abs(((hue - its + 540) % 360) - 180) < 25;
  });
};

export function Shell() {
  const s = useAll();
  const { choices, theme, two } = useLook();
  const wide = useWide();
  const tall = useTall();
  const slot = useSlot();
  useKeys();
  useWindowKeys();
  useStops();
  useRoom(wide);
  useAway();
  useNames(two && choices.card === "ask");
  ends.tall = tall;
  const joined = choices.rail === "joined";
  const own = COLOURS[WORKSPACES.indexOf(wsOf(s))];
  // The accent's rule: no workspace, no colour, or one that could be read as a state's: the theme's own.
  const colour = own && !likeAState(theme, own) ? own : null;
  const tint = choices.accent === "workspace" && s.project === 0 && colour
    ? tinted(theme, colour, ["accent.base", "accent.fill", "accent.fill-hover", "list.selected", "list.selected-edge", "focus.ring", "accent.surface"]) : {};
  return (
    <div className="w-window" data-frame={choices.frame} data-rail={choices.rail} data-buttons={choices.buttons} data-work={choices.work} data-says={choices.says} data-marks={choices.marks} data-tabs={choices.tabs} data-line={choices.line} data-joints={choices.tabs !== "as" || undefined} data-two={two || undefined} data-narrow={(two && wide < 1200) || undefined} {...pickOf(choices)} data-foot={choices.foot}>
      {/* On the root, so that menus and dialogs, which hang outside the window, have the same accent. */}
      <style>{`:root { ${Object.entries(tint).map(([name, is]) => `${name}: ${is} !important;`).join(" ")} }`}</style>
      <TitleBar />
      <div className="w-body">
        {joined ? <nav className="w-bar w-joined" aria-label="Projects and views"><ViewIcons side="left" tall={tall} projects={!s.noRail && <Projects />} /></nav> : <>{!s.noRail && <Rail />}<nav className="w-bar" aria-label="Left views"><ViewIcons side="left" tall={tall} /></nav></>}
        <SideColumn side="left" tall={tall} />
        {slot.main ?? <Work />}
        <SideColumn side="right" tall={tall} />
        <nav className="w-bar" aria-label="Right views"><ViewIcons side="right" tall={tall} /></nav>
      </div>
      {slot.over}
      <StatusBar />
      {s.palette && <Palette />}
      {two && (choices.card === "hover" ? <ChatCards /> : <Details />)}
    </div>
  );
}

/** Where the work would have less than its room, the right column folds to its icons first, then the left; panes fold last.
 *  What folded by itself comes back with the room. A side that is opened there closes the other, and lies over the work. */
function useRoom(wide: number) {
  const { shut } = useAll();
  const was = useRef(shut);
  const itself = useRef<Side[]>([]);
  useLayoutEffect(() => {
    const had = was.current;
    const fits = (to: Record<Side, boolean>) => wide - BARS - (to.left ? 0 : firstOf("left", wide)) - (to.right ? 0 : firstOf("right", wide)) >= WORK;
    const opened = (["left", "right"] as const).find((side) => had[side] && !shut[side]);
    let next = { ...shut };
    if (opened) {
      const other: Side = opened === "left" ? "right" : "left";
      itself.current = itself.current.filter((one) => one !== opened);
      if (!fits(next) && !next[other]) { next[other] = true; itself.current.push(other); }
    } else {
      for (const side of ["right", "left"] as const) if (!fits(next) && !next[side]) { next = { ...next, [side]: true }; itself.current.push(side); }
      for (const side of ["left", "right"] as const) if (itself.current.includes(side) && next[side] && fits({ ...next, [side]: false })) { next = { ...next, [side]: false }; itself.current = itself.current.filter((one) => one !== side); }
    }
    was.current = next;
    if (next.left !== shut.left || next.right !== shut.right) set({ shut: next });
  }, [wide, shut]);
}

function useTall() {
  const [tall, setTall] = useState(innerHeight - 72 >= LOW_FROM);
  useEffect(() => {
    const look = () => setTall(innerHeight - 72 >= LOW_FROM);
    addEventListener("resize", look);
    return () => removeEventListener("resize", look);
  }, []);
  return tall;
}

/** ⇧F10 and the right button. Every other key is in `one/keys.tsx`. */
function useKeys() {
  useEffect(() => {
    const down = (event: KeyboardEvent) => {
      if ((event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) && menuOf(event.target)) event.preventDefault();
    };
    const right = (event: MouseEvent) => { if (menuOf(event.target)) event.preventDefault(); };
    addEventListener("keydown", down);
    addEventListener("contextmenu", right);
    return () => { removeEventListener("keydown", down); removeEventListener("contextmenu", right); };
  }, []);
}
/** A row's own menu, by its ⋯: the calm tree has no context menu of its own. */
function menuOf(on: EventTarget | null) {
  const row = (on as Element | null)?.closest?.<HTMLElement>('[role="row"]');
  const icon = (on as Element | null)?.closest?.<HTMLElement>(".w-view-icon");
  const button = (row ?? icon)?.querySelector<HTMLElement>(row ? ".calm-more button" : ".w-end-menu button");
  button?.click();
  // Closed again, the keyboard is back on the row it came from, not on its button.
  setTimeout(() => button?.addEventListener("focus", () => (row ?? icon?.querySelector("button"))?.focus(), { once: true }), 150);
  return button != null;
}

// ---- The title bar ----------------------------------------------------------------------------
function TitleBar() {
  const s = useAll();
  const waiting = asksOf(s, "project");
  const here = asksOf(s, "workspace").length;
  const button = useRef<HTMLButtonElement>(null);
  const was = useRef(waiting.length);
  // Something new needs you: three small hops, never while Quiet.
  useEffect(() => {
    if (waiting.length > was.current && !s.quiet && !matchMedia("(prefers-reduced-motion: reduce)").matches)
      button.current?.querySelector("svg")?.animate(
        [{ transform: "none" }, { transform: "translateY(-4px)", offset: 0.17 }, { transform: "none", offset: 0.33 }, { transform: "translateY(-3px)", offset: 0.5 }, { transform: "none", offset: 0.67 }, { transform: "translateY(-1px)", offset: 0.83 }, { transform: "none" }],
        { duration: 900, easing: "ease-in-out" },
      );
    was.current = waiting.length;
  }, [waiting.length, s.quiet]);
  const { choices, two } = useLook();
  const asking = choices.card === "ask";
  const slot = useSlot();
  const n = waiting.length;
  const refused = waiting.some((one) => one.kind === "save");
  const elsewhere = s.asks.length - n;
  return (
    <header className="title-bar w-title" data-tips={two ? "below" : undefined}>
      <Icon aria-label={`${PROJECTS[s.project]}: overview`} icon={<House aria-hidden="true" />} onPress={() => say("The project's overview is not drawn here")} />
      <span className="w-project">{PROJECTS[s.project]}</span>
      <Workspaces />
      <span className="w-space" />
      {slot.saved ?? (s.saved
        ? <span className="w-saved">Saved</span>
        : refused ? <Button variant="ghost" size="md" tooltip={asking ? undefined : "The forge refused the push. Open its ask"} onPress={showSave}><span className="w-unsaved">Not saved</span></Button>
        : <Button variant="ghost" size="md" tooltip={two && asking ? undefined : "Two files of the project are not saved yet"} onPress={() => { set({ saved: true }); say("Saved the project"); }}>2 to save</Button>)}
      {/* The second round has it at the foot, at the other end of the window from the hand. */}
      {!two && (
        <Icon
          aria-label={s.stopped === null ? "Stop everything" : "Everything is stopped. Start again"}
          icon={s.stopped === null ? <CircleStop aria-hidden="true" /> : <RotateCcw aria-hidden="true" />} onPress={() => stopAll()}
        />
      )}
      {slot.hand ?? <Tooltip tip={two && asking ? "Asks, ⌘⇧I" : two ? <HandTip /> : n > 0 ? `${here} here, ${n - here} in other workspaces${s.quiet ? ". Quiet is on" : ""}` : elsewhere > 0 ? `Nothing here. ${elsewhere} in other projects` : "Nothing needs you"}>
        <button ref={button} type="button" className="w-hand" data-lit={n > 0 || undefined} data-quiet={s.quiet || undefined} aria-label={two ? handSays() : n > 0 ? `${n} need you, open Asks` : "Nothing needs you, open Asks"} onClick={showAsks}>
          <Hand aria-hidden="true" />{n > 0 && <span>{choices.count === "true" ? upTo99(n) : nine(n)}</span>}
        </button>
      </Tooltip>}
      {slot.gear}
    </header>
  );
}

/** The workspaces that fit, then the rest in a menu. The one in front always shows. */
function Workspaces() {
  const s = useAll();
  const { theme, two } = useLook();
  const all = workspacesOf(s);
  const front = wsOf(s);
  const box = useRef<HTMLDivElement>(null);
  const [fits, setFits] = useState(all.length);
  useLayoutEffect(() => {
    const look = () => {
      const room = box.current!.clientWidth - 84;
      let used = 0;
      let many = 0;
      for (const one of all) {
        used += Math.min(184, 34 + one.length * 7.1);
        if (used > room) break;
        many += 1;
      }
      setFits(Math.max(1, many));
    };
    look();
    const seen = new ResizeObserver(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, [all.join()]);
  const at = all.indexOf(front);
  const shown = all.length <= fits || at < fits ? all.slice(0, fits) : [...all.slice(0, fits - 1), front];
  const rest = all.filter((one) => !shown.includes(one));
  const go = (one: string) => set((now) => ({ ws: { ...now.ws, [now.project]: one }, openAsk: null }));
  return (
    <div className="w-workspaces" ref={box} role="group" aria-label="Workspaces">
      {shown.map((one) => (
        <button key={one} type="button" className="w-ws" aria-current={one === front || undefined} onClick={() => go(one)} title={one.length > 20 && !two ? one : undefined}>
          <i style={tinted(theme, COLOURS[WORKSPACES.indexOf(one)] ?? "purple", ["accent.base"]) as CSSProperties} data-none={COLOURS[WORKSPACES.indexOf(one)] === null || undefined} />
          <span>{one}</span>
        </button>
      ))}
      {rest.length > 0 && (
        <More label={`${rest.length} more workspaces`} className="w-rest-tabs" icon={<><span>{rest.length} more</span><ChevronDown aria-hidden="true" /></>} groups={[{ rows: rest.map((one) => ({ id: one, says: `${one}`, act: () => go(one) })) }]} />
      )}
    </div>
  );
}

// ---- The rail ---------------------------------------------------------------------------------
function Rail() {
  return <nav className="w-rail" aria-label="Projects"><div className="w-rail-in"><Projects /></div></nav>;
}
const initials = (name: string) => (name.includes("-") ? name.split("-").filter((one) => one !== "the").slice(0, 2).map((one) => one[0]).join("") : name[0]).toUpperCase();
/** A project's own colour, for the foot on trial. */
const OWN = ["blue", "green", "orange", "purple", "pink"];
function Projects() {
  const s = useAll();
  const { choices, theme } = useLook();
  const slim = choices.rail === "slim";
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => { list.current?.querySelector("[aria-current]")?.scrollIntoView({ block: "nearest" }); }, [s.project]);
  const add = <Icon aria-label="Open a project" icon={<Plus aria-hidden="true" />} onPress={() => say("Opening a project is not drawn here")} />;
  if (ends.on) return <><div className="w-projects" role="group" aria-label="Projects" ref={list}>{tiles()}</div>{add}<span className="w-space" /></>;
  return (
    <>
      {tiles()}
      {slim
        ? <button type="button" className="w-project-tile" aria-label="Open a project" onClick={() => say("Opening a project is not drawn here")}><span className="w-tile w-add"><Plus aria-hidden="true" /></span><span className="w-tile-name">Open a project</span></button>
        : add}
    </>
  );
  function tiles() {
    return projectsOf(s).map((name, at) => {
        const waits = s.asks.filter((one) => one.project === at).length;
        const front = at === s.project;
        const tile = (
          <button key={name} type="button" className="w-project-tile" aria-current={front || undefined} aria-label={waits && !front ? `${name}, ${waits} need you` : name} onClick={() => set({ project: at, openAsk: null })}>
            <span className="w-tile" data-initials={initials(name)} style={choices.foot === "own" ? { "--own": tinted(theme, OWN[at % OWN.length], ["accent.base"])["--accent-base"] } as CSSProperties : undefined} />
            {waits > 0 && !front && <b>{nine(waits)}</b>}
            {slim && <span className="w-tile-name">{name}</span>}
          </button>
        );
        return slim ? tile : <Tooltip key={name} tip={waits && !front ? `${name}: ${waits} need you` : name}>{tile}</Tooltip>;
      });
  }
}

// ---- The sides --------------------------------------------------------------------------------
function ViewIcons({ side, tall, projects }: { side: Side; tall: boolean; projects?: ReactNode }) {
  const s = useAll();
  const { two, choices } = useLook();
  if (ends.on) return (
    <>
      <End side={side} part="up" tall={tall} />
      {projects ? <><hr />{projects}</> : <span className="w-space" />}
      {choices.low === "ends" && <End side={side} part="low" tall={tall} />}
    </>
  );
  const shown = s.covered ? [] : [s[side].top, s[side].low];
  const mine = VIEWS.filter((one) => one.side === side);
  const more = mine.filter((one) => one.more);
  return (
    <>
      {mine.filter((one) => !one.more).map((one) => (
        <span key={one.id} className="w-view-icon" data-on={shown.includes(one.id) || undefined}>
          <Icon aria-label={one.name} aria-pressed={shown.includes(one.id)} icon={one.icon} onPress={() => pressView(side, one.id)} />
          {/* Went wrong, and out of sight: a save the forge refused. */}
          {one.id === "notices" && s.size.noise && !s.saved && !two && !shown.includes("notices") && <b className="w-dot" />}
        </span>
      ))}
      {more.length > 0 && (
        <span className="w-view-icon" data-on={more.some((one) => shown.includes(one.id)) || undefined}>
          <More label="More views" icon={<Ellipsis aria-hidden="true" />} groups={[{ rows: more.map((one) => ({ id: one.id, says: one.name, act: () => pressView(side, one.id) })) }]} />
        </span>
      )}
      {projects && <><hr />{projects}</>}
    </>
  );
}
function SideColumn({ side, tall }: { side: Side; tall: boolean }) {
  const s = useAll();
  const { choices, two } = useLook();
  const window_ = useWide();
  const { top, low } = s[side];
  if ((top === null && low === null) || (ends.on && s.shut[side])) return null;
  const first = two ? firstOf(side, window_) : FIRST[side](choices);
  const drawn = widthsOf(s, window_);
  const wide = two ? drawn[side] : s.wide[side] || first;
  // No room beside the work: it lies over it, and below 600 it is the one thing there is.
  const over = two && window_ - BARS - wide < WORK;
  const both = tall && top !== null && low !== null;
  const only = top ?? low!;
  const other: Side = side === "left" ? "right" : "left";
  const most = Math.max(first, Math.min(480, window_ - BARS - WORK - drawn[other]));
  const resize = (by: number) => set((now) => ({ wide: { ...now.wide, [side]: Math.min(most, Math.max(two ? Math.min(180, first) : 180, wide + (side === "left" ? by : -by))) } }));
  return (
    <div className="w-side" data-side={side} role="region" aria-label={side === "left" ? "Navigation" : "Attention"} data-over={over || undefined} style={{ inlineSize: over && window_ < 600 ? window_ - 96 : wide }}>
      {ends.on ? <Parts side={side} tall={tall} view={(id, isLow) => <ViewIn key={id} side={side} id={id} low={isLow} />} /> : <ViewIn key={only} side={side} id={only} low={false} />}
      {!ends.on && both && (
        <>
          <Handle label={`Between ${viewOf(top).name} and ${viewOf(low).name}`} dir="column" at="low" now={s.low[side] * 100} onReset={() => set((now) => ({ low: { ...now.low, [side]: 0.34 } }))} onMove={(by, box) => set((now) => ({ low: { ...now.low, [side]: Math.min(0.7, Math.max(0.15, now.low[side] - by / box.height)) } }))} />
          <div className="w-lower" style={{ flexBasis: `${s.low[side] * 100}%` }}><ViewIn key={low} side={side} id={low} low /></div>
        </>
      )}
      <Handle label={`Width of the ${side} column`} dir="row" at={side} now={wide} onMove={resize} onReset={() => set((now) => ({ wide: { ...now.wide, [side]: 0 } }))} />
    </div>
  );
}

function StatusBar() {
  const s = useAll();
  const inWs = running(s, true).filter((one) => one.ws === wsOf(s)).length;
  const { two, choices } = useLook();
  if (two) {
    const stopSays = s.stopped === null ? "Stops every chat, in every project. You can start them again" : "Lets every chat go on where it stopped";
    // Its words say what it does: no tooltip, and a reader is told the rest.
    const every = running(s, false);
    const all = running(s, true).length;
    const many = new Set(every.map((one) => one.project)).size;
    // What it would stop is said before the press, and the first row is what the words beside it name.
    const stop = s.stopped === null ? (
      <button type="button" className="w-stop-all" onClick={() => stopAll(inWs > 0 ? "ws" : true)} aria-label={`Stop ${inWs || all} running in ${inWs > 0 ? wsOf(s) : PROJECTS[s.project]}`}><CircleStop aria-hidden="true" />Stop {inWs || all}</button>
    ) : (
      <button type="button" className="w-stop-all" data-stopped="" aria-description={stopSays} onClick={() => stopAll()}><Play aria-hidden="true" />Stopped · Start again</button>
    );
    return (
      <footer className="w-status" aria-label="Status">
        {/* No question (ADR 0071): nothing is lost, and one press starts them again. */}
        {all === 0 && s.stopped === null ? null : choices.card === "ask" ? stop : <Tooltip tip={stopSays}>{stop}</Tooltip>}
        <span role="status" className="w-stopped">{s.stopped !== null && `${s.stopped.length} ${s.stopped.length === 1 ? "chat is" : "chats are"} stopped, ${s.stoppedHere === null ? "in every project" : `all of ${s.stoppedWs ?? PROJECTS[s.stoppedHere]}`}. No chat starts there until you start again.`}</span>
        <span hidden={s.stopped !== null}>{all === 0 ? `No chat is running in ${PROJECTS[s.project]}` : `running in ${inWs > 0 ? wsOf(s) : PROJECTS[s.project]}`}</span>
        {s.stopped === null && every.length > (inWs || all) && (
          <More label={`${inWs > 0 && all > inWs ? `${all} in ${PROJECTS[s.project]}` : `${every.length} in all`}. Stop more`} className="w-rest-tabs w-stop-some" icon={<span>{inWs > 0 && all > inWs ? `${all} in ${PROJECTS[s.project]}` : `${every.length} in all`}</span>} groups={[{ rows: [
            ...(inWs > 0 && all > inWs ? [{ id: "here", says: `Stop ${PROJECTS[s.project]}: ${all} chats`, act: () => stopAll(true) }] : []),
            ...(many > 1 ? [{ id: "all", says: `Stop everything: ${every.length} chats in ${many} projects`, act: () => stopAll() }] : []),
          ] }]} />
        )}
        <span className="w-space" />
      </footer>
    );
  }
  return (
    <footer className="w-status" aria-label="Status">
      <span>{s.stopped !== null ? "Everything is stopped" : inWs === 0 ? "No chat is running" : inWs === 1 ? "1 chat running" : `${inWs} chats running`}</span>
      <span className="w-space" />
      <button type="button" onClick={() => s.right.top !== "notices" && s.right.low !== "notices" && pressView("right", "notices")}>Notices</button>
    </footer>
  );
}
