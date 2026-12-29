// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useId, useState } from "react";
import { harnessCardId } from "./actions";
import { FirstOnHarness, noteHarness, ReasonWithCard } from "./cardLink";
import { Notice } from "./Notice";
import { askSettingsAction } from "./settings/links";
import { ApprovalSentence, ProfileMeta } from "./ProfileApproval";
import { Choice, SettingActions } from "./settings/components";
import {
  commands,
  type FirstTaskRun,
  type FirstTaskStarted,
  type PlaneId,
  type ProfileRow,
  type StartOptions,
} from "./bindings";
import { Button } from "./ui/button/Button";

/** The runs the script has (`purlis_core::firsttask::RUNS`). */
const RUNS = [1, 2] as const;

/** What each chat is called on the tab: ADR 0072's first-hour words, so "chat" and not "run". */
const ORDINAL: Record<number, string> = { 1: "First chat", 2: "Second chat" };

/** The harnesses whose program is not installed on this machine, by kind, with their titles.
 *  Empty until read, and when it could not be: every profile is then offered as before. */
type NotInstalled = Readonly<Record<string, string>>;

/** What the plane does for the tab: starts a run and puts its chat's tab on the strip, and
 *  opens a run's diff. */
export interface FirstTaskDoes {
  /** Starts run `run` in `clone` on `profile`, as `persona`: the run, or why it did not start. */
  start: (
    clone: string,
    profile: string,
    persona: string | null,
    run: number,
  ) => Promise<FirstTaskRun | string>;
  /** Show a run's diff: a shell tab in its branch's folder with its diff command run. A run
   *  this launch started, or one read back from the clone (#945). */
  showDiff: (run: Pick<FirstTaskRun, "folder" | "workspace" | "diff">) => Promise<void>;
  /** The press that opens a tour of `repo` in `workspace` (#616), where one is offered. */
  explains?: (workspace: string, repo: string) => (() => void) | undefined;
  /** The runs started so far, by clone and then by number. The plane's, not the tab's: a run's
   *  chat opens in front, and the tab is drawn again when the operator comes back to it. */
  runs: Readonly<Record<string, Readonly<Partial<Record<number, FirstTaskRun>>>>>;
}

/**
 * The repo and the workspace a clone's folder is of, read from the project's root `root` down
 * (#9813): `workspaces/<workspace>/repos/<repo>` in the project's layout, or
 * `workspaces/<workspace>/<repo>` for a clone made before it. Read from the root, a workspace
 * named `repos` or `workspaces` is read as itself. A folder outside the root's `workspaces` has
 * no place.
 *
 * The root and the folder may spell one place two ways (#9960): one canonical and one not
 * (`/var` and `/private/var`, or `\\?\` before a drive), or a drive letter in either case. So
 * either may carry folders in front that the other has not ({@link rootEndsAt}).
 */
export function placeOf(folder: string, root: string): { repo?: string; workspace?: string } {
  const parts = (path: string) => path.split(/[\\/]/).filter(Boolean);
  const all = parts(folder);
  const from = rootEndsAt(all, parts(root));
  if (from === undefined) return {};
  const [top, workspace, next, repo, ...more] = all.slice(from);
  if (top !== "workspaces" || workspace === undefined || next === undefined) return {};
  if (repo === undefined) return { workspace, repo: next };
  return next === "repos" && more.length === 0 ? { workspace, repo } : {};
}

/** One folder's name in two spellings of a path: the same, or one drive letter in either case. */
const sameName = (one: string, other: string) =>
  one === other || (/^[A-Za-z]:$/.test(one) && one.toLowerCase() === other.toLowerCase());

/** The folders that may stand in front of one spelling of a path and not the other (#9960):
 *  macOS's `/private` before `/var` or `/tmp`, and Windows's `\\?\` before a drive. */
const ALIAS_FRONTS: readonly (readonly string[])[] = [["private"], ["?"]];

/**
 * **Where the root `under` ends in the folder `all`**, both as their folders' names: the index of
 * the folder's first part below the root, or `undefined` where the folder is not under it. The
 * root is read whole from the folder's start, or with one of {@link ALIAS_FRONTS} in front of it
 * on either side, never at any other place in the folder: `/Volumes/backup` before the root's
 * folders is another place, not the root.
 */
function rootEndsAt(all: readonly string[], under: readonly string[]): number | undefined {
  const matches = (at: number, rest: readonly string[]) =>
    rest.length > 0 &&
    rest.every((part, index) => {
      const there = all[at + index];
      return there !== undefined && sameName(there, part);
    });
  const startsWith = (path: readonly string[], front: readonly string[]) =>
    front.every((part, index) => path[index] === part);
  if (matches(0, under)) return under.length;
  for (const front of ALIAS_FRONTS) {
    if (startsWith(all, front) && matches(front.length, under)) return front.length + under.length;
    const rest = under.slice(front.length);
    if (startsWith(under, front) && matches(0, rest)) return rest.length;
  }
  return undefined;
}

/**
 * **The first task** (FR-28, #621): the guided task FR-1 measures, offered in a tab beside the
 * first chat so it costs none of W10's interrupt budget.
 *
 * The same task twice, on two harnesses or on two profiles of one, each a chat **on a branch of
 * its own** in charter's copy of the repo, with the task **typed and never sent** (ADR 0061): the
 * operator reads it and presses Enter. The task's text, each run's name and the diff command are
 * the core's (`purlis_core::firsttask`), which the CI run of the script uses too.
 *
 * **The month-two moment is the second run's briefing**: the task asks each run to record what it
 * learned, and the second run starts with that lesson in its briefing, whichever harness it is on,
 * because the lesson is kept in the project and not in a harness.
 *
 * A profile whose command is not approved yet is approved by the press that starts the chat, and
 * only with the picker's own sentence, command and mark in front of the operator
 * (`ProfileApproval.tsx`): the operator's ruling V69, on ADR 0022.
 */
export function FirstTaskTab({
  plane,
  clone,
  does,
}: {
  plane: PlaneId;
  /** The repo's clone, where each run's branch is cut. */
  clone: string;
  does?: FirstTaskDoes;
}) {
  const [options, setOptions] = useState<StartOptions>();
  /** Why the start options could not be read, which Read again clears. */
  const [unread, setUnread] = useState<string>();
  /** Bumped by Read again: the tab reads once when it opens (NO-8's follow-up, #1296). */
  const [again, setAgain] = useState(0);
  /** Why the run just pressed did not start. */
  const [trouble, setTrouble] = useState<string>();
  const [picked, setPicked] = useState<Partial<Record<number, string>>>({});
  const [starting, setStarting] = useState<number>();
  /** The harnesses whose program is not installed here (#1698), by kind, with their titles. */
  const [notInstalled, setNotInstalled] = useState<NotInstalled>({});
  /** Whether that look has answered once, or failed: until then a built-in profile, whose
   *  program the look judges, does not start (a missing harness never starts on a quick press). */
  const [looked, setLooked] = useState(false);
  /** The runs whose branch is in the clone (#945): the ones that started before this launch. */
  const [onDisk, setOnDisk] = useState<Partial<Record<number, FirstTaskStarted>>>({});
  /** Why either look below could not answer: said under the intro, never swallowed (#1719). */
  const [unlooked, setUnlooked] = useState<string>();
  const [unlisted, setUnlisted] = useState<string>();
  const groupId = useId();

  useEffect(() => {
    let gone = false;
    void commands
      .startOptions(plane)
      .then((answer) => {
        if (gone) return;
        if (answer.status === "error") setUnread(answer.error);
        else setOptions(answer.data);
      })
      .catch((err: unknown) => {
        if (!gone) setUnread(String(err));
      });
    return () => {
      gone = true;
    };
  }, [plane, again]);

  // Which harness's program is on this machine: the harness setup tab's look (FR-29), read when
  // the tab opens and on Read again. Unread, every profile is offered as before, and a start on
  // a missing program says so itself.
  useEffect(() => {
    let gone = false;
    void commands
      .harnessSetupFound()
      .then((answer) => {
        if (gone) return;
        if (answer.status === "error") {
          setUnlooked(answer.error);
          return;
        }
        setUnlooked(undefined);
        const missing: Record<string, string> = {};
        for (const one of answer.data?.harnesses ?? []) {
          if (!one.installed) missing[one.name] = one.title;
        }
        setNotInstalled(missing);
      })
      .catch((err: unknown) => {
        if (!gone) setUnlooked(String(err));
      })
      .finally(() => {
        if (!gone) setLooked(true);
      });
    return () => {
      gone = true;
    };
  }, [again]);

  // Which runs started before this launch: their branches are in the clone, whatever the window
  // remembers, each with the command that shows its diff (#945).
  useEffect(() => {
    let gone = false;
    const { repo, workspace } = placeOf(clone, plane);
    if (!repo || !workspace) return;
    void commands
      .firstTaskStarted(plane, workspace, repo)
      .then((answer) => {
        if (gone) return;
        if (answer.status === "error") {
          setUnlisted(answer.error);
          return;
        }
        setUnlisted(undefined);
        const started: Partial<Record<number, FirstTaskStarted>> = {};
        for (const one of answer.data ?? []) started[one.run] = one;
        setOnDisk(started);
      })
      .catch((err: unknown) => {
        if (!gone) setUnlisted(String(err));
      });
    return () => {
      gone = true;
    };
  }, [plane, clone, again]);

  const runs = does?.runs[clone] ?? {};
  const { repo: repoName, workspace: inWorkspace } = placeOf(clone, plane);
  const explain = repoName && inWorkspace ? does?.explains?.(inWorkspace, repoName) : undefined;
  const profiles = options?.profiles ?? [];
  const chosen = (run: number): ProfileRow | undefined => {
    const first = run === 1 ? undefined : chosen(1);
    const name =
      picked[run] ??
      suggested(
        profiles,
        run,
        first && { kind: runs[1]?.harness ?? first.kind, name: first.name },
        (one) => notInstalled[one.kind] === undefined,
      );
    return profiles.find((one) => one.name === name);
  };
  /** Why `profile` cannot start here: its program is not installed. Said only of a built-in
   *  profile, which runs its harness's own program; one the project defines names its own
   *  command, which this look does not check (D-1698-7). */
  const missing = (profile: ProfileRow | undefined): string | undefined => {
    const title = profile?.source === "built-in" ? notInstalled[profile.kind] : undefined;
    return title === undefined ? undefined : `${title} is not installed on this machine.`;
  };
  /** Whether `profile` cannot start yet or here: not looked at, or its program is missing. */
  const held = (profile: ProfileRow): boolean =>
    (!looked && profile.source === "built-in") || missing(profile) !== undefined;

  async function start(run: number) {
    const profile = chosen(run);
    if (!profile || !options || held(profile)) return;
    setStarting(run);
    setTrouble(undefined);
    if (profile.approval !== null) {
      const approved = await commands
        .approveProfile(plane, profile.name, profile.shown)
        .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
      if (approved.status === "error") {
        setStarting(undefined);
        setTrouble(approved.error);
        return;
      }
    }
    const persona =
      options.persona !== null && options.personas.includes(options.persona)
        ? options.persona
        : null;
    const answer = does
      ? await does.start(clone, profile.name, persona, run)
      : "This tab cannot start a chat here.";
    setStarting(undefined);
    if (typeof answer === "string") {
      setTrouble(answer);
      return;
    }
    if (profile.harness) noteHarness(profile.harness.name);
    if (profile.approval !== null) {
      // Approved now: the row's next read says so, and a second press asks nothing.
      setOptions(
        (was) =>
          was && {
            ...was,
            profiles: was.profiles.map((one) =>
              one.name === profile.name ? { ...one, approval: null } : one,
            ),
          },
      );
    }
  }

  return (
    <div className="first-task">
      <p className="came-back ui-text-secondary">
        Give one small, real task to two chats, each started with something different below, and
        compare what each did. Each chat works on a branch of its own in purlis&apos;s copy of your
        repo, and the task is typed in for you to read before you send it.
      </p>
      {unread !== undefined && (
        <Notice
          cause={`first-task-unread:${clone}`}
          tone="trouble"
          fixes={[
            {
              label: "Read again",
              onPress: () => {
                setUnread(undefined);
                setAgain((was) => was + 1);
              },
            },
          ]}
        >
          {unread}
        </Notice>
      )}
      {/* What the tab could not look at, and what that means for what it offers: footnotes to
          the tab's own read refusal above, which is the Notice, said to a screen reader as they
          arrive (#1719). */}
      {unlooked !== undefined && (
        <p className="came-back ui-text-secondary" role="status">
          {`purlis could not look at which harnesses this machine has, so every profile is offered: ${unlooked}`}
        </p>
      )}
      {unlisted !== undefined && (
        <p className="came-back ui-text-secondary" role="status">
          {`purlis could not list the branches of this repo, so a chat started before this launch may show as not started: ${unlisted}`}
        </p>
      )}
      {RUNS.map((run) => {
        const done = runs[run];
        // Started before this launch: its branch is in the clone, and the core read back the
        // commit it was cut from, or says why it could not.
        const before = done ? undefined : onDisk[run];
        const beforeDiff = before?.diff;
        const profile = chosen(run);
        const labelId = `${groupId}-${run}`;
        return (
          <section className="first-task-run" key={run} aria-labelledby={labelId}>
            <h2 id={labelId}>{ORDINAL[run]}</h2>
            {run === 2 && (
              <p className="came-back ui-text-secondary">
                Start it once the first chat has finished. It starts knowing what the first one
                learned: the lesson the first chat recorded is in its memory, whatever it is started
                with.
              </p>
            )}
            {done ? (
              <p className="came-back ui-text-secondary">
                {`Started on the branch ${done.branch}.`}{" "}
                <Button onPress={() => does?.showDiff(done)}>Show its diff</Button>
              </p>
            ) : before ? (
              <p className="came-back ui-text-secondary">
                {`Started on the branch ${before.branch}.`}{" "}
                {beforeDiff ? (
                  <Button
                    onPress={() =>
                      does?.showDiff({
                        folder: before.folder,
                        workspace: before.workspace,
                        diff: beforeDiff,
                      })
                    }
                  >
                    Show its diff
                  </Button>
                ) : (
                  before.no_diff
                )}
              </p>
            ) : (
              <>
                <Choice
                  ids={{ id: `${labelId}-pick`, labelledBy: labelId }}
                  kind="radio"
                  value={profile?.name ?? ""}
                  onValueChange={(name) => setPicked((was) => ({ ...was, [run]: name }))}
                  disabled={starting !== undefined}
                  options={profiles.map((one) => {
                    const notHere = missing(one);
                    return {
                      value: one.name,
                      label: one.name,
                      disabled: !one.ready_to_type || notHere !== undefined,
                      // The capability it lacks, in its harness card's words (HP-19), or the
                      // program this machine does not have (#1698).
                      title: one.harness?.cannot_type ?? notHere,
                      says: (
                        <ProfileMeta row={one}>
                          {!one.ready_to_type ? (
                            <span className="what">
                              {/* The card's label is a link to its tab (#1134, ADR 0072 §3). */}
                              {one.harness?.cannot_type ? (
                                <ReasonWithCard
                                  reason={one.harness.cannot_type}
                                  cards={[one.harness]}
                                  onOpen={(card) =>
                                    askSettingsAction(plane, harnessCardId(card.name))
                                  }
                                />
                              ) : (
                                "purlis cannot type the task into it"
                              )}
                            </span>
                          ) : (
                            notHere && <span className="what">{notHere}</span>
                          )}
                        </ProfileMeta>
                      ),
                    };
                  })}
                />
                {/* The picker's own sentence, before the press that approves (V69). */}
                <ApprovalSentence row={profile} />
                {/* What its harness lacks, said once: the first chat on it here (#1134, W10). Not for
                    a profile that cannot start here, which says why instead. */}
                {profile?.ready_to_type && missing(profile) === undefined && (
                  <FirstOnHarness glance={profile.harness} />
                )}
                <SettingActions>
                  <Button
                    pending={starting === run}
                    unavailable={starting !== undefined}
                    isDisabled={profile === undefined || held(profile)}
                    onPress={() => void start(run)}
                  >
                    {profile?.approval != null
                      ? `Approve and start the ${ORDINAL[run].toLowerCase()}`
                      : `Start the ${ORDINAL[run].toLowerCase()}`}
                  </Button>
                </SettingActions>
              </>
            )}
          </section>
        );
      })}
      {/* A quiet way to a tour of the repo (#616), there from the start and never primary. */}
      {explain && (
        <p className="came-back ui-text-secondary">
          {`New to ${repoName}? A chat reads it and gives you a short tour.`}{" "}
          <Button size="sm" onPress={explain}>{`Explain ${repoName}`}</Button>
        </p>
      )}
      {trouble && (
        <p className="trouble said-in-full" role="alert">
          {trouble}
        </p>
      )}
    </div>
  );
}

/**
 * The profile a run starts on until the operator picks one: for run 1 the project's default, and
 * for run 2 one of another harness than run 1's (`first`), else another profile, so the two runs
 * differ. Never a profile charter cannot type into, and one whose program is `found` on this
 * machine while there is one (#1698).
 */
export function suggested(
  profiles: readonly ProfileRow[],
  run: number,
  first?: { kind: string; name: string },
  found: (profile: ProfileRow) => boolean = () => true,
): string | undefined {
  const ready = profiles.filter((one) => one.ready_to_type);
  const here = ready.filter(found);
  const typed = here.length > 0 ? here : ready;
  const byDefault = typed.find((one) => one.is_default) ?? typed[0];
  if (run === 1 || first === undefined) return byDefault?.name;
  const other =
    typed.find((one) => one.kind !== first.kind) ?? typed.find((one) => one.name !== first.name);
  return (other ?? byDefault)?.name;
}
