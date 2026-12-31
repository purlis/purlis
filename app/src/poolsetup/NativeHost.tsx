// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, useState } from "react";
import { KeyRound } from "lucide-react";
import type { NativeHostKey, NativeHostRow } from "../bindings";
import { addNativeHost, readNativeHostKey } from "../pools";
import { Button } from "../ui/button/Button";
import { CodeBlock } from "../ui/code/CodeBlock";
import { TextField } from "../ui/field/Field";
import { routeOf } from "./ConnectStep";
import { MakingLine } from "./PoolStep";
import { Action, APPROVE_SIGN_IN, Say, SeeWhat } from "./parts";

/** Prints the host key's fingerprint on the machine itself, as Connect says for a Docker one. */
const CHECK_THERE = "ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub";

/** The install names no step of its own: its line says what it does and how long it has run. */
const noStep = () => Promise.resolve(null);

/** The machine's name in `route`: no user, no port. */
function hostOf(route: string): string {
  const at = route.replace(/^ssh:\/\//, "").replace(/^[^@]*@/, "");
  return at.startsWith("[") ? at.slice(1).replace(/\].*$/, "") : at.replace(/:.*$/, "");
}

/** The heading of what the form asks now. Pressing on takes the button pressed away, so the
 *  keyboard lands here, on what came of it; `first` leaves it on the step's own heading. */
function Heading({ first = false, children }: { first?: boolean; children: string }) {
  const ref = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (!first) ref.current?.focus();
    // What it asks changes under one heading drawn on, so its words say when to move again.
  }, [first, children]);
  return (
    <h2 ref={ref} tabIndex={-1} className="pool-setup-h2">
      {children}
    </h2>
  );
}

type Now =
  | { at: "typing" }
  | { at: "meeting" }
  | { at: "checking"; key: NativeHostKey }
  | { at: "adding"; key: NativeHostKey }
  | { at: "added"; pool: NativeHostRow };

/**
 * **A Linux machine that runs chats without Docker** (#10266), added in place on Pool setup's
 * first step. Two presses: Connect reads the key the machine shows, signing in with nothing, and
 * Trust and add keeps it, installs purlis there and pairs with it. The core holds the second press
 * to the key the first one showed, so a machine that shows another by then is refused.
 */
export function NativeHost({
  onStartChat,
  onAdding,
}: {
  onStartChat?: (pool: string) => void;
  /** Whether a machine is being added now: the step stays on it until its answer is shown. */
  onAdding?: (adding: boolean) => void;
}) {
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [now, setNow] = useState<Now>({ at: "typing" });
  const [trouble, setTrouble] = useState<string>();
  const [met, setMet] = useState(false);
  const route = routeOf(address);
  const host = hostOf(route);

  if (now.at === "added")
    return (
      <>
        <Heading>{`Pool ${now.pool.name} is ready`}</Heading>
        <p className="pool-setup-p">
          Chats you start on it run on {hostOf(now.pool.route)}, with the sign-ins that machine
          already has.
        </p>
        {onStartChat && <Action main="Start a chat…" onMain={() => onStartChat(now.pool.name)} />}
      </>
    );

  const connect = () => {
    setTrouble(undefined);
    setNow({ at: "meeting" });
    void readNativeHostKey(name.trim(), route).then((said) => {
      if ("trouble" in said) {
        setTrouble(said.trouble);
        setNow({ at: "typing" });
      } else {
        setMet(true);
        setNow({ at: "checking", key: said });
      }
    });
  };
  const add = (key: NativeHostKey) => {
    setTrouble(undefined);
    setNow({ at: "adding", key });
    onAdding?.(true);
    void addNativeHost({ name: name.trim(), on: route, trust: key.fingerprint }).then((said) => {
      onAdding?.(false);
      if ("trouble" in said) {
        setTrouble(said.trouble);
        setNow({ at: "checking", key });
      } else setNow({ at: "added", pool: said });
    });
  };
  const refused = trouble !== undefined && (
    <Say tone="trouble" title="The machine was not added">
      {trouble}
    </Say>
  );

  if (now.at === "checking" || now.at === "adding")
    return (
      <>
        <Heading>Check it&apos;s the right machine</Heading>
        <CodeBlock
          label={`${host}'s key, ${now.key.algorithm}`}
          text={now.key.fingerprint}
          copy="Copy fingerprint"
        />
        <SeeWhat
          open
          note={`Run this on ${host}. If it prints the same fingerprint, it is the right machine.`}
          text={CHECK_THERE}
        />
        {refused}
        {now.at === "adding" && (
          <MakingLine
            pool={name.trim()}
            readStep={noStep}
            says={`Installing purlis on ${host}. This can take a few minutes. ${APPROVE_SIGN_IN}`}
          />
        )}
        <Action
          does={`Keeps this key for pool ${name.trim()}, installs purlis in your account on ${host} and starts it there. purlis connects only to a machine showing this key.`}
          main="Trust and add"
          icon={<KeyRound aria-hidden size={16} />}
          pressing={now.at === "adding"}
          pressingSays="Adding…"
          onMain={() => {
            if (now.at === "checking") add(now.key);
          }}
        >
          <Button
            variant="ghost"
            unavailable={now.at === "adding"}
            onPress={() => {
              setTrouble(undefined);
              setNow({ at: "typing" });
            }}
          >
            This isn&apos;t it
          </Button>
        </Action>
      </>
    );

  return (
    <>
      <Heading first={!met}>Which machine?</Heading>
      {/* Read-only while the key is read, so the key shown next is the typed address's. */}
      <TextField
        label="Pool name"
        value={name}
        onChange={setName}
        isReadOnly={now.at === "meeting"}
        placeholder="build-box"
      />
      <TextField
        label="The machine's address"
        value={address}
        onChange={setAddress}
        isReadOnly={now.at === "meeting"}
        placeholder="you@build-box"
        help="A name from your SSH settings, or a user and an address. purlis signs in the way ssh does."
      />
      {refused}
      <Action
        does="Reads the key the machine shows, for you to check. Nothing is installed yet."
        main="Connect"
        pressing={now.at === "meeting"}
        lacks={name.trim() === "" || route === ""}
        onMain={() => {
          if (now.at === "typing") connect();
        }}
      />
    </>
  );
}
