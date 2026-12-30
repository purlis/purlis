// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * PROTOTYPE, throwaway, never merged. What each section asks, its one press, and what is said of
 * its work. The three structures place these; none draws a field of its own.
 */
import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { Loader2, Server } from "lucide-react";
import { Badge } from "../ui/badge/Badge";
import { Button, ButtonRow } from "../ui/button/Button";
import { CheckLine, CheckList } from "../ui/checks/Checks";
import { Checkbox, CheckboxGroup } from "../ui/choice/Checkbox";
import { OptionCard, OptionCards, Radio, RadioGroup } from "../ui/choice/Radio";
import { Switch } from "../ui/choice/Switch";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Disclosure } from "../ui/disclosure/Disclosure";
import { TextField } from "../ui/field/Field";
import { NoticeBox, NoticeMark, NoticeMessage, NoticeTitle } from "../ui/notice/Notice";
import { Select } from "../ui/select/Select";
import { tookWords } from "../poolsetup/took";
import {
  CLUSTERS,
  CPUS,
  FILES,
  FINGERPRINT,
  MACHINES,
  MEMORY,
  PARTS,
  PLACES,
  PROFILES,
  TITLES,
  cannotInstall,
  isDone,
  keyLacks,
  keyWrong,
  needsKey,
  needsOnlyMe,
  nextPart,
  partKind,
  partsOn,
  poolsOf,
  workSaid,
  type Draft,
  type Place,
  type SectionId,
  type Undoes,
  type WorkKind,
} from "./model";

export type Asked = { at: SectionId; patch: Partial<Draft>; undoes: Undoes };
export type Held = {
  d: Draft;
  name: string;
  now: number;
  asked: Asked | undefined;
  set: (patch: Partial<Draft>) => void;
  /** Changes an answer: at once where it undoes nothing, else asked first. */
  change: (at: SectionId, patch: Partial<Draft>) => void;
  answer: (yes: boolean) => void;
  begin: (kind: WorkKind) => void;
  stop: () => void;
  open: (at: SectionId) => void;
  taken: (name: string) => boolean;
};
export const HeldContext = createContext<Held | null>(null);
export function useHeld(): Held {
  const held = useContext(HeldContext);
  if (!held) throw new Error("no draft");
  return held;
}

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

const P = ({ children }: { children: ReactNode }) => <p className="pool-setup-p">{children}</p>;
export const Does = ({ children }: { children: ReactNode }) => (
  <p className="pool-setup-does">{children}</p>
);

/** **Work in progress**: what runs, for how long, what it waits on, and Stop. */
export function WorkLine() {
  const { d, now, stop } = useHeld();
  if (!d.work) return null;
  const said = workSaid(d, d.work.kind);
  const ran = Math.max(0, Math.floor((now - d.work.since) / 1000));
  return (
    <div className="pd-work">
      <Loader2 aria-hidden size={18} className="spinning" />
      <div>
        <p className="pd-work-doing">
          {said.doing}{" "}
          <span className="pd-time">
            {tookWords(Math.max(ran, 0) * 1000 || 0)?.replace(".0", "")}
          </span>
        </p>
        <Does>
          {said.usual}.{said.on && ran >= 3 && <> Waiting on {said.on}.</>}
        </Does>
      </div>
      <Button onPress={stop}>Stop</Button>
    </div>
  );
}

/** **What went wrong here**, with its own words folded under it and one useful action. */
export function FailureSay() {
  const { d, set, begin, open } = useHeld();
  const [copied, setCopied] = useState(false);
  const failed = d.failed;
  if (!failed) return null;
  const { fix } = failed;
  const press = () => {
    if (fix.act === "admin") set({ failed: undefined, admin: {} });
    else if (fix.act === "copy") {
      void navigator.clipboard?.writeText(fix.copy ?? "");
      setCopied(true);
    } else if (fix.act === "open") {
      set({ failed: undefined });
      open(fix.at ?? failed.at);
    } else {
      const again: Partial<Record<SectionId, WorkKind>> = {
        cluster: "check",
        install: nextPart(d),
        claim: "claim",
        machine: "meet",
        runner: "runner",
        add: "add",
        signins: "signin",
        try: "try",
      };
      const kind = again[failed.at];
      if (kind) begin(kind);
    }
  };
  return (
    <Say
      tone="trouble"
      title={failed.title}
      actions={
        <Button variant="primary" onPress={press}>
          {copied ? "Copied" : fix.label}
        </Button>
      }
    >
      <p className="pd-flat">{failed.why}</p>
      {fix.copy && <code className="pd-command">{fix.copy}</code>}
      {failed.said && (
        <p className="pd-flat pd-said">
          It said: <code>{failed.said}</code>
        </p>
      )}
    </Say>
  );
}

const WORD: Partial<Record<SectionId, string>> = {
  place: "where chats run",
  cluster: "the cluster",
  claim: "the pool",
  machine: "the machine",
  runner: "the runner",
};

/** **What a change undoes, before it happens.** */
export function UndoAsk() {
  const { d, asked, answer } = useHeld();
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => ref.current?.focus(), []);
  if (!asked) return null;
  const what = WORD[asked.at] ?? TITLES[asked.at].toLowerCase();
  return (
    <div ref={ref} tabIndex={-1} role="group" aria-label={`Change ${what}?`} className="pd-ask">
      <Say
        tone="attention"
        title={`Change ${what}?`}
        actions={
          <>
            <Button variant="primary" onPress={() => answer(true)}>
              Change {what}
            </Button>
            <Button onPress={() => answer(false)}>Keep it as it is</Button>
          </>
        }
      >
        {asked.undoes.gone.length > 0 && (
          <>
            <p className="pd-flat">What this undoes:</p>
            <ul className="pd-list">
              {asked.undoes.gone.map((one) => (
                <li key={one}>{one}</li>
              ))}
            </ul>
          </>
        )}
        {asked.undoes.stays.length > 0 && (
          <>
            <p className="pd-flat">What stays, and purlis won&apos;t remove:</p>
            <ul className="pd-list">
              {asked.undoes.stays.map((one) => (
                <li key={one}>{one}</li>
              ))}
            </ul>
          </>
        )}
        {asked.at === "place" && d.place && (
          <p className="pd-flat">
            Your answers for {PLACES[d.place].title.toLowerCase()} are kept, in case you come back.
          </p>
        )}
      </Say>
    </div>
  );
}

/** The draft as its fields show it: with the pick being asked about in its place. */
function useShown(at: SectionId): Draft {
  const { d, asked } = useHeld();
  return asked?.at === at ? { ...d, ...asked.patch } : d;
}

export function NameField() {
  const { d, set, taken } = useHeld();
  const name = d.named ?? d.suggest ?? "";
  const clash = !d.replaces && d.named !== undefined && d.named !== "" && taken(d.named);
  return (
    <TextField
      className="pd-field"
      label="Name"
      value={name}
      placeholder={d.suggest}
      onChange={(named) => set({ named })}
      error={
        clash ? `Another pool or draft is named ${d.named}. Give this one its own name.` : undefined
      }
      help={
        d.named
          ? "Yours alone: teammates never see it."
          : "purlis suggested this name. It follows what you choose below until you type your own."
      }
    />
  );
}

export function PlaceFields({ compact = false }: { compact?: boolean }) {
  const { change } = useHeld();
  const shown = useShown("place");
  const pick = (to: string) => change("place", { place: to as Place });
  const places = Object.entries(PLACES) as [Place, (typeof PLACES)[Place]][];
  if (compact)
    return (
      <Select
        aria-label="Where chats run"
        className="pd-field"
        value={shown.place ?? ""}
        placeholder="Choose where"
        options={places.map(([value, { title }]) => ({ value, label: title }))}
        onValueChange={pick}
      />
    );
  return (
    <OptionCards aria-label="Where chats run" value={shown.place ?? null} onChange={pick}>
      {places.map(([value, { title, detail }]) => (
        <OptionCard
          key={value}
          value={value}
          icon={<Server size={18} />}
          title={title}
          detail={detail}
        />
      ))}
    </OptionCards>
  );
}

const ANOTHER = "another";

function ClusterFields() {
  const { d, change } = useHeld();
  const shown = useShown("cluster");
  const [typing, setTyping] = useState(false);
  const [file, setFile] = useState("");
  const read = d.checked === d.context && d.context ? CLUSTERS[d.context] : undefined;
  return (
    <>
      <Select
        aria-label="Cluster"
        className="pd-field"
        value={typing ? ANOTHER : shown.context ? `${shown.file}|${shown.context}` : ""}
        placeholder="Choose a cluster"
        options={[
          ...FILES.flatMap(({ file: from, contexts, current }) =>
            contexts.map((name) => ({
              value: `${from}|${name}`,
              label: name === current ? `${name}, the one kubectl uses now` : name,
              group: from,
            })),
          ),
          { value: ANOTHER, label: "In another kubeconfig file…", stays: true },
        ]}
        onValueChange={(to) => {
          setTyping(to === ANOTHER);
          if (to === ANOTHER) return;
          const [from, context] = to.split("|");
          change("cluster", { file: from, context });
        }}
      />
      {typing && (
        <div className="pd-row">
          <TextField
            className="pd-field"
            label="Kubeconfig file"
            value={file}
            onChange={setFile}
            placeholder="~/clusters/lab.yaml"
          />
          <Button
            isDisabled={file.trim() === ""}
            onPress={() => {
              const from = file.trim();
              if (!FILES.some((one) => one.file === from))
                FILES.push({ file: from, contexts: ["lab"], current: "" });
              CLUSTERS.lab ??= { version: "v1.36.4", ready: false, may: true, pools: [] };
              setTyping(false);
              change("cluster", { file: from, context: "lab" });
            }}
          >
            Read this file
          </Button>
        </div>
      )}
      <Does>
        These are the clusters in the kubeconfig files on this machine. purlis reaches one with your
        own sign-in, and keeps only the file&apos;s path and the cluster&apos;s name.
      </Does>
      {read && (
        <CheckList aria-label={`What ${d.context} has`}>
          <CheckLine verdict="ok" title={`Kubernetes ${read.version}, and your sign-in works`} />
          {read.ready ? (
            <CheckLine verdict="ok" title="purlis's cluster operator runs here already" />
          ) : read.may ? (
            <CheckLine verdict="ok" title="You may install what purlis needs here" />
          ) : (
            <CheckLine verdict="missing" title="You may not install what purlis needs here">
              Your cluster&apos;s admin can. The next section has the words to send them.
            </CheckLine>
          )}
        </CheckList>
      )}
    </>
  );
}

const ADMIN_WORDS = `Hello. I'd like our Kubernetes cluster to run my purlis chats, and purlis's check
found it lacks what I can't add with my own sign-in. Could you have a look?

What it needs: purlis's cluster operator, installed as this guide says:
https://github.com/purlis/purlis/blob/main/docs/cluster-pool-setup.md

Once it's there, send me the pool's name and its key. My draft notices by itself.`;

function InstallFields() {
  const { d } = useHeld();
  const on = partsOn(d);
  if (d.admin && !d.admin.ready)
    return (
      <>
        <Say tone="news" title="Waiting for your admin">
          purlis looks at {d.context} again by itself, every half minute while this is open and
          every ten minutes while it&apos;s closed. Needs you gets one entry when it&apos;s ready.
        </Say>
        <P>Send these words to your cluster&apos;s admin. They hold no password, token or key.</P>
        <CodeBlock label="For your admin" text={ADMIN_WORDS} />
      </>
    );
  if (cannotInstall(d) && !d.failed)
    return (
      <Say tone="attention" title={`${d.context} needs its admin`}>
        purlis isn&apos;t on this cluster, and your sign-in has no right to install it. Nothing was
        changed. purlis can write the words to send, and then waits and checks for you.
      </Say>
    );
  if (d.context && (CLUSTERS[d.context]?.ready || d.admin?.ready))
    return <P>Your team installed purlis on {d.context}, so there is nothing to add.</P>;
  return (
    <CheckList aria-label="Parts of the install">
      {PARTS.map((part) => {
        const kind = partKind(part.id);
        const busy = d.work?.kind === kind;
        const took = tookWords(d.took[kind]);
        return (
          <CheckLine
            key={part.id}
            verdict={on.includes(part.id) ? "ok" : busy ? "running" : "todo"}
            title={part.name}
            trail={on.includes(part.id) && took && <span className="pool-setup-took">{took}</span>}
          >
            {part.line}
          </CheckLine>
        );
      })}
    </CheckList>
  );
}

function ClaimFields() {
  const { d, change, set } = useHeld();
  const shown = useShown("claim");
  const pools = poolsOf(d);
  const [image, setImage] = useState(d.image ?? "");
  return (
    <>
      {pools.length > 0 ? (
        <Select
          aria-label="Pool in the cluster"
          className="pd-field"
          value={shown.poolThere ?? ""}
          options={pools.map((value) => ({ value, label: value }))}
          onValueChange={(poolThere) => change("claim", { poolThere })}
        />
      ) : (
        <P>
          {d.context} has no pool yet, so purlis makes one named <strong>team</strong>. Teammates
          can claim runners of their own from it later.
        </P>
      )}
      {needsKey(d) ? (
        <TextField
          className="pd-field"
          label="Operator key your admin gave you"
          value={d.key ?? ""}
          onChange={(key) => set({ key })}
          placeholder="ed25519:…"
          error={keyWrong(d)}
          help={
            d.key && !keyWrong(d)
              ? "It is the key the pool names. purlis links only to runners vouched for with it."
              : "It proves the runner comes from your team's operator. purlis can't look it up for you: a key read from the cluster would prove nothing."
          }
        />
      ) : (
        <Does>The operator&apos;s key was made from here, so there is nothing to check.</Does>
      )}
      {pools.length === 0 && (
        <Disclosure label="Options" level={5} defaultExpanded={d.image !== undefined}>
          <div className="pool-setup-fold-body">
            <div className="pd-row">
              <TextField
                className="pd-field"
                label="Runner image"
                value={image}
                onChange={setImage}
                placeholder="ghcr.io/purlis/purlis-runner, of this version"
                help="Left empty, the image this version of purlis was released with."
              />
              <Button
                isDisabled={image === (d.image ?? "")}
                onPress={() => change("claim", { image: image || undefined })}
              >
                Use this image
              </Button>
            </div>
          </div>
        </Disclosure>
      )}
    </>
  );
}

function MachineFields() {
  const { d, change, set } = useHeld();
  const shown = useShown("machine");
  const known = MACHINES.filter((one) => d.place === "remote" || !one.from.includes("Docker"));
  const own = shown.machine !== undefined && !known.some((one) => one.id === shown.machine);
  const [typing, setTyping] = useState(own);
  const [address, setAddress] = useState(own ? shown.machine : "");
  return (
    <>
      <Select
        aria-label="Machine"
        className="pd-field"
        value={typing ? ANOTHER : (shown.machine ?? "")}
        placeholder="Choose a machine"
        options={[
          ...known.map(({ id, from }) => ({ value: id, label: id, group: from })),
          { value: ANOTHER, label: "Another address…", stays: true },
        ]}
        onValueChange={(to) => {
          setTyping(to === ANOTHER);
          if (to !== ANOTHER) change("machine", { machine: to });
        }}
      />
      {typing && (
        <div className="pd-row">
          <TextField
            className="pd-field"
            label="Address"
            value={address}
            onChange={setAddress}
            placeholder="you@build-box"
            help="A user and an address. purlis signs in the way ssh does."
          />
          <Button
            isDisabled={!address?.trim() || address.trim() === d.machine}
            onPress={() => change("machine", { machine: address?.trim() })}
          >
            Connect
          </Button>
        </div>
      )}
      {d.met && d.met === d.machine && (
        <>
          <CodeBlock
            label={
              d.trusted ? `${d.machine}'s key, which you trusted` : `The key ${d.machine} shows`
            }
            text={FINGERPRINT}
            copy="Copy fingerprint"
          />
          {!d.trusted && (
            <>
              <Does>
                To be sure it is the right machine, run this on {d.machine}. It prints the same
                fingerprint.
              </Does>
              <code className="pd-command">ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub</code>
              <ButtonRow>
                <Button variant="primary" onPress={() => set({ trusted: true })}>
                  Trust {d.machine}
                </Button>
              </ButtonRow>
            </>
          )}
        </>
      )}
    </>
  );
}

function RunnerFields() {
  const { change } = useHeld();
  const shown = useShown("runner");
  return (
    <>
      <RadioGroup
        aria-label="What it runs"
        value={shown.runs}
        onChange={(runs) => change("runner", { runs: runs as Draft["runs"] })}
      >
        <Radio value="chats" description="A smaller image, with what chats need.">
          Chats <Badge variant="accent">Recommended</Badge>
        </Radio>
        <Radio value="builds" description="Has compilers and build tools too, and is larger.">
          Chats and code builds
        </Radio>
      </RadioGroup>
      <div className="pd-row">
        <div className="pd-labelled">
          <span id="pd-cpus">CPUs</span>
          <Select
            aria-labelledby="pd-cpus"
            value={shown.cpus}
            options={CPUS.map((value) => ({ value, label: value }))}
            onValueChange={(cpus) => change("runner", { cpus })}
          />
        </div>
        <div className="pd-labelled">
          <span id="pd-memory">Memory</span>
          <Select
            aria-labelledby="pd-memory"
            value={shown.memory}
            options={MEMORY.map((value) => ({ value, label: value }))}
            onValueChange={(memory) => change("runner", { memory })}
          />
        </div>
      </div>
    </>
  );
}

function SignInFields() {
  const { d, set } = useHeld();
  const asks = d.place === "cluster" || d.place === "remote";
  return (
    <>
      {asks && (
        <Switch isSelected={d.onlyMe === true} onChange={(onlyMe) => set({ onlyMe })}>
          {d.place === "cluster"
            ? "Only I can use this runner"
            : `Only I, and people I trust with my sign-ins, can sign in to ${d.machine}`}
        </Switch>
      )}
      {asks && (
        <Does>
          purlis keeps sign-ins on it only while this is on, as anyone else there could use them.
        </Does>
      )}
      <CheckboxGroup aria-label="Profiles to sign in">
        {PROFILES.map((one) => (
          <Checkbox
            key={one.id}
            isSelected={d.profiles.includes(one.id)}
            onChange={(on) =>
              set({
                profiles: on
                  ? [...d.profiles, one.id]
                  : d.profiles.filter((other) => other !== one.id),
              })
            }
          >
            {one.name}
            {d.signed.includes(one.id) && <Badge variant="ok">Signed in</Badge>}
          </Checkbox>
        ))}
      </CheckboxGroup>
      <Does>GitHub: chats there use the account you are signed in to on this machine.</Does>
    </>
  );
}

export function Fields({ id, compact }: { id: SectionId; compact?: boolean }) {
  const { d, name } = useHeld();
  switch (id) {
    case "place":
      return <PlaceFields compact={compact} />;
    case "cluster":
      return <ClusterFields />;
    case "install":
      return <InstallFields />;
    case "claim":
      return <ClaimFields />;
    case "machine":
      return <MachineFields />;
    case "runner":
      return <RunnerFields />;
    case "add":
      return (
        <P>
          purlis goes in your account on {d.machine}, needs no admin rights there, and starts again
          by itself when the machine does.
        </P>
      );
    case "signins":
      return <SignInFields />;
    case "try":
      return (
        <P>
          purlis starts one chat on it, waits for its answer, and ends it. Then{" "}
          <strong>{name}</strong> is a pool, and you can run chats on it.
        </P>
      );
  }
}

export type Press = {
  label: string;
  does: string;
  run: () => void;
  lacks?: string;
  skip?: () => void;
  see?: string;
};
/** **A section's one press**, and what it does, said before it. */
export function pressOf(id: SectionId, held: Held): Press | undefined {
  const { d, begin, set } = held;
  if (d.work || isDone(d, id) || d.failed?.at === id) return undefined;
  switch (id) {
    case "install": {
      if (d.admin) return undefined;
      if (cannotInstall(d))
        return {
          label: "Send to your admin",
          does: "Shows the words to send, and waits for the cluster to be ready. Nothing is sent for you.",
          run: () => set({ admin: {} }),
        };
      const left = PARTS.length - partsOn(d).length;
      const kind = nextPart(d);
      return {
        label:
          left === PARTS.length
            ? `Install ${left} parts`
            : left === 1
              ? "Install the last part"
              : `Install the other ${left}`,
        does: `Adds what isn't ticked above to ${d.context}, one after another, with your own sign-in. Others on the cluster can use it too. You can stop between parts.`,
        run: () => kind && begin(kind),
        see: `kubectl --context ${d.context} apply --server-side -k agent-sandbox/v1.0.6\nkubectl --context ${d.context} apply --server-side -f crds.yaml -f policy.yaml\nkubectl --context ${d.context} -n purlis-system create secret generic purlis-operator-key …\nkubectl --context ${d.context} apply --server-side -f operator.yaml`,
      };
    }
    case "claim":
      return {
        label: poolsOf(d).length > 0 ? "Make my runner" : "Make the pool and my runner",
        does: `Makes a runner on ${d.context} that is yours alone, and pairs it with this machine.`,
        lacks: keyLacks(d) ? "Paste the operator key first." : undefined,
        run: () => begin("claim"),
      };
    case "runner":
      return {
        label: "Make the runner",
        does: `Downloads the runner image and starts it in Docker on ${d.place === "here" ? "this machine" : d.machine}.`,
        run: () => begin("runner"),
        see: `purlis pool add ${held.name} --cpus ${d.cpus} --memory ${d.memory.replace(" GB", "g")}${d.place === "remote" ? ` --on ssh://${d.machine}` : ""}`,
      };
    case "add":
      return {
        label: `Install purlis on ${d.machine}`,
        does: `Copies purlis to your account on ${d.machine} and starts it there.`,
        run: () => begin("add"),
      };
    case "signins":
      return {
        label: "Sign in",
        does: "Opens each profile's sign-in page in your browser. The sign-in is kept on this pool alone.",
        lacks: needsOnlyMe(d)
          ? "Turn on the switch above first, or skip."
          : d.profiles.length === 0
            ? "Pick a profile first, or skip."
            : undefined,
        run: () => begin("signin"),
        skip: () => set({ skipped: true }),
      };
    case "try":
      return {
        label: "Start a test chat",
        does:
          d.skipped && d.signed.length === 0
            ? "No profile is signed in, so this checks the runner alone. You can sign in later, under Profiles."
            : "Uses one short turn of your first profile.",
        run: () => begin("try"),
      };
    default:
      return undefined;
  }
}

export function PressRow({ press }: { press: Press }) {
  return (
    <section className="pool-setup-action" aria-label="What to do next">
      <Does>{press.lacks ?? press.does}</Does>
      <ButtonRow size="lg">
        <Button variant="primary" onPress={press.run} isDisabled={press.lacks !== undefined}>
          {press.label}
        </Button>
        {press.skip && <Button onPress={press.skip}>Skip for now</Button>}
      </ButtonRow>
      {press.see && (
        <Disclosure label="See what this does" level={5}>
          <div className="pool-setup-fold-body">
            <CodeBlock label="Commands" text={press.see} />
          </div>
        </Disclosure>
      )}
    </section>
  );
}

/** What stands under a section's fields: the question, the work, the failure, the stop. */
export function Under({ id }: { id: SectionId }) {
  const { d, asked } = useHeld();
  const here = d.work && isWorkAt(d.work.kind, id);
  return (
    <>
      {asked?.at === id && <UndoAsk key={JSON.stringify(asked.patch)} />}
      {here && <WorkLine />}
      {d.failed?.at === id && <FailureSay />}
      {d.stopped && !d.work && id === stoppedAt(d) && (
        <Say tone="news" title="Stopped">
          {d.stopped}
        </Say>
      )}
    </>
  );
}
const isWorkAt = (kind: WorkKind, id: SectionId) =>
  id ===
  (kind.startsWith("part:")
    ? "install"
    : ((
        { check: "cluster", meet: "machine", signin: "signins" } as Partial<
          Record<WorkKind, SectionId>
        >
      )[kind] ?? kind));
const stoppedAt = (d: Draft): SectionId => d.stoppedAt ?? "place";
