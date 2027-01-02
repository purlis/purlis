// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Starting a chat from the phone** (#9914, ADR 0135 §4): a project the computer lists as one
 * that takes a start, and the first message. The computer picks everything else: the persona, the
 * harness and the folder.
 *
 * - **One project is not a choice**: the project is asked only where two or more take a start.
 * - **A start needs the phone's own unlock**, as a message does, and is one act with one id, so a
 *   retry of it starts one chat.
 * - **While the phone is reading only, Start chat is off and a line says why** (`Approvals.tsx`).
 * - **The chat it started opens by itself** once the computer lists it with that act's id, also
 *   where the answer was lost: what the computer lists is what happened.
 * - **The words are kept** until the chat starts, whatever came of the try. They are drawn nowhere
 *   else: the chat's conversation shows them as the computer masked them.
 * - **It never waits for ever**: a chat the computer started and has not listed after a while is
 *   looked for in Chats, one press away.
 */
import { useEffect, useId, useRef, useState } from "react";
import { ArrowUp } from "lucide-react";
import { Button, IconButton } from "../ui/button/Button";
import { TextArea } from "../ui/field/Field";
import { Select } from "../ui/select/Select";
import type { ApprovalWays, Doing, Home, Outcome, Project, Proof, Shown, Unlock } from "./home";
import { ReadsOnly, unlockName } from "./Approvals";
import { PhonePage, type Back } from "./Page";
import { asASentence, oneLine } from "./said";

/** What is said where no one can say whether the chat started. */
const START_NOT_KNOWN =
  "purlis can't tell whether the chat started. Look in Chats before you start it again.";

/** How long a started chat is waited for before the person is sent to Chats, in ms. */
export const LISTED_WITHIN = 15_000;

/** What is said once a started chat has not been listed for {@link LISTED_WITHIN}. */
const NOT_LISTED = "It started, but your computer hasn't listed it yet. Look for it in Chats.";

/** The projects a phone may start a chat in now, as the computer lists them. */
export const startable = ({ snapshot }: Shown): Project[] =>
  (snapshot.projects ?? []).filter((one) => one.starts === true);

/** What came of a start. */
export function startedSaid(outcome: Outcome): string {
  if ("done" in outcome) return "Started. It opens here once your computer lists it.";
  if ("too_old" in outcome)
    return "This waited too long to go, so nothing was started. Start it again.";
  if ("gone" in outcome || "changed" in outcome)
    return "This project no longer takes a chat from your phone, so nothing was started.";
  if ("refused" in outcome)
    // The computer's reason says what to do about it.
    return `Your computer didn't start it. ${asASentence(outcome.refused.why)}`;
  if ("no_approval_key" in outcome)
    return `Nothing was started. ${asASentence(outcome.no_approval_key.why)}`;
  return START_NOT_KNOWN;
}

/** Where the start is. */
type At =
  | { is: "ready"; said?: string }
  | { is: "unlocking" }
  | { is: "starting" }
  | { is: "started"; late?: true };

export function NewChat({
  shown,
  back,
  act,
  unlock,
  ways,
  onStarted,
}: {
  shown: Shown;
  back: Back;
  act: Home["act"];
  unlock: Unlock;
  /** What gets this phone approving again. */
  ways?: ApprovalWays;
  /** Opens the chat this started, by its id. */
  onStarted: (chat: string) => void;
}) {
  const label = useId();
  const projects = startable(shown);
  const [picked, setPicked] = useState("");
  const [words, setWords] = useState("");
  const [at, setAt] = useState<At>({ is: "ready" });
  /** Every act sent from here: a chat any of them started is this screen's to open. */
  const [sent, setSent] = useState<readonly Proof[]>([]);
  // Which start is waited on: leaving the screen moves it on, so a late answer finds itself late.
  const turn = useRef(0);
  useEffect(
    () => () => {
      turn.current += 1;
    },
    [],
  );
  const started = shown.snapshot.chats.find(
    (chat) => chat.action !== undefined && sent.includes(chat.action),
  )?.chat;
  const opens = useRef(onStarted);
  useEffect(() => {
    opens.current = onStarted;
  });
  useEffect(() => {
    if (started !== undefined) opens.current(started);
  }, [started]);

  const waits = at.is === "started" && at.late !== true;
  useEffect(() => {
    if (!waits) return;
    const late = setTimeout(() => setAt({ is: "started", late: true }), LISTED_WITHIN);
    return () => clearTimeout(late);
  }, [waits]);

  const project = projects.find((one) => one.project === picked) ?? projects[0];
  const busy = at.is !== "ready";
  const empty = words.trim() === "";
  const readsOnly = shown.approval?.reads_only !== undefined;
  const name = unlockName(shown.approval);

  const start = () => {
    if (project === undefined || empty || busy || readsOnly) return;
    const doing: Doing = { start_chat: { project: project.project, words: words.trim() } };
    turn.current += 1;
    const mine = turn.current;
    const now = (to: At) => turn.current === mine && setAt(to);
    const ready = (said: string) => now({ is: "ready", said });
    now({ is: "unlocking" });
    unlock(doing).then(
      (unlocked) => {
        if (turn.current !== mine) return;
        if (unlocked.is === "declined")
          return ready(`${name} didn't go through, so nothing was started.`);
        if (unlocked.is === "failed")
          return ready(`Nothing was started. ${asASentence(unlocked.why)}`);
        now({ is: "starting" });
        setSent((was) => [...was, unlocked.proof]);
        act(doing, unlocked.proof).then(
          (acted) =>
            acted.class === "done" ? now({ is: "started" }) : ready(startedSaid(acted.outcome)),
          () => ready(START_NOT_KNOWN),
        );
      },
      () => ready(`Nothing was started. ${name} couldn't be asked for.`),
    );
  };

  const closed = !shown.reached
    ? "You can start a chat when your computer is back in reach."
    : project === undefined
      ? "No project on your computer takes a chat from your phone now."
      : undefined;
  return (
    <PhonePage
      title="New chat"
      back={back}
      screen="start_chat"
      done={at.is === "starting" || at.is === "started"}
      foot={
        <div className="phone-foot">
          <section aria-label="Start a chat" aria-busy={busy || undefined}>
            {closed === undefined ? (
              <TextArea
                composer
                aria-label="Message"
                placeholder="Message"
                value={words}
                onChange={setWords}
                enterKeyHint="enter"
                isReadOnly={busy}
                end={
                  <IconButton
                    aria-label="Start chat"
                    size="touch"
                    variant={empty || readsOnly ? "ghost" : "primary"}
                    icon={<ArrowUp />}
                    isDisabled={empty || readsOnly}
                    pending={busy && !(at.is === "started" && at.late === true)}
                    unavailable={busy}
                    onPress={start}
                  />
                }
              />
            ) : (
              <p className="phone-closed ui-text-secondary">{closed}</p>
            )}
            {closed === undefined && <ReadsOnly approval={shown.approval} ways={ways} />}
            <p role="status" className="phone-line ui-text-secondary">
              {at.is === "unlocking"
                ? `Use ${name} to start this chat.`
                : at.is === "starting"
                  ? "Starting it on your computer…"
                  : at.is === "started"
                    ? at.late === true
                      ? NOT_LISTED
                      : startedSaid({ done: {} })
                    : at.said}
            </p>
            {at.is === "started" && at.late === true && (
              <Button size="touch" onPress={back.go}>
                Go to Chats
              </Button>
            )}
          </section>
        </div>
      }
    >
      {projects.length > 1 && (
        <div className="phone-picks">
          <span id={label} className="ui-text-label">
            Project
          </span>
          <Select
            size="touch"
            aria-labelledby={label}
            value={project?.project ?? ""}
            options={projects.map((one) => ({
              value: one.project,
              label: one.name === undefined ? "A project" : oneLine(one.name),
            }))}
            onValueChange={setPicked}
            isDisabled={busy}
          />
        </div>
      )}
      <p className="phone-line ui-text-secondary">
        Your computer starts it with the project&apos;s own persona and harness, as a new chat there
        does.
      </p>
    </PhonePage>
  );
}
