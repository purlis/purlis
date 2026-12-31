// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { whyOf } from "../commandAnswer";
import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { KeyRound } from "lucide-react";
import {
  commands,
  type PlaneId,
  type PoolSetupDockerContext,
  type PoolSetupPodmanConnection,
  type PoolSetupPrefill,
  type PoolSetupShown,
  type PoolSetupStep,
} from "../bindings";
import { Badge } from "../ui/badge/Badge";
import { Button } from "../ui/button/Button";
import { Card } from "../ui/card/Card";
import { Fact, Facts } from "../ui/card/Facts";
import { CheckLine, CheckList, type CheckVerdict } from "../ui/checks/Checks";
import { Radio, RadioGroup } from "../ui/choice/Radio";
import { CodeBlock } from "../ui/code/CodeBlock";
import { TextField } from "../ui/field/Field";
import {
  Action,
  APPROVE_SIGN_IN,
  Busy,
  Options,
  Recommended,
  Say,
  SeeWhat,
  StepHead,
  Took,
  WaitingOn,
} from "./parts";
import { SecretField } from "../SecretField";
import { SettingRow } from "../settings/components";
import { WhoCanSignIn } from "./WhoCanSignIn";
import { MergedFields, type Merged } from "./MergedFields";
import { poolStateOf, type WithPoolState } from "./poolState";
import { asked, MakingLine, type Adding } from "./PoolStep";
import { mintStartId } from "../startId";
import { readReleaseImage, rereadPools, type ReleaseImage } from "../pools";

/**
 * **Connect, the step of a pool on another machine** (#6266, ADR 0123 §3 and §6), as the accepted
 * prototype draws it (#6265): one page that grows. The machine is picked from the person's SSH
 * settings or typed; Connect to only reads the key the machine shows; the person checks it and
 * presses Trust this machine, or This isn't it; Docker there is checked, and each finding marks
 * its line of the check list with one trouble card. Every sentence of a state is the core's
 * (`purlis_core::poolsetup::connecting`), so this and `purlis pool setup` say the same.
 *
 * The machines offered are the person's SSH hosts and their Podman connections (#6269), each
 * read into an SSH route: a Podman connection's carries its key file, which the core keeps beside
 * the route. **Two routes** (#6267): SSH, recommended, and Docker's API over TLS, whose CA, client
 * certificate and key are named under Options, the key a file or a vault entry. **The person's
 * Docker contexts** (#6268) are offered on the route their endpoint names, and one on this
 * machine's own socket isn't, as it is no other machine: a context is picked by its name, and the
 * core reads it again, once, into its route and files. A pool whose context now names another route
 * says so, with Connect again and Keep the pool as it is.
 *
 * **Its last question, once every check passed** (#6271, ADR 0123 §5): who can sign in to the
 * machine ({@link WhoCanSignIn}), not sure until the person says otherwise. Before the pool is made
 * the answer is kept beside the pin Connect trusted; for a made pool met again it marks the pool.
 */

/** What the person may be doing on the page, beside what the core read. */
type Pressing = "connecting" | "trusting" | "creating" | "checking" | "keeping" | undefined;

/** How purlis reaches the machine (ADR 0123 §2). */
export type Over = "ssh" | "tls";

/** The causes of a TLS check's failure (#6267), each the core's. */
const TLS_CAUSES = [
  "tls-not-signed",
  "tls-expired",
  "tls-wrong-name",
  "tls-client-refused",
  "tls-client-expired",
  "tls-file",
] as const;

type Check = { title: (host: string) => string; causes: readonly string[] };

/**
 * **What doctor asks of the engine once it is reached** (#6272, ADR 0123 §7), the same over
 * either route: that it confines runners, that its platform has a runner image, that its kernel
 * has the Landlock purlis's sandbox needs (#7084), that the image downloads there, and that its
 * disk has room. The kernel's line follows the platform's, as Connect asks it; doctor reads it
 * once the image is there, so a line after it is never said to pass that didn't.
 */
const ENGINE_CHECKS: readonly Check[] = [
  { title: () => "Docker confines runners there", causes: ["unconfined"] },
  { title: () => "Its platform has a runner image", causes: ["unsupported-architecture"] },
  { title: () => "It runs Linux 6.12 or later", causes: ["kernel-short"] },
  { title: () => "It can download the runner image", causes: ["image-unreachable"] },
  { title: () => "It has room for a runner", causes: ["disk-full"] },
];

/** What Connect checks over SSH, in order, and the causes that fail each line. */
const SSH_CHECKS: readonly Check[] = [
  { title: (host) => `${host} is found`, causes: ["no-such-name"] },
  // Not SSH: its port took the connection and no SSH server greeted purlis there. Not met
  // through a jump host or proxy fails no line: purlis can't tell which of the jump host, the
  // machine or saving its key stopped it, so none is claimed (#6942 review).
  { title: (host) => `${host} answers`, causes: ["no-answer", "not-ssh"] },
  {
    // Not met: an SSH server greeted purlis there, and ssh saved no key from it.
    title: () => "Its key is the one you trusted",
    causes: ["not-met", "pool-pin-changed"],
  },
  { title: () => "It accepts your sign-in", causes: ["sign-in-refused", "sign-in-late"] },
  {
    title: () => "Docker answers there",
    causes: ["no-engine", "engine-silent", "forwarding-refused", "needs-podman"],
  },
  { title: () => "Your account may use Docker", causes: ["not-allowed"] },
  { title: () => "Its Docker is the one you trusted", causes: ["pool-engine-changed"] },
  ...ENGINE_CHECKS,
];

/** What Connect checks over TLS, in order: there is no sign-in, and the certificate is checked. */
const TLS_CHECKS: readonly Check[] = [
  { title: (host) => `${host} is found`, causes: ["no-such-name"] },
  { title: (host) => `${host} answers`, causes: ["no-answer"] },
  { title: () => "Its authority is the one you trusted", causes: ["pool-pin-changed"] },
  { title: () => "Its certificate checks out", causes: TLS_CAUSES },
  { title: () => "Docker answers there", causes: ["engine-silent"] },
  { title: () => "Its Docker is the one you trusted", causes: ["pool-engine-changed"] },
  ...ENGINE_CHECKS,
];

const checksOf = (over: Over) => (over === "tls" ? TLS_CHECKS : SSH_CHECKS);

/** The trouble card's title for each cause: what a check found, in words (the strip's last check too). */
export const TITLES: Record<string, string> = {
  "no-such-name": "purlis couldn't find that machine",
  "no-answer": "The machine didn't answer",
  "not-ssh": "The machine didn't answer as SSH",
  "not-met": "purlis couldn't save the machine's key",
  "not-met-through": "purlis couldn't meet the machine",
  "pool-pin-changed": "The machine shows a different key",
  "sign-in-refused": "The machine didn't accept your sign-in",
  "sign-in-late": "The sign-in didn't finish in time",
  "no-engine": "No Docker there that you can use",
  "engine-silent": "Docker didn't answer there",
  "forwarding-refused": "SSH there doesn't allow forwarding",
  "not-allowed": "Your account can't use Docker there",
  "pool-engine-changed": "Docker there isn't the one you trusted",
  "needs-podman": "purlis needs Podman on this machine too",
  "tls-not-signed": "Its certificate is from another authority",
  "tls-expired": "Its certificate has expired",
  "tls-wrong-name": "Its certificate is for another name",
  "tls-client-refused": "Docker there didn't accept your certificate",
  "tls-client-expired": "Your certificate has expired",
  "tls-file": "purlis can't use one of the files you named",
  "not-a-route": "That isn't an address purlis can read",
  "context-moved": "Your context points somewhere else",
  unconfined: "Docker there doesn't confine runners",
  "unsupported-architecture": "There's no runner image for that machine",
  "image-unreachable": "The machine couldn't download the runner image",
  "disk-full": "Docker's disk there is full",
  "kernel-short": "Its kernel can't run purlis's sandbox",
  here: "That didn't work",
};

/** The card's title for the person's own image, not built for the machine (#6272). */
const ANOTHER_IMAGE = "Your image isn't built for that machine";

/**
 * **Which of doctor's checks of the engine passed, last it ran on the machine** (#6272): by the
 * cause each would fail with, and whether it couldn't measure the disk.
 */
export type EngineChecked = { checked: readonly string[]; diskUnmeasured: boolean };

const NOT_CHECKED: EngineChecked = { checked: [], diskUnmeasured: false };

/** What the core says doctor checked of the machine's engine. */
export const engineCheckedOf = (machine: PoolSetupStep["machine"] | undefined): EngineChecked => ({
  checked: machine?.checked ?? [],
  diskUnmeasured: machine?.disk_unmeasured === true,
});

/**
 * **Each check's verdict**: those before the failing line passed, the rest were not reached. With
 * nothing failing, a line of the engine's passed only where doctor ran it (#6272 review): Connect
 * asks the engine two of them before the pool is made, and Check again asks all four of a pool.
 */
export function verdictsOf(
  cause: string | null,
  done: boolean,
  over: Over = "ssh",
  engine: EngineChecked = NOT_CHECKED,
): CheckVerdict[] {
  const checks = checksOf(over);
  const failing = cause === null ? -1 : checks.findIndex((one) => one.causes.includes(cause));
  const passed = (check: Check): CheckVerdict => {
    if (!ENGINE_CHECKS.includes(check)) return "ok";
    if (check.causes.every((one) => engine.checked.includes(one))) return "ok";
    return check.causes.includes("disk-full") && engine.diskUnmeasured ? "warn" : "todo";
  };
  return checks.map((check, at) =>
    failing === -1
      ? done
        ? passed(check)
        : "todo"
      : at < failing
        ? "ok"
        : at === failing
          ? "missing"
          : "todo",
  );
}

/** The route a picked or typed machine is kept as: Docker's spelling. */
export function routeOf(typed: string): string {
  const text = typed.trim();
  return text === "" || text.includes("://") ? text : `ssh://${text}`;
}

/** The route a machine typed for Docker's API over TLS is kept as: `tcp://` and the address. */
export function tcpRouteOf(typed: string): string {
  const text = typed.trim();
  return text === "" || text.includes("://") ? text : `tcp://${text}`;
}

/**
 * **How a kept machine is reached**: over TLS where it is a `tcp://` address with its files named.
 * A `tcp://` address with none is plain TCP, refused on its card until the person chooses TLS.
 */
export const overOf = (machine: PoolSetupStep["machine"] | undefined): Over =>
  machine?.route?.startsWith("tcp://") === true && machine.tls !== null ? "tls" : "ssh";

/** **How should purlis reach it?**, SSH first and recommended (#6265's route choice). */
function RouteChoice({ over, onChange }: { over: Over; onChange: (to: Over) => void }) {
  return (
    <Asked
      label="How should purlis reach it?"
      value={over}
      onChange={(to) => onChange(to === "tls" ? "tls" : "ssh")}
    >
      <Radio
        value="ssh"
        description="Signs in with your SSH keys and settings. Nothing changes on the other machine but what SSH needs."
      >
        <span className="pool-setup-choice">
          SSH <Recommended />
        </span>
      </Radio>
      <Radio
        value="tls"
        description="For a machine whose Docker is already set up to take connections, with certificates."
      >
        Docker&apos;s API over TLS
      </Radio>
    </Asked>
  );
}

function Asked({
  label,
  value,
  onChange,
  children,
}: {
  label: string;
  value: string;
  onChange: (to: string) => void;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <section className="pool-setup-action">
      <h5 id={id} className="pool-setup-h2">
        {label}
      </h5>
      <RadioGroup aria-labelledby={id} value={value} onChange={onChange}>
        {children}
      </RadioGroup>
    </section>
  );
}

/** The machine picked, folded into its facts once purlis contacts it, with Change. */
function Chosen({ step, onChange }: { step: PoolSetupStep; onChange?: () => void }) {
  const machine = step.machine;
  const tls = machine?.over === "tls";
  return (
    <Card>
      <Facts aria-label="What this pool connects to">
        <Fact label="Machine">{machine?.host ?? "The machine"}</Fact>
        <Fact label="Reached by">{tls ? "Docker's API over TLS" : "SSH"}</Fact>
        {tls && machine?.trusted_ca && (
          <Fact label="Its authority">
            <span className="pool-setup-choice">
              <Badge variant="ok">Trusted</Badge>
              {/* Its first eight pairs, as the prototype shows it: the whole is in the line. */}
              {`${machine.trusted_ca.slice(0, 23)}…`}
            </span>
          </Fact>
        )}
        {!tls && machine?.trusted && (
          <Fact label="Its key">
            <span className="pool-setup-choice">
              <Badge variant="ok">Trusted</Badge>
              {machine.trusted.fingerprint}
            </span>
          </Fact>
        )}
      </Facts>
      {onChange && (
        <Button variant="link" onPress={onChange}>
          Change
        </Button>
      )}
    </Card>
  );
}

/** A Podman connection's choice, apart from any SSH host's name. */
const PODMAN = "podman:";

/** A Docker context's choice, apart from any SSH host's or Podman connection's name (#6268). */
const CONTEXT = "context:";

/** What a context's radio says of it. */
const CONTEXT_SAYS = "From your Docker contexts";

/** **The pick**: the machines the person's SSH settings and Podman connections name, and another
 * one typed. */
function Pick({
  step,
  hosts,
  podmans,
  contexts,
  busy,
  onPick,
  onPickContext,
  onConnect,
}: {
  step: PoolSetupStep;
  hosts: readonly string[];
  podmans: readonly PoolSetupPodmanConnection[];
  /** The contexts reached over SSH (#6268). */
  contexts: readonly PoolSetupDockerContext[];
  busy: boolean;
  onPick: (route: string | null, identity: string | null) => void;
  onPickContext: (name: string) => void;
  onConnect: () => void;
}) {
  const kept = step.machine?.route ?? "";
  const keptIdentity = step.machine?.identity ?? null;
  const keptContext = step.machine?.context ?? null;
  const keptHost =
    keptIdentity === null && keptContext === null
      ? hosts.find((host) => routeOf(host) === kept)
      : undefined;
  const keptPodman =
    keptContext === null
      ? podmans.find((one) => one.route === kept && (one.identity ?? null) === keptIdentity)
      : undefined;
  const keptByContext = contexts.find((one) => one.name === keptContext);
  const offers = hosts.length + podmans.length + contexts.length > 0;
  // Until the person picks, the pick follows what is kept, and is none where nothing is: a pick is
  // kept as it is made, and the first SSH host may be no machine for a pool.
  const [chosen, setPicked] = useState<string>();
  const picked =
    chosen ??
    keptHost ??
    (keptPodman ? PODMAN + keptPodman.name : undefined) ??
    (keptByContext ? CONTEXT + keptByContext.name : undefined) ??
    (kept === "" && offers ? "" : "typed");
  const [typed, setTyped] = useState(
    keptHost !== undefined || keptPodman !== undefined || keptContext !== null
      ? ""
      : kept.replace(/^ssh:\/\//, ""),
  );
  const podman = picked.startsWith(PODMAN)
    ? podmans.find((one) => PODMAN + one.name === picked)
    : undefined;
  const context = picked.startsWith(CONTEXT)
    ? contexts.find((one) => CONTEXT + one.name === picked)
    : undefined;
  const route = context
    ? (context.route ?? "")
    : podman
      ? podman.route
      : picked === "typed"
        ? routeOf(typed)
        : picked && routeOf(picked);
  const identity = podman?.identity ?? null;
  // What is picked is kept as it is picked, so coming back finds it: the route and the key file
  // it signs in with, either of which may change alone, or the context it is read from, by its
  // name. Nothing is contacted.
  const asKept = context
    ? context.name === keptContext
    : route === kept && identity === keptIdentity && keptContext === null;
  useEffect(() => {
    if (asKept) return;
    const later = setTimeout(() => {
      if (context) onPickContext(context.name);
      else onPick(route === "" ? null : route, identity);
    }, 400);
    return () => clearTimeout(later);
  }, [asKept, context, route, identity, onPick, onPickContext]);
  const next = step.next;
  const host = step.machine?.host;
  return (
    <>
      {offers ? (
        <Asked label="Which machine?" value={picked} onChange={setPicked}>
          {hosts.map((one) => (
            <Radio key={one} value={one} description="From your SSH settings">
              {one}
            </Radio>
          ))}
          {podmans.map((one) => (
            <Radio
              key={PODMAN + one.name}
              value={PODMAN + one.name}
              description="From your Podman connections"
            >
              {one.name}
            </Radio>
          ))}
          {contexts.map((one) => (
            <Radio key={CONTEXT + one.name} value={CONTEXT + one.name} description={CONTEXT_SAYS}>
              {one.name}
            </Radio>
          ))}
          <Radio value="typed" description="A machine that isn't in your SSH settings.">
            Another machine
          </Radio>
        </Asked>
      ) : null}
      {(!offers || picked === "typed") && (
        <TextField
          label="Its address"
          value={typed}
          onChange={setTyped}
          placeholder="you@build-box"
          help="The same address you'd give ssh: your account on it, an @ and its name. An alias from your SSH settings works too."
        />
      )}
      {step.see && <SeeWhat text={step.see.text} note={step.see.note} />}
      <Action
        does={next?.does}
        main={route !== "" && route === kept && host ? `Connect to ${host}` : "Connect"}
        onMain={onConnect}
        lacks={route === "" || !asKept}
        pressing={busy}
      />
    </>
  );
}

/** The files a `tcp://` machine is reached with, as the person types them. */
type TlsTyped = {
  ca: string;
  cert: string;
  keyIn: "file" | "vault";
  key: string;
  vault: string;
  name: string;
};

/** **The machine reached over Docker's API over TLS** (#6267): its address, and under Options the
 * CA, the client certificate and the key, a file or a vault entry. Each is kept as it is typed,
 * as the SSH machine is, and nothing is contacted until Connect to. */
function TlsPick({
  plane,
  step,
  contexts,
  busy,
  onPick,
  onPickContext,
  onFiles,
  onConnect,
}: {
  plane: PlaneId;
  step: PoolSetupStep;
  /** The contexts reached over TLS (#6268), each with its own files. */
  contexts: readonly PoolSetupDockerContext[];
  busy: boolean;
  onPick: (route: string | null) => void;
  onPickContext: (name: string) => void;
  onFiles: (files: TlsTyped | null) => void;
  onConnect: () => void;
}) {
  const kept = step.machine?.route ?? "";
  const keptFiles = step.machine?.tls ?? null;
  const keptContext = step.machine?.context ?? null;
  // A context is picked by its name, and the core reads its route and files; never for the
  // person, so a machine typed stays typed.
  const [chosen, setChosen] = useState<string>();
  const picked =
    chosen ??
    (contexts.some((one) => one.name === keptContext) ? CONTEXT + (keptContext ?? "") : "typed");
  const byContext = picked.startsWith(CONTEXT);
  useEffect(() => {
    if (!picked.startsWith(CONTEXT)) return;
    const name = picked.slice(CONTEXT.length);
    if (name === keptContext) return;
    const later = setTimeout(() => onPickContext(name), 400);
    return () => clearTimeout(later);
  }, [picked, keptContext, onPickContext]);
  const [typed, setTyped] = useState(
    kept.startsWith("tcp://") ? kept.replace(/^tcp:\/\//, "") : "",
  );
  const [files, setFiles] = useState<TlsTyped>({
    ca: keptFiles?.ca ?? "",
    cert: keptFiles?.cert ?? "",
    keyIn: keptFiles?.key_vault ? "vault" : "file",
    key: keptFiles?.key ?? "",
    vault: keptFiles?.key_vault ?? "",
    name: keptFiles?.key_name ?? "",
  });
  // Once kept, the fields show the files as purlis keeps them: a path typed from the home
  // (`~/.docker/ca.pem`) is kept absolute.
  const keptOnce = keptFiles === null ? null : JSON.stringify(keptFiles);
  const [shownKept, setShownKept] = useState(keptOnce);
  if (keptOnce !== shownKept) {
    setShownKept(keptOnce);
    if (keptFiles !== null)
      setFiles({
        ca: keptFiles.ca,
        cert: keptFiles.cert,
        keyIn: keptFiles.key_vault ? "vault" : "file",
        key: keptFiles.key ?? "",
        vault: keptFiles.key_vault ?? "",
        name: keptFiles.key_name ?? "",
      });
  }
  const route = byContext ? kept : tcpRouteOf(typed);
  // The route is kept as it is typed, so coming back finds it. Nothing is contacted.
  useEffect(() => {
    if (byContext || route === kept) return;
    const later = setTimeout(() => onPick(route === "" ? null : route), 400);
    return () => clearTimeout(later);
  }, [byContext, route, kept, onPick]);
  const named =
    files.ca.trim() !== "" &&
    files.cert.trim() !== "" &&
    (files.keyIn === "file"
      ? files.key.trim() !== ""
      : files.vault.trim() !== "" && files.name.trim() !== "");
  const same =
    keptFiles !== null &&
    keptFiles.ca === files.ca.trim() &&
    keptFiles.cert === files.cert.trim() &&
    (files.keyIn === "file"
      ? keptFiles.key === files.key.trim()
      : keptFiles.key_vault === files.vault.trim() && keptFiles.key_name === files.name.trim());
  // The files are kept once the route is, and once all of them are named.
  useEffect(() => {
    if (byContext || route === "" || route !== kept || !named || same) return;
    const later = setTimeout(() => onFiles(files), 400);
    return () => clearTimeout(later);
  }, [byContext, route, kept, named, same, files, onFiles]);
  const set = (to: Partial<TlsTyped>) => setFiles((was) => ({ ...was, ...to }));
  // A context picked is kept once the core has read it.
  const contextKept = !byContext || picked === CONTEXT + (keptContext ?? "");
  const host = step.machine?.host;
  return (
    <>
      {contexts.length > 0 && (
        <Asked label="Which machine?" value={picked} onChange={setChosen}>
          {contexts.map((one) => (
            <Radio key={CONTEXT + one.name} value={CONTEXT + one.name} description={CONTEXT_SAYS}>
              {one.name}
            </Radio>
          ))}
          <Radio value="typed" description="A machine that isn't one of your Docker contexts.">
            Another machine
          </Radio>
        </Asked>
      )}
      {!byContext && (
        <TextField
          label="The machine's address"
          value={typed}
          onChange={setTyped}
          placeholder="lab.example.internal:2376"
          help="Its name, and the port Docker takes TLS connections on: 2376 unless it was set otherwise."
        />
      )}
      {!byContext && (
        <Options open={!same}>
          <p className="pool-setup-does">
            purlis reads these where they are, and checks the authority before every run.
          </p>
          <div className="pool-setup-grid">
            <TextField
              label="Authority (CA) file"
              value={files.ca}
              onChange={(ca) => set({ ca })}
              placeholder="~/.docker/ca.pem"
            />
            <TextField
              label="Certificate"
              value={files.cert}
              onChange={(cert) => set({ cert })}
              placeholder="~/.docker/cert.pem"
            />
          </div>
          <Asked
            label="Where is the key?"
            value={files.keyIn}
            onChange={(to) => set({ keyIn: to === "vault" ? "vault" : "file" })}
          >
            <Radio value="file" description="A file on this machine, beside the certificate.">
              In a file
            </Radio>
            <Radio
              value="vault"
              description="purlis writes it only for each run, in a folder of the run's own, and removes it after."
            >
              In a vault entry
            </Radio>
          </Asked>
          {files.keyIn === "file" ? (
            <TextField
              label="Key"
              value={files.key}
              onChange={(key) => set({ key })}
              placeholder="~/.docker/key.pem"
            />
          ) : (
            <SettingRow
              label="Vault entry"
              grouped
              control={(ids) => (
                <SecretField
                  ids={ids}
                  plane={plane}
                  required
                  picked={
                    files.vault === "" || files.name === ""
                      ? undefined
                      : { vault: files.vault, key: files.name }
                  }
                  onPick={(to) => set({ vault: to?.vault ?? "", name: to?.key ?? "" })}
                />
              )}
            />
          )}
        </Options>
      )}
      {step.see && <SeeWhat text={step.see.text} note={step.see.note} />}
      <Action
        does={step.next?.id === "connect-machine" ? step.next.does : undefined}
        // Named for the machine only once everything typed is kept, as the SSH pick is: what a
        // press of it reads is what Connect keeps.
        main={
          route !== "" && route === kept && same && contextKept && host
            ? `Connect to ${host}`
            : "Connect"
        }
        onMain={onConnect}
        lacks={route === "" || route !== kept || !same || !contextKept}
        pressing={busy}
      />
    </>
  );
}

/** **The authority a TLS machine's certificate is signed by**, to check before it is trusted. */
function ConfirmCa({
  step,
  busy,
  onTrust,
  onNotIt,
  merged,
  onTrustAndCreate,
}: {
  step: PoolSetupStep;
  busy: boolean;
  onTrust: (fingerprint: string) => Promise<void>;
  onNotIt: () => void;
  merged?: Merged;
  onTrustAndCreate?: (fingerprint: string) => Promise<void> | undefined;
}) {
  const machine = step.machine;
  const ca = machine?.ca;
  if (!machine || !ca) return null;
  const host = machine.host ?? "the machine";
  return (
    <>
      <h5 className="pool-setup-h2">Check it&apos;s the right machine&apos;s authority</h5>
      {step.findings.map((finding) => (
        <p key={finding} className="pool-setup-does">
          {finding}
        </p>
      ))}
      <Facts aria-label="The authority">
        <Fact label="Issued to">{ca.subject ?? "No name it gives"}</Fact>
        <Fact label="Its file">{ca.file}</Fact>
      </Facts>
      <CodeBlock
        label={`${host}'s authority, SHA-256`}
        text={ca.fingerprint}
        copy="Copy fingerprint"
      />
      {step.see && <SeeWhat open note={step.see.note} text={step.see.text} />}
      {merged && <MergedFields merged={merged} host={host} />}
      <Action
        does={
          merged
            ? `Keeps this CA for pool ${merged.name.trim() || merged.recommended}, checks Docker on ${host} and that it has room for the runner image, then makes the pool's runner there.`
            : step.next?.does
        }
        main={merged ? "Trust and create the pool" : "Trust this machine"}
        reserve={["Trust this machine", "Trust and create the pool", "Continue"]}
        icon={<KeyRound aria-hidden size={16} />}
        unavailable={busy}
        lacks={merged?.readingImage || merged?.taken}
        onMain={() =>
          merged && onTrustAndCreate ? onTrustAndCreate(ca.fingerprint) : onTrust(ca.fingerprint)
        }
      >
        {merged && (
          <Button variant="secondary" onPress={() => onTrust(ca.fingerprint)} unavailable={busy}>
            Trust this machine only
          </Button>
        )}
        <Button variant="ghost" onPress={onNotIt} unavailable={busy}>
          This isn&apos;t it
        </Button>
      </Action>
    </>
  );
}

/** **The key the machine showed**, to check before it is trusted (#6265 choices 6 and 7). */
function Confirm({
  step,
  busy,
  onTrust,
  onNotIt,
  merged,
  onTrustAndCreate,
}: {
  step: PoolSetupStep;
  busy: boolean;
  onTrust: (fingerprint: string) => Promise<void>;
  onNotIt: () => void;
  /** Where Connect and Pool are one (#7191): the pool's name and who can sign in. */
  merged?: Merged;
  onTrustAndCreate?: (fingerprint: string) => Promise<void> | undefined;
}) {
  const machine = step.machine;
  const key = machine?.key;
  if (!machine || !key) return null;
  const host = machine.host ?? "the machine";
  return (
    <>
      <h5 className="pool-setup-h2">Check it&apos;s the right machine</h5>
      {step.findings.map((finding) => (
        <p key={finding} className="pool-setup-does">
          {finding}
        </p>
      ))}
      <CodeBlock
        label={`${host}'s key, ${key.algorithm}`}
        text={key.fingerprint}
        copy="Copy fingerprint"
      />
      {step.see && (
        <SeeWhat open={machine.known !== true} note={step.see.note} text={step.see.text} />
      )}
      {merged && <MergedFields merged={merged} host={host} />}
      <Action
        does={
          merged
            ? `Keeps this key for pool ${merged.name.trim() || merged.recommended}, checks Docker on ${host} and that it has room for the runner image, then makes the pool's runner there. purlis connects only to a machine showing this key.`
            : step.next?.does
        }
        main={merged ? "Trust and create the pool" : "Trust this machine"}
        reserve={["Trust this machine", "Trust and create the pool", "Continue"]}
        icon={<KeyRound aria-hidden size={16} />}
        unavailable={busy}
        lacks={merged?.readingImage || merged?.taken}
        onMain={() =>
          merged && onTrustAndCreate ? onTrustAndCreate(key.fingerprint) : onTrust(key.fingerprint)
        }
      >
        {merged && (
          <Button variant="secondary" onPress={() => onTrust(key.fingerprint)} unavailable={busy}>
            Trust this machine only
          </Button>
        )}
        <Button variant="ghost" onPress={onNotIt} unavailable={busy}>
          This isn&apos;t it
        </Button>
      </Action>
    </>
  );
}

/** **What was checked on the machine**, the failing line marked. */
function Checked({ step, done }: { step: PoolSetupStep; done: boolean }) {
  const host = step.machine?.host ?? "the machine";
  const over = overOf(step.machine);
  const verdicts = verdictsOf(step.cause, done, over, engineCheckedOf(step.machine));
  return (
    <>
      <h5 className="pool-setup-h2">{`Docker on ${host}`}</h5>
      <CheckList aria-label={`What purlis checked on ${host}`}>
        {checksOf(over).map((check, at) => {
          // A line's time is the core's, by the cause it would fail with (#7191).
          const times = (step.machine?.took ?? []).filter((one) =>
            check.causes.includes(one.cause),
          );
          const ms = times.reduce<number | null>(
            (sum, one) => (one.took_ms == null ? sum : (sum ?? 0) + one.took_ms),
            null,
          );
          const waiting = times.find((one) => one.waiting_on)?.waiting_on;
          return (
            <CheckLine
              key={check.title(host)}
              verdict={verdicts[at] ?? "todo"}
              title={
                verdicts[at] === "warn" ? "purlis couldn't measure its disk" : check.title(host)
              }
              trail={ms === null ? undefined : <Took ms={ms} />}
            >
              {waiting && <WaitingOn text={waiting} />}
            </CheckLine>
          );
        })}
      </CheckList>
    </>
  );
}

export function ConnectStep({
  step,
  shown,
  plane,
  onShown,
  changed,
  onNext,
  onConnectAgain,
  adding,
}: {
  step: PoolSetupStep;
  shown: PoolSetupShown;
  plane: PlaneId;
  /**
   * The pool being made, held above the step (#7191): where it is given, Connect and Pool are
   * one for a new pool, and Trust and create the pool runs every check to a linked runner.
   */
  adding?: Adding;
  /** What a press of Connect to or Trust this machine read, with its finding laid over. */
  onShown: (shown: PoolSetupShown) => void;
  /** Something was kept: read again. */
  changed: () => void;
  onNext: () => void;
  /** Connect again (#6268): a new pool's setup on the machine the pool's context names now. */
  onConnectAgain?: (prefill: PoolSetupPrefill) => void;
}) {
  const [hosts, setHosts] = useState<readonly string[]>([]);
  const [podmans, setPodmans] = useState<readonly PoolSetupPodmanConnection[]>([]);
  const [contexts, setContexts] = useState<readonly PoolSetupDockerContext[]>([]);
  const [pressing, setPressing] = useState<Pressing>();
  const [trouble, setTrouble] = useState<string>();
  /** Send to your admin's words shown (#6272): nothing is asked of the core, only shown. */
  const [forAdmin, setForAdmin] = useState(false);
  useEffect(() => {
    let live = true;
    void commands.poolSetupSshHosts().then((answer) => {
      if (live && answer.status === "ok") setHosts(answer.data);
    });
    void commands.poolSetupPodmanConnections().then((answer) => {
      if (live && answer.status === "ok") setPodmans(answer.data);
    });
    void commands.poolSetupDockerContexts().then((answer) => {
      if (live && answer.status === "ok") setContexts(answer.data);
    });
    return () => {
      live = false;
    };
  }, []);
  /** A call that failed before the core could answer: why, where a refusal is said. */
  const notDone = (why: unknown) => setTrouble(whyOf(why));
  const host = step.machine?.host ?? "the machine";
  // The route chosen: a kept tcp:// machine is reached over TLS, until the person picks another.
  const [chosenOver, setOver] = useState<Over>();
  const over = chosenOver ?? overOf(step.machine);
  /** The key or authority last confirmed for the machine picked, and what was pressed with it. */
  const confirmed = useRef<{ fingerprint: string; creates: boolean }>(undefined);
  const pick = (route: string | null, identity: string | null = null) => {
    confirmed.current = undefined;
    return commands
      .poolSetupMachine(route, identity)
      .then((answer) => {
        if (answer.status === "error") setTrouble(answer.error);
        else changed();
      })
      .catch(notDone);
  };
  const pickContext = (name: string) => {
    void commands
      .poolSetupDockerContext(name)
      .then((answer) => {
        if (answer.status === "error") setTrouble(answer.error);
        else changed();
      })
      .catch(notDone);
  };
  /** Keep the pool as it is (#6268): it stays on its route, and forgets its context's name. */
  const keepAsItIs = () => {
    if (shown.pool === null) return;
    setPressing("keeping");
    setTrouble(undefined);
    return commands
      .poolSetupKeepPoolAsItIs(shown.pool)
      .then((answer) => {
        if (answer.status === "error") setTrouble(answer.error);
        else changed();
      })
      .catch(notDone)
      .finally(() => setPressing(undefined));
  };
  const connect = () => {
    confirmed.current = undefined;
    setPressing("connecting");
    setTrouble(undefined);
    return commands
      .poolSetupConnect(plane)
      .then((answer) => {
        if (answer.status === "error") setTrouble(answer.error);
        else onShown(answer.data);
      })
      .catch(notDone)
      .finally(() => setPressing(undefined));
  };
  /** A made pool's machine looked at again now, whatever wait a failing forward was in. */
  const checkAgain = () => {
    setPressing("checking");
    setTrouble(undefined);
    return commands
      .poolSetupCheckAgain(plane)
      .then((answer) => {
        if (answer.status === "error") setTrouble(answer.error);
        else onShown(answer.data);
      })
      .catch(notDone)
      .finally(() => setPressing(undefined));
  };
  /** **Check and trust again** (#6270): a made pool's machine met again, without its pin, for the
   *  person to check what it shows now. */
  const checkAndTrustAgain = (pool: string) => {
    setPressing("connecting");
    setTrouble(undefined);
    return commands
      .poolSetupCheckAndTrustAgain(plane, pool)
      .then((answer) => {
        if (answer.status === "error") setTrouble(answer.error);
        else onShown(answer.data);
      })
      .catch(notDone)
      .finally(() => setPressing(undefined));
  };
  const [owned, setOwned] = useState(false);
  const [offered, setOffered] = useState<ReleaseImage>();
  const newPool = shown.pool === null && adding !== undefined;
  const readingImage = offered === undefined;
  // The image of the kind chosen at the Pool step (#9610).
  const kind = adding?.chosen.image === "builds" ? "dev_lane" : "runner";
  useEffect(() => {
    if (!newPool) return;
    let live = true;
    void readReleaseImage(kind).then((read) => {
      if (live) setOffered(read);
    });
    return () => {
      live = false;
    };
  }, [newPool, kind]);
  const recommended = shown.recommended ?? "";
  const naming = adding?.typed ?? shown.name ?? "";
  // The Start the last Trust and create named, and the step it is on, as the Pool step's Create.
  const pressed = useRef<string>(undefined);
  const readStep = useCallback(
    () =>
      pressed.current === undefined
        ? Promise.resolve(null)
        : commands.startChatStep(pressed.current),
    [],
  );
  /** **Trust and create the pool** (#7191): every check from first contact to a linked runner. */
  const trustAndCreate = (fingerprint: string) => {
    // Until purlis has said which image it offers, there is nothing to say it names none (#7871).
    if (!adding || readingImage) return;
    const named = offered && "image" in offered ? offered.image : undefined;
    const team = adding.chosen.image === "team" || named === undefined;
    const using = team ? adding.chosen.team.trim() : (named ?? "");
    const wanted = asked(naming.trim() === "" ? recommended : naming, using, adding.chosen);
    if (wanted === undefined || using === "") {
      // Only a build that names none is said to; an image that could not be read says why.
      setTrouble(
        using === ""
          ? offered.state === "trouble"
            ? offered.trouble
            : "This build of purlis names no runner image, so give one by its digest."
          : "A limit under Options isn't a whole number.",
      );
      return;
    }
    confirmed.current = { fingerprint, creates: true };
    const start = mintStartId();
    pressed.current = start;
    setPressing("creating");
    setTrouble(undefined);
    return commands
      .poolSetupTrustAndCreate(plane, fingerprint, owned, wanted, start)
      .then((answer) => {
        if (answer.status === "error") return setTrouble(answer.error);
        // The rest of the window lists the new pool too, a refused one that was kept included.
        void rereadPools();
        onShown(answer.data.shown);
        if (answer.data.breaks.length > 0) {
          adding.set({ making: false, breaks: answer.data.breaks });
          return setTrouble(
            `The image breaks what a runner needs: ${answer.data.breaks.join(" ")} Nothing was made.`,
          );
        }
        // A refused add keeps the pool, Refused, with its reason: the status bar says it.
        if (answer.data.refused) return setTrouble(answer.data.refused);
        adding.set({ making: false });
        changed();
      })
      .catch(notDone)
      .finally(() => setPressing(undefined));
  };
  const merged: Merged | undefined = newPool
    ? {
        name: naming,
        recommended,
        onName: adding.type,
        taken: shown.others.includes(naming.trim()),
        owned,
        onOwned: setOwned,
        readingImage,
      }
    : undefined;
  const trust = (fingerprint: string) => {
    confirmed.current = { fingerprint, creates: false };
    setPressing("trusting");
    setTrouble(undefined);
    // A made pool met again keeps the pin confirmed in place of its own (#6270).
    const made = shown.pool;
    return (
      made === null
        ? commands.poolSetupTrust(plane, fingerprint)
        : commands.poolSetupTrustAgain(plane, made, fingerprint)
    )
      .then((answer) => {
        if (answer.status === "error") setTrouble(answer.error);
        else onShown(answer.data);
      })
      .catch(notDone)
      .finally(() => setPressing(undefined));
  };
  /** **Check again for a pool not made yet** (D6): what was confirmed is held to again, and the
   *  press that failed goes on from there. The core refuses it where the machine shows another key
   *  by then, as a cause of its own, and Check again then reads the key it shows now. */
  const checkNewAgain = () => {
    const was = confirmed.current;
    if (was === undefined || step.cause === null || step.cause === "here") return connect();
    return was.creates ? trustAndCreate(was.fingerprint) : trust(was.fingerprint);
  };
  const keepFiles = (files: TlsTyped | null) => {
    void commands
      .poolSetupTlsFiles(
        plane,
        files?.ca.trim() ?? "",
        files?.cert.trim() ?? "",
        files?.keyIn === "file" ? files.key.trim() : null,
        files?.keyIn === "vault" ? files.vault.trim() : null,
        files?.keyIn === "vault" ? files.name.trim() : null,
      )
      .then((answer) => {
        if (answer.status === "error") setTrouble(answer.error);
        else onShown(answer.data);
      })
      .catch(notDone);
  };
  const madePool = shown.pool !== null;
  /** Who can sign in there (#6271): kept for the pool to be made, or a made pool's own mark. */
  // Sent on Save alone, with the pin it was given for: one trusted again since refuses it.
  const answer = (owned: boolean) => {
    setTrouble(undefined);
    const made = shown.pool;
    const pin = step.machine?.pin ?? "";
    return (
      made === null
        ? commands.poolSetupChooseOwned(owned, pin)
        : commands.setRemotePoolOwned(made, owned, pin)
    )
      .then((kept) => {
        if (kept.status === "error") setTrouble(kept.error);
        else changed();
      })
      .catch(notDone);
  };
  // A made pool's machine is never forgotten: This isn't it reads it again as it stands.
  const notIt = () => (madePool ? checkAgain() : pick(null));
  // A pool whose add was not taken is never Connected beside its Not added bar (#7191).
  const turnedDown = poolStateOf(shown as WithPoolState)?.state === "refused";
  const done = step.state === "done" && !turnedDown;
  const meeting = step.next?.id === "trust-machine";
  // A tcp:// machine is refused on its card until the person chooses a route (#6267): chosen
  // TLS, the pick with Options open says how to name its files; chosen SSH, it is read again.
  const refused =
    (step.cause === "plain-tcp" && chosenOver === undefined) || step.cause === "not-a-route";
  /** Said beside each wait that signs in. */
  const approve = over === "ssh" ? ` ${APPROVE_SIGN_IN}` : "";
  // Plain TCP and an address that isn't one are refusals of what was typed, never findings of
  // the machine: once the person chose a route they are only stale until the next read.
  const declined = step.cause === "plain-tcp" || step.cause === "not-a-route";
  const finding = step.state === "attention" && !declined;
  // The pool's Docker context names another route (ADR 0123 §7): every check of the pool holds.
  const moved = step.cause === "context-moved";
  // Every line passed, the engine's included, only where doctor ran them all (#6272 review).
  const everyPassed = verdictsOf(
    step.cause,
    done,
    overOf(step.machine),
    engineCheckedOf(step.machine),
  ).every((one) => one === "ok");
  // The person's own image isn't built for the machine (#6272): a new setup on it, to pick one.
  const anotherImage = step.next?.id === "change-image";
  // A made pool whose pin no longer holds is checked and trusted again (#6270).
  const againPool = madePool && step.next?.id === "check-and-trust-again" ? shown.pool : null;

  return (
    <>
      <StepHead
        title={
          (finding || meeting) && madePool ? `Check ${host} again` : "Connect to the other machine"
        }
        tag={
          done ? (
            everyPassed ? (
              <Badge variant="ok">Every check passed</Badge>
            ) : (
              <Badge variant="ok">Connected</Badge>
            )
          ) : undefined
        }
        lead={
          done
            ? `${host} is ready to run your chats.`
            : over === "tls"
              ? "Choose the machine, and check it's the one you mean. purlis keeps no copy of your certificates: it reads them where they are."
              : "Choose the machine, and check it's the one you mean. purlis keeps no password or key of yours: SSH signs in with your own agent."
        }
      />
      {trouble && (
        <Say tone="trouble" title="That didn't work">
          <p className="pool-setup-p">{trouble}</p>
        </Say>
      )}
      {done || finding || meeting ? (
        <Chosen step={step} onChange={madePool ? undefined : notIt} />
      ) : null}
      {!done && !finding && !meeting && !refused && !madePool && (
        <RouteChoice
          over={over}
          onChange={(to) => {
            setOver(to);
            // A machine kept for the other route is forgotten; one that fits this one stays.
            const route = step.machine?.route;
            const tcp = route?.startsWith("tcp://") === true;
            if (route && tcp !== (to === "tls")) pick(null);
          }}
        />
      )}
      {!done && !finding && !meeting && !refused && over === "ssh" && (
        <Pick
          step={step}
          hosts={hosts}
          podmans={podmans}
          contexts={contexts.filter((one) => one.over === "ssh")}
          busy={pressing !== undefined}
          onPick={pick}
          onPickContext={pickContext}
          onConnect={connect}
        />
      )}
      {!done && !finding && !meeting && !refused && over === "tls" && (
        <TlsPick
          plane={plane}
          step={step}
          contexts={contexts.filter((one) => one.over === "tls")}
          busy={pressing !== undefined}
          onPick={pick}
          onPickContext={pickContext}
          onFiles={keepFiles}
          onConnect={connect}
        />
      )}
      {pressing === "connecting" && (
        <Busy>
          {over === "tls"
            ? `Checking ${host}'s certificate. This only reads.`
            : `Asking ${host} for its key. This only reads.`}
        </Busy>
      )}
      {meeting && over === "ssh" && (
        <Confirm
          step={step}
          busy={pressing !== undefined}
          onTrust={trust}
          onNotIt={notIt}
          merged={merged}
          onTrustAndCreate={trustAndCreate}
        />
      )}
      {meeting && over === "tls" && (
        <ConfirmCa
          step={step}
          busy={pressing !== undefined}
          onTrust={trust}
          onNotIt={notIt}
          merged={merged}
          onTrustAndCreate={trustAndCreate}
        />
      )}
      {pressing === "creating" && (
        <MakingLine
          pool={naming.trim() === "" ? recommended : naming.trim()}
          readStep={readStep}
          says={`Checking Docker on ${host}, then making the pool's runner there. If it lacks the runner image, purlis downloads it there first, which can take up to an hour on a slow connection.${approve}`}
        />
      )}
      {pressing === "trusting" && (
        <Busy>{`Checking Docker on ${host}. This only reads.${approve}`}</Busy>
      )}
      {pressing === "checking" && (
        <Busy>
          {madePool
            ? `Checking ${host} again. If it lacks the runner image, purlis downloads it there first, which can take a few minutes.${approve}`
            : `Checking ${host} again. This only reads.${approve}`}
        </Busy>
      )}
      {refused && (
        <Say
          tone="attention"
          title={
            step.cause === "plain-tcp"
              ? `purlis won't use ${host}'s Docker without TLS`
              : (TITLES[step.cause ?? "here"] ?? TITLES.here ?? "")
          }
          actions={
            <>
              <Button variant="primary" onPress={notIt}>
                {step.next?.label ?? "Change the machine"}
              </Button>
              {step.cause === "plain-tcp" && (
                <Button variant="secondary" onPress={() => setOver("tls")}>
                  Use TLS instead
                </Button>
              )}
            </>
          }
        >
          {step.findings.map((one) => (
            <p key={one} className="pool-setup-p">
              {one}
            </p>
          ))}
        </Say>
      )}
      {(done || finding) && <Checked step={step} done={done || moved} />}
      {finding && (
        <Say
          tone="trouble"
          title={
            step.cause === "pool-pin-changed" && overOf(step.machine) === "tls"
              ? "The authority isn't the one you trusted"
              : anotherImage
                ? ANOTHER_IMAGE
                : (TITLES[step.cause ?? "here"] ?? TITLES.here ?? "")
          }
          actions={
            moved ? (
              <>
                <Button
                  variant="primary"
                  unavailable={pressing === "keeping"}
                  onPress={() => step.prefill && onConnectAgain?.(step.prefill)}
                >
                  {step.next?.label ?? "Connect again"}
                </Button>
                <Button
                  variant="secondary"
                  pending={pressing === "keeping"}
                  unavailable={pressing !== undefined}
                  onPress={keepAsItIs}
                >
                  {step.other?.label ?? "Keep the pool as it is"}
                </Button>
              </>
            ) : (
              <>
                {anotherImage ? (
                  <Button
                    variant="primary"
                    onPress={() => step.prefill && onConnectAgain?.(step.prefill)}
                  >
                    {step.next?.label ?? "Use another image"}
                  </Button>
                ) : againPool !== null ? (
                  <>
                    <Button
                      variant="primary"
                      unavailable={pressing !== undefined}
                      onPress={() => checkAndTrustAgain(againPool)}
                    >
                      {step.next?.label ?? "Check and trust again"}
                    </Button>
                    <Button
                      variant="secondary"
                      unavailable={pressing !== undefined}
                      onPress={checkAgain}
                    >
                      Check again
                    </Button>
                  </>
                ) : (
                  <Button
                    variant="primary"
                    unavailable={pressing !== undefined}
                    onPress={
                      step.next?.id === "change-machine"
                        ? notIt
                        : madePool
                          ? checkAgain
                          : checkNewAgain
                    }
                  >
                    {step.next?.id === "change-machine" ? "Change the machine" : "Check again"}
                  </Button>
                )}
                {!madePool && !anotherImage && step.next?.id !== "change-machine" && (
                  <Button variant="secondary" unavailable={pressing !== undefined} onPress={notIt}>
                    Change the machine
                  </Button>
                )}
                {step.also?.id === "send-to-admin" && step.admin !== null && (
                  <Button
                    variant="secondary"
                    aria-expanded={forAdmin}
                    onPress={() => setForAdmin((open) => !open)}
                  >
                    {step.also.label}
                  </Button>
                )}
              </>
            )
          }
        >
          {step.findings.map((one) => (
            <p key={one} className="pool-setup-p">
              {one}
            </p>
          ))}
        </Say>
      )}
      {finding && forAdmin && step.admin !== null && (
        <>
          <p className="pool-setup-p">
            {`Send these words to the admin of ${host}, by chat or email. They hold no password, token, key or credential.`}
          </p>
          <CodeBlock label="For your admin" text={step.admin} />
        </>
      )}
      {finding && step.see && <SeeWhat text={step.see.text} note={step.see.note} />}
      {done && (
        <WhoCanSignIn
          host={host}
          owned={step.machine?.owned === true}
          over={step.machine?.over === "tls" ? "tls" : "ssh"}
          onSave={answer}
          forgetsLoginsOf={shown.pool ?? undefined}
        />
      )}
      {done && (
        <Action
          does={`Keeps ${host} as this pool's machine. Next, you choose its image and limits.`}
          main="Continue"
          reserve={["Trust this machine", "Continue"]}
          onMain={onNext}
        />
      )}
      {done && <SeeWhat text={step.see?.text ?? ""} note={step.see?.note} />}
    </>
  );
}
