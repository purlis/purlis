// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What every step of Pool setup shares** (spec #4469, Q30): its heading, its one main action and
 * what that does, Options, See what this does, and a line of what happened. Drawn from the kit, so
 * a later step only says what it says.
 */
import { tookWords } from "./took";
import { useEffect, useRef, type ReactNode } from "react";
import { Loader2 } from "lucide-react";
import { Badge } from "../ui/badge/Badge";
import { Button, ButtonRow } from "../ui/button/Button";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Disclosure } from "../ui/disclosure/Disclosure";
import { Reserved } from "../ui/dialog/Reserved";
import { NoticeBox, NoticeMark, NoticeMessage, NoticeTitle } from "../ui/notice/Notice";
import { goToPlaced, goToPlacedSays, placedControlsNamedIn } from "../placedControls";
import { showSettingsLink } from "../settings/show";

/** A step's heading and its plain sentences. Takes the focus as a step opens. */
export function StepHead({
  title,
  lead,
  tag,
}: {
  title: string;
  lead?: ReactNode;
  tag?: ReactNode;
}) {
  const ref = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (document.activeElement?.closest('[data-scope="steps"]')) return;
    ref.current?.focus({ preventScroll: true });
  }, [title]);
  return (
    <header className="pool-setup-head">
      <div className="pool-setup-title-row">
        <h4 ref={ref} tabIndex={-1} className="pool-setup-title ui-text-title">
          {title}
        </h4>
        {tag}
      </div>
      {lead && <p className="pool-setup-lead">{lead}</p>}
    </header>
  );
}

/** One main action, and what it will do, said before it is pressed (Q31). */
export function Action({
  does,
  main,
  onMain,
  lacks,
  pressing,
  pressingSays,
  unavailable,
  icon,
  reserve,
  children,
}: {
  does?: string;
  main?: string;
  /** Every word the main button can say, so changing them moves nothing beside it. */
  reserve?: readonly string[];
  onMain?: () => void;
  /** Something it needs is not given yet: natively disabled, out of the tab sequence. */
  lacks?: boolean;
  /** Its own press is running, which it says, keeping the focus it was pressed with (#10789). */
  pressing?: boolean;
  /** What it says meanwhile, its room kept at rest. */
  pressingSays?: string;
  /** Something is running, its own press or another's beside it: off, keeping the focus. An
   *  `onMain` that answers with a promise says by itself that it is the one. */
  unavailable?: boolean;
  icon?: ReactNode;
  /** What stands beside it: Skip for now. */
  children?: ReactNode;
}) {
  return (
    <section className="pool-setup-action" aria-label="What to do next">
      {does && <p className="pool-setup-does">{does}</p>}
      {(main || children) && (
        <ButtonRow size="lg">
          {main && (
            <Button
              variant="primary"
              onPress={onMain}
              isDisabled={lacks}
              pending={pressing}
              pendingSays={pressingSays}
              unavailable={unavailable}
              icon={icon}
            >
              {reserve ? <Reserved texts={reserve}>{main}</Reserved> : main}
            </Button>
          )}
          {children}
        </ButtonRow>
      )}
    </section>
  );
}

/** Words that take their time, said once and politely. */
export function Busy({ children }: { children: ReactNode }) {
  return (
    <p className="pool-setup-busy" role="status">
      <Loader2 aria-hidden size={18} className="spinning" />
      <span>{children}</span>
    </p>
  );
}

/** Said while purlis signs in over SSH: each sign-in may wait on the person, and nothing else says so. */
export const APPROVE_SIGN_IN =
  "If your SSH agent or security key asks you to approve a sign-in, approve it there. It may ask more than once.";

/** The mark of the value purlis recommends (Q30). */
export const Recommended = () => <Badge variant="accent">Recommended</Badge>;

/** **Everything that can be set**, each with the recommended value marked (Q30). */
export function Options({ open, children }: { open?: boolean; children: ReactNode }) {
  return (
    <Disclosure label="Options" level={5} defaultExpanded={open} className="pool-setup-fold">
      <div className="pool-setup-fold-body">{children}</div>
    </Disclosure>
  );
}

/** What See what this does says of commands that do what the button does. */
export const RUN_IT_YOURSELF =
  "This is exactly what the button runs. Run it yourself if you prefer, and purlis marks this step done.";

/**
 * **The exact commands**, and what running them means (Q30). A note that names a control in
 * Settings carries Go to it, through the project `plane`'s window (R-357: Remove on the pool).
 */
export function SeeWhat({
  text,
  note = RUN_IT_YOURSELF,
  open,
  plane,
}: {
  text: string;
  note?: string;
  open?: boolean;
  plane?: string;
}) {
  const named =
    plane === undefined
      ? []
      : placedControlsNamedIn(note).filter((control) => "settings" in control.at);
  return (
    <Disclosure
      label="See what this does"
      level={5}
      defaultExpanded={open}
      className="pool-setup-fold"
    >
      <div className="pool-setup-fold-body">
        <p className="pool-setup-does">{note}</p>
        {plane !== undefined && named.length > 0 && (
          <ButtonRow size="md">
            {named.map((control) => (
              <Button
                key={control.words}
                onPress={() =>
                  goToPlaced(control, plane, note, (link) => showSettingsLink(link, plane))
                }
              >
                {goToPlacedSays(control)}
              </Button>
            ))}
          </ButtonRow>
        )}
        {text !== "" && <CodeBlock label="Commands" text={text} />}
      </div>
    </Disclosure>
  );
}

/** Words on what happened, and the one thing to try (Q33), in a step, where nothing is dismissed. */
export function Say({
  tone,
  title,
  children,
  actions,
}: {
  tone: "news" | "trouble" | "attention";
  title: string;
  children?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <NoticeBox layout="card" tone={tone} placement="alone" opened={false} asks={false}>
      <NoticeMark tone={tone} />
      <NoticeMessage>
        <NoticeTitle>{title}</NoticeTitle>
        {children && <div className="pool-setup-say">{children}</div>}
        {actions && (
          <div className="pool-setup-say-actions">
            <ButtonRow size="md">{actions}</ButtonRow>
          </div>
        )}
      </NoticeMessage>
    </NoticeBox>
  );
}

/** **How long a check took**, once it was done (#7191): nothing where it wasn't timed. */
export function Took({ ms }: { ms: number | null | undefined }) {
  const words = tookWords(ms);
  if (words === undefined) return null;
  return <span className="pool-setup-took">{words}</span>;
}

/**
 * **What a check past thirty seconds is waiting on, and why** (#7191), in the core's own words, so
 * a slow line never reads as a stuck one.
 */
export function WaitingOn({ text }: { text: string }) {
  return (
    <span className="pool-setup-waiting-on">
      <strong>Waiting on:</strong> {text}
    </span>
  );
}
