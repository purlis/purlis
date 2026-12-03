// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import {
  commands,
  PREREQUISITES_CHANGED,
  type NeversToKeep,
  type PlaneId,
  type PolicyPress,
  type PolicyState,
  type Prerequisites,
} from "./bindings";
import { listen, untilStopped } from "./here";
import { LooseningPress, pressReasonSaid } from "./LooseningPress";
import { Notice } from "./Notice";
import { inTheWindow } from "./personaHostsAllow";
import { holdPolicy } from "./projectPolicy";
import { SETTINGS, usePlaneChanged } from "./planeChanged";
import { sandboxCommandReturned } from "./sandboxAsked";
import { inertly } from "./sandboxBlocks";

/** Whether this page may accept the project's policy: the window may, a link may not. */
export const mayAcceptPolicy = (): boolean => inTheWindow(commands, "acceptProjectPolicy");

/**
 * What the window says where a new seal key left the project's never-dispatch list unread
 * (#7714). Accept never keeps it: Keep these nevers is a press of its own, and it seals exactly
 * the pairs shown (H1 of #7734's round 3).
 */
export const NEVERS_NEW_KEY_SAID =
  "purlis made a new seal key on this machine, so it cannot vouch for your never-dispatch list, and no chat dispatches to another persona until you keep the pairs it holds now.";

/**
 * What the window says of the pairs Keep these nevers seals: that it holds none, that its file
 * does not read, or that it holds a name purlis cannot show as it is (#7734's round 4), each with
 * nothing offered where nothing can be kept. The pairs themselves are drawn apart
 * ({@link NeverPairs}), never joined into a sentence, so no name can read as several pairs.
 */
export const neversToKeepSaid = (kept: NeversToKeep | null, unshowable: boolean): string => {
  if (kept === null)
    return unshowable
      ? "It holds a name no persona can have, which purlis cannot show as it is, so there is nothing to keep. Fix the file, and its pairs show here."
      : "Its file does not read, so there is nothing to keep yet. Fix the file, and its pairs show here.";
  if (kept.pairs.length === 0)
    return "It holds no pair now. Keep these nevers keeps it empty, so no pair is refused.";
  return `Keep these nevers seals exactly ${kept.pairs.length === 1 ? "the pair" : "the pairs"} below.`;
};

/**
 * What the window says where a list purlis cannot vouch for keeps the project's never-dispatch
 * list unread, and no delete helps (#7852). Seal these nevers is the way out: it seals exactly the
 * pairs shown and clears the project's dispatch grants, so every dispatch asks again.
 */
export const NEVERS_UNVOUCHED_SAID =
  "purlis cannot vouch that your never-dispatch list is whole, and something other than purlis may have changed it, so no chat dispatches to another persona until you seal the pairs it holds now.";

/** What Seal these nevers does beyond sealing the pairs: the grants it clears. */
const SEAL_CLEARS =
  "and clears this project's dispatch grants on this machine, so every dispatch to another persona asks you again until you grant it.";

/**
 * What the window says of the pairs Seal these nevers seals (#7852), as {@link neversToKeepSaid}
 * says those Keep these nevers keeps, with the grants it clears.
 */
export const neversToSealSaid = (kept: NeversToKeep | null, unshowable: boolean): string => {
  if (kept === null)
    return unshowable
      ? "It holds a name no persona can have, which purlis cannot show as it is, so there is nothing to seal. Fix the file, and its pairs show here."
      : "Its file does not read, so there is nothing to seal yet. Fix the file, and its pairs show here.";
  if (kept.pairs.length === 0)
    return `It holds no pair now. Seal these nevers keeps it empty ${SEAL_CLEARS}`;
  return `Seal these nevers seals exactly ${kept.pairs.length === 1 ? "the pair" : "the pairs"} below ${SEAL_CLEARS}`;
};

/** The pairs a nevers press seals, each an item of its own with each name as code. */
export function NeverPairs({
  kept,
  label = "The pairs Keep these nevers seals",
}: {
  kept: NeversToKeep | null;
  label?: string;
}) {
  if (kept === null || kept.pairs.length === 0) return null;
  return (
    <ul className="granted-list" aria-label={label}>
      {kept.pairs.map((one, at) => (
        // The list is drawn once per answer, and two pairs may be alike: the place is the key.
        <li key={at}>
          <code>{one.asking}</code> never dispatches to <code>{one.target}</code>
        </li>
      ))}
    </ul>
  );
}

/** Keep these nevers: the pairs shown, by their digest, on the project `plane` names. */
export const keepNevers = (plane: PlaneId, kept: NeversToKeep) =>
  commands.keepProjectNevers(plane, kept.digest);

/** Seal these nevers: the pairs shown, by their digest, on the project `plane` names (#7852). */
export const sealNevers = (plane: PlaneId, kept: NeversToKeep) =>
  commands.sealUnvouchedProjectNevers(plane, kept.digest);

/** What Accept means, after the families that wait: Settings › Project › Policy says it. */
export const POLICY_ACCEPT_MEANS =
  "Accept, and your chats here run that way from now on. Until you do, they keep what you accepted before.";

/** What Settings › Project › Policy says where this machine's acceptance does not hold. */
export const POLICY_UNSEALED_SAID =
  "The policy this machine kept as accepted does not hold, so every family is enforced and no chat dispatches to another persona until you accept the project's policy again.";

/** What Accept means for a press: where nothing is allowed until it, no earlier acceptance holds. */
const acceptMeans = (press: PolicyPress): string =>
  press.reason === "past-the-cap" || press.reason === "lost-store"
    ? "Accept, and your chats here run that way from now on."
    : POLICY_ACCEPT_MEANS;

/**
 * What the press says where the policy prerequisite stands (a loosening waits, or this machine's
 * acceptance does not hold): its own Accept is withheld, because an Accept accepts the settings
 * too, and those are the prerequisite's dialog's to show and accept first.
 */
export const PRESS_AFTER_PREREQUISITE =
  "The project's policy waits for you in its own dialog first. Once you accept it there, Accept for these changes shows here.";

/**
 * Whether the policy prerequisite stands in this read: a loosening waits, or this machine's
 * acceptance does not hold. Then the press offers no Accept of its own.
 */
const prerequisiteStands = (state: PolicyState): boolean =>
  state.waiting.length > 0 || state.unsealed;

/** Whether an answer is a policy state to draw: one of any other shape says nothing. */
const drawable = (data: PolicyState | null | undefined): data is PolicyState =>
  Array.isArray(data?.waiting);

/** The families that wait, one clause each: "guards.merge from enforce to log". */
export const waitingSaid = (state: PolicyState): string =>
  state.waiting.map((one) => `${one.family} from ${one.accepted} to ${one.committed}`).join(", ");

/**
 * What runs without a sandbox leaves out (Q308a): "Without a sandbox, network, ports and
 * processes are not in force. ", or nothing where the project keeps one.
 */
export const notInForceSaid = (state: PolicyState): string => {
  const families = state.not_in_force ?? [];
  if (families.length === 0) return "";
  const listed =
    families.length === 1
      ? families[0]
      : `${families.slice(0, -1).join(", ")} and ${families[families.length - 1]}`;
  return `Without a sandbox, ${listed} are not in force. `;
};

/**
 * **What the project's `[policy]` says that purlis could not read**, each value enforced
 * meanwhile, and **a never-dispatch list a new seal key left unread** (#7714, #7852), each with
 * its own press. A loosening that waits and an acceptance that does not hold are the policy
 * prerequisite's, said by its Notice (`PrerequisiteDialog.tsx`, #7720; ADR 0130 §6), never
 * here. **The loosening press** (M75-15) is said here, with its diff: the prerequisite never
 * opens for a press alone (`Standing::waits`), and its Accept accepts the settings without the
 * press, so a past-the-cap lockout stands in the window only here. Its own Accept is offered only
 * where the prerequisite does not stand, so it accepts what its body shows and nothing the
 * dialog has yet to: where it stands, the press says the dialog comes first. Read as the project
 * opens, when its settings file changes, and when the core tells a new prerequisite list (another
 * window's Accept, or a press a move of `HEAD` alone raised), never because the window was
 * focused: the pane heads' mark is held from the same read (`holdPolicy`).
 */
export function ProjectPolicyNotice({
  plane,
  canAccept = mayAcceptPolicy(),
}: {
  plane: PlaneId;
  /** Whether this page may accept: the window may, a link may not. */
  canAccept?: boolean;
}) {
  const [state, setState] = useState<PolicyState>();
  const [said, setSaid] = useState<string>();
  const [busy, setBusy] = useState(false);
  const onDisk = usePlaneChanged([plane], SETTINGS);
  const [again, setAgain] = useState(0);
  // The press hidden by Not now or Dismiss, keyed by the digest it was shown with and whether its
  // Accept was offered: a different press shows, and so does one whose Accept is now offered (the
  // dialog's Accept changes neither half of the digest).
  const [pressHiddenAt, setPressHiddenAt] = useState<string>();
  const [refusedHidden, setRefusedHidden] = useState(false);
  const [orphanedHidden, setOrphanedHidden] = useState(false);
  const [neversSaid, setNeversSaid] = useState<string>();
  const [neversHidden, setNeversHidden] = useState(false);

  useEffect(() => {
    let live = true;
    void commands
      .projectPolicyState(plane)
      .then((answer) => {
        // Only a policy state is drawn: an answer of any other shape says nothing.
        if (live && answer.status === "ok" && drawable(answer.data)) {
          setState(answer.data);
          // The pane heads say it from here: one read per project (`projectPolicy.ts`).
          holdPolicy(plane, answer.data);
        }
      })
      // A state that cannot be read asks nothing: until an Accept, nothing is loosened.
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [plane, onDisk, again]);

  // A new list for this project (an Accept, here or in another window) is read again: the event,
  // never a poll on focus (ADR 0130 §1).
  useEffect(
    () =>
      untilStopped(
        listen<Prerequisites>(PREREQUISITES_CHANGED, (event) => {
          if (event.payload?.plane === plane) setAgain((n) => n + 1);
        }),
      ),
    [plane],
  );

  if (state === undefined) return null;

  // The press's Accept names both reads' digest. It is offered only where nothing waits and the
  // acceptance holds, so the settings' half accepts nothing the body does not show: it only
  // holds the press to the file it was shown with.
  const accept = () => {
    if (busy) return;
    setBusy(true);
    setSaid(undefined);
    void commands
      .acceptProjectPolicy(plane, state.digest)
      .then((done) => {
        if (done.status !== "ok") {
          setSaid(done.error);
          setAgain((n) => n + 1);
          return;
        }
        if (drawable(done.data)) {
          setState(done.data);
          holdPolicy(plane, done.data);
        }
        sandboxCommandReturned();
      })
      .catch((err: unknown) => setSaid(`purlis could not keep your acceptance: ${String(err)}`))
      .finally(() => setBusy(false));
  };

  const refused =
    state.refused.length > 0 && !refusedHidden ? (
      <Notice
        cause="policy-unreadable"
        label="The project's policy"
        onDismiss={() => setRefusedHidden(true)}
      >
        <p>
          {state.refused.map((one) => inertly(one)).join(". ")}. Fix the project's settings file;
          until then every family is enforced.
        </p>
      </Notice>
    ) : null;

  const pressNevers = (kept: NeversToKeep | null, press: typeof keepNevers) => {
    if (busy || kept === null) return;
    setBusy(true);
    setNeversSaid(undefined);
    void press(plane, kept)
      .then((done) => {
        if (done.status !== "ok") {
          setNeversSaid(done.error);
          setAgain((n) => n + 1);
          return;
        }
        if (drawable(done.data)) {
          setState(done.data);
          holdPolicy(plane, done.data);
        }
        sandboxCommandReturned();
      })
      .catch((err: unknown) =>
        setNeversSaid(`purlis could not keep your never-dispatch list: ${String(err)}`),
      )
      .finally(() => setBusy(false));
  };
  const keep = () => pressNevers(state.nevers_to_keep, keepNevers);
  const seal = () => pressNevers(state.nevers_to_seal, sealNevers);

  const neversBody = (
    <>
      <p>
        {`${NEVERS_NEW_KEY_SAID} ${neversToKeepSaid(state.nevers_to_keep, state.nevers_unshowable)}`}
        {!canAccept && " Keep them from purlis's own window on this machine."}
        {neversSaid !== undefined && ` ${neversSaid}`}
      </p>
      <NeverPairs kept={state.nevers_to_keep} />
    </>
  );
  const unvouchedBody = (
    <>
      <p>
        {`${NEVERS_UNVOUCHED_SAID} ${neversToSealSaid(state.nevers_to_seal, state.nevers_unshowable)}`}
        {!canAccept && " Seal them from purlis's own window on this machine."}
        {neversSaid !== undefined && ` ${neversSaid}`}
      </p>
      <NeverPairs kept={state.nevers_to_seal} label="The pairs Seal these nevers seals" />
    </>
  );
  const nevers = neversHidden ? null : state.nevers_new_key ? (
    canAccept && state.nevers_to_keep !== null ? (
      <Notice
        cause="nevers-new-key"
        label="Your never-dispatch list"
        fixes={[{ label: "Keep these nevers", onPress: keep, busy }]}
      >
        {neversBody}
      </Notice>
    ) : (
      <Notice
        cause="nevers-new-key"
        label="Your never-dispatch list"
        onDismiss={() => setNeversHidden(true)}
      >
        {neversBody}
      </Notice>
    )
  ) : state.nevers_unvouched ? (
    canAccept && state.nevers_to_seal !== null ? (
      <Notice
        cause="nevers-unvouched"
        label="Your never-dispatch list"
        fixes={[{ label: "Seal these nevers", onPress: seal, busy }]}
      >
        {unvouchedBody}
      </Notice>
    ) : (
      <Notice
        cause="nevers-unvouched"
        label="Your never-dispatch list"
        onDismiss={() => setNeversHidden(true)}
      >
        {unvouchedBody}
      </Notice>
    )
  ) : null;

  // A project rule that replaced a shipped rule this purlis no longer ships (Q316.10).
  const orphaned =
    (state.orphaned ?? []).length > 0 && !orphanedHidden ? (
      <Notice
        cause="policy-shipped-rule-removed"
        label="The project's policy"
        onDismiss={() => setOrphanedHidden(true)}
      >
        <p>
          This version of purlis no longer ships{" "}
          {state.orphaned.map((id) => inertly(id)).join(", ")}, which the project's own rule of the
          same name replaced. The project's rule stays and now runs as a plain rule of the project.
        </p>
      </Notice>
    ) : null;
  // The loosening press (M75-15): why it is raised, what Accept changes, and its own Accept. The
  // families that wait are the prerequisite's Notice's to name, never said twice; while they
  // wait, or the acceptance does not hold, the dialog comes first and the press has no Accept.
  const press = state.press ?? null;
  const first = prerequisiteStands(state);
  const pressBody =
    press === null ? null : (
      <p>
        {`${pressReasonSaid(press)} ${first ? PRESS_AFTER_PREREQUISITE : acceptMeans(press)}`}
        {!first && !canAccept && " Accept it from purlis's own window on this machine."}
        {said !== undefined && ` ${said}`}
      </p>
    );
  const offered = canAccept && !first;
  const pressKey = `${state.digest}\n${offered ? "offered" : "withheld"}`;
  const hidePress = () => setPressHiddenAt(pressKey);
  const pressed =
    press === null || pressHiddenAt === pressKey ? null : offered ? (
      <Notice
        cause="policy-press"
        label="The project's policy"
        fixes={[
          { label: "Accept", onPress: accept, busy, allows: true },
          { label: "Not now", onPress: hidePress },
        ]}
        under={<LooseningPress press={press} />}
      >
        {pressBody}
      </Notice>
    ) : (
      <Notice
        cause="policy-press"
        label="The project's policy"
        onDismiss={hidePress}
        under={<LooseningPress press={press} />}
      >
        {pressBody}
      </Notice>
    );

  return (
    <>
      {refused}
      {orphaned}
      {nevers}
      {pressed}
    </>
  );
}
