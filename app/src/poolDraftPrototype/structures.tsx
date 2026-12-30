// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * PROTOTYPE, throwaway, never merged. Three structures for a draft's detail:
 *
 * - A, One form: every section on one page. One opens as the one before it is done, and what was
 *   answered stays in sight with Change beside it.
 * - B, Steps: a wizard on the draft. One step on screen, the rest in a list over it.
 * - C, Plan, then run: every answer at once, filled in by purlis, then one press does it all.
 */
import { useEffect, useRef, type ReactNode } from "react";
import { AlertTriangle, Check, Clock, Loader2, Minus } from "lucide-react";
import { Button, ButtonRow } from "../ui/button/Button";
import { CheckLine, CheckList, type CheckVerdict } from "../ui/checks/Checks";
import { StepList } from "../ui/steps/Steps";
import { tookWords } from "../poolsetup/took";
import {
  Does,
  Fields,
  NameField,
  PressRow,
  Say,
  Under,
  WorkLine,
  pressOf,
  useHeld,
} from "./fields";
import {
  PARTS,
  TITLES,
  cannotInstall,
  currentOf,
  isDone,
  keyLacks,
  needsOnlyMe,
  nextAct,
  opensWhen,
  orderOf,
  partKind,
  partsOn,
  settled,
  stateOf,
  whereOf,
  type Draft,
  type SectionId,
  type SectionState,
  type WorkKind,
} from "./model";

/** Which section is opened or shown, kept with the draft so reopening Settings comes back to it. */
export type View = { opened?: SectionId; page?: SectionId };
export type StructureProps = { view: View; onView: (view: View) => void };

const MARK: Partial<Record<SectionState, ReactNode>> = {
  done: <Check size={14} strokeWidth={3} />,
  working: <Loader2 size={14} className="spinning" />,
  attention: <AlertTriangle size={14} />,
  waiting: <Clock size={14} />,
  skipped: <Minus size={14} strokeWidth={3} />,
};
const SAID: Record<SectionState, string> = {
  done: "Done",
  current: "Next",
  working: "Working",
  attention: "Needs attention",
  waiting: "Waiting on someone",
  skipped: "Skipped",
  later: "Not open yet",
};

// --- A: one form ------------------------------------------------------------------------------

export function OneForm({ view, onView }: StructureProps) {
  const held = useHeld();
  const { d, asked } = held;
  const now = currentOf(d);
  const root = useRef<HTMLDivElement>(null);
  // Only where the control the keyboard was on went with its section: to what is asked next.
  useEffect(() => {
    if (document.activeElement && document.activeElement !== document.body) return;
    root.current?.querySelector<HTMLElement>('[data-now] [tabindex="-1"]')?.focus();
  }, [now]);
  return (
    <div className="pd-form" ref={root}>
      <NameField />
      {orderOf(d).map((id, at) => {
        const state = stateOf(d, id);
        const settledNow = state === "done" || state === "skipped";
        const chosen = view.opened === id || asked?.at === id;
        const open = state !== "later" && (!settledNow || chosen);
        const press = pressOf(id, held);
        return (
          <section
            key={id}
            className="pd-section"
            data-state={state}
            data-now={id === now ? "" : undefined}
            aria-labelledby={`${d.id}-${id}`}
          >
            <header className="pd-section-head">
              <span className="pd-mark" data-state={state} aria-hidden="true">
                {MARK[state] ?? at + 1}
              </span>
              <div className="pd-section-words">
                <h4 id={`${d.id}-${id}`} tabIndex={-1} className="ui-text-heading">
                  {TITLES[id]}
                  <span className="sr-only">, {SAID[state]}</span>
                </h4>
                {settledNow && <p>{settled(d, id)}</p>}
                {state === "later" && <p>{opensWhen(d, id)}</p>}
              </div>
              {settledNow && (
                <Button
                  size="sm"
                  aria-expanded={open}
                  aria-label={`${open ? "Close" : id === "install" || id === "add" ? "Show" : "Change"} ${TITLES[id].toLowerCase()}`}
                  onPress={() => {
                    if (asked) held.answer(false);
                    onView({ ...view, opened: open ? undefined : id });
                  }}
                >
                  {open ? "Close" : id === "install" || id === "add" ? "Show" : "Change"}
                </Button>
              )}
            </header>
            {open && (
              <div className="pd-section-body">
                <Fields id={id} />
                <Under id={id} />
                {press && !asked && <PressRow press={press} />}
              </div>
            )}
          </section>
        );
      })}
      {d.place === undefined && <Does>The rest of the form follows from where the chats run.</Does>}
    </div>
  );
}

// --- B: steps ---------------------------------------------------------------------------------

export function Steps({ view, onView }: StructureProps) {
  const held = useHeld();
  const { d, asked } = held;
  const order = orderOf(d);
  const now = currentOf(d);
  const page = view.page && order.includes(view.page) ? view.page : now;
  const state = stateOf(d, page);
  const press = pressOf(page, held);
  const at = order.indexOf(page);
  const heading = useRef<HTMLHeadingElement>(null);
  const was = useRef(page);
  useEffect(() => {
    if (was.current !== page) heading.current?.focus();
    was.current = page;
  }, [page]);
  const go = (to: SectionId | undefined) => onView({ ...view, page: to === now ? undefined : to });
  return (
    <div className="pool-setup">
      <StepList
        aria-label={`Steps of ${held.name}`}
        className="pool-setup-rail"
        steps={order.map((id) => {
          const one = stateOf(d, id);
          return {
            id,
            name: TITLES[id],
            state: one === "working" ? "current" : one,
            line: one === "done" || one === "skipped" ? settled(d, id) : undefined,
          };
        })}
        showing={page}
        onGo={(id) => go(id as SectionId)}
      />
      <div className="pool-setup-page">
        <h4 ref={heading} tabIndex={-1} className="pool-setup-title ui-text-title">
          {TITLES[page]}
        </h4>
        {page === "place" && <NameField />}
        <Fields id={page} />
        <Under id={page} />
        {d.work && page !== now && <WorkLine />}
        {press && !asked && <PressRow press={press} />}
        <ButtonRow>
          {at > 0 && <Button onPress={() => go(order[at - 1])}>Back</Button>}
          {(state === "done" || state === "skipped") && !asked && (
            <Button variant="primary" onPress={() => go(order[at + 1])}>
              Continue
            </Button>
          )}
        </ButtonRow>
      </div>
    </div>
  );
}

// --- C: plan, then run ------------------------------------------------------------------------

type Act = { kinds: WorkKind[]; at: SectionId; title: string; done: boolean };
function actsOf(d: Draft): Act[] {
  const on = whereOf(d);
  return orderOf(d).flatMap((at): Act[] => {
    const one = (kind: WorkKind, title: string): Act[] => [
      { kinds: [kind], at, title, done: isDone(d, at) },
    ];
    switch (at) {
      case "install":
        return PARTS.map((part) => ({
          kinds: [partKind(part.id)],
          at,
          title: `Install ${part.name} on ${on}`,
          done: partsOn(d).includes(part.id),
        }));
      case "claim":
        return one("claim", `Make your runner on ${on}`);
      case "runner":
        return one("runner", `Make the runner in Docker on ${on}`);
      case "add":
        return one("add", `Install purlis on ${on}`);
      case "signins":
        return one("signin", "Open your sign-in pages in the browser");
      case "try":
        return one("try", "Start a test chat, and end it once it answers");
      default:
        return [];
    }
  });
}

/** What of the person's the run still needs, in words. */
function lacks(d: Draft): string[] {
  const out: string[] = [];
  if (d.place === undefined) return ["where chats run"];
  const order = orderOf(d);
  if (order.includes("cluster") && !isDone(d, "cluster")) out.push("a cluster purlis can read");
  if (cannotInstall(d)) out.push("your admin's install");
  if (order.includes("machine") && !d.trusted) out.push("a machine you trust");
  if (keyLacks(d)) out.push("the operator key");
  if (order.includes("signins") && !d.skipped && d.signed.length === 0) {
    if (d.profiles.length === 0) out.push("a profile to sign in");
    else if (needsOnlyMe(d)) out.push("the switch under Sign-ins");
  }
  return out;
}

export function PlanThenRun() {
  const held = useHeld();
  const { d, asked, begin, set } = held;
  const missing = lacks(d);
  const rows = orderOf(d).filter((id) => id !== "try" && id !== "add");
  const started = d.made || Object.values(d.installed).some((parts) => parts.length > 0);
  const admin = cannotInstall(d) || (d.admin && !d.admin.ready);
  return (
    <div className="pd-form">
      <h4 className="ui-text-heading">Your answers</h4>
      <NameField />
      <div className="pd-plan">
        {rows
          .filter((id) => id !== "install" || admin)
          .map((id) => (
            <section key={id} className="pd-plan-row" aria-labelledby={`${d.id}-${id}`}>
              <h5 id={`${d.id}-${id}`} className="ui-text-body">
                {TITLES[id]}
              </h5>
              <div className="pd-section-body">
                {isLater(d, id) ? (
                  <Does>purlis fills this in once the row above is settled.</Does>
                ) : (
                  <Fields id={id} compact />
                )}
                {(asked?.at === id || id === "cluster" || id === "machine") && <Under id={id} />}
                {id === "install" && cannotInstall(d) && !d.admin && (
                  <ButtonRow>
                    <Button variant="primary" onPress={() => set({ admin: {} })}>
                      Send to your admin
                    </Button>
                  </ButtonRow>
                )}
              </div>
            </section>
          ))}
      </div>
      <h4 className="ui-text-heading">What Set up does, in order</h4>
      {d.place === undefined ? (
        <Does>Choose where chats run, and purlis lists every change it will make.</Does>
      ) : (
        <CheckList aria-label="What Set up does">
          {actsOf(d).map((act) => {
            const kind = act.kinds[0];
            const took = kind && tookWords(d.took[kind]);
            const verdict: CheckVerdict = act.done
              ? "ok"
              : d.work?.kind === kind
                ? "running"
                : d.failed?.at === act.at && kind === firstLeft(d)
                  ? "missing"
                  : act.at === "signins" && d.skipped
                    ? "skip"
                    : "todo";
            return (
              <CheckLine
                key={act.title}
                verdict={verdict}
                title={act.title}
                trail={act.done && took && <span className="pool-setup-took">{took}</span>}
              />
            );
          })}
        </CheckList>
      )}
      {(["install", "claim", "runner", "add", "signins", "try"] as SectionId[])
        .filter((id) => orderOf(d).includes(id) && asked?.at !== id)
        .map((id) => (
          <Under key={id} id={id} />
        ))}
      {!d.work && !d.failed && (
        <section className="pool-setup-action" aria-label="What to do next">
          <Does>
            {missing.length > 0
              ? `Set up still needs ${missing.join(", and ")}.`
              : "Runs the list above without stopping, but for signing in. Stop is there all along."}
          </Does>
          <ButtonRow size="lg">
            <Button
              variant="primary"
              isDisabled={missing.length > 0 || asked !== undefined}
              onPress={() => {
                const act = nextAct(d);
                if (!act) return;
                set({ running: true });
                begin(act);
              }}
            >
              {started ? "Go on setting up" : "Set up this pool"}
            </Button>
            {orderOf(d).includes("signins") && d.signed.length === 0 && (
              <Button onPress={() => set({ skipped: !d.skipped })}>
                {d.skipped ? "Sign in too" : "Skip the sign-ins"}
              </Button>
            )}
          </ButtonRow>
        </section>
      )}
      {d.failed && d.failed.at !== "cluster" && d.failed.at !== "machine" && (
        <Say tone="news" title="Everything ticked is kept">
          Set up goes on from the line that failed.
        </Say>
      )}
    </div>
  );
}
const isLater = (d: Draft, id: SectionId) => {
  const order = orderOf(d);
  const before = order.slice(0, order.indexOf(id));
  return before.some((one) => (one === "cluster" || one === "machine") && !isDone(d, one));
};
const firstLeft = (d: Draft) => actsOf(d).find((act) => !act.done)?.kinds[0];
