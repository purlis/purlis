// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useId, useState, type ReactNode } from "react";
import { commands, type SignInProgram as Asked, type SignInProgramText } from "../bindings";
import { whyOf } from "../commandAnswer";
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
  certificate: "certificate file",
  "certificate-name": "certificate name",
  "certificate-check": "certificate check",
};

const FIRST =
  "Your kubeconfig starts this program, as you, each time purlis reaches the cluster. Continue only if you expected it.";

const changedSaid = (changed: readonly string[]) =>
  `These changed since you last said yes: ${changed.map((one) => CHANGED[one] ?? one).join(", ")}. Check them before purlis signs in again.`;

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
  onAnswered: (yes: boolean) => void | Promise<unknown>;
  onAnother: () => void;
  /** Drawn among a form's fields, not as a step of its own. */
  inline?: boolean;
}) {
  const heading = useId();
  const [saying, setSaying] = useState(false);
  const [trouble, setTrouble] = useState<string>();
  const again = asks.changed.length > 0;
  const title = again
    ? `${asks.context}'s sign-in changed`
    : `${asks.context} signs in with a program`;
  const lead = again ? changedSaid(asks.changed) : FIRST;
  const run = () => {
    if (saying) return;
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
      <p className="ui-text-secondary">purlis asks again if any of this changes.</p>
    </>
  );
  return inline ? (
    <section className="sign-in-program" aria-labelledby={heading}>
      {body}
    </section>
  ) : (
    <section className="sign-in-program" aria-label={title}>
      {body}
    </section>
  );
}

/** What the program is, what it is handed, and how the cluster is reached. */
function Parts({ asks, of }: { asks: Asked; of: SignInOf }) {
  const value = (variable: boolean, at: number, what: string) => (
    <Hidden asks={asks} of={of} variable={variable} at={at} what={what} />
  );
  // An argument whose value is the next one is what the person knows that value by.
  const named = (at: number) => {
    const own = asks.arguments[at]?.text.replace(/=$/, "");
    const before = asks.arguments[at - 1]?.text;
    return own || before || `argument ${at + 1}`;
  };
  return (
    <Facts aria-label="What it runs and reaches">
      <Fact label="Program">
        <code className="sign-in-program-value">{asks.program}</code>
      </Fact>
      {asks.arguments.length > 0 && (
        <Fact label="Arguments">
          <Lines>
            {asks.arguments.map((one, at) => (
              <Line key={at} text={one}>
                {value(false, at, named(at))}
              </Line>
            ))}
          </Lines>
        </Fact>
      )}
      {asks.variables.length > 0 && (
        <Fact label="Variables">
          <Lines>
            {asks.variables.map((one, at) => (
              <Line
                key={at}
                text={{ text: `${one.name}=${one.value.text}`, hidden: one.value.hidden }}
              >
                {value(true, at, one.name)}
              </Line>
            ))}
          </Lines>
        </Fact>
      )}
      {(
        [
          ["Server", asks.server],
          ["Proxy", asks.proxy],
          ["Certificate file", asks.certificate],
          ["Certificate name", asks.certificate_name],
        ] as const
      ).map(
        ([label, said]) =>
          said !== null && (
            <Fact key={label} label={label}>
              <code className="sign-in-program-value">{said}</code>
            </Fact>
          ),
      )}
    </Facts>
  );
}

const Lines = ({ children }: { children: ReactNode }) => (
  <ul className="sign-in-program-lines">{children}</ul>
);

/** One argument or variable: its text, then `children` where a value isn't shown. */
function Line({ text, children }: { text: SignInProgramText; children: ReactNode }) {
  return (
    <li className="sign-in-program-line">
      {(text.text !== "" || !text.hidden) && (
        <code className="sign-in-program-value">{text.text === "" ? '""' : text.text}</code>
      )}
      {text.hidden && children}
    </li>
  );
}

/** **A value that isn't shown**, and Show, which asks for it alone. */
function Hidden({
  asks,
  of,
  variable,
  at,
  what,
}: {
  asks: Asked;
  of: SignInOf;
  variable: boolean;
  at: number;
  what: string;
}) {
  const [value, setValue] = useState<string>();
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
      .signInProgramValue(of.pool, of.kubeconfig, of.context, asks.id, variable, at)
      .then(
        (answer) => {
          if (answer.status === "ok") setValue(answer.data);
          else setWhy(answer.error);
        },
        (failed: unknown) => setWhy(whyOf(failed)),
      )
      .finally(() => setAsking(false));
  };
  return (
    <>
      {value === undefined ? (
        <span className="ui-text-secondary">value not shown</span>
      ) : (
        <code className="sign-in-program-value">{value}</code>
      )}
      <Button
        size="sm"
        variant="quiet"
        aria-label={`${value === undefined ? "Show" : "Hide"} the value of ${what}`}
        pending={asking}
        onPress={press}
      >
        {value === undefined ? "Show" : "Hide"}
      </Button>
      {why !== undefined && <span className="ui-text-secondary">{`Not shown: ${why}`}</span>}
    </>
  );
}
