// PROTOTYPE (#10907), throwaway: never merged. A button whose press is answered in the next frame and
// stays answered until its work ends (#10903). It never changes its width: both of its words lie in
// one cell, and the mark stands in the room before them.
import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { Button, type ButtonProps } from "../../src/ui/button/Button";
import { put } from "./queue";
import { switches } from "./switches";

export const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
/** A mark that came stays at least this long. The answer itself is never held back. */
const LEAST = 300;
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
  const as = switches.mark;
  useEffect(() => {
    const move = reduced() ? mark.current!.animate([{ opacity: 1 }, { opacity: 0.35 }], { duration: 800, iterations: Infinity, direction: "alternate", easing: "ease-in-out" })
      : as === "ring" ? mark.current!.animate([{ transform: "rotate(0)" }, { transform: "rotate(1turn)" }], { duration: 900, iterations: Infinity })
      : mark.current!.animate([{ opacity: 1 }, { opacity: 1, offset: 0.55 }, { opacity: 0.2, offset: 0.65 }, { opacity: 0.2 }], { duration: 1000, iterations: Infinity });
    return () => move.cancel();
  }, [as]);
  return <i ref={mark} className="n-mark" data-as={as} aria-hidden="true" />;
}

type Phase = "rest" | "held" | "marked";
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
  const markedAt = useRef(0);
  const together = useContext(Together);
  useEffect(() => {
    alive.current = true;
    return () => { alive.current = false; clearTimeout(marker.current); };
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
    if (left > 0) await wait(left);
    if (!out.current) to("rest");
  };
  const said = phase === "marked" ? working : says;
  return (
    <Button
      {...rest}
      icon={icon && (phase === "marked" ? <Busy /> : icon)}
      data-act="" data-same={working === says || undefined} data-phase={phase} aria-busy={phase !== "rest" || undefined}
      unavailable={unavailable || (together.busy && phase === "rest")}
      onPress={() => void press()}
    >
      <span className="n-words">
        <span>{phase === "marked" && !icon && <Busy />}{said}</span>
        <span aria-hidden="true" data-kept={says} />
        <span aria-hidden="true" data-kept={working} data-marked={(!icon && working !== says) || undefined} />
      </span>
    </Button>
  );
}
