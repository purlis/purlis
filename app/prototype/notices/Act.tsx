// PROTOTYPE (#10907), throwaway: never merged. A button whose press is answered in the next frame and
// stays answered until its work ends (#10903). It never changes its width: both of its words lie in
// one cell, and the mark stands in the room before them.
import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { Button, type ButtonProps } from "../../src/ui/button/Button";
import { drawnAt, act, put, useQ, wait, type Ask } from "./queue";
export { wait };
import { switches } from "./switches";

/** A mark that came stays at least this long. What came back, and the next press, never wait for it. */
export const LEAST = 1000;
/** One card, dialog or foot: while one of its buttons works, the others are off. */
const Together = createContext<{ busy: boolean; set: (on: boolean) => void }>({ busy: false, set: () => undefined });
export function OneAtATime({ children }: { children: ReactNode }) {
  const [busy, set] = useState(false);
  return <Together.Provider value={{ busy, set }}>{children}</Together.Provider>;
}

export const reduced = () => document.documentElement.dataset.motion === "reduced" || matchMedia("(prefers-reduced-motion: reduce)").matches;
/** At work. Moved by script, since the window's one switch for reduced motion stops every
 *  animation of a stylesheet: reduced, this mark alone breathes, in opacity. */
export function Busy() {
  const mark = useRef<HTMLElement>(null);
  useEffect(() => {
    const move = reduced() ? mark.current!.animate([{ opacity: 1 }, { opacity: 0.35 }], { duration: 800, iterations: Infinity, direction: "alternate", easing: "ease-in-out" })
      : mark.current!.animate([{ transform: "rotate(0)" }, { transform: "rotate(1turn)" }], { duration: 1600, iterations: Infinity });
    return () => move.cancel();
  }, []);
  return <i ref={mark} className="n-mark" aria-hidden="true" />;
}

/** `tail`: its work is over and said, and the button can be pressed; only the mark ends its second. */
type Phase = "rest" | "held" | "marked" | "tail";
export type ActProps = Omit<ButtonProps, "onPress" | "pending" | "pendingSays" | "children"> & {
  says: string;
  /** The same act, under way. */
  working?: string;
  /** Resolves with what was refused, or nothing. */
  work: () => Promise<string | void> | void;
  onRefused?: (why: string) => void;
  /** After how long the mark comes; the bar's switch when left out. */
  after?: number;
  onPhase?: (phase: Phase) => void;
  counts?: boolean;
};
export function Act({ says, working = says, work, onRefused, after, onPhase, counts = true, unavailable, icon, ...rest }: ActProps) {
  const [phase, setPhase] = useState<Phase>("rest");
  const out = useRef(false);
  const alive = useRef(true);
  const marker = useRef(0);
  const tail = useRef(0);
  const markedAt = useRef(0);
  const together = useContext(Together);
  useEffect(() => {
    alive.current = true;
    return () => { alive.current = false; clearTimeout(marker.current); clearTimeout(tail.current); };
  }, []);
  const to = (next: Phase) => {
    if (!alive.current) return;
    if (next === "marked" && markedAt.current === 0) markedAt.current = performance.now();
    if (next === "rest") markedAt.current = 0;
    setPhase(next);
    onPhase?.(next);
  };
  const press = async () => {
    // A second press starts nothing, and is answered: the mark shows now.
    if (out.current) return to("marked");
    if (counts) put((s) => ({ presses: s.presses + 1 }));
    const made = work();
    if (!(made instanceof Promise)) return;
    out.current = true;
    clearTimeout(tail.current);
    markedAt.current = 0;
    to("held");
    together.set(true);
    marker.current = window.setTimeout(() => to("marked"), after ?? Number(switches.after));
    let why: string | void;
    try { why = await made; } catch (error) { why = String(error); }
    clearTimeout(marker.current);
    out.current = false;
    if (!alive.current) return;
    together.set(false);
    if (why) onRefused?.(why);
    const left = markedAt.current === 0 ? 0 : LEAST - (performance.now() - markedAt.current);
    if (left <= 0) return to("rest");
    to("tail");
    tail.current = window.setTimeout(() => to("rest"), left);
  };
  return <Drawn {...rest} phase={phase} says={says} working={working} icon={icon} unavailable={unavailable || (together.busy && phase === "rest")} onPress={() => void press()} />;
}
function Drawn({ phase, says, working, icon, ...rest }: ButtonProps & { phase: Phase; says: string; working: string }) {
  const said = phase === "marked" ? working : says;
  return (
    <Button
      {...rest}
      icon={icon && (phase === "marked" || phase === "tail" ? <Busy /> : icon)}
      data-act="" data-same={working === says || undefined} data-phase={phase} aria-busy={phase === "held" || phase === "marked" || undefined}
    >
      <span className="n-words">
        <span>{(phase === "marked" || phase === "tail") && !icon && <Busy />}{said}</span>
        <span aria-hidden="true" data-kept={says} />
        <span aria-hidden="true" data-kept={working} data-marked={(!icon && working !== says) || undefined} />
      </span>
    </Button>
  );
}

/** Held in the next frame, marked after a moment, by when the work began: so a place that is drawn
 *  while it runs shows it as far along as the one it was pressed in. */
export function usePhase(since: number | undefined): Phase {
  const [, again] = useState(0);
  const after = Number(switches.after);
  const left = since === undefined ? 0 : after - (performance.now() - since);
  useEffect(() => {
    if (since === undefined || left <= 0) return undefined;
    const timer = setTimeout(() => again((n) => n + 1), left);
    return () => clearTimeout(timer);
  });
  return since === undefined ? "rest" : left > 0 ? "held" : "marked";
}
/** The mark of a work of this ask that is over, until its second is full; and which press it was. */
export function useSign(id: string) {
  const sign = useQ().signs[id];
  const [, again] = useState(0);
  const left = sign === undefined ? 0 : sign.until - performance.now();
  useEffect(() => {
    if (left <= 0) return undefined;
    const timer = setTimeout(() => again((n) => n + 1), left);
    return () => clearTimeout(timer);
  });
  return left > 0 ? sign!.act : undefined;
}
/** One answer of one ask. Its work is the ask's, so every place that shows the ask shows it. */
export function AskAct({ ask, name, says, working = says, done, job, press, unavailable, ...rest }: Omit<ButtonProps, "onPress" | "pending" | "pendingSays" | "children"> & {
  ask: Ask; name: string; says: string; working?: string; done?: string; job?: () => Promise<string | void>;
  /** Its own way to start, for a yes. */
  press?: () => unknown;
}) {
  const work = useQ().works[ask.id];
  const now = usePhase(work?.act === name ? work.since : undefined);
  useEffect(() => { if (now === "marked") requestAnimationFrame(() => { drawnAt[ask.id] ??= performance.now(); }); }, [now, ask.id]);
  const sign = useSign(ask.id);
  const phase = now === "rest" && work === undefined && sign === name ? "tail" : now;
  return (
    <Drawn
      {...rest} data-work={work?.act === name || undefined} phase={phase} says={says} working={working}
      unavailable={unavailable || (work !== undefined && phase === "rest")}
      onPress={() => void (work === undefined && (press ? press() : act(ask, name, working, done ?? says, job ?? (() => wait(90)))))}
    />
  );
}
/** How far a slow one is: its seconds from the second one, its step and a way to stop from the tenth. */
export function useFar(ask: Ask) {
  const work = useQ().works[ask.id];
  const [, tick] = useState(0);
  useEffect(() => {
    if (!work) return undefined;
    const timer = setInterval(() => tick((n) => n + 1), 250);
    return () => clearInterval(timer);
  }, [work]);
  if (!work) return undefined;
  const s = Math.floor((performance.now() - work.since) / 1000);
  const step = [...(work.steps ?? [])].reverse().find(([from]) => s >= from)?.[1];
  return { work, s, says: s < 2 ? "" : step ? `${step}, ${s} s` : `${s} s`, stop: s >= 10 ? work.stop : undefined };
}
