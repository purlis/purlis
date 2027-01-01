// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useId, useState, type ReactNode } from "react";
import {
  commands,
  type SignInProgram as Asked,
  type SignInProgramPlace,
  type SignInProgramText,
} from "../bindings";
import { whyOf } from "../commandAnswer";
import { NothingDone, useSettledPlace } from "../inboxRowParts";
import type { SignInOf } from "../pools";
import { Button, ButtonRow } from "../ui/button/Button";
import { Fact, Facts } from "../ui/card/Facts";
import { Say, StepHead } from "./parts";

/** What changed, as the question names it. */
const CHANGED: Record<string, string> = {
  kubeconfig: "kubeconfig file",
  context: "context",
  program: "program file",
  arguments: "arguments",
  variables: "variables",
  server: "server",
  proxy: "proxy",
  "certificate-file": "certificate file",
  certificate: "certificate",
  "certificate-name": "certificate name",
  "certificate-check": "certificate check",
  "acts-as": "who it acts as",
  "interactive-mode": "interactive mode",
  "cluster-details": "cluster details for the program",
};

const FIRST =
  "Your kubeconfig starts this program, as you, each time purlis reaches the cluster. Continue only if you expected it.";

const changedSaid = (changed: readonly string[]) =>
  `These changed since you last said yes: ${changed.map((one) => CHANGED[one] ?? one).join(", ")}. Check them before purlis signs in again.`;

/** What a press on a question drawn or moved just now says: nothing was run. */
const DRAWN_JUST_NOW =
  "This question was drawn or moved just now, so nothing ran. Read it and press again.";

/**
 * **The program a Kubernetes context signs in with, asked about before anything runs on it.** The
 * kubeconfig names it, and kubectl starts it as the person. Where shows it as a context is picked,
 * a pool's Settings before it reaches its cluster, and Add a cluster pool before it checks a key.
 * purlis asks again when any part of it changes, and names that part.
 *
 * - **A value that may be a credential isn't sent to the window**: it says _value not shown_, with
 *   Show, which asks for that one value and holds it only while it is on screen.
 * - **Run this program grants**, so it never takes the keyboard as the question opens, and is no
 *   louder than Choose another context beside it.
 * - **It waits to settle** (#1695): the question is drawn where the person pressed just now, so a
 *   quick second press answers nothing, and says so.
 * - **The yes names the question shown.** Where the kubeconfig changed since, it is refused and read
 *   again.
 */
export function SignInProgram({
  asks,
  of,
  onAnswered,
  onAnother,
  inline = false,
}: {
  asks: Asked;
  /** Whose sign-in it is, as the core is told. */
  of: SignInOf;
  /** The yes was kept, or what is asked changed: read again. The press is at work until it settles. */
  onAnswered: (yes: boolean) => unknown;
  onAnother: () => void;
  /** Drawn among a form's fields, not as a step of its own. */
  inline?: boolean;
}) {
  const heading = useId();
  const [saying, setSaying] = useState(false);
  const [trouble, setTrouble] = useState<string>();
  const [early, setEarly] = useState(false);
  const { drawnAt, tooSoon } = useSettledPlace<HTMLElement>([asks.id, trouble ?? ""].join("\n"));
  const again = asks.changed.length > 0;
  const title = again
    ? `${asks.context}'s sign-in changed`
    : `${asks.context} signs in with a program`;
  const lead = again ? changedSaid(asks.changed) : FIRST;
  const run = () => {
    if (saying) return;
    const tooEarly = tooSoon();
    setEarly(tooEarly);
    if (tooEarly) return;
    setSaying(true);
    setTrouble(undefined);
    void commands
      .signInProgramConfirm(of.pool, of.kubeconfig, of.context, asks.id)
      .then((answer) => (answer.status === "error" ? answer.error : undefined), whyOf)
      .then((why) => {
        setTrouble(why);
        return onAnswered(why === undefined);
      })
      .finally(() => setSaying(false));
  };
  const body = (
    <>
      {inline ? (
        <>
          <h5 id={heading} className="ui-text-heading">
            {title}
          </h5>
          <p className="ui-text-secondary">{lead}</p>
        </>
      ) : (
        <StepHead title={title} lead={lead} />
      )}
      {asks.unencrypted && (
        <Say
          tone="attention"
          title="This cluster is reached without encryption, so others on the network can read and change what is sent."
        />
      )}
      {asks.unchecked && (
        <Say
          tone="attention"
          title="This context doesn't check the server's certificate, so another machine could answer as your cluster."
        />
      )}
      {/* A value shown goes with the question it was asked of. */}
      <Parts key={asks.id} asks={asks} of={of} />
      {trouble !== undefined && (
        <Say tone="trouble" title="Your answer wasn't kept">
          {trouble}
        </Say>
      )}
      <ButtonRow size={inline ? "sm" : "lg"}>
        <Button variant="grants" pending={saying} onPress={run}>
          Run this program
        </Button>
        <Button variant="secondary" unavailable={saying} onPress={onAnother}>
          Choose another context
        </Button>
      </ButtonRow>
      <NothingDone said={early ? DRAWN_JUST_NOW : undefined} />
      <p className="ui-text-secondary">purlis asks again if any of this changes.</p>
    </>
  );
  return inline ? (
    <section ref={drawnAt} className="sign-in-program" aria-labelledby={heading}>
      {body}
    </section>
  ) : (
    <section ref={drawnAt} className="sign-in-program" aria-label={title}>
      {body}
    </section>
  );
}

/** What the program is, what it is handed, and how the cluster is reached. */
function Parts({ asks, of }: { asks: Asked; of: SignInOf }) {
  const line = (place: SignInProgramPlace, at: number, what: string, text: SignInProgramText) => (
    <Line key={at} asks={asks} of={of} place={place} at={at} what={what} text={text} />
  );
  // An argument whose value is the next one is what the person knows that value by.
  const named = (at: number) => {
    const own = asks.arguments[at]?.text.replace(/=$/, "");
    const before = asks.arguments[at - 1]?.text;
    return (!asks.arguments[at]?.cut && own) || before || `argument ${at + 1}`;
  };
  return (
    <Facts aria-label="What it runs and reaches">
      <Fact label="Kubeconfig">
        <code className="sign-in-program-value">{asks.kubeconfig}</code>
      </Fact>
      <Fact label="Program">
        <code className="sign-in-program-value">{asks.program}</code>
      </Fact>
      {asks.arguments.length > 0 && (
        <Fact label="Arguments">
          <Lines>{asks.arguments.map((one, at) => line("argument", at, named(at), one))}</Lines>
        </Fact>
      )}
      {asks.variables.length > 0 && (
        <Fact label="Variables">
          <Lines>
            {asks.variables.map((one, at) => line("variable", at, one.name, one.value))}
          </Lines>
        </Fact>
      )}
      {(
        [
          ["Server", asks.server],
          ["Proxy", asks.proxy],
        ] as const
      ).map(
        ([label, said]) =>
          said !== null && (
            <Fact key={label} label={label}>
              <code className="sign-in-program-value">{said.text}</code>
              {said.left_out && <LeftOut />}
            </Fact>
          ),
      )}
      {(
        [
          ["Certificate file", asks.certificate_file],
          ["Certificate", asks.certificate && `SHA-256 ${asks.certificate}`],
          ["Certificate name", asks.certificate_name],
          ["Interactive mode", asks.interactive_mode],
        ] as const
      ).map(
        ([label, said]) =>
          said !== null && (
            <Fact key={label} label={label}>
              <code className="sign-in-program-value">{said}</code>
            </Fact>
          ),
      )}
      {asks.acts_as.length > 0 && (
        <Fact label="Acts as">
          <Lines>
            {asks.acts_as.map((one, at) => (
              <li key={at} className="sign-in-program-line">
                <code className="sign-in-program-value">{one}</code>
              </li>
            ))}
          </Lines>
        </Fact>
      )}
      {asks.cluster_details !== null && (
        <Fact label="Cluster details for the program">
          {asks.cluster_details.length === 0 ? (
            "Only how the cluster is reached."
          ) : (
            <Lines>
              {asks.cluster_details.map((one, at) => line("detail", at, one.name, one.value))}
            </Lines>
          )}
        </Fact>
      )}
    </Facts>
  );
}

/** Said beside text with a user name or password taken out of an address in it. */
const LeftOut = () => (
  <span className="ui-text-secondary"> A user name or password in it is left out.</span>
);

const Lines = ({ children }: { children: ReactNode }) => (
  <ul className="sign-in-program-lines">{children}</ul>
);

/**
 * **One argument, variable or detail of the cluster**: its text, and where that isn't all of it, what
 * isn't shown and Show, which asks for that one value.
 */
function Line({
  asks,
  of,
  place,
  at,
  what,
  text,
}: {
  asks: Asked;
  of: SignInOf;
  place: SignInProgramPlace;
  at: number;
  /** What the person knows it by. */
  what: string;
  text: SignInProgramText;
}) {
  const [value, setValue] = useState<SignInProgramText>();
  const [why, setWhy] = useState<string>();
  const [asking, setAsking] = useState(false);
  const press = () => {
    if (asking) return;
    if (value !== undefined) {
      setValue(undefined);
      return;
    }
    setAsking(true);
    setWhy(undefined);
    void commands
      .signInProgramValue(of.pool, of.kubeconfig, of.context, asks.id, place, at)
      .then(
        (answer) => {
          if (answer.status === "ok") setValue(answer.data);
          else setWhy(answer.error);
        },
        (failed: unknown) => setWhy(whyOf(failed)),
      )
      .finally(() => setAsking(false));
  };
  const name = place === "variable" ? `${what}=` : place === "detail" ? `${what}: ` : "";
  // All of a cut one takes the place of its start. A hidden value follows what is shown of it.
  const start = name + (text.cut && value !== undefined ? value.text : text.text);
  return (
    <li className="sign-in-program-line">
      {(start !== "" || !text.hidden) && (
        <code className="sign-in-program-value">{start === "" ? '""' : start}</code>
      )}
      {text.hidden && value !== undefined && (
        <code className="sign-in-program-value">{value.text}</code>
      )}
      {(value ?? text).left_out && <LeftOut />}
      {(text.hidden || text.cut) && (
        <>
          {value === undefined && (
            <span className="ui-text-secondary">
              {text.cut
                ? "… This is only the start of it."
                : text.several
                  ? "value not shown. It holds more than one word: look at it before you continue."
                  : "value not shown"}
            </span>
          )}
          <Button
            size="sm"
            variant="quiet"
            aria-label={`${value === undefined ? "Show" : "Hide"} ${text.cut ? "all" : "the value"} of ${what}`}
            pending={asking}
            onPress={press}
          >
            {value === undefined ? "Show" : "Hide"}
          </Button>
        </>
      )}
      {why !== undefined && <span className="ui-text-secondary">{`Not shown: ${why}`}</span>}
    </li>
  );
}
