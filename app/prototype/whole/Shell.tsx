// PROTOTYPE (#10905), throwaway: never merged. The window round the work: title bar, rail, both
// sides and the status bar, with the keys that move between them.
import { flushSync } from "react-dom";
import { useKeeps } from "../one/keeps";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { CircleStop, Hand, Play, RotateCcw } from "lucide-react";
import { COLOURS, PROJECTS, WORKSPACES } from "../world";
import { Button } from "../../src/ui/button/Button";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";
import { hueIn, type Theme } from "../../src/theme/theme";
import { tinted } from "../calm/themes";
import { asksOf, ends, get, pressView, running, wouldStop, say, set, showAsks, showSave, stopAll, wsOf, type Side, type S, onFoot } from "./store";
import { Result } from "../notices/Panes";
import { pressStop } from "./dialogs";
import { Palette } from "./Palette";
import { TypedIn } from "../one/homes";
import { ViewIn } from "./views";
import { Work } from "./Work";
import { ChatCards, handSays, HandTip } from "./two";
import { pickOf, useAway } from "./pick";
import { Details, useNames } from "./quiet";
import { useGlide } from "../one/glide";
import { End, Parts } from "./ends";
import { ProjectIcon } from "./projects";
import { Root, Title, Workspaces } from "./workspaces";
import { useStops, useWindowKeys } from "../one/keys";
import { Handle, Icon, upTo99, useAll, useLook, useSlot } from "./ui";

/** Under this height a column shows one view at a time. */
const LOW_FROM = 700;
const FIRST: Record<Side, (choices: { rail: string }) => number> = {
  left: ({ rail }) => (rail === "tiles" ? 201 : 240),
  right: ({ rail }) => (rail === "tiles" ? 276 : 280),
};
/** The second round's: narrower as the window is, down to today's own widths at 1024, and wider
 *  from 1600, where the names of chats take what the panes do not need. */
// By a slope, never by a step: two pixels less of the window are never 40 less of a column (attack 29).
// The left one takes what the pane has beyond 100 columns of code, so that names of chats stand whole.
const CODE = 788;
const rightOf = (wide: number) => (wide >= 2200 ? 360 : Math.min(280, Math.max(260, Math.round(wide / 5))));
const firstOf = (side: Side, wide: number) => side === "right" ? rightOf(wide)
  : Math.min(360, Math.max(330, Math.round(wide / 6.5)), Math.max(200, Math.min(280, Math.round(wide / 6)), wide - 108 - rightOf(wide) - CODE));
/** The work keeps this much; the bars and the gaps beside it take the rest of what no side has. */
/** Below 1400 a right side without asks gives way further, so that both sides stand at 1024. */
const leastSide = (s: S, side: Side, wide: number) => side === "right" && wide < 1400 && s.right.top !== "asks" ? 200 : firstOf(side, wide);
const WORK = 480, BARS = 108;
/** From here on both sides stand beside the work. At about 1024 one folds by itself (M, 31 December). */
const BOTH = 1100;
/** Both sides as they are drawn: one that was dragged wide gives way down to its first width, the right one before the left. */
function widthsOf(s: S, wide: number): Record<Side, number> {
  const out = (side: Side) => (s.shut[side] ? 0 : s.wide[side] || firstOf(side, wide));
  const to = { left: out("left"), right: out("right") };
  let lack = WORK + BARS + to.left + to.right - wide;
  for (const side of ["right", "left"] as const) {
    const give = Math.max(0, Math.min(lack, to[side] - leastSide(s, side, wide)));
    to[side] -= give; lack -= give;
  }
  return to;
}
export function useWide() {
  const [wide, setWide] = useState(innerWidth);
  useEffect(() => {
    const look = () => flushSync(() => setWide(innerWidth));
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
  useKeeps();
  useStops();
  useGlide();
  useRoom(wide);
  useAway();
  useNames(two && choices.card === "ask");
  ends.tall = tall;
  const own = COLOURS[WORKSPACES.indexOf(wsOf(s))];
  // The accent's rule: no workspace, no colour, or one that could be read as a state's: the theme's own.
  const colour = own && !likeAState(theme, own) ? own : null;
  const tint = choices.accent === "workspace" && colour
    ? tinted(theme, colour, ["accent.base", "accent.fill", "accent.fill-hover", "list.selected", "list.selected-edge", "focus.ring", "accent.surface"]) : {};
  return (
    <div className="w-window" data-frame={choices.frame} data-rail={choices.rail} data-buttons={choices.buttons} data-work={choices.work} data-says={choices.says} data-marks={choices.marks} data-tabs={choices.tabs} data-line={choices.line} data-joints="true" data-two={two || undefined} data-narrow={(two && wide < 1200) || undefined} {...pickOf(choices)}>
      {/* On the root, so that menus and dialogs, which hang outside the window, have the same accent. */}
      <style>{`:root { ${Object.entries(tint).map(([name, is]) => `${name}: ${is} !important;`).join(" ")} }`}</style>
      <TitleBar />
      <div className="w-body">
        <nav className="w-bar w-joined" aria-label="Project and views"><ViewIcons side="left" tall={tall} /></nav>
        <SideColumn side="left" tall={tall} />
        {slot.main ?? <Work />}
        <SideColumn side="right" tall={tall} />
        <nav className="w-bar" aria-label="Right views"><ViewIcons side="right" tall={tall} /></nav>
      </div>
      {slot.over}
      <StatusBar />
      {s.palette && <Palette key={String(s.among)} />}
      <TypedIn />
      {two && (choices.card === "hover" ? <ChatCards /> : <Details />)}
    </div>
  );
}

/** Where the work would have less than its room, one column folds to its icons, then the other; panes fold last.
 *  What folded by itself comes back with the room. A side that is opened there closes the other, and lies over the work. */
function useRoom(wide: number) {
  const s = useAll();
  const { shut, right } = s;
  // Asks open: the chats fold first for them, for what waits is answered there.
  const order: readonly Side[] = right.top === "asks" ? ["left", "right"] : ["right", "left"];
  const was = useRef(shut), at = useRef(wide);
  const itself = useRef<Side[]>([]), began = useRef(false);
  useLayoutEffect(() => {
    const had = was.current;
    if (began.current && at.current === wide && had.left === shut.left && had.right === shut.right) return;
    // Nothing comes back while the window only gets narrower.
    const grew = !began.current || wide >= at.current;
    began.current = true;
    at.current = wide;
    const fits = (to: Record<Side, boolean>) => (wide >= BOTH || to.left || to.right) && wide - BARS - (to.left ? 0 : leastSide(s, "left", wide)) - (to.right ? 0 : leastSide(s, "right", wide)) >= WORK;
    const opened = (["left", "right"] as const).find((side) => had[side] && !shut[side]);
    let next = { ...shut };
    if (opened) {
      const other: Side = opened === "left" ? "right" : "left";
      itself.current = itself.current.filter((one) => one !== opened);
      if (!fits(next) && !next[other]) { next[other] = true; itself.current.push(other); }
    } else {
      for (const side of order) if (!fits(next) && !next[side]) { next = { ...next, [side]: true }; itself.current.push(side); }
      if (grew) for (const side of [...itself.current].reverse()) { if (!next[side]) continue; /* Last out is first back: else one width gives two windows (attack 55). */ if (!fits({ ...next, [side]: false })) break; next = { ...next, [side]: false }; itself.current = itself.current.filter((one) => one !== side); }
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
let back = new AbortController();
/** A row's own menu, by its ⋯: the calm tree has no context menu of its own. */
function menuOf(on: EventTarget | null) {
  const row = (on as Element | null)?.closest?.<HTMLElement>('[role="row"], .w-todo');
  const icon = (on as Element | null)?.closest?.<HTMLElement>(".w-view-icon");
  const chip = (on as Element | null)?.closest?.<HTMLElement>(".w-ws-slot");
  // A tab has its pane's menu: it comes to the front, and the menu opens.
  const tab = (on as Element | null)?.closest?.<HTMLElement>(".w-tab");
  if (tab) {
    if (!tab.hasAttribute("data-on")) tab.querySelector("button")?.click();
    const says = tab.querySelector(".w-tab-name")?.textContent;
    setTimeout(() => [...document.querySelectorAll<HTMLElement>('button[aria-label^="More for "]')].find((one) => !one.closest(".w-ws-menu, [data-view]") && one.ariaLabel === `More for ${says}`)?.click(), 80);
    return true;
  }
  const square = (on as Element | null)?.closest?.<HTMLElement>(".w-project-now[aria-current]");
  const title = (on as Element | null)?.closest?.<HTMLElement>(".w-title-name");
  if (title) { back.abort(); back = new AbortController(); title.querySelector<HTMLElement>("button")?.click(); return true; }
  if (square) { back.abort(); back = new AbortController(); square.parentElement!.querySelector<HTMLElement>(".w-project-menu button")?.click(); return true; }
  // Anywhere on a pane that has no menu of its own: the pane's. A field keeps the system's.
  const pane = !row && !icon && !chip && !(on as Element | null)?.closest?.('input, textarea, [contenteditable="true"], a, .n-line, .n-over') && (on as Element | null)?.closest?.<HTMLElement>("[data-pane]");
  if (pane) {
    const label = `More for ${get().chats[pane.dataset.pane!]?.name}`, all = [pane, document].flatMap((where) => [...where.querySelectorAll<HTMLElement>('button[aria-label^="More for "]')]);
    const found = all.find((one) => !one.closest(".w-ws-menu, [data-view]") && one.ariaLabel === label);
    found?.click();
    return found !== undefined;
  }
  const button = (row ?? icon ?? chip)?.querySelector<HTMLElement>(row ? ".calm-more button, .one-log-more button" : icon ? ".w-end-menu button" : ".w-ws-menu button");
  // A way back that was never used, for the menu ended in a dialog, would take the keyboard out of the menu that opens now.
  back.abort(); back = new AbortController();
  const { signal } = back;
  button?.click();
  // Closed again, the keyboard is back on the row it came from, not on its button.
  // Armed only once the menu has the keyboard: by a fixed time it was armed too early on a busy Mac, and took the keyboard out of it.
  const home = () => (row ?? icon?.querySelector("button") ?? chip?.querySelector<HTMLElement>(".w-ws"))?.focus();
  const arm = (left: number) => { if (signal.aborted || left === 0) return; if (document.activeElement?.closest('[role="menu"]')) button?.addEventListener("focus", home, { once: true, signal }); else setTimeout(() => arm(left - 1), 40); };
  arm(75);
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
      <Title />
      <Root />
      <Workspaces />
      <span className="w-space" />
      {slot.saved ?? (s.saved
        ? <span className="w-saved">Project saved</span>
        : refused ? <Button variant="ghost" size="md" tooltip={asking ? undefined : "GitHub refused the push. Open its ask"} onPress={showSave}><span className="w-unsaved">Not saved</span></Button>
        : <Button variant="ghost" size="md" tooltip={two && asking ? undefined : "Two files of the project are not saved yet"} onPress={() => { set({ saved: true }); say("Saved the project"); }}>2 to save</Button>)}
      {/* The second round has it at the foot, at the other end of the window from the hand. */}
      {!two && (
        <Icon
          aria-label={s.stopped === null ? "Stop everything" : "Everything is stopped. Let chats start"}
          icon={s.stopped === null ? <CircleStop aria-hidden="true" /> : <RotateCcw aria-hidden="true" />} onPress={() => stopAll()}
        />
      )}
      {slot.hand ?? <Tooltip tip={two && asking ? "Asks, ⌘⇧I" : two ? <HandTip /> : n > 0 ? `${here} here, ${n - here} in other workspaces${s.quiet ? ". Quiet is on" : ""}` : elsewhere > 0 ? `Nothing here. ${elsewhere} in other projects` : "Nothing needs you"}>
        <button ref={button} type="button" className="w-hand" data-lit={n > 0 || undefined} data-quiet={s.quiet || undefined} aria-label={two ? handSays() : n > 0 ? `${n} need you, open Asks` : "Nothing needs you, open Asks"} onClick={showAsks}>
          <Hand aria-hidden="true" />{n > 0 && <span>{upTo99(n)}</span>}
        </button>
      </Tooltip>}
      {slot.gear}
    </header>
  );
}

// ---- The sides --------------------------------------------------------------------------------
function ViewIcons({ side, tall }: { side: Side; tall: boolean }) {
  return (
    <>
      {side === "left" && <ProjectIcon />}
      <End side={side} part="up" tall={tall} />
      <span className="w-space" />
      <End side={side} part="low" tall={tall} />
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
  const only = top ?? low!;
  const other: Side = side === "left" ? "right" : "left";
  const most = Math.max(first, Math.min(480, window_ - BARS - WORK - drawn[other]));
  const resize = (by: number, _: DOMRect, from: number) => set((now) => ({ wide: { ...now.wide, [side]: Math.min(most, Math.max(side === "right" && s.right.top === "asks" ? 260 : 180, from + (side === "left" ? by : -by))) } }));
  return (
    <div className="w-side" data-side={side} role="region" aria-label={side === "left" ? "Navigation" : "Attention"} data-over={over || undefined} style={{ inlineSize: over && (window_ < 600 || !tall && innerHeight < 472) ? window_ - 96 : wide }}>
      {ends.on ? <Parts side={side} tall={tall} view={(id, isLow) => <ViewIn key={id} side={side} id={id} low={isLow} />} /> : <ViewIn key={only} side={side} id={only} low={false} />}
      <Handle label={`Width of the ${side} column`} dir="row" at={side} now={wide} onMove={resize} onReset={() => set((now) => ({ wide: { ...now.wide, [side]: 0 } }))} />
    </div>
  );
}

function StatusBar() {
  const s = useAll();
  const inWs = running(s, true).filter((one) => one.ws === wsOf(s)).length;
  const { two, choices } = useLook();
  if (two) {
    const stopSays = s.stopped === null ? "Stops every chat, in every project. Browsers they opened close too. None starts again by itself" : "Lets chats start again. None starts by this press";
    // Its words say what it does: no tooltip, and a reader is told the rest.
    // It always means the place in front. The whole project is a press of its own, in its question and in ⌘K (70.1).
    const n = wouldStop(s, "ws").length, all = wouldStop(s, true).length;
    const stop = s.stopped === null ? (
      <button type="button" className="w-stop-all" onClick={() => pressStop("ws")} aria-label={`Stop ${n} ${n === 1 ? "chat" : "chats"} in ${wsOf(s)}`}><CircleStop aria-hidden="true" />Stop {n}<span className="w-stop-where">in {wsOf(s)}</span></button>
    ) : (
      <button type="button" className="w-stop-all" data-stopped="" aria-description={stopSays} onClick={() => stopAll()}><Play aria-hidden="true" />Stopped. Let chats start</button>
    );
    return (
      <footer className="w-status" aria-label="Status">
                {n === 0 && s.stopped === null ? null : choices.card === "ask" ? stop : <Tooltip tip={stopSays}>{stop}</Tooltip>}
        <span role="status" className="w-stopped">{s.stopped !== null && `${s.stopped.length} ${s.stopped.length === 1 ? "chat is" : "chats are"} stopped, ${s.stoppedHere === null ? "in every project" : `all of ${s.stoppedWs ?? PROJECTS[s.stoppedHere]}`}. No chat starts there until you let them.`}</span>
        {s.stopped === null && n === 0 && <span>No chat is working in {all === 0 ? PROJECTS[s.project] : wsOf(s)}</span>}
        {/* A tab of one pane has no room for both, so what can be undone stands here with its Undo, side by side (143). */}
        {onFoot(s, s.result) && <Result />}
        <span className="w-space" />
      </footer>
    );
  }
  return (
    <footer className="w-status" aria-label="Status">
      <span>{s.stopped !== null ? "Everything is stopped" : inWs === 0 ? "No chat is working" : inWs === 1 ? "1 chat running" : `${inWs} chats running`}</span>
      <span className="w-space" />
      <button type="button" onClick={() => s.right.top !== "notices" && s.right.low !== "notices" && pressView("right", "notices")}>Notices</button>
    </footer>
  );
}
