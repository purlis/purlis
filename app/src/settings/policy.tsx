// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import {
  commands,
  type NeversToKeep,
  type PlaneId,
  type PolicyLog,
  type PolicyState,
  type SettingsEdit,
  type SettingsFile,
  type SettingsStep,
} from "../bindings";
import { chatNumberSaid } from "../chatNumber";
import { SETTLE_MS } from "../noticeSettle";
import { pressBegan } from "../pressBegan";
import { codeSpans } from "../PanelList";
import { SETTINGS, usePlaneChanged } from "../planeChanged";
import { grantingAnswer, pressToAccept } from "../PrerequisiteDialog";
import { holdPolicy, modeSaid, templateSaid, useHeldPolicy } from "../projectPolicy";
import {
  keepNevers,
  mayAcceptPolicy,
  NEVERS_NEW_KEY_SAID,
  NEVERS_UNVOUCHED_SAID,
  NeverPairs,
  neversToKeepSaid,
  neversToSealSaid,
  sealNevers,
  POLICY_ACCEPT_MEANS,
  POLICY_UNSEALED_SAID,
  waitingSaid,
} from "../ProjectPolicyNotice";
import { useReadOnlySaid } from "../ReadOnlyLine";
import { sandboxCommandReturned } from "../sandboxAsked";
import { inertly } from "../sandboxBlocks";
import { Button, ButtonRow } from "../ui/button/Button";
import { useWindowFocused } from "../windowFocused";
import { carriedSaid, UNKNOWN_CHAT_SAID } from "./carriedSaid";
import { Choice, type RowIds } from "./components";
import { useNotYet, type LiveSetting, type SettingsGroup } from "./groups";
import { linkedControl, linkToGroup, settingsPlace } from "./links";

/** The Policy group's address in Settings › Project. */
export const POLICY = "project.policy";

/** The enforcement log's page, under Policy. */
export const POLICY_LOG = "project.policy.log";

/** Whether an answer is a policy state to draw: one of any other shape says nothing. */
const drawable = (data: PolicyState | null | undefined): data is PolicyState =>
  Array.isArray(data?.overrides) && Array.isArray(data?.waiting);

/** What a press on Make a new key and accept says within {@link SETTLE_MS} of it being drawn. */
export const NEW_KEY_TOO_SOON =
  "That button was drawn or changed just now, so nothing was done. Read it and press again.";

/** The project's policy as the core reads it now, read again when the project's settings change
 *  and after a press the core refused, so a second press names what is shown. */
function usePolicyState(plane: PlaneId) {
  const [state, setState] = useState<PolicyState>();
  const [said, setSaid] = useState<string>();
  const onDisk = usePlaneChanged([plane], SETTINGS);
  // Reads may answer out of order: each takes a number, and an older one never replaces what a
  // newer one drew.
  const asked = useRef(0);
  const drawn = useRef(0);
  const draw = useCallback(
    (read: number, data: PolicyState) => {
      if (read < drawn.current) return;
      drawn.current = read;
      setState(data);
      holdPolicy(plane, data);
    },
    [plane],
  );
  useEffect(() => {
    let live = true;
    const read = ++asked.current;
    void commands
      .projectPolicyState(plane)
      .then((answer) => {
        if (!live) return;
        if (answer.status !== "ok") setSaid(answer.error);
        else if (drawable(answer.data)) draw(read, answer.data);
      })
      .catch((err: unknown) => live && setSaid(`purlis could not read the policy: ${String(err)}`));
    return () => {
      live = false;
    };
  }, [plane, onDisk, draw]);
  /** Reads it once more, as after a refused press, and answers what it read. */
  const readAgain = useCallback(async (): Promise<PolicyState | undefined> => {
    const read = ++asked.current;
    const answer = await commands.projectPolicyState(plane).catch(() => undefined);
    if (answer?.status !== "ok" || !drawable(answer.data)) return undefined;
    draw(read, answer.data);
    return answer.data;
  }, [plane, draw]);
  /** Draws what a press answered, numbered as it answers: a read asked before then that
   *  answers later never replaces it. */
  const drawPressed = useCallback((data: PolicyState) => draw(++asked.current, data), [draw]);
  return { state, said, setSaid, readAgain, drawPressed };
}

/**
 * **The project's policy, as it stands for you** (rulings Q308a, Q308b; instruction 45): its
 * template, each family it sets apart and how your chats run it, what an administrator locks,
 * and a loosening that waits, with Accept where this page is the window. It only says the
 * policy: the core resolves it, and Accept is the same sealed press as the policy alert's.
 * Where the seal key is foreign or lost it reads Make a new key and accept (#9208), which waits
 * {@link SETTLE_MS}, as the alert's answers do, after each time it is drawn (in Accept's place,
 * or into a page already open), after what it accepts changes (the digest, the waiting rows, an
 * acceptance that stops holding), and after Go to puts the keyboard on it. A chat can time the
 * first two by committing the policy file.
 */
export function PolicyStanding({
  plane,
  ids,
  canAccept = mayAcceptPolicy(),
}: {
  plane: PlaneId;
  ids: RowIds;
  canAccept?: boolean;
}) {
  const { state, said, setSaid, readAgain, drawPressed } = usePolicyState(plane);
  const [busy, setBusy] = useState(false);
  const newKey = state?.key_foreign === true;
  const offered = state !== undefined && (state.waiting.length > 0 || state.unsealed);
  /** What Make a new key and accept accepts while it is drawn, as one value. */
  const newKeyShows =
    canAccept && newKey && offered
      ? JSON.stringify([state.digest, state.unsealed, state.waiting])
      : undefined;
  const armedAt = useRef(-Infinity);
  const arm = () => {
    armedAt.current = performance.now();
  };
  useLayoutEffect(() => {
    if (newKeyShows !== undefined) armedAt.current = performance.now();
  }, [newKeyShows]);
  // A link into Settings still names its control while it puts the keyboard on it (Go to).
  const reached = () => {
    if (linkedControl(settingsPlace("project", plane)) !== undefined) arm();
  };
  const accept = () => {
    if (state === undefined || busy) return;
    if (newKey && pressBegan() - armedAt.current < SETTLE_MS) {
      setSaid(NEW_KEY_TOO_SOON);
      return;
    }
    const shown = state.digest;
    setBusy(true);
    setSaid(undefined);
    return pressToAccept(plane, shown, newKey, async () => {
      const now = await readAgain();
      return now?.digest === shown && now.key_foreign;
    })
      .then((done) => {
        if (done.status !== "ok") setSaid(done.error);
        else if (drawable(done.data)) {
          drawPressed(done.data);
          sandboxCommandReturned();
        }
      })
      .finally(() => setBusy(false));
  };
  const pressNevers = (kept: NeversToKeep | null | undefined, press: typeof keepNevers) => {
    if (kept === null || kept === undefined || busy) return;
    setBusy(true);
    setSaid(undefined);
    return press(plane, kept)
      .then((done) => {
        if (done.status !== "ok") {
          // Refused, as where the list changed since it was shown: read what stands now.
          setSaid(done.error);
          void readAgain();
        } else if (drawable(done.data)) {
          drawPressed(done.data);
          sandboxCommandReturned();
        }
      })
      .catch((err: unknown) =>
        setSaid(`purlis could not keep your never-dispatch list: ${String(err)}`),
      )
      .finally(() => setBusy(false));
  };
  const keep = () => pressNevers(state?.nevers_to_keep, keepNevers);
  const seal = () => pressNevers(state?.nevers_to_seal, sealNevers);
  return (
    <div
      id={ids.id}
      role="group"
      className="ui-setting-status"
      aria-labelledby={ids.labelledBy}
      aria-describedby={ids.describedBy}
    >
      {state === undefined ? (
        said === undefined && <p>Reading the project's policy…</p>
      ) : (
        <>
          <p>
            Template: <code>{templateSaid(state)}</code>.
          </p>
          {state.overrides.length === 0 ? (
            <p>No family is set apart from the template.</p>
          ) : (
            <ul className="granted-list" aria-label="Set apart from the template">
              {state.overrides.map((one) => (
                <li key={one.family}>
                  <code>{one.family}</code> <span>{modeSaid(one)}</span>
                </li>
              ))}
            </ul>
          )}
          {state.locked.length > 0 && (
            <p>This machine's administrator keeps these enforced: {state.locked.join(", ")}.</p>
          )}
          {state.refused.length > 0 && (
            <p>
              {state.refused.map((one) => inertly(one)).join(". ")}. Until the file is fixed, every
              family is enforced.
            </p>
          )}
          {state.merge_lineage_refused !== null && (
            <p>{codeSpans(inertly(state.merge_lineage_refused))}</p>
          )}
          {state.nevers_new_key && (
            <>
              <p>
                {`${NEVERS_NEW_KEY_SAID} ${neversToKeepSaid(state.nevers_to_keep, state.nevers_unshowable)}`}
                {!canAccept && " Keep them from purlis's own window on this machine."}
              </p>
              <NeverPairs kept={state.nevers_to_keep} />
              {canAccept && state.nevers_to_keep !== null && (
                <ButtonRow>
                  {/* It seals the pairs shown: an answer that refuses, never one that grants. */}
                  <Button unavailable={busy} onPress={keep}>
                    Keep these nevers
                  </Button>
                </ButtonRow>
              )}
            </>
          )}
          {state.nevers_unvouched && !state.nevers_new_key && (
            <>
              <p>
                {`${NEVERS_UNVOUCHED_SAID} ${neversToSealSaid(state.nevers_to_seal, state.nevers_unshowable)}`}
                {!canAccept && " Seal them from purlis's own window on this machine."}
              </p>
              <NeverPairs kept={state.nevers_to_seal} label="The pairs Seal these nevers seals" />
              {canAccept && state.nevers_to_seal !== null && (
                <ButtonRow>
                  {/* It seals the pairs shown and clears grants: it refuses, never grants. */}
                  <Button unavailable={busy} onPress={seal}>
                    Seal these nevers
                  </Button>
                </ButtonRow>
              )}
            </>
          )}
          {offered && (
            <>
              <p>
                {state.unsealed && `${POLICY_UNSEALED_SAID} `}
                {state.waiting.length > 0 &&
                  `The project loosened its policy: ${waitingSaid(state)}. ${POLICY_ACCEPT_MEANS}`}
                {!canAccept && " Accept it from purlis's own window on this machine."}
              </p>
              {canAccept && (
                <ButtonRow>
                  {/* Accepting loosens what your chats run under: an answer that grants. */}
                  <Button variant="grants" unavailable={busy} onPress={accept} onFocus={reached}>
                    {grantingAnswer({ needs_new_key: state.key_foreign })}
                  </Button>
                </ButtonRow>
              )}
            </>
          )}
        </>
      )}
      {said !== undefined && <p>{said}</p>}
    </div>
  );
}

/** The project's enforcement log, read again when the project's settings change, when the
 *  window is focused and when its project comes back to the front: a chat may log at any time. */
function usePolicyLog(plane: PlaneId) {
  const [log, setLog] = useState<PolicyLog>();
  const [said, setSaid] = useState<string>();
  const onDisk = usePlaneChanged([plane], SETTINGS);
  // Counts each focus of the window, and each return of its project to the front.
  const focused = useWindowFocused();
  useEffect(() => {
    let live = true;
    void commands
      .policyLog(plane)
      .then((answer) => {
        if (!live) return;
        if (answer.status !== "ok") setSaid(answer.error);
        else if (Array.isArray(answer.data?.lines)) setLog(answer.data);
      })
      .catch(
        (err: unknown) =>
          live && setSaid(`purlis could not read the enforcement log: ${String(err)}`),
      );
    return () => {
      live = false;
    };
  }, [plane, onDisk, focused]);
  return { log, said };
}

/** "Would have blocked: 3", the count Settings shows and the log's page heads. */
export const wouldHaveBlocked = (count: number): string => `Would have blocked: ${count}`;

/**
 * **What the policy let through** (Q308a's count): how many refusals a family set to `log` let
 * through and wrote down, every chat's, with the way to the log that lists them.
 */
export function WouldHaveBlocked({ plane, ids }: { plane: PlaneId; ids: RowIds }) {
  const { log, said } = usePolicyLog(plane);
  return (
    <div id={ids.id} className="ui-setting-status" aria-labelledby={ids.labelledBy}>
      {log === undefined ? (
        said === undefined && <p>Reading the enforcement log…</p>
      ) : (
        <>
          <p>{wouldHaveBlocked(log.count)}</p>
          {log.count > 0 && (
            <ButtonRow>
              <Button onPress={() => linkToGroup(settingsPlace("project", plane), POLICY_LOG)}>
                Open the enforcement log
              </Button>
            </ButtonRow>
          )}
        </>
      )}
      {said !== undefined && <p>{said}</p>}
    </div>
  );
}

/** How many lines of the log were left out for not being as purlis writes them. */
const droppedSaid = (dropped: number): string =>
  dropped === 1
    ? "One line of the log is not as purlis writes it, so it is left out."
    : `${dropped} lines of the log are not as purlis writes them, so they are left out.`;

/** One line of the log as the window says it: the family, the rule, the chat and the host, or the
 *  merge that was carried. */
function lineSaid(line: PolicyLog["lines"][number]): string {
  if (line.carried) return carriedSaid(line.carried, line.session);
  const chat = line.session === null ? UNKNOWN_CHAT_SAID : chatNumberSaid(line.session);
  const host = line.host === null ? "" : `, about ${line.host}`;
  return `${line.family} would have blocked it in ${chat}${host}`;
}

/** **The enforcement log** (Q308a): each block a family set to `log` let through, and each merge
 *  carried without the person, newest first. */
export function PolicyLogList({ plane, ids }: { plane: PlaneId; ids: RowIds }) {
  const { log, said } = usePolicyLog(plane);
  return (
    <div id={ids.id} aria-labelledby={ids.labelledBy}>
      {log === undefined ? (
        said === undefined && <p>Reading the enforcement log…</p>
      ) : log.lines.length === 0 ? (
        <p>Nothing would have been blocked here yet.</p>
      ) : (
        <>
          <ul className="granted-list" aria-label="Enforcement log">
            {log.lines.map((line, at) => (
              <li key={`${at}\u0000${line.at}\u0000${line.rule}`}>
                <code>{line.rule}</code> <span>{codeSpans(lineSaid(line))}</span>{" "}
                <span className="granted-note">{line.at}</span>
              </li>
            ))}
          </ul>
          {log.count > log.lines.length && (
            <p>
              The newest {log.lines.length} of {log.count} are shown.
            </p>
          )}
          {log.dropped > 0 && <p>{droppedSaid(log.dropped)}</p>}
        </>
      )}
      {said !== undefined && <p>{said}</p>}
    </div>
  );
}

/** The committed key that lets a chat merge from any step below it, and its one value. */
const MERGE_LINEAGE: SettingsStep[] = [{ key: "merge_lineage" }];
const REACH: SettingsStep[] = [...MERGE_LINEAGE, { key: "reach" }];
const ANY = "any";

/** Whether `file` says `[merge_lineage] reach = "any"` and nothing beside it, as the core reads
 *  it (`enforcement::merge_lineage_in`). */
function saysAnyStep(file: SettingsFile): boolean {
  const held = file.fields.filter((one) => one.path[0]?.key === "merge_lineage");
  return (
    held.length === 1 &&
    held[0].path.length === 2 &&
    held[0].path[1].key === "reach" &&
    held[0].value.kind === "text" &&
    held[0].value.value === ANY
  );
}

/**
 * **Where the key stands, in one sentence**: `written` is what the file on disk says, `state`
 * what `HEAD` says and what is in force. On is never said alone while something else holds the
 * merges it is for: what holds every merge first, then what narrows them.
 */
function mergeLineageSaid(state: PolicyState, written: boolean): string {
  if (written !== (state.merge_lineage !== "off"))
    return "Written. It applies once the project is saved.";
  if (state.merge_lineage === "off")
    return "A chat merges only its own requests and those of tasks it started itself. To be asked before every merge, set `guards.merge` to `enforce`.";
  if (state.merge_lineage === "waiting") return "Saved. Accept it below.";
  if (state.locked.includes("guards.merge"))
    return "On, but merges are held here: an administrator's lock enforces `guards.merge`.";
  if (!state.merges_accepted)
    return "On, but merges are held here: `guards.merge` is `enforce` in this project.";
  if (state.lineage_locked)
    return "On, but only a chat's own requests merge here: an administrator's lock denies `[policy] lineage`.";
  if (!state.lineage_allowed)
    return "On, but only a chat's own requests merge here: `[policy] lineage` is denied.";
  return "On.";
}

/** What turning the key off leaves in the merge queue. */
const queuedSaid = (count: number): string =>
  count === 1
    ? "1 request is already in a merge queue and will still merge."
    : `${count} requests are already in a merge queue and will still merge.`;

/**
 * The project's committed file and its policy, read together and again when either changes. What
 * is in force is what the window last held ({@link useHeldPolicy}), so an Accept pressed on this
 * page is said at once; the queue's count is this read's, since only it counts.
 */
function useMergeLineage(plane: PlaneId) {
  const [read, setRead] = useState<PolicyState>();
  const [file, setFile] = useState<SettingsFile>();
  const [trouble, setTrouble] = useState<readonly string[]>([]);
  const [busy, setBusy] = useState(false);
  /** Turned off here: what is queued is still said once the project is saved. */
  const [turnedOff, setTurnedOff] = useState(false);
  const [wrote, setWrote] = useState(0);
  const held = useHeldPolicy(plane);
  const onDisk = usePlaneChanged([plane], SETTINGS);
  useEffect(() => {
    let live = true;
    void commands
      .projectPolicyState(plane)
      .then((answer) => {
        if (!live) return;
        if (answer.status !== "ok") setTrouble([answer.error]);
        else if (drawable(answer.data)) setRead(answer.data);
      })
      .catch(
        (err: unknown) => live && setTrouble([`purlis could not read the policy: ${String(err)}`]),
      );
    void commands
      .projectSettings(plane)
      .then((answer) => {
        if (!live) return;
        if (answer.status !== "ok") setTrouble([answer.error]);
        // A whole-window test answers a command it does not care about with nothing.
        else if (Array.isArray(answer.data?.shared?.fields)) setFile(answer.data.shared);
      })
      .catch(
        (err: unknown) =>
          live && setTrouble([`purlis could not read the project's settings: ${String(err)}`]),
      );
    return () => {
      live = false;
    };
  }, [plane, onDisk, wrote]);

  const turn = (on: boolean) => {
    if (file === undefined || busy) return;
    // The table goes whole: a key beside `reach`, or a value that is no table, is not read as on.
    const edits: SettingsEdit[] = [{ path: MERGE_LINEAGE, value: null }];
    if (on) edits.push({ path: REACH, value: { kind: "text", value: ANY } });
    setBusy(true);
    setTrouble([]);
    void commands
      .saveProjectSettings(plane, "shared", file.exists ? file.text : null, {
        kind: "edits",
        edits,
      })
      .then((done) => {
        if (done.status === "error") setTrouble([done.error]);
        else if (done.data.kind === "refused") setTrouble(done.data.reasons);
        else {
          setFile(done.data.file);
          setTurnedOff(!on);
        }
        // Read again either way: a refusal is most often a file that changed since it was read.
        setWrote((was) => was + 1);
      })
      .catch((err: unknown) =>
        setTrouble([`purlis could not save the project's settings: ${String(err)}`]),
      )
      .finally(() => setBusy(false));
  };
  const queued = turnedOff ? (read?.merges_queued ?? 0) : 0;
  return { state: held ?? read, file, queued, trouble, turn };
}

/**
 * **Merges from further down** (`[merge_lineage]`, #10505): writes the key to the committed file
 * or takes it out, with no confirm, since off only tightens. It then waits for the project's
 * save and, to loosen, for the Accept under it on this page. Hidden until C2-03 opens the key's
 * gate in the core, which reads it as off meanwhile.
 */
function mergeLineageSetting(plane: PlaneId): LiveSetting {
  return {
    id: `${POLICY}.merge_lineage`,
    label: "Merges from further down",
    writes: "per control",
    // The sentence on giving goes with D-04, which brings it.
    help: "Let a chat merge requests from further down: the tasks its tasks started. It may also give a task's branch to another task, which may then push to it. Another chat must check each request first. You are not asked; each merge shows in Updates. purlis checks the vouch, not CI. Giving a branch arrives in a later build.",
    useShown: useNotYet,
    useControl: function useMergeLineageControl() {
      const { state, file, queued, trouble, turn } = useMergeLineage(plane);
      const readOnly = useReadOnlySaid();
      const standing = useId();
      const written = file !== undefined && saysAnyStep(file);
      return {
        error: trouble.length === 0 ? undefined : trouble,
        control: (ids) => (
          <div className="ui-setting-status">
            <Choice
              kind="switch"
              ids={{
                ...ids,
                title: readOnly,
                describedBy: [ids.describedBy, standing].filter(Boolean).join(" "),
              }}
              checked={written}
              disabled={readOnly !== undefined || state === undefined || file?.parsed !== true}
              onCheckedChange={turn}
            />
            {state !== undefined && file !== undefined && (
              <p id={standing} data-testid="merge-lineage-standing">
                {codeSpans(mergeLineageSaid(state, written))}
              </p>
            )}
            {queued > 0 && <p>{queuedSaid(queued)}</p>}
            <p>Chats already running follow from their next call.</p>
          </div>
        ),
      };
    },
  };
}

/**
 * **Settings › Project › Policy** (instruction 45): the project's `[policy]`, which families of
 * purlis's refusals run, and the count of what the families set to `log` let through.
 */
export function policyGroup(plane: PlaneId, file = "the project's settings file"): SettingsGroup {
  return {
    id: POLICY,
    label: "Policy",
    help: "Which of purlis's blocks run in this project: off, logged or enforced, by a template and the families set apart from it. A loosening reaches your chats once you accept it.",
    also: ["enforcement", "template", "would have blocked", "watch", "strict"],
    kept: `Kept in ${file}, under [policy], which your team sees.`,
    settings: [
      // Above the Accept that "Accept it below" names.
      mergeLineageSetting(plane),
      {
        id: `${POLICY}.standing`,
        label: "Template and families",
        writes: "this machine",
        help: "Change it in the project's settings file and commit it. A tightening applies at once.",
        useControl: () => ({
          grouped: true,
          control: (ids) => <PolicyStanding plane={plane} ids={ids} />,
        }),
      },
      {
        id: `${POLICY}.blocked`,
        label: "Would have blocked",
        writes: "nothing",
        help: "What a family set to log let through, in every chat here, and each merge carried without your press: each would have been blocked under enforce.",
        useControl: () => ({
          control: (ids) => <WouldHaveBlocked plane={plane} ids={ids} />,
        }),
      },
    ],
  };
}

/** The enforcement log's page, under Policy. */
export function policyLogGroup(plane: PlaneId): SettingsGroup {
  return {
    id: POLICY_LOG,
    label: "Enforcement log",
    help: "Each block a family set to log let through, newest first: the rule, the family, the chat and the host:port it was about, never the command, a path or a value. A merge carried without your press is listed whether guards.merge is log or off, with its request, repo and commit.",
    sub: true,
    settings: [
      {
        id: `${POLICY_LOG}.lines`,
        label: "Blocks let through",
        writes: "nothing",
        help: "Set a family to enforce in the project's settings file to block these.",
        useControl: () => ({
          control: (ids) => <PolicyLogList plane={plane} ids={ids} />,
        }),
      },
    ],
  };
}
