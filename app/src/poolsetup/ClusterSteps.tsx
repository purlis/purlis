// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { whyOf } from "../commandAnswer";
import { GetHelp } from "./GetHelp";
import { useEffect, useRef, useState } from "react";
import {
  commands,
  type PlaneId,
  type PoolSetupCheck,
  type PoolSetupContexts,
  type PoolSetupPart,
  type PoolSetupStep,
} from "../bindings";
import { Button } from "../ui/button/Button";
import { CheckLine, CheckList, type CheckVerdict } from "../ui/checks/Checks";
import { Radio, RadioGroup } from "../ui/choice/Radio";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Disclosure } from "../ui/disclosure/Disclosure";
import { TextField } from "../ui/field/Field";
import { Select } from "../ui/select/Select";
import { addClusterPool, checkClusterPoolKey, keyNotConfirmed } from "../pools";
import { NetworkPoliciesLine } from "./NetworkPolicies";
import {
  Action,
  Busy,
  Options,
  Recommended,
  Say,
  SeeWhat,
  StepHead,
  Took,
  WaitingOn,
} from "./parts";

/**
 * **Pool setup's cluster steps** (#4492, #4493, spec #4469): what Where chooses for a cluster,
 * Check the cluster, doctor's lines in its own words, and Install, a part at a time. What a step
 * finds is the core's (`purlis_core::poolsetup::cluster`), so `purlis pool setup` says the same.
 */

const VERDICTS: readonly string[] = ["ok", "missing", "running", "todo", "warn", "skip"];
const verdictOf = (check: PoolSetupCheck): CheckVerdict =>
  VERDICTS.includes(check.verdict) ? (check.verdict as CheckVerdict) : "warn";

/**
 * **Which of the kubeconfig's contexts reaches the cluster** (Q30): every one, the recommended
 * marked. Only its name is kept, never what it signs in with.
 */
export function ContextOptions({
  contexts,
  value,
  onChange,
}: {
  contexts: PoolSetupContexts;
  value: string | undefined;
  onChange: (to: string) => void;
}) {
  if (contexts.names.length === 0) return null;
  return (
    <Options open={contexts.recommended === null && value === undefined}>
      <RadioGroup aria-label="Kubeconfig context" value={value ?? null} onChange={onChange}>
        {contexts.names.map((name) => (
          <Radio key={name} value={name}>
            <span className="pool-setup-choice">
              {name}
              {name === contexts.recommended && <Recommended />}
            </span>
          </Radio>
        ))}
      </RadioGroup>
      <p className="pool-setup-does">
        purlis reaches the cluster with your own sign-in, through kubectl, and keeps only the
        context&apos;s name.
      </p>
    </Options>
  );
}

/**
 * **The cluster card's two fields** (#7192): the one kubeconfig file, named and never inherited
 * from `KUBECONFIG` (#3292), and a pick among that file's contexts. Typing another file reads its
 * contexts again, through kubectl, which leaves every credential out. Only the file's path and
 * the context's name are kept, on this machine, and never committed.
 */
export function ClusterFields({
  contexts,
  kubeconfig,
  onKubeconfig,
  context,
  onContext,
}: {
  contexts: PoolSetupContexts;
  kubeconfig: string;
  onKubeconfig: (to: string) => void;
  context: string | undefined;
  onContext: (to: string | undefined) => void;
}) {
  // What a file typed holds, read by its own path; nothing while it is the file the core read.
  const [typed, setTyped] = useState<
    { file: string; names: string[]; current: string | null } | { file: string; trouble: string }
  >();
  const same = kubeconfig.trim() === (contexts.kubeconfig ?? "");
  useEffect(() => {
    const file = kubeconfig.trim();
    if (same || file === "") return;
    let live = true;
    const timer = window.setTimeout(() => {
      void commands.clusterContexts(file).then((answer) => {
        if (!live) return;
        if (answer.status === "error") {
          setTyped({ file, trouble: answer.error });
          onContext(undefined);
        } else {
          setTyped({ file, names: answer.data.contexts, current: answer.data.current });
          const pick = answer.data.current ?? answer.data.contexts[0];
          onContext(pick);
        }
      });
    }, 300);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
    // The context is set by the answer, never read back into this effect.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kubeconfig, same]);
  const settled = typed && typed.file === kubeconfig.trim() ? typed : undefined;
  const trouble = settled && "trouble" in settled ? settled.trouble : undefined;
  const names = settled && "names" in settled ? settled.names : same ? contexts.names : [];
  const recommended =
    settled && "names" in settled
      ? (settled.current ?? undefined)
      : (contexts.recommended ?? undefined);
  const none = names.length === 0 && trouble === undefined;
  return (
    <div className="pool-setup-cluster-fields">
      <TextField
        label="Kubeconfig file"
        value={kubeconfig}
        onChange={onKubeconfig}
        placeholder="~/.kube/config"
        help="One file, as kubectl reads it. purlis keeps its path here and never merges several."
        error={trouble}
      />
      <Select
        aria-label="Context"
        value={context ?? ""}
        placeholder={none ? "No context in this file" : "Choose a context"}
        isDisabled={names.length === 0}
        options={names.map((name) => ({
          value: name,
          label: name === recommended ? `${name} (recommended)` : name,
        }))}
        onValueChange={onContext}
      />
      {none && (
        <p className="pool-setup-does">
          {kubeconfig.trim() === ""
            ? "Name the kubeconfig file your cluster's sign-in is in."
            : "This file names no context, so there is no cluster to reach through it."}
        </p>
      )}
      <p className="pool-setup-does">
        purlis reaches the cluster with your own sign-in, through kubectl, and keeps only the
        file&apos;s path and the context&apos;s name.
      </p>
    </div>
  );
}

const VOUCH_WRONG = "Give a whole number of minutes, or leave it empty.";

const CHECK_LEAD =
  "Doctor looks at what the cluster has before anything changes. It only reads, with your own sign-in.";

/** What the waiting step says of its rechecks, held to the tab's and the background's pace. */
const WAITING_SAYS =
  "purlis checks the cluster again by itself, every half minute while this is open and every ten minutes while it's closed. Needs you gets one entry when it's ready.";

/**
 * **Check the cluster** (#4492): doctor's findings first, and a cluster that lacks something stops
 * here. Where doctor shows the person can't install (#4496), Send to your admin gives the words
 * to send, with what's missing and the commands, and the step then waits for the admin, across a
 * close, checking again by itself.
 */
export function CheckStep({
  step,
  plane,
  pool,
  onNext,
  onRecheck,
  checking = false,
}: {
  step: PoolSetupStep;
  /** The project the tab is in: where the ready entry is listed. */
  plane: PlaneId;
  /** The pool this setup made, where it made one: its runner checks network policies. */
  pool?: string | null;
  onNext: () => void;
  onRecheck: () => void;
  /** The check asked for is running: a cluster far away can take a minute or more. */
  checking?: boolean;
}) {
  const [refused, setRefused] = useState<string>();
  const [folder, setFolder] = useState("");
  const waiting = step.state === "waiting";
  const needsPlugin = step.next?.id === "use-plugin-folder";
  const keepFolder = () => {
    setRefused(undefined);
    void commands.poolSetupPluginFolder(folder.trim()).then((answer) => {
      if (answer.status === "error") setRefused(answer.error);
      else onRecheck();
    });
  };
  const press = (id: string) => {
    setRefused(undefined);
    const done =
      id === "send-to-admin" ? commands.poolSetupAskAdmin(plane) : commands.poolSetupStopWaiting();
    void done.then((answer) => {
      if (answer.status === "error") setRefused(answer.error);
      onRecheck();
    });
  };
  const also = step.also;
  return (
    <>
      <StepHead title="Check the cluster" lead={CHECK_LEAD} />
      {waiting && (
        <Say tone="news" title="Waiting for your admin">
          {WAITING_SAYS}
        </Say>
      )}
      {step.findings.map((finding) => (
        <p key={finding} className="pool-setup-p">
          {finding}
        </p>
      ))}
      {step.checks.length > 0 && (
        <CheckList
          aria-label={
            step.checks.every((check) => check.about === "network")
              ? "Network policies"
              : "What doctor found"
          }
        >
          {step.checks.map((check) =>
            check.about === "network" ? (
              <NetworkPoliciesLine
                key={check.about}
                check={check}
                pool={pool}
                onChecked={onRecheck}
              />
            ) : (
              <CheckLine
                key={check.title}
                verdict={verdictOf(check)}
                title={check.title}
                trail={<Took ms={check.took_ms} />}
              >
                {check.more}
                {check.waiting_on && <WaitingOn text={check.waiting_on} />}
              </CheckLine>
            ),
          )}
        </CheckList>
      )}
      {waiting && step.admin && (
        <>
          <p className="pool-setup-p">
            Send these words to your cluster&apos;s admin, by chat or email. They hold no password,
            token, key or credential.
          </p>
          <CodeBlock label="For your admin" text={step.admin} />
        </>
      )}
      {refused && (
        <Say
          tone="trouble"
          title="That didn't work"
          actions={<GetHelp step={step.id} error={refused} />}
        >
          {refused}
        </Say>
      )}
      {step.see && <SeeWhat text={step.see.text} note={step.see.note} />}
      {needsPlugin && (
        <TextField
          label="Folder with the plugin"
          value={folder}
          onChange={setFolder}
          placeholder="~/google-cloud-sdk/bin"
          help="Only this folder is added to the commands purlis runs for this cluster. Your shell's own search path isn't."
        />
      )}
      {step.next ? (
        <Action
          does={also?.does ?? step.next.does}
          main={step.next.label}
          lacks={needsPlugin && folder.trim() === ""}
          pressing={checking}
          onMain={needsPlugin ? keepFolder : onRecheck}
        >
          {also && (also.id === "send-to-admin" || also.id === "stop-waiting") && (
            <Button variant="secondary" onPress={() => press(also.id)}>
              {also.label}
            </Button>
          )}
        </Action>
      ) : (
        step.state === "done" && <Action main="Continue" onMain={onNext} />
      )}
    </>
  );
}

/** How long typing rests before the operator's image is kept. */
const KEEP_IMAGE_MS = 400;

/** **The operator's image, by its digest** (Q30): kept as it is typed, once it rests. */
function OperatorImage({ open, changed }: { open: boolean; changed: () => void }) {
  const [typed, setTyped] = useState("");
  const [refused, setRefused] = useState<string>();
  const first = useRef(true);
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    const later = setTimeout(() => {
      const image = typed.trim();
      void commands.poolSetupOperatorImage(image === "" ? null : image).then((answer) => {
        setRefused(answer.status === "error" ? answer.error : undefined);
        if (answer.status === "ok") changed();
      });
    }, KEEP_IMAGE_MS);
    return () => clearTimeout(later);
  }, [typed, changed]);
  return (
    <Options open={open}>
      <TextField
        label="Operator image"
        value={typed}
        onChange={setTyped}
        placeholder="ghcr.io/purlis/purlis-cluster-operator@sha256:…"
        help="By its digest, so the cluster runs exactly the image you checked. See what this does says how to find it and check its signature."
        error={refused}
      />
    </Options>
  );
}

/** One part of the install: whether it is there, what it is, and its own button. */
function PartLine({
  part,
  busy,
  held,
  onApply,
}: {
  part: PoolSetupPart;
  busy: boolean;
  /** Another part is being applied: one at a time. */
  held: boolean;
  onApply: (part: PoolSetupPart) => void;
}) {
  const next = part.next;
  const pressable = next !== null && next.id !== "choose-operator-image";
  return (
    <CheckLine
      verdict={busy ? "running" : part.done ? "ok" : "todo"}
      title={part.name}
      trail={
        pressable && (
          <Button variant="primary" pending={busy} unavailable={held} onPress={() => onApply(part)}>
            {next.label}
          </Button>
        )
      }
    >
      {part.line}
      {next && <span className="pool-setup-does"> {next.does}</span>}
    </CheckLine>
  );
}

/**
 * **Install** (#4493): upstream, definitions, signing key and operator, each on its own button
 * that says what it applies, each run again on its own. A failure is said under the part, with
 * what to try, and nothing else changes. Uninstalling is never a button: its commands, and how
 * many people they affect.
 */
export function InstallStep({
  step,
  onNext,
  changed,
  onRecheck = changed,
  checking = false,
}: {
  step: PoolSetupStep;
  onNext: () => void;
  changed: () => void;
  onRecheck?: () => void;
  /** The check asked for is running. */
  checking?: boolean;
}) {
  const [applying, setApplying] = useState<string>();
  const [failed, setFailed] = useState<{ part: PoolSetupPart; why: string }>();
  const apply = (part: PoolSetupPart) => {
    if (applying !== undefined) return;
    setFailed(undefined);
    setApplying(part.id);
    void commands
      .poolSetupInstall(part.id)
      .then((answer) => {
        if (answer.status === "error") setFailed({ part, why: answer.error });
        changed();
      })
      .catch((why: unknown) => setFailed({ part, why: whyOf(why) }))
      .finally(() => setApplying(undefined));
  };
  const naming = step.parts.some((part) => part.next?.id === "choose-operator-image");
  return (
    <>
      <StepHead title="Install" />
      {step.findings.map((finding) => (
        <p key={finding} className="pool-setup-p">
          {finding}
        </p>
      ))}
      {step.parts.length > 0 && (
        <CheckList aria-label="Parts of the install">
          {step.parts.map((part) => (
            <PartLine
              key={part.id}
              part={part}
              busy={applying === part.id}
              held={applying !== undefined && applying !== part.id}
              onApply={apply}
            />
          ))}
        </CheckList>
      )}
      {applying !== undefined && (
        <Busy>Applying it to your cluster. This can take a few minutes.</Busy>
      )}
      {failed && (
        <Say
          tone="trouble"
          title={`${failed.part.name}: this didn't finish`}
          actions={
            <>
              <Button variant="secondary" onPress={() => apply(failed.part)}>
                Try again
              </Button>
              <GetHelp step={step.id} error={`${failed.part.name}: ${failed.why}`} />
            </>
          }
        >
          {failed.why}
        </Say>
      )}
      {step.parts.length > 0 && <OperatorImage open={naming} changed={changed} />}
      {step.see && <SeeWhat text={step.see.text} note={step.see.note} />}
      {step.undo && (
        <Disclosure label="Uninstalling" level={5} className="pool-setup-fold">
          <div className="pool-setup-fold-body">
            <p className="pool-setup-does">{step.undo.note}</p>
            <CodeBlock label="Commands" text={step.undo.text} />
          </div>
        </Disclosure>
      )}
      {step.next?.id === "check-again" ? (
        <Action
          does={step.next.does}
          main={step.next.label}
          onMain={onRecheck}
          pressing={checking}
        />
      ) : (
        step.state === "done" && <Action main="Continue" onMain={onNext} />
      )}
    </>
  );
}

const POOL_LEAD =
  "A pool is a named place your chats run. On a cluster, each chat's runner is a pod the cluster operator makes for you alone.";

/** Where the Pool step on a cluster has got to, held above its screen so leaving loses nothing. */
type Claiming =
  | { state: "idle" }
  | { state: "busy"; said: string }
  /** The pool is chosen: its key is shown only once it is confirmed (#4495). */
  | { state: "keyed"; pool: string; namespace: string; key: string | null; madeHere: boolean }
  | { state: "refused"; why: string };

/** The main button's words as a key is pinned. */
const PIN_AND_ADD = "Pin the key and add the pool";
const PIN_AGAIN = "Pin the new key";
const CHECK_THE_KEY = "Check the key";
const PASTE_FIRST =
  "Paste the key your cluster's admin gave you first. purlis pins the pool's key only if it is the same.";

/**
 * **The key a person confirms before it is pinned** (#4495, F on #4469): a box for the key their
 * cluster's admin gave them, and the key the Pool names only once the core found it the same,
 * so the box is never filled from what the cluster says. A key this machine made in this setup
 * is shown at once, and needs no paste.
 */
function KeyToCheck({
  pool,
  named,
  madeHere,
  pinned,
  pasted,
  paste,
  error,
}: {
  pool: string;
  /** The key the Pool names, once confirmed. */
  named: string | null;
  madeHere: boolean;
  /** The key pinned before, where the Pool names another now. */
  pinned?: string;
  pasted: string;
  paste: (pasted: string) => void;
  /** Why nothing was pinned yet, said on the box. */
  error?: string;
}) {
  return (
    <>
      <Say tone={named === null ? "attention" : "news"} title="Check the cluster operator key">
        {pinned !== undefined
          ? `Pool ${pool} now names another key than the one pinned here. Your cluster's admin knows whether they changed it. Paste the key they give you, and purlis pins it only if it is the same.`
          : madeHere
            ? `Pool ${pool} names the key this machine made in this setup. purlis pins it and links only to runners its operator vouches for with it.`
            : named === null
              ? `Paste the key your cluster's admin gave you. purlis compares it with the key pool ${pool} names, and shows that key only if it is the same.`
              : `Pool ${pool} names the key your admin gave you. purlis pins it and links only to runners its operator vouches for with it.`}
      </Say>
      {pinned !== undefined && <CodeBlock label="Key pinned here" text={pinned} />}
      {!madeHere && (
        <TextField
          label="Key your admin gave you"
          value={pasted}
          onChange={paste}
          help="Spaces, line breaks and capitals don't matter."
          error={error}
        />
      )}
      {named !== null && <CodeBlock label="Key the pool names" text={named} />}
    </>
  );
}

/**
 * **The Pool step on a cluster** (#4494, #4495): makes a Pool in the cluster where it has none, on
 * its own button, then claims this person's runner of one. The key the Pool names is confirmed
 * against the one the cluster's admin gave, pasted, and shown only once it is the same; only a
 * key this machine made in this setup needs no paste. Then a press pins it and claims the runner,
 * which becomes the pool this setup goes on with. A teammate joining types the pool's name where
 * they can't list the pools. A key that changed since it was pinned is pinned again only against
 * a paste, and the new key isn't shown before it.
 */
export function ClusterPoolStep({
  step,
  contexts,
  image,
  pool: kept,
  draft = null,
  onNext,
  onOpenPools,
  onOpenInstall,
  changed,
  onRecheck,
}: {
  step: PoolSetupStep;
  contexts: PoolSetupContexts;
  /** The runner image this build names, by digest, where it names one. */
  image: string | undefined;
  /** The pool this setup made, where it made one. */
  pool?: string | null;
  /** The draft shown, which goes once its pool is made (ADR 0144). */
  draft?: string | null;
  onNext: () => void;
  onOpenPools?: () => void;
  /** Goes to Install, where another operator runs than this purlis installs. */
  onOpenInstall?: () => void;
  /** The step is over, or another is due: what is shown moves on. */
  changed: () => void;
  /** Only what is drawn may have moved: read it again, and stay here. */
  onRecheck: () => void;
}) {
  const pools = contexts.pools;
  const [name, setName] = useState("");
  const [teamImage, setTeamImage] = useState("");
  const [typedPool, setTypedPool] = useState("");
  const [pasted, setPasted] = useState("");
  const [pasteWhy, setPasteWhy] = useState<string>();
  const paste = (typed: string) => {
    setPasted(typed);
    setPasteWhy(undefined);
    // A key shown for one paste is checked again for another.
    setClaiming((was) => (was.state === "keyed" && !was.madeHere ? { ...was, key: null } : was));
  };
  const [chosen, choose] = useState<string | undefined>(pools[0]);
  const [claiming, setClaiming] = useState<Claiming>({ state: "idle" });
  const [vouch, setVouch] = useState("");
  const [checkingKey, setCheckingKey] = useState(false);
  const context = contexts.chosen ?? contexts.recommended ?? undefined;
  const next = step.next;
  const busy = claiming.state === "busy" || checkingKey;
  const making = next?.id === "create-cluster-pool";
  const typing = next?.id === "add-cluster-pool" && pools.length === 0;
  const checkingAgain = next?.id === "check-key-again" && contexts.key_changed;
  const named = name.trim() === "" ? "team" : name.trim();
  const runnerImage = teamImage.trim() === "" ? image : teamImage.trim();

  const create = async () => {
    if (runnerImage === undefined) {
      setClaiming({
        state: "refused",
        why: "This build of purlis names no runner image, so give one by its digest under Options.",
      });
      return;
    }
    setClaiming({ state: "busy", said: "Making the pool in your cluster." });
    const made = await commands.poolSetupClusterPool(named, runnerImage);
    if (made.status === "error") setClaiming({ state: "refused", why: made.error });
    else {
      choose(named);
      setClaiming({ state: "idle" });
      changed();
    }
  };

  const readKey = async () => {
    const pool = typing ? typedPool.trim() : (chosen ?? pools[0]);
    if (pool === undefined || context === undefined) return;
    if (pool === "") {
      setClaiming({
        state: "refused",
        why: "Type the pool's name your cluster's admin gave you, then read its key.",
      });
      return;
    }
    await check(pool);
  };

  /** Asks the core whether the key pasted is the one `pool` names: shown only if it is. */
  const check = async (pool: string) => {
    if (context === undefined) return;
    // Checking a paste keeps its box where it is, with the person's focus in it.
    if (claiming.state === "keyed") setCheckingKey(true);
    else setClaiming({ state: "busy", said: "Reading the cluster operator key the pool names." });
    const key = await checkClusterPoolKey(contexts.kubeconfig ?? "", context, pool, pasted);
    setCheckingKey(false);
    if ("trouble" in key) {
      setClaiming({ state: "refused", why: key.trouble });
      return;
    }
    setClaiming({
      state: "keyed",
      pool,
      namespace: key.namespace,
      key: key.key,
      madeHere: key.made_here,
    });
    if (key.matches === false) setPasteWhy(keyNotConfirmed(key, pool));
  };

  const vouchMinutes = /^\d+$/.test(vouch.trim()) ? Number(vouch.trim()) : null;

  const claim = async (keyed: Extract<Claiming, { state: "keyed" }>) => {
    if (context === undefined) return;
    if (keyed.key === null) {
      if (pasted.trim() === "") setPasteWhy(PASTE_FIRST);
      else await check(keyed.pool);
      return;
    }
    setClaiming({ state: "busy", said: "Claiming your runner. This can take a few minutes." });
    const refused = await addClusterPool({
      name: keyed.pool,
      // The one file the cluster was chosen from (#7192), never the default behind its back.
      kubeconfig: contexts.kubeconfig,
      context,
      pool: keyed.pool,
      pasted: keyed.madeHere ? null : pasted,
      vouch_wait: vouchMinutes,
    });
    if (refused !== undefined) {
      setClaiming({ state: "refused", why: refused.words });
      return;
    }
    const kept = await commands.poolSetupPool(draft, keyed.pool);
    if (kept.status === "error") setClaiming({ state: "refused", why: kept.error });
    else {
      setClaiming({ state: "idle" });
      changed();
    }
  };

  const pinAgain = async () => {
    if (kept === null || kept === undefined) return;
    if (pasted.trim() === "") {
      setPasteWhy(PASTE_FIRST);
      return;
    }
    setClaiming({ state: "busy", said: "Checking the key and pinning it." });
    const pinned = await commands.poolSetupPinAgain(kept, pasted);
    if (pinned.status === "error") setClaiming({ state: "refused", why: pinned.error });
    else {
      setPasted("");
      setClaiming({ state: "idle" });
      changed();
    }
  };

  return (
    <>
      <StepHead title="Pool" lead={POOL_LEAD} />
      {step.state === "done" ? (
        <p className="pool-setup-p">
          <strong>Chats will run on:</strong> {step.line}.
        </p>
      ) : (
        step.findings.map((finding) => (
          <p key={finding} className="pool-setup-p">
            {finding}
          </p>
        ))
      )}
      {step.also?.id === "open-install" && (
        <Say
          tone="news"
          title="The cluster operator can be updated"
          actions={
            <Button variant="secondary" onPress={onOpenInstall}>
              {step.also.label}
            </Button>
          }
        >
          {step.also.does}
        </Say>
      )}
      {step.state === "done" && contexts.pinned !== null && (
        <>
          <p className="pool-setup-p">
            This machine pinned the cluster operator key below. Teammates who join this pool check
            theirs against it, so send it to them yourself, apart from the pool&apos;s name.
          </p>
          <CodeBlock label="Cluster operator key pinned here" text={contexts.pinned} />
        </>
      )}
      {step.checks.length > 0 && (
        <CheckList aria-label="Network policies">
          {step.checks.map((check) => (
            <NetworkPoliciesLine
              key={check.about}
              check={check}
              pool={kept}
              onChecked={onRecheck}
            />
          ))}
        </CheckList>
      )}
      {typing && claiming.state !== "keyed" && (
        <TextField
          label="Pool's name"
          value={typedPool}
          onChange={setTypedPool}
          help="As your cluster's admin gave it to you."
        />
      )}
      {!making && pools.length > 1 && step.state !== "done" && (
        <RadioGroup aria-label="Pool" value={chosen ?? null} onChange={choose}>
          {pools.map((pool, at) => (
            <Radio key={pool} value={pool}>
              <span className="pool-setup-choice">
                {pool}
                {at === 0 && <Recommended />}
              </span>
            </Radio>
          ))}
        </RadioGroup>
      )}
      {making && (
        <Options>
          <TextField
            label="Name"
            value={name}
            onChange={setName}
            placeholder="team"
            help="Lower-case letters, digits and dashes. Recommended: team."
          />
          <TextField
            label="Runner image"
            value={teamImage}
            onChange={setTeamImage}
            placeholder={image}
            help={
              image === undefined
                ? "By its digest. This build of purlis names none."
                : "By its digest. Recommended: purlis's image of this version, shown in the box."
            }
          />
        </Options>
      )}
      {!making && step.state !== "done" && claiming.state !== "busy" && (
        <Options>
          <TextField
            label="Longest wait for a cluster runner to be vouched for"
            value={vouch}
            onChange={setVouch}
            inputMode="numeric"
            placeholder="20"
            error={vouchMinutes === null && vouch.trim() !== "" ? VOUCH_WRONG : undefined}
            help="In minutes, as this pool's own limit. Time the cluster spends adding a machine or downloading the runner image isn't counted, up to an hour in all. After that, purlis says why it stopped waiting. Recommended: 20."
          />
        </Options>
      )}
      {claiming.state === "busy" && <Busy>{claiming.said}</Busy>}
      {claiming.state === "keyed" && (
        <>
          <KeyToCheck
            pool={claiming.pool}
            named={claiming.key}
            madeHere={claiming.madeHere}
            pasted={pasted}
            paste={paste}
            error={pasteWhy}
          />
          <p className="pool-setup-p">Your runner is claimed in namespace {claiming.namespace}.</p>
        </>
      )}
      {checkingAgain && (
        <KeyToCheck
          pool={kept ?? ""}
          named={null}
          madeHere={false}
          pinned={contexts.pinned ?? undefined}
          pasted={pasted}
          paste={paste}
          error={pasteWhy}
        />
      )}
      {claiming.state === "refused" && (
        <Say
          tone="trouble"
          title="That didn't work"
          actions={<GetHelp step={step.id} error={claiming.why} />}
        >
          {claiming.why}
        </Say>
      )}
      {step.see && <SeeWhat text={step.see.text} note={step.see.note} />}
      {step.state === "done" ? (
        <Action main="Continue" onMain={onNext} />
      ) : claiming.state === "keyed" ? (
        <Action
          does={
            claiming.key === null
              ? "Compares the key you pasted with the one the pool names. Nothing is pinned yet."
              : "Pins the key shown on this machine, claims your runner of the pool and pairs it here."
          }
          main={claiming.key === null ? CHECK_THE_KEY : PIN_AND_ADD}
          onMain={() => void claim(claiming)}
          pressing={busy}
        />
      ) : checkingAgain ? (
        <Action
          does="Pins the key the pool names now, only if it is the one you pasted. Your runner stays the one paired here."
          main={PIN_AGAIN}
          onMain={() => void pinAgain()}
          pressing={busy}
        />
      ) : next?.id === "remove-pool" ? (
        <Action does={next.does} main={next.label} onMain={onOpenPools} />
      ) : next && (next.id === "create-cluster-pool" || next.id === "add-cluster-pool") ? (
        <Action
          does={next.does}
          main={next.label}
          pressing={busy}
          onMain={() => void (making ? create() : readKey())}
        />
      ) : (
        next && <Action does={next.does} />
      )}
    </>
  );
}
