// PROTOTYPE (#10913), throwaway: never merged.
import type { ReactNode } from "react";
import { Working } from "./Working";

/** A chat's nine states: the app's eight, and Hibernated, which has none of its own yet. */
export const STATES = [
  "needs", "stuck", "failed", "working", "idle", "ended", "waiting", "cant-tell", "hibernated",
] as const;
/** "doubt": it ended, and something of its work is doubtful. Only the truth of a finished piece says it (whole/finished.ts). */
export type State = (typeof STATES)[number] | "doubt";
export const SAID: Record<State, string> = {
  needs: "needs you", stuck: "stuck?", failed: "failed", working: "working", idle: "idle",
  ended: "done", doubt: "done, with a doubt", waiting: "waiting on a chat", "cant-tell": "can't tell", hibernated: "hibernated",
};
/** Nobody works and nothing is left for you: the name is muted. */
export const isQuiet = (state: State | undefined) =>
  state === "ended" || state === "doubt" || state === "waiting" || state === "cant-tell" || state === "hibernated";

const DRAWN: Record<State, ReactNode> = {
  needs: (
    <g fill="currentColor">
      <rect x="3.2" y="2.1" width="1.75" height="6" rx=".87" />
      <rect x="5.25" y=".8" width="1.75" height="7" rx=".87" />
      <rect x="7.3" y="1.1" width="1.75" height="7" rx=".87" />
      <rect x="9.35" y="2.6" width="1.75" height="6" rx=".87" />
      <path d="M3.2 6.2h7.9v2.5a3.9 3.9 0 0 1-3.9 3.9c-1.7 0-2.7-.7-3.5-1.9L1.4 7.7c-.5-.9.5-1.7 1.2-1.1l.6.6z" />
    </g>
  ),
  stuck: (
    <>
      <circle cx="6.5" cy="6.5" r="6" fill="currentColor" />
      <path className="cut was-asked" d="M4.9 5.2a1.65 1.65 0 1 1 2.5 1.4c-.6.35-.9.7-.9 1.2M6.5 9.6v.05" fill="none" strokeWidth="1.4" strokeLinecap="round" />
      <path className="cut now-said" d="M6.5 3.3v3.7M6.5 9.6v.05" fill="none" strokeWidth="1.7" strokeLinecap="round" />
    </>
  ),
  failed: (
    <>
      <rect x=".5" y=".5" width="12" height="12" rx="3" fill="currentColor" />
      <path className="cut" d="m4.3 4.3 4.4 4.4m0-4.4L4.3 8.7" fill="none" strokeWidth="1.7" strokeLinecap="round" />
    </>
  ),
  working: <rect x="2" y="0" width="7" height="11" rx="1" fill="currentColor" />,
  idle: <rect x="2.65" y=".65" width="5.7" height="9.7" rx=".9" fill="none" stroke="currentColor" strokeWidth="1.3" />,
  ended: <path d="M1.2 6 4.2 9 10 2.6" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" />,
  doubt: <path d="M5.5 1.1 10.2 9.6H.8z M5.5 4.3v2.3M5.5 8.1v.05" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />,
  waiting: <path d="M2 .8h7v1.4L6.5 5.5 9 8.8v1.4H2V8.8l2.5-3.3L2 2.2z" fill="currentColor" />,
  "cant-tell": <path d="M2 5.5h7" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" />,
  hibernated: <path d="M9.9 7A4.6 4.6 0 1 1 4.4 1.1 3.9 3.9 0 0 0 9.9 7z" fill="currentColor" />,
};
const loud = (state: State) => state === "needs" || state === "stuck" || state === "failed";

/** A state's shape: in a mark's cut corner, or `alone` in a line of words. */
export function Shape({ state, alone = false }: { state: State; alone?: boolean }) {
  return (
    <span className="calm-shape" data-state={state} data-alone={alone || undefined} aria-hidden="true">
      <svg viewBox={loud(state) ? "0 0 13 13" : "0 0 11 11"}>{DRAWN[state]}</svg>
      {state === "working" && <Working />}
    </span>
  );
}
