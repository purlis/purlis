// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useId, useRef, useState } from "react";
import { whyOf } from "./commandAnswer";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, Loader2 } from "lucide-react";
import {
  commands,
  POOL_NETWORK_CHECKED,
  type PlaneId,
  type PoolSetupAction,
  type PoolSetupContexts,
  type PoolSetupPrefill,
  type PoolSetupShown,
  type PoolSetupStep,
} from "./bindings";
import { listen, untilStopped } from "./here";
import { Notice } from "./Notice";
import { askNewChatOnPool } from "./settings/links";
import {
  CheckStep,
  ClusterFields,
  ClusterPoolStep,
  ContextOptions,
  InstallStep,
} from "./poolsetup/ClusterSteps";
import { ConnectStep } from "./poolsetup/ConnectStep";
import { Action, Busy, Recommended, SeeWhat, StepHead } from "./poolsetup/parts";
import { GET_HELP_SAYS, GetHelp, PoolSetupPlane } from "./poolsetup/GetHelp";
import { IdentityStep } from "./poolsetup/IdentityStep";
import { NativeHost } from "./poolsetup/NativeHost";
import { NOTHING_CHOSEN, PoolStep, type Chosen } from "./poolsetup/PoolStep";
import { NotReadNotice } from "./poolsetup/NotReadNotice";
import { SetupLeftNotice } from "./poolsetup/SetupLeftNotice";
import { SignInProgram } from "./poolsetup/SignInProgram";
import { SignInsStep } from "./poolsetup/SignInsStep";
import { tookWords } from "./poolsetup/took";
import { ForgetPoolDialog, machineAnswers } from "./poolsetup/ForgetPool";
import { barStateOf, PoolStatusBar, type Where } from "./poolsetup/PoolStatusBar";
import { WithStanding } from "./poolsetup/standing";
import { poolStateOf, type WithPoolState } from "./poolsetup/poolState";
import { TryStep } from "./poolsetup/TryStep";
import {
  closePoolSetup,
  forgetPool,
  pickPool,
  readReleaseImage,
  rereadPools,
  pickPoolSetupMachine,
  onlyAMake,
  removePool,
  startANewPoolSetup,
  useSetupMake,
  startPoolSetupOn,
  usePools,
  usePoolSetupOpen,
  usePoolSetupStart,
  type SetupLeft,
} from "./pools";
import { Button } from "./ui/button/Button";
import { Card } from "./ui/card/Card";
import { OptionCard, OptionCards } from "./ui/choice/Radio";
import { Server } from "lucide-react";
import { STEP_STATES, StepList, type StepState } from "./ui/steps/Steps";

/**
 * **A new pool's setup** (spec #4469, #4480), in Settings › Pools, where the pool shown otherwise
 * is (#10265): it takes anyone from nothing to a working chat on a pool, its steps at the start or
 * over the one shown, each with one main action. **Only for a new pool**: what an existing one
 * keeps is changed in its own Settings, never by going through steps again.
 *
 * **What it shows, the core reads** (`purlis_core::poolsetup`): each step's state, what purlis found
 * and what to do next, read again as it opens, after each press, and every few seconds while
 * it waits on Docker (Q28). The sentences that frame a step are the guide's; a state's are the
 * core's, so the guide and `purlis pool setup` say the same.
 *
 * **Nothing changes but on a step's own button** (Q31), and each says what it will do before it is
 * pressed. Choosing Docker and the name given are kept as they are made, so coming back resumes.
 *
 * **Each step has two more levels** (#4481, Q30): Options, with every setting and the recommended
 * value marked, and See what this does, with the commands the button runs ({@link SeeWhat}). A pool
 * made by hand under the name typed is noticed, and setup follows it.
 *
 * **Add a pool… starts a new pool's setup** (#6256, #9925): always from its first step, the name
 * empty and one no pool has recommended. Close setup puts it away whenever the person likes: a pool
 * it made is in the list. Its last screen offers Add another pool. Each start draws it from its
 * first read ({@link usePoolSetupStart}), and says the setup it replaced where that one had made no
 * pool, or was open here when Add was pressed in another window ({@link SetupLeftNotice}, #9952).
 *
 * Every step has its screen. Forge sign-in signs the person in to their forge in place, as
 * Settings › Accounts does (#8244). Try it ends setup on a real chat started on the pool (#4483),
 * and its last screen opens a chat there in the window's own picker.
 */

/** How often the tab asks again while it waits on Docker. */
const RECHECK_MS = 5000;
/** How often a step waiting for an admin, or on a cluster's pool, is checked again while the tab is
 *  open (#4496): each check signs in to the cluster. */
const ADMIN_RECHECK_MS = 30_000;

const STATES: readonly string[] = STEP_STATES;

function stateOf(step: PoolSetupStep): StepState {
  return STATES.includes(step.state) ? (step.state as StepState) : "later";
}

type Read =
  | { state: "reading" }
  | { state: "trouble"; trouble: string }
  | { state: "read"; shown: PoolSetupShown };

/** A recheck that runs by itself, said once and politely (Q28). */
function Rechecking() {
  return (
    <p className="pool-setup-recheck" role="status">
      <Loader2 aria-hidden size={14} className="spinning" />
      <span>Checking again by itself every few seconds.</span>
    </p>
  );
}

function Findings({ step }: { step: PoolSetupStep }) {
  return (
    <>
      {step.findings.map((finding) => (
        <p key={finding} className="pool-setup-p">
          {finding}
        </p>
      ))}
    </>
  );
}

const WHERE_TITLE = "Where should your chats run?";
const WHERE_LEAD =
  "Right now your chats run directly on this machine. A pool gives each chat a separate machine, so it can work on its own.";

/**
 * The Where step: what purlis found of Docker or of the person's cluster, the one thing to do
 * about it, and the place purlis didn't recommend, to take instead (#4492).
 */
function Where({
  step,
  kind,
  contexts,
  onNext,
  onChose,
  onChoseRemote,
  onChoseCluster,
  onRecheck,
  onAnswered,
  onStartChat,
  said,
  pool,
}: {
  step: PoolSetupStep;
  /** The pool this setup made, if any: three places are offered only before there is one. */
  pool: string | null;
  /** Where the chats of this setup run: `docker`, `cluster` or `remote-docker` (#6266). */
  kind: string;
  contexts: PoolSetupContexts;
  onNext: () => void;
  onChose: () => void;
  /** Docker on another machine, with the machine to open Connect with where there is one. */
  onChoseRemote: (prefill?: PoolSetupPrefill | null) => void;
  /** The context chosen, and the one kubeconfig file it is read from (#7192). */
  onChoseCluster: (context: string, kubeconfig: string) => void;
  onRecheck: () => void;
  /** Reads again once the question about the sign-in program is answered, and settles with it. */
  onAnswered: () => Promise<unknown>;
  /** Opens the picker for a new chat on a pool this step added itself (#10266). */
  onStartChat: (pool: string) => void;
  said: (trouble: string) => void;
}) {
  const [picking, pick] = useState(
    kind === "remote-docker" ? "remote" : kind === "cluster" ? "cluster" : "local",
  );
  /** A machine is being added on this step (#10266): another choice would lose its answer. */
  const [adding, setAdding] = useState(false);
  const [kubeconfig, setKubeconfig] = useState(contexts.kubeconfig ?? "");
  const next = step.next;
  const inUse = contexts.chosen ?? contexts.recommended ?? undefined;
  const [context, setContext] = useState<string | undefined>(inUse);
  const sameFile = (file: string) => file.trim() === (contexts.kubeconfig ?? "");
  // One file's context is never kept with another file: it is picked again once that is read.
  const nameFile = (file: string) => {
    setKubeconfig(file);
    setContext(sameFile(file) ? inUse : undefined);
  };
  const cluster = kind === "cluster";
  /** The person would rather reach another context than run this one's program. */
  const [another, setAnother] = useState(false);
  const signsIn = contexts.signs_in;
  const press = (action: PoolSetupAction) => {
    if (action.url) void openUrl(action.url);
    else if (action.id === "start-docker") {
      void commands.poolSetupOpenDocker().then((answer) => {
        if (answer.status === "error") said(answer.error);
      });
    } else if (action.id === "use-docker") onChose();
    else if (action.id === "use-cluster") {
      const to = context ?? contexts.recommended ?? contexts.names[0];
      if (to === undefined) said("Choose a context first.");
      else onChoseCluster(to, kubeconfig.trim());
    } else onRecheck();
  };
  const also = step.also;
  const other = also && (
    <Button variant="secondary" onPress={() => press(also)}>
      {also.label}
    </Button>
  );
  // **Nothing runs on a context before the person said yes to the program it signs in with.**
  if (signsIn && !another)
    return (
      <SignInProgram
        asks={signsIn}
        of={{ pool, kubeconfig: contexts.kubeconfig, context: contexts.chosen ?? signsIn.context }}
        onAnswered={onAnswered}
        // The context of a pool already made is changed in its own Settings.
        onAnother={() => (pool === null ? setAnother(true) : pickPool(pool, "settings"))}
      />
    );
  // **Every place, always** (#7191): This machine, another one with Docker, one without (#10266),
  // and a cluster, while there is no pool. The cluster is reachable whatever Docker here is, and whether or not a
  // context was found: the card says what it lacks. A cluster chosen stays here to see and change
  // until there is a pool (#11086).
  if (step.other || step.also || (pool === null && (cluster || step.state !== "done"))) {
    const needsDocker = step.state === "attention" && !signsIn;
    const local = kind === "docker" ? next : (step.other ?? also);
    const remote = kind === "remote-docker" ? next : (step.other ?? undefined);
    const clusterNext = kind === "cluster" ? next : (also ?? undefined);
    const here = kind === "docker" && step.state !== "attention";
    const named = picking === "cluster";
    const chosen = picking === "remote" ? remote : picking === "local" ? local : undefined;
    // The core's own words for each way on, and Continue where it is already the one chosen.
    const chosenAlready =
      step.state === "done" &&
      picking === (kind === "docker" ? "local" : cluster ? "cluster" : "remote") &&
      (!named || (sameFile(kubeconfig) && context === contexts.chosen));
    const clusterLabel = clusterNext?.id === "use-cluster" ? clusterNext.label : "Use this cluster";
    const mainLabel = chosenAlready
      ? "Continue"
      : named
        ? clusterLabel
        : (chosen?.label ??
          (cluster && step.state === "done"
            ? picking === "remote"
              ? "Use another machine"
              : "Use this machine"
            : "Continue"));
    // Another machine's Docker is reached with this one's command, and there is none here.
    const missingHere = picking === "remote" && kind === "remote-docker" && needsDocker;
    const canCluster = context !== undefined && kubeconfig.trim() !== "";
    return (
      <>
        <StepHead title={WHERE_TITLE} lead={WHERE_LEAD} />
        <OptionCards
          aria-label="Where your chats run"
          value={picking}
          onChange={pick}
          isDisabled={adding}
        >
          <OptionCard
            value="local"
            icon={<Server size={18} />}
            title={
              <span className="pool-setup-choice">This machine {here && <Recommended />}</span>
            }
            detail="Docker on this machine runs your chats, each in its own container."
          />
          <OptionCard
            value="remote"
            icon={<Server size={18} />}
            title={<span className="pool-setup-choice">Another machine with Docker</span>}
            detail="A second Mac, a Linux box or a server, reached over SSH. Your chats keep running there while this machine sleeps."
          />
          <OptionCard
            value="native"
            icon={<Server size={18} />}
            title={<span className="pool-setup-choice">A Linux machine without Docker</span>}
            detail="Reached over SSH. Your chats run right on it, as your account there, with its tools and sign-ins. It needs systemd, and Linux 6.12 or later is best."
          />
          <OptionCard
            value="cluster"
            icon={<Server size={18} />}
            title={<span className="pool-setup-choice">A Kubernetes cluster</span>}
            detail="Your team's cluster. Each chat gets its own pod, made for you alone by the cluster operator. purlis signs in with your kubeconfig."
          />
        </OptionCards>
        {picking === "native" && <NativeHost onStartChat={onStartChat} onAdding={setAdding} />}
        {(picking === "local" || missingHere) &&
          (needsDocker ? (
            <Card>
              <Findings step={step} />
              <Rechecking />
            </Card>
          ) : (
            !signsIn && <Findings step={step} />
          ))}
        {/* A context purlis never signs in with: the fields say so themselves where there is none. */}
        {named && cluster && needsDocker && contexts.names.length > 0 && (
          <Card>
            <Findings step={step} />
          </Card>
        )}
        {named && (
          <ClusterFields
            contexts={contexts}
            kubeconfig={kubeconfig}
            onKubeconfig={nameFile}
            context={context}
            onContext={setContext}
          />
        )}
        {!named && picking !== "native" && step.see && (
          <SeeWhat text={step.see.text} note={step.see.note} />
        )}
        {picking !== "native" && (
          <Action
            does={
              chosenAlready
                ? undefined
                : named
                  ? "Keeps this context for the pool. Next, doctor looks at what the cluster has."
                  : chosen?.does
            }
            main={picking === "local" && needsDocker && !chosen ? undefined : mainLabel}
            lacks={named && !chosenAlready && !canCluster}
            reserve={[local?.label, remote?.label, clusterLabel, mainLabel, "Continue"].filter(
              (one): one is string => one !== undefined,
            )}
            onMain={() => {
              if (named) {
                if (chosenAlready) onNext();
                else if (canCluster) onChoseCluster(context, kubeconfig.trim());
              } else if (missingHere && remote) press(remote);
              else if (picking === "remote") {
                if (kind === "remote-docker" && step.state === "done") onNext();
                else if (step.prefill && kind === "docker") onChoseRemote(step.prefill);
                else onChoseRemote();
              } else if (needsDocker && chosen) press(chosen);
              else if (kind === "docker" && step.state === "done") onNext();
              else onChose();
            }}
          />
        )}
      </>
    );
  }
  // Nothing here can do it for the person: the words say what to do, and the recheck notices.
  const onlySaid = next?.id === "use-local-docker";
  return (
    <>
      <StepHead title={WHERE_TITLE} lead={WHERE_LEAD} />
      <div className="pool-setup-terms">
        <p className="pool-setup-term">
          <strong>A pool</strong> is the place your chats run instead of directly on this machine.
        </p>
        <p className="pool-setup-term">
          <strong>A runner</strong> is one separate machine in that pool. A chat there can only
          touch what you send to it.
        </p>
      </div>
      {step.state === "attention" ? (
        <Card>
          <Findings step={step} />
          <Rechecking />
        </Card>
      ) : step.state === "done" ? (
        <>
          <p className="pool-setup-p">
            <strong>Chats will run on:</strong> {step.line}.
          </p>
          {cluster && contexts.kubeconfig !== null && (
            <p className="pool-setup-p">
              <strong>Kubeconfig file:</strong> <code>{contexts.kubeconfig}</code>
            </p>
          )}
        </>
      ) : cluster ? (
        <Findings step={step} />
      ) : (
        <>
          <Findings step={step} />
          <p className="pool-setup-p">
            <strong>Why Docker:</strong> it is already running here, so you can have a working chat
            in a few minutes.
          </p>
        </>
      )}
      {cluster && step.state !== "done" && (
        <ContextOptions contexts={contexts} value={context} onChange={setContext} />
      )}
      {step.see && <SeeWhat text={step.see.text} note={step.see.note} />}
      {next && onlySaid ? (
        <Action does={next.does}>{other}</Action>
      ) : next ? (
        <Action
          does={next.does}
          main={next.label}
          icon={next.url ? <ExternalLink aria-hidden size={14} /> : undefined}
          onMain={() => press(next)}
        >
          {other}
        </Action>
      ) : (
        <Action main="Continue" onMain={onNext}>
          {cluster && pool !== null && (
            <Button variant="secondary" onPress={() => pickPool(pool, "settings")}>
              Change it in the pool&apos;s settings
            </Button>
          )}
        </Action>
      )}
    </>
  );
}

/** A later step, whose own screen comes with its ticket: what the core finds, and what to do. */
function Found({ step, onRecheck }: { step: PoolSetupStep; onRecheck: () => void }) {
  return (
    <>
      <StepHead title={step.name} />
      <Findings step={step} />
      {step.next?.id === "check-again" ? (
        <Action does={step.next.does} main={step.next.label} onMain={onRecheck} />
      ) : (
        step.next && <Action does={step.next.does} />
      )}
      {step.see && <SeeWhat text={step.see.text} note={step.see.note} />}
    </>
  );
}

/**
 * **Sign-ins on a cluster pool not marked as the person's own** (#4071): its one button shows the
 * pool's own Settings, where This is my own is. The step reads again itself once the pools this
 * machine keeps say the pool is marked (#4494).
 */
function MarkAsOwn({
  step,
  pool,
  onMarked,
}: {
  step: PoolSetupStep;
  pool: string | null;
  onMarked: () => void;
}) {
  const pools = usePools();
  const owned =
    pools.read.state === "read" &&
    (pools.read.shown.clusters ?? []).some((one) => one.name === pool && one.owned);
  useEffect(() => {
    if (owned) onMarked();
  }, [owned, onMarked]);
  return (
    <>
      <StepHead title={step.name} />
      <Findings step={step} />
      {step.next && (
        <Action
          does={step.next.does}
          main={step.next.label}
          onMain={() => {
            if (pool !== null) pickPool(pool, "settings");
          }}
        />
      )}
    </>
  );
}

type SetupProps = {
  plane: PlaneId;
  /** The workspace in front, where there is one: where Try it starts its chat. */
  workspace?: string;
};

export function PoolSetup(props: SetupProps) {
  const start = usePoolSetupStart();
  usePoolSetupOpen(true);
  const heading = useId();
  // The pool this setup made, once it did: Close setup goes on to it.
  const [made, setMade] = useState<string>();
  const heardMade = useCallback((pool: string | null) => {
    setMade(pool ?? undefined);
    // It stands in the list from here on.
    if (pool !== null) void rereadPools();
  }, []);
  return (
    <PoolSetupPlane.Provider value={props.plane}>
      <section className="pool-detail" aria-labelledby={heading}>
        <header className="pool-detail-head">
          <div>
            <h3 id={heading} className="ui-text-title">
              New pool
            </h3>
            <p className="ui-text-secondary">
              Your choices are saved as you go, and a pool made here stays in the list.
            </p>
          </div>
          <Button size="sm" onPress={() => closePoolSetup(made)}>
            Close setup
          </Button>
        </header>
        <PoolSetupGuide key={start.count} left={start.left} onPool={heardMade} {...props} />
      </section>
    </PoolSetupPlane.Provider>
  );
}

/** Where `setup` makes its pool, as the person chose it: the kind, and its cluster or machine. */
function placeOf(setup: PoolSetupShown): string {
  const { kubeconfig, chosen } = setup.contexts;
  const machine = setup.steps.find((one) => one.id === "connect")?.machine;
  return JSON.stringify(
    setup.kind === "cluster" ? ["cluster", kubeconfig, chosen] : [setup.kind, machine?.route],
  );
}

function PoolSetupGuide({
  plane,
  workspace,
  onPool,
  left,
}: SetupProps & {
  /** The pool this setup made, or none, as each read says it. */
  onPool: (pool: string | null) => void;
  /** The setup this one replaced, where there is one to say (#9952). */
  left?: SetupLeft;
}) {
  const [read, setRead] = useState<Read>({ state: "reading" });
  const [showing, setShowing] = useState<string>();
  const [trouble, setTrouble] = useState<string>();
  /** Another place or cluster is being kept: the steps read before it are not shown. */
  const [keeping, setKeeping] = useState(false);
  /** The draft a name typed here started, until a read says which draft is shown. */
  const [named, setNamed] = useState<string>();
  const draft = (read.state === "read" ? read.shown.draft : undefined) ?? named ?? null;
  const { made, any, setMade, startedDraft } = useSetupMake(draft);
  /** Opened while a pool was being made: the page Create was pressed on is gone, and with it
   *  the read it would have asked for once the pool was made. */
  const cameBack = useRef(any);
  // As it is for the draft drawn now, for a read or a closing that outlives this drawing.
  const setMadeNow = useRef(setMade);
  useEffect(() => {
    setMadeNow.current = setMade;
  }, [setMade]);
  const [forgetting, setForgetting] = useState(false);
  const [typed, setTyped] = useState<string>();
  const [chosen, choose] = useState<Chosen>(NOTHING_CHOSEN);
  // The runner image this build names, for a Pool made in a cluster (#4494).
  const [releaseImage, setReleaseImage] = useState<string>();
  useEffect(() => {
    let gone = false;
    void readReleaseImage().then((read) => {
      if (!gone && "image" in read) setReleaseImage(read.image);
    });
    return () => {
      gone = true;
    };
  }, []);
  const reads = useRef(0);
  /** The read on its way, so a slow Docker is waited for and never asked twice at once. */
  const reading = useRef(0);
  /**
   * The newest read whose answer is shown. Only an answer older than it is dropped: one that a
   * later read merely started after is shown, or presses faster than a read would drop them all
   * (#10966).
   */
  const settled = useRef(0);
  /** Whether something moved during the read on its way, which may have missed it. */
  const missed = useRef(false);

  /** A read through `run`: the plain read, or one that first tries a forward again or runs doctor. */
  /** The draft and the place the last read was of: what Create said of one place is no word on
   *  another. */
  const last = useRef<{ draft: string | null; place: string }>(undefined);
  const rereadThrough = useCallback(
    function through(run: typeof commands.poolSetup) {
      const mine = ++reads.current;
      reading.current = mine;
      return run(plane).then((answer) => {
        if (reading.current === mine) reading.current = 0;
        if (mine <= settled.current) return;
        settled.current = mine;
        if (missed.current && reading.current === 0) {
          missed.current = false;
          void through(commands.poolSetup);
        }
        if (answer.status === "ok") {
          const now = { draft: answer.data.draft ?? null, place: placeOf(answer.data) };
          if (last.current?.draft === now.draft && last.current.place !== now.place)
            setMadeNow.current(onlyAMake, now.draft);
          last.current = now;
          if (now.draft !== null || answer.data.pool !== null) setNamed(undefined);
        }
        // A refusal of a pool that stands now is over.
        if (answer.status === "ok" && answer.data.pool !== null) {
          const step = answer.data.steps.find((one) => one.id === "pool");
          if (step?.state !== "attention")
            setMadeNow.current(
              (was) => (was.refused ? { making: was.making } : was),
              answer.data.draft ?? null,
            );
        }
        // What went wrong starting Docker is over once Docker needs nothing.
        if (answer.status === "ok" && answer.data.steps[0]?.state !== "attention")
          setTrouble(undefined);
        setRead(
          answer.status === "ok"
            ? { state: "read", shown: answer.data }
            : { state: "trouble", trouble: answer.error },
        );
      });
    },
    [plane],
  );
  const reread = useCallback(() => void rereadThrough(commands.poolSetup), [rereadThrough]);
  useEffect(() => {
    if (!cameBack.current || any) return;
    cameBack.current = false;
    reread();
  }, [any, reread]);
  // What was said here was seen, and goes with the page. What a make says once the page is gone
  // waits for the next one.
  useEffect(() => () => setMadeNow.current(onlyAMake), []);
  /** A read the person asked for: a cluster far away takes a while, and the button says so. */
  const [checking, setChecking] = useState(false);
  const checkAgain = () => {
    setChecking(true);
    void rereadThrough(commands.poolSetup).finally(() => setChecking(false));
  };

  useEffect(() => {
    reread();
    return () => {
      // Nothing asked before this is shown after it.
      settled.current = reads.current;
      missed.current = false;
    };
  }, [reread]);
  /**
   * **Keeps a choice every later step rests on** (#11086): what was read before it was kept is
   * never shown after it, so no button of an old step can be pressed. A choice refused leaves
   * everything as it was, with what was typed.
   */
  const rechoose = (keep: Promise<{ status: "ok" } | { status: "error"; error: string }>) => {
    setTrouble(undefined);
    setKeeping(true);
    settled.current = Number.POSITIVE_INFINITY;
    void keep
      .then((answer) => (answer.status === "error" ? answer.error : undefined), whyOf)
      .then((why) => {
        settled.current = reads.current;
        setKeeping(false);
        if (why !== undefined) {
          setTrouble(why);
          return;
        }
        setShowing(undefined);
        setRead({ state: "reading" });
        reread();
      });
  };
  // Work done elsewhere is picked up as the person comes back to the window (Q30): a command
  // run from See what this does, in their own terminal.
  useEffect(() => {
    const back = () => {
      if (document.visibilityState === "visible" && reading.current === 0) reread();
    };
    window.addEventListener("focus", back);
    document.addEventListener("visibilitychange", back);
    return () => {
      window.removeEventListener("focus", back);
      document.removeEventListener("visibilitychange", back);
    };
  }, [reread]);

  // A new runner checks the network policies by itself, once it is up.
  useEffect(
    () =>
      untilStopped(
        listen(POOL_NETWORK_CHECKED, () => {
          if (reading.current === 0) reread();
          else missed.current = true;
        }),
      ),
    [reread],
  );

  const shown = read.state === "read" ? read.shown : undefined;
  const madeHere = shown?.pool ?? null;
  useEffect(() => onPool(madeHere), [onPool, madeHere]);
  const at = shown?.at ?? null;
  // What only the outside world can change: Docker starting, a runner being made. A question waits
  // on the person, and is read again once they answer it.
  const waiting =
    (at === "where" || at === "pool") &&
    !shown?.contexts.signs_in &&
    shown?.steps.find((step) => step.id === at)?.state === "attention";
  const every = at === "pool" && shown?.kind === "cluster" ? ADMIN_RECHECK_MS : RECHECK_MS;
  useEffect(() => {
    if (!waiting) return;
    const timer = setInterval(() => {
      if (reading.current === 0) reread();
    }, every);
    return () => clearInterval(timer);
  }, [waiting, every, reread]);
  // Waiting for an admin (#4496): doctor asks the cluster, so slower than a Docker that starts.
  const onTheAdmin = shown?.steps.some((step) => step.state === "waiting") ?? false;
  useEffect(() => {
    if (!onTheAdmin) return;
    const every = setInterval(() => {
      if (reading.current === 0) reread();
    }, ADMIN_RECHECK_MS);
    return () => clearInterval(every);
  }, [onTheAdmin, reread]);

  if (read.state === "reading")
    return (
      <div className="pool-setup-alone">
        <p className="pool-setup-busy" role="status">
          <Loader2 aria-hidden size={18} className="spinning" />
          <span>Looking at what this machine has. This only reads.</span>
        </p>
      </div>
    );
  if (read.state === "trouble")
    return (
      <div className="pool-setup-alone">
        <Notice
          cause="pool-setup.read"
          tone="trouble"
          title="purlis couldn't read Pool setup"
          fixes={[{ label: "Check again", onPress: reread, primary: true }]}
        >
          {read.trouble}
        </Notice>
      </div>
    );

  const { shown: setup } = read;
  const adding = {
    ...made,
    set: setMade,
    started: (by: string) => {
      startedDraft(by);
      setNamed(by);
    },
    typed,
    type: setTyped,
    chosen,
    choose,
  };
  const madePool = setup.pool;
  const here = showing ?? at ?? setup.steps[setup.steps.length - 1]?.id ?? null;
  const step = setup.steps.find((one) => one.id === here);
  const after = (id: string) => {
    const was = setup.steps.findIndex((one) => one.id === id);
    const to = setup.steps[was + 1];
    setShowing(to && stateOf(to) !== "later" ? to.id : undefined);
  };
  // **One status bar for the pool's state** (#7191), through the one adapter that reads it.
  const status = poolStateOf(setup as WithPoolState);
  // A refused add made no pool, so the state names the pool it keeps.
  const shownPool = status?.pool ?? madePool;
  const where: Where =
    setup.kind === "cluster"
      ? { kind: "cluster", context: setup.contexts.chosen ?? shownPool ?? "unknown" }
      : {
          kind: "machine",
          host:
            setup.steps.find((one) => one.id === "connect")?.machine?.host ??
            shownPool ??
            "this machine",
        };
  return (
    <>
      {/* **One bar** (#7191, #7865): the kept link's state where it says one, else Pool setup's. */}
      <WithStanding pool={shownPool}>
        {(standing) => {
          const state = barStateOf(standing, status);
          if (state === undefined || !shownPool) return null;
          return (
            <>
              <PoolStatusBar
                pool={shownPool}
                where={where}
                status={status}
                standing={standing}
                // The forward's own retry, and doctor's own checks: not a read of what is kept
                // (#7191).
                onTryNow={() => void rereadThrough(commands.poolSetupTryNow)}
                onCheckPool={() => void rereadThrough(commands.poolSetupCheckAgain)}
                onCheckKey={() => setShowing("connect")}
                onRemake={() => setShowing("pool")}
                onForget={() => setForgetting(true)}
              />
              {forgetting && (
                <ForgetPoolDialog
                  pool={shownPool}
                  where={where.kind === "cluster" ? where.context : where.host}
                  canRemove={
                    madePool === shownPool && where.kind === "machine" && machineAnswers(state)
                  }
                  onCancel={() => setForgetting(false)}
                  onForget={() => {
                    setForgetting(false);
                    // The refusal Pool setup keeps is forgotten here; a pool on Docker, in
                    // whatever state, is forgotten without contacting its machine; a cluster's
                    // pool is Settings'.
                    if (status?.state === "refused")
                      void commands.poolSetupForgetRefused().then(() => reread());
                    else if (where.kind === "machine")
                      void forgetPool(shownPool).then(() => reread());
                    else pickPool(shownPool, "settings");
                  }}
                  onRemove={() => {
                    setForgetting(false);
                    void removePool(shownPool).then(() => reread());
                  }}
                />
              )}
            </>
          );
        }}
      </WithStanding>
      <div className="pool-setup">
        <StepList
          aria-label="Steps of Pool setup"
          className="pool-setup-rail"
          steps={setup.steps.map((one) => ({
            id: one.id,
            name: one.name,
            state: stateOf(one),
            line: one.line,
            took: tookWords(one.took_ms),
          }))}
          showing={here}
          onGo={(id) => setShowing(id)}
        />
        <div className="pool-setup-main">
          <div className="pool-setup-page">
            {left && <SetupLeftNotice left={left} />}
            <NotReadNotice files={setup.not_read ?? []} />
            {trouble && (
              <Notice
                cause="pool-setup.where"
                tone="trouble"
                title="That didn't work"
                onDismiss={() => setTrouble(undefined)}
              >
                {trouble}
              </Notice>
            )}
            {keeping && step?.id !== "where" ? (
              <Busy>Keeping your choice.</Busy>
            ) : step?.id === "where" ? (
              <Where
                key={setup.kind}
                step={step}
                kind={setup.kind}
                onChoseRemote={(prefill) => {
                  setTrouble(undefined);
                  setShowing(undefined);
                  if (prefill) {
                    void pickPoolSetupMachine(prefill).then((why) => {
                      if (why) setTrouble(why);
                      else reread();
                    });
                    return;
                  }
                  if (setup.kind === "cluster") {
                    rechoose(commands.poolSetupChooseRemoteDocker());
                    return;
                  }
                  void commands.poolSetupChooseRemoteDocker().then((answer) => {
                    if (answer.status === "error") setTrouble(answer.error);
                    else reread();
                  });
                }}
                contexts={setup.contexts}
                said={setTrouble}
                pool={setup.pool}
                onChoseCluster={(context, kubeconfig) =>
                  rechoose(commands.poolSetupChooseCluster(context, kubeconfig))
                }
                onNext={() => after("where")}
                onRecheck={reread}
                onAnswered={() => rereadThrough(commands.poolSetup)}
                onStartChat={(on) => {
                  // As Try it ends: the page comes back to the pool.
                  closePoolSetup(on);
                  askNewChatOnPool(plane, on, workspace);
                }}
                onChose={() => {
                  if (setup.kind === "cluster") {
                    rechoose(commands.poolSetupChooseDocker());
                    return;
                  }
                  setTrouble(undefined);
                  setShowing(undefined);
                  void commands.poolSetupChooseDocker().then((answer) => {
                    if (answer.status === "error") setTrouble(answer.error);
                    else reread();
                  });
                }}
              />
            ) : step?.id === "check" ? (
              <CheckStep
                step={step}
                plane={plane}
                pool={setup.pool}
                onNext={() => after("check")}
                onRecheck={checkAgain}
                checking={checking}
              />
            ) : step?.id === "install" ? (
              <InstallStep
                step={step}
                onNext={() => after("install")}
                changed={reread}
                onRecheck={checkAgain}
                checking={checking}
              />
            ) : step?.id === "pool" && setup.kind === "cluster" ? (
              <ClusterPoolStep
                step={step}
                contexts={setup.contexts}
                image={releaseImage}
                pool={setup.pool}
                draft={setup.draft ?? null}
                onOpenPools={() => {
                  if (setup.pool !== null) pickPool(setup.pool, "settings");
                }}
                onOpenInstall={() => setShowing("install")}
                onNext={() => after("pool")}
                changed={() => {
                  setShowing(undefined);
                  reread();
                }}
                onRecheck={reread}
              />
            ) : step?.id === "connect" ? (
              <ConnectStep
                step={step}
                shown={setup}
                plane={plane}
                adding={adding}
                onShown={(now) => setRead({ state: "read", shown: now })}
                changed={() => {
                  setShowing(undefined);
                  reread();
                }}
                onNext={() => after("connect")}
                onConnectAgain={(prefill) => {
                  setTrouble(undefined);
                  setShowing(undefined);
                  void startPoolSetupOn(prefill).then((why) => why && setTrouble(why));
                }}
              />
            ) : step?.id === "signins" && step.next?.id === "mark-as-own" ? (
              <MarkAsOwn step={step} pool={setup.pool} onMarked={reread} />
            ) : step?.id === "pool" ? (
              <PoolStep
                step={step}
                shown={setup}
                plane={plane}
                adding={adding}
                onNext={() => after("pool")}
                changed={() => {
                  setShowing(undefined);
                  reread();
                }}
              />
            ) : step?.id === "signins" && setup.pool !== null ? (
              <SignInsStep
                key={setup.pool}
                step={step}
                pool={setup.pool}
                plane={plane}
                changed={() => {
                  setShowing(undefined);
                  reread();
                }}
              />
            ) : step?.id === "identity" && madePool !== null ? (
              <IdentityStep
                key={madePool}
                step={step}
                pool={madePool}
                plane={plane}
                changed={() => {
                  setShowing(undefined);
                  reread();
                }}
                onNext={() => after("identity")}
              />
            ) : step?.id === "try" && madePool !== null ? (
              <TryStep
                key={madePool}
                step={step}
                pool={madePool}
                plane={plane}
                workspace={workspace}
                changed={() => {
                  setShowing(undefined);
                  reread();
                }}
                onGo={(id) => setShowing(id)}
                onAddAnother={() => void startANewPoolSetup()}
                onOpenChat={(triedIn) => {
                  // Setup is over: the page comes back to the pool, not to its last screen.
                  closePoolSetup(madePool);
                  askNewChatOnPool(plane, madePool, triedIn ?? workspace);
                }}
              />
            ) : (
              step && <Found step={step} onRecheck={reread} />
            )}
            {step && (step.state === "attention" || step.state === "waiting") && (
              <div className="pool-setup-help">
                <p className="pool-setup-p">{GET_HELP_SAYS}</p>
                <GetHelp step={step.id} />
              </div>
            )}
          </div>
        </div>
      </div>
    </>
  );
}
