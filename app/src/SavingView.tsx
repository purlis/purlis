// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import {
  type FocusEvent,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { CircleAlert, CircleCheck, CircleDot, LoaderCircle, Save } from "lucide-react";
import {
  commands,
  type PlaneId,
  type PlaneSaving,
  type ProjectUpdate,
  type RepoSaving,
  type SaveEntry,
  type SaveStale,
} from "./bindings";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { StatusItem } from "./ui/status/StatusItem";
import {
  askWayOut,
  behindness,
  repoFilesToSave,
  repoSavable,
  repoSaveGoesTo,
  repoStageText,
  requestIsRed,
  requestOf,
  requestWords,
  saveAll,
  SAVING_SAID,
  takeSavingSaid,
  takeUpdateAsk,
  tellSavingSaid,
  useSavingElsewhere,
  tellSaved,
  UPDATE_ASKED,
  usePlaneSaving,
  useRepoSaving,
} from "./saving";
import { Choice, Field, SettingActions, SettingRow, type Option } from "./settings/components";
import { useReadOnlySaid } from "./ReadOnlyLine";
import { capitalised } from "./textCase";
import { type SettingsLink } from "./settings/links";
import { showSettingsLink } from "./settings/show";
import { Notice } from "./Notice";
import { RemoteQuestionNotice } from "./RemoteQuestion";
import { useFocusKept } from "./focusKept";
import { HeldFiles } from "./HeldFiles";
import { heldInTheBar, holdsDefinite, stuckInTheBar } from "./heldWords";
import { saveBringsIn, updateSaid, UpdateFromRemote, UpdateLeftNotice } from "./SavingUpdate";
import { RequestMerge } from "./SavingMerge";
import { SaveConflict } from "./SavingResolve";
import { Button, IconButton } from "./ui/button/Button";
import { AlertDialog } from "./ui/dialog/Dialog";
import { Table, TableBody, TableCell, TableColumn, TableHeader, TableRow } from "./ui/table/Table";
import { clockNow } from "./rowClock";

/** Settings › Saving › Mode: where a project's save mode is changed (SE-22's address). */
const SAVING_MODE: SettingsLink = { group: "project.saving", setting: "project.saving.plane.mode" };

/** What the Saving view has under way. */
type Doing =
  { act: "save" | "save-all" | "update" | "remote" } | { act: "save-repo"; repo: string };

/**
 * **The Saving view** (charter-app#294, ADR 0051): where this plane's unsaved work sits, what
 * the next save takes, how far a save goes, a save button, and the last saves.
 *
 * Everything on it is the core's answer: the stage is `planegit::standing`, read from git and the
 * push record; the save is `planegit::save_as` — the function `charter save` runs — so the button
 * and the command cannot disagree about what a save does. After a save the view reads the plane
 * again rather than guessing what changed.
 */
export function SavingView({
  plane,
  workspace,
  onSaved,
}: {
  plane: PlaneId;
  /** The workspace whose repos get a row each (charter-app#299); none outside every one. */
  workspace?: string;
  onSaved?: () => void;
}) {
  // The title bar's reader: fresh on focus, on plane changes, on a timer and after any save.
  const { saving } = usePlaneSaving(plane);
  const repos = useRepoSaving(plane, workspace);
  /** Why the last save was refused — kept across the reads that follow it. */
  const [refused, setRefused] = useState<string | null>(null);
  const [said, setSaid] = useState<string[] | null>(null);
  /** What is under way: one act at a time, a repo's own save by the repo's name. */
  const [doing, setDoing] = useState<Doing>();
  // A press made from this view goes on when the view closes: one opened again waits for it.
  const savingElsewhere = useSavingElsewhere(plane);
  const busy = doing !== undefined || savingElsewhere;
  const [message, setMessage] = useState("");
  /** Why the project is read-only, when it is (#826): its own Save is off with the sentence,
   *  and Save all saves the repos only. A repo is a clone, and a clone is still written. */
  const readOnly = useReadOnlySaid();
  /** Whether the project's own save could do anything here. */
  const planeSavable = (now: PlaneSaving) => readOnly === undefined && savable(now);

  /** The last Update from remote that left the project as it was (qw348): its Notice, until it
   *  is dismissed or the next save or update is pressed. */
  const [left, setLeft] = useState<ProjectUpdate | null>(null);

  const save = async () => {
    setDoing({ act: "save" });
    setSaid(null);
    setRefused(null);
    setLeft(null);
    const typed = message.trim();
    try {
      const got = await commands.savePlane(plane, typed === "" ? null : typed);
      if (got.status === "ok") {
        setSaid(got.data);
        setMessage("");
        onSaved?.();
      } else {
        setRefused(got.error);
      }
    } catch (err: unknown) {
      setRefused(String(err));
    } finally {
      setDoing(undefined);
      tellSaved();
    }
  };

  /** Bring the incoming commits in, after `first` where it is given (the save of *Save, then
   *  update*): what `first` refuses is said, and nothing is then updated. The update's own
   *  answer is the core's, which leaves the project at the new commit or exactly as it was. */
  const update = async (first?: () => Promise<string | null>) => {
    setDoing({ act: "update" });
    setSaid(null);
    setRefused(null);
    setLeft(null);
    try {
      const refusal = first === undefined ? null : await first();
      if (refusal !== null) {
        setRefused(refusal);
        return;
      }
      const got = await commands.updateProject(plane);
      if (got.status === "error") setRefused(got.error);
      else if (got.data.outcome === "left") setLeft(got.data);
      else {
        setSaid([...got.data.lines, got.data.said]);
        onSaved?.();
      }
    } catch (err: unknown) {
      setRefused(String(err));
    } finally {
      setDoing(undefined);
      tellSaved();
    }
  };
  /** *Save, then update*: the project's own save with the message typed, then the update. */
  const saveThenUpdate = () =>
    update(async () => {
      const typed = message.trim();
      const got = await commands.savePlane(plane, typed === "" ? null : typed);
      if (got.status === "error") return got.error;
      setMessage("");
      return null;
    });

  /** The title bar's `↓N` asked for an update (`askUpdate`): run here, once, where its
   *  progress and result are said. An ask that arrives while something runs is dropped. */
  const asked = useRef<() => void>(() => undefined);
  useEffect(() => {
    asked.current = () => {
      const follow = takeUpdateAsk(plane);
      if (follow !== undefined && !busy) follow(update());
    };
  });
  useEffect(() => {
    const hear = (event: Event) => {
      if ((event as CustomEvent<{ plane: string }>).detail.plane === plane) asked.current();
    };
    window.addEventListener(UPDATE_ASKED, hear);
    asked.current();
    return () => window.removeEventListener(UPDATE_ASKED, hear);
  }, [plane]);

  /** What a press came to that this view did not make, or did not outlive. */
  const resultLine = useRef<HTMLPreElement>(null);
  const [focusResult, setFocusResult] = useState(false);
  useEffect(() => {
    const take = () => {
      const result = takeSavingSaid(plane);
      if (result === undefined) return;
      setRefused(null);
      setSaid(result.lines);
      setFocusResult(result.focus);
    };
    window.addEventListener(SAVING_SAID, take);
    take();
    return () => window.removeEventListener(SAVING_SAID, take);
  }, [plane]);
  // Once the line is drawn, which waits for the project to have been read.
  const read = saving !== undefined;
  useEffect(() => {
    if (!focusResult || resultLine.current === null) return;
    resultLine.current.focus();
    setFocusResult(false);
  }, [focusResult, said, read]);
  /** Keeps the keyboard in the view when an answered Notice goes. */
  const kept = useFocusKept();

  /** Save all's confirmation, while it is open: every tree it would save, as read when Save all
   *  was pressed. Held still, so what is saved is exactly what the operator read — the rereads
   *  that keep the view fresh never add a repo to a list already on screen. */
  const [confirming, setConfirming] = useState<{
    plane: PlaneSaving | null;
    repos: RepoSaving[];
  }>();

  /** Save all: the plane and every repo with something to take, one after another. Only ever
   *  run from its confirmation (ADR 0051, amended 2026-09-25). */
  const saveEverything = async (what: { plane: PlaneSaving | null; repos: RepoSaving[] }) => {
    setConfirming(undefined);
    setDoing({ act: "save-all" });
    setSaid(null);
    setRefused(null);
    const typed = message.trim();
    try {
      const got = await saveAll(
        plane,
        what.plane !== null,
        typed === "" ? null : typed,
        workspace,
        what.repos,
      );
      if (got.said.length > 0) setSaid(got.said);
      if (got.refused.length > 0) setRefused(got.refused.join("\n"));
      else {
        setMessage("");
        onSaved?.();
      }
    } finally {
      setDoing(undefined);
      tellSaved();
    }
  };

  /** One repo's own Save. The message box is the plane's; a repo's commit says its files. */
  const saveOne = async (name: string) => {
    if (workspace === undefined) return;
    setDoing({ act: "save-repo", repo: name });
    setSaid(null);
    setRefused(null);
    try {
      const got = await commands.saveRepo(plane, workspace, name, null);
      if (got.status === "ok") setSaid(got.data);
      else setRefused(got.error);
    } catch (err: unknown) {
      setRefused(String(err));
    } finally {
      setDoing(undefined);
      tellSaved();
    }
  };

  /** The person's answer to the question about the project's remote, or a repo's (#1848,
   *  #1852): record `shown`, the remote the Notice named, or keep the recorded one (`null`);
   *  then save as Save does. */
  const answerRemote = async (repo: string | null, shown: string | null) => {
    setDoing({ act: "remote" });
    setSaid(null);
    setRefused(null);
    const from = repo === null ? null : (workspace ?? null);
    try {
      const got = await (shown === null
        ? commands.keepRecordedRemote(plane, from, repo)
        : commands.confirmRemote(plane, from, repo, shown));
      if (got.status === "ok") {
        setSaid(got.data);
        onSaved?.();
      } else setRefused(got.error);
    } catch (err: unknown) {
      setRefused(String(err));
    } finally {
      setDoing(undefined);
      tellSaved();
    }
  };

  /** Whether the project has unsaved work a save could take before an update. */
  const savesFirst = (now: PlaneSaving) => now.changed.length > 0 && planeSavable(now);

  /** Whether every push waits on a held file. */
  const stuck = (saving?.waitsOn ?? []).length > 0;

  const anyToSave = (now: PlaneSaving) => planeSavable(now) || (repos ?? []).some(repoSavable);

  return (
    <div ref={kept} className="saving" data-testid="saving-view">
      {saving === undefined ? (
        <p className="pending" aria-busy="true">
          <LoaderCircle className="node-icon spinning" aria-hidden="true" />
          Reading the project
        </p>
      ) : (
        <>
          <p className={`saving-stage saving-${saving.stage}`} tabIndex={-1} data-focus-fallback="">
            {stageText(saving)}
          </p>
          <p className="saving-note">{modeText(saving)}</p>
          {saving.live.length > 0 && (
            <p className="saving-note">
              {`Live workspaces, published by every save: ${saving.live.join(", ")}`}
            </p>
          )}
          {/* A file the save holds back says where and why, and opens there: never a line with
              nothing to press. */}
          <HeldFiles
            plane={plane}
            secrets={saving.secrets ?? []}
            saving={saving}
            stuck={saving.stage === "blocked"}
            waitsOn={saving.waitsOn ?? []}
            beside={saving.waitsBeside ?? false}
            busy={busy}
            off={readOnly}
            onSaid={(lines) => {
              tellSavingSaid(plane, lines);
              onSaved?.();
            }}
          />
          {/* Where they wait on a held file, Update could only refuse: its Notice is the way. */}
          {(saving.behind ?? 0) > 0 && !stuck && !(savesFirst(saving) && saveBringsIn(saving)) && (
            <UpdateFromRemote
              incoming={saving.behind ?? 0}
              updating={doing?.act === "update"}
              busy={busy}
              saveFirst={savesFirst(saving)}
              onUpdate={() => void update()}
              onSaveThenUpdate={() => void saveThenUpdate()}
            />
          )}
          {left !== null && (
            <UpdateLeftNotice
              left={left}
              busy={busy}
              canSave={savesFirst(saving)}
              bringsIn={saveBringsIn(saving)}
              onUpdate={() => void update()}
              onSave={() => void save()}
              onSaveThenUpdate={() => void saveThenUpdate()}
              onTerminal={() => askWayOut(plane, "terminal")}
              onDismiss={() => setLeft(null)}
            />
          )}
          {saving.stage === "blocked" && (
            /* A save's replay that conflicted, or the window's own replay stopped on one
               (qw382): Resolve, Continue and Abort are the window's, and a chat only edits. */
            <SaveConflict plane={plane} saving={saving} onSaved={onSaved} />
          )}
          {saving.stage === "blocked" &&
            saving.toResolve == null &&
            // Held files every push waits on have their own Notices.
            !stuck &&
            saving.stoppedBy !== "rebase" &&
            saving.stoppedBy !== "merge" &&
            saving.stoppedBy !== "resolve" && (
              <div className="saving-question" role="group" aria-label="Ways out">
                {saving.conflicts.length > 0 && (
                  <ul className="saving-files" aria-label="Where it conflicts">
                    {saving.conflicts.map((path) => (
                      <li key={path}>{path}</li>
                    ))}
                  </ul>
                )}
                <SettingActions>
                  {/* A rebase, `git am`, cherry-pick, revert or bisect git stopped part-way is
                    finished with git, which a chat may not run in the project's root (qw382). */}
                  {chatMaySettle(saving) && (
                    <Button
                      size="sm"
                      onPress={() => askWayOut(plane, "chat")}
                      className="panel-view"
                    >
                      Resolve in a chat
                    </Button>
                  )}
                  <Button
                    size="sm"
                    onPress={() => askWayOut(plane, "terminal")}
                    className="panel-view"
                  >
                    Open terminal here
                  </Button>
                </SettingActions>
              </div>
            )}
          {saving.notice !== null && (
            /* A request mode on an origin no forge charter knows (NO-7, #1232): the mode it
               complains about is changed in Settings › Saving, so that is where it links. */
            <Notice
              cause="saving-no-forge"
              link={{
                label: "Change the mode",
                onPress: () => showSettingsLink(SAVING_MODE, plane),
              }}
            >
              {saving.notice}
            </Notice>
          )}
          {saving.remote != null && (
            <RemoteQuestionNotice
              question={saving.remote}
              name="this project"
              busy={busy}
              onConfirm={(shown) => void answerRemote(null, shown)}
              onKeep={() => void answerRemote(null, null)}
            />
          )}
          {(repos ?? []).map(
            (repo) =>
              repo.remote != null && (
                <RemoteQuestionNotice
                  key={repo.name}
                  question={repo.remote}
                  name={repo.name}
                  busy={busy}
                  onConfirm={(shown) => void answerRemote(repo.name, shown)}
                  onKeep={() => void answerRemote(repo.name, null)}
                />
              ),
          )}
          {saving.pushFailed !== null && (
            <p className="saving-note">{`The last push did not land: ${saving.pushFailed}`}</p>
          )}
          {saving.stale != null && (
            <p className="saving-note" data-testid="saving-stale">
              {`${staleSaid(saving.stale)}. The next look tries again.`}
            </p>
          )}
          {saving.mode === null && <ModeQuestion plane={plane} branch={saving.branch} />}
          {saving.pr !== null && (
            <p className="saving-note">
              {`${capitalised(saving.request)}: `}
              <a href={saving.pr} target="_blank" rel="noreferrer">
                {saving.pr}
              </a>
            </p>
          )}
          {saving.pr !== null && saving.merge != null && (
            <RequestMerge
              plane={plane}
              workspace={null}
              repo={null}
              name="this project"
              request={saving.request}
              pr={saving.pr}
              target={saving.branch}
              merge={saving.merge}
            />
          )}
          {/* A repo's row says where its request stands; what is wrong with one, or what its
              wait needs of the person, is said in full here, as the project's is. */}
          {(repos ?? []).map(
            (repo) =>
              workspace !== undefined &&
              repo.pr !== null &&
              repo.merge != null &&
              (repo.merge.state === "red" ||
                repo.merge.state === "cannot-merge" ||
                repo.merge.needs != null) && (
                <RequestMerge
                  key={repo.name}
                  plane={plane}
                  workspace={workspace}
                  repo={repo.name}
                  name={repo.name}
                  request={repo.request}
                  pr={repo.pr}
                  target={repo.target}
                  merge={repo.merge}
                  needsSave={!repo.autosave}
                />
              ),
          )}
          {saving.changed.length > 0 && (
            <ul className="saving-files" aria-label="What the next save takes">
              {saving.changed.map((path) => (
                <li key={path}>{path}</li>
              ))}
            </ul>
          )}
          <SettingRow
            label="Message"
            help="Leave empty for one that says what changed"
            control={(ids) => (
              <Field ids={ids} kind="text" value={message} onChange={setMessage} disabled={busy} />
            )}
          />
          <SettingActions>
            <Button
              size="sm"
              onPress={() => void save()}
              pending={doing?.act === "save"}
              // Nothing left to save is what its own press comes to: off, with the keyboard kept.
              unavailable={busy || !planeSavable(saving)}
              tooltip={readOnly}
              icon={<Save className="node-icon" aria-hidden="true" />}
              className="panel-view"
            >
              Save
            </Button>
            {workspace !== undefined && (
              <Button
                size="sm"
                onPress={() =>
                  setConfirming({
                    plane: planeSavable(saving) ? saving : null,
                    repos: (repos ?? []).filter(repoSavable),
                  })
                }
                pending={doing?.act === "save-all"}
                unavailable={busy || !anyToSave(saving)}
                icon={<Save className="node-icon" aria-hidden="true" />}
                className="panel-view"
              >
                Save all
              </Button>
            )}
          </SettingActions>
          {confirming !== undefined && workspace !== undefined && (
            <ConfirmSaveAll
              plane={confirming.plane}
              workspace={workspace}
              repos={confirming.repos}
              onSave={() => void saveEverything(confirming)}
              onCancel={() => setConfirming(undefined)}
            />
          )}
          {workspace !== undefined && repos !== undefined && repos.length > 0 && (
            <RepoRows
              workspace={workspace}
              repos={repos}
              atWork={doing?.act === "save-repo" ? doing.repo : undefined}
              busy={busy}
              onSave={(name) => void saveOne(name)}
            />
          )}
          {refused !== null && (
            <p className="trouble" role="alert">
              {refused}
            </p>
          )}
          {said !== null && (
            <pre ref={resultLine} className="saving-said" role="status" tabIndex={-1}>
              {said.join("\n")}
            </pre>
          )}
          <h2 className="saving-recent">Recent saves</h2>
          {saving.journal.length === 0 ? (
            <EmptyState
              variant="panel"
              headline="No saves recorded yet"
              body="Each save is listed here, the newest first, with what started it and how it ended."
              testid="saving-empty"
            />
          ) : (
            <ul className="saving-journal" aria-label="Recent saves">
              {saving.journal.map((one, n) => (
                <li key={`${one.at}-${n}`}>{entryText(one)}</li>
              ))}
            </ul>
          )}
        </>
      )}
    </div>
  );
}

/**
 * **One row per repo in the workspace** (charter-app#299): its stage, the branch it is on, the
 * request it waits on, and its own Save. A table for the reason the bottom bar's is one:
 * "which of these is unsaved" is a column question.
 */
export function RepoRows({
  workspace,
  repos,
  atWork,
  busy,
  onSave,
}: {
  workspace: string;
  repos: readonly RepoSaving[];
  /** The repo being saved, and whether any save is under way. */
  atWork?: string;
  busy: boolean;
  onSave: (name: string) => void;
}) {
  return (
    <Table aria-label={`Repos in ${workspace}`} className="saving-repos">
      <TableHeader>
        <TableColumn isRowHeader>Repo</TableColumn>
        <TableColumn>Branch</TableColumn>
        <TableColumn>Stage</TableColumn>
        <TableColumn>{capitalised(requestOf(repos))}</TableColumn>
        <TableColumn>Mode</TableColumn>
        <TableColumn size="fill" minWidth="12rem">
          Save goes to
        </TableColumn>
        <TableColumn hideName>Save</TableColumn>
      </TableHeader>
      <TableBody>
        {repos.map((repo) => (
          <TableRow
            key={repo.name}
            id={repo.name}
            textValue={repo.name}
            data-repo={repo.name}
            data-stage={repo.stage}
          >
            <TableCell>{repo.name}</TableCell>
            <TableCell>{repo.branch ?? "no branch"}</TableCell>
            <TableCell>{repoStageText(repo)}</TableCell>
            <TableCell>
              {repo.pr === null ? (
                "—"
              ) : (
                <a href={repo.pr} target="_blank" rel="noreferrer">
                  {repo.pr}
                </a>
              )}
            </TableCell>
            <TableCell>{`${repo.mode} (${repo.modeFrom})${repo.autosave ? " · auto-save" : ""}`}</TableCell>
            <TableCell data-testid="save-goes-to" className="saving-goes-to">
              {repoSaveGoesTo(repo, workspace)}
            </TableCell>
            <TableCell>
              <IconButton
                size="sm"
                aria-label={`Save ${repo.name}`}
                tooltip={`Save ${repo.name}: ${repoSaveGoesTo(repo, workspace)}`}
                pending={atWork === repo.name}
                unavailable={busy}
                isDisabled={!repoSavable(repo)}
                onPress={() => onSave(repo.name)}
                icon={<Save className="node-icon" aria-hidden="true" />}
                className="panel-view"
              />
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

/**
 * **Save all's confirmation** (ADR 0051, amended 2026-09-25): every tree it would save, each
 * repo with the branch it is on, what it would take, and where its save goes — because a repo
 * is a developer's, and a save commits every file changed in it but the scan's allowlist (ADR
 * 0141), and may push it. Nothing is saved until the operator says so here.
 *
 * The family's `AlertDialog`, as `DeleteWorkspace` is: an action that reaches past this machine is
 * one the operator confirms, and focus starts on Cancel.
 */
function ConfirmSaveAll({
  plane,
  workspace,
  repos,
  onSave,
  onCancel,
}: {
  /** The project's standing, when it has something to save; else `null`. */
  plane: PlaneSaving | null;
  workspace: string;
  repos: readonly RepoSaving[];
  onSave: () => void;
  onCancel: () => void;
}) {
  const count = (plane === null ? 0 : 1) + repos.length;
  const reposSaid = `${repos.length} ${repos.length === 1 ? "repo" : "repos"}`;
  const title =
    plane === null
      ? `Save ${reposSaid}?`
      : repos.length === 0
        ? "Save the project?"
        : `Save the project and ${reposSaid}?`;
  return (
    <AlertDialog
      onClose={onCancel}
      title={title}
      description={
        <p className="came-back ui-text-secondary">
          A repo&apos;s save commits every file changed in it on the branch it is on, except the
          secret scan&apos;s allowlist, then goes as far as its mode says.
        </p>
      }
      // `danger`: a save commits, and goes as far as each repo's mode says, a push included, and
      // purlis has no Undo for it (D-1719-3, `docs/ui-primitives.md`).
      main={{ children: `Save all ${count}`, variant: "danger", onPress: onSave }}
    >
      <ul className="saving-files" aria-label="What Save all saves">
        {plane !== null && <li>{`The project — ${planeTakes(plane)}`}</li>}
        {repos.map((repo) => (
          <li key={repo.name}>
            {`${repo.name} on ${repo.branch ?? "no branch"} — ${repoTakes(repo)} — ${repoSaveGoesTo(repo, workspace)}`}
          </li>
        ))}
      </ul>
    </AlertDialog>
  );
}

/** "1 file changed", "3 files changed". */
function filesSaid(n: number): string {
  return `${n} ${n === 1 ? "file" : "files"} changed`;
}

/** What the project's save would take: its changed files, else the commits a push would carry,
 *  else the blocked save it tries again. */
function planeTakes(plane: PlaneSaving): string {
  if (plane.changed.length > 0) return filesSaid(plane.changed.length);
  if (plane.stage === "blocked") return "trying its blocked save again";
  if (plane.stage === "changed") return "trying again what it holds back";
  if (plane.ahead === null) return "a branch never pushed";
  return `${plane.ahead} ${plane.ahead === 1 ? "commit" : "commits"} not pushed`;
}

/** What a repo's save would take: its changed files, else the commits a push would carry. */
function repoTakes(repo: RepoSaving): string {
  if (repoFilesToSave(repo) > 0) return filesSaid(repoFilesToSave(repo));
  if (repo.stage === "blocked") return "trying its blocked save again";
  if (repo.ahead === null) return "a branch never pushed";
  return `${repo.ahead} ${repo.ahead === 1 ? "commit" : "commits"} not pushed`;
}

/**
 * **The question a project with no mode is asked once** (ADR 0051): how far its saves go. The
 * answer is written as `[plane] mode` in `charter.toml` by the core's own writer, and until
 * there is one, nothing saves the project by itself. The pull request modes are set in Project
 * settings; this asks the three a person can answer without knowing the repository's rules.
 *
 * Drawn as a setting is (DS-3b, #1174): a row whose control is a radio choice, each answer with
 * the line on what it does. The answer is written only when **Use this** confirms it: a radio's
 * pick follows the arrow keys, and a mode — `push` sends every save to the team — is not one to
 * set by moving through the answers.
 */
function ModeQuestion({ plane, branch }: { plane: PlaneId; branch: string }) {
  const [refused, setRefused] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  /** The answer picked and not yet written. The radio group (React Aria's) moves the pick with
   *  the arrow keys, so a pick is only ever held here: the mode is written by **Use this**,
   *  never by the pick. */
  const [picked, setPicked] = useState<string>();
  const choose = async (mode: string) => {
    setBusy(true);
    setRefused(null);
    try {
      const got = await commands.choosePlaneMode(plane, mode);
      if (got.status === "error") setRefused(got.error);
    } catch (err: unknown) {
      setRefused(String(err));
    } finally {
      setBusy(false);
      tellSaved();
    }
  };
  const options: Option[] = [
    {
      value: "push",
      label: `Push to ${branch || "the remote"}`,
      says: "Every save is committed and pushed, so the team has it.",
    },
    {
      value: "commit",
      label: "Commit only",
      says: "Saves stay on this machine until you push them yourself.",
    },
    { value: "off", label: "Off", says: "purlis commits nothing here; you use git yourself." },
  ];
  return (
    <>
      <SettingRow
        label="How should this project be saved?"
        grouped
        control={(ids) => (
          <Choice
            ids={ids}
            kind="radio"
            options={options}
            value={picked}
            onValueChange={setPicked}
          />
        )}
      />
      <SettingActions>
        <Button
          variant="primary"
          pending={busy}
          isDisabled={picked === undefined}
          onPress={() => {
            if (picked !== undefined) void choose(picked);
          }}
        >
          Use this
        </Button>
      </SettingActions>
      {refused !== null && (
        <p className="trouble" role="alert">
          {refused}
        </p>
      )}
    </>
  );
}

/** **The title bar's save indicator while the project's standing is still coming** (#5325). */
export function SaveReading({ onOpen }: { onOpen: () => void }) {
  return <SaveIndicator reading onOpen={onOpen} />;
}

/** What the indicator draws before the standing is read: a way to the Saving tab alone. */
export type SaveStillReading = { reading: true; onOpen: () => void };

/** The indicator once the standing is read. */
export type SaveShown = {
  saving: PlaneSaving;
  /** The active workspace's repos (charter-app#299): the indicator shows the furthest-back
   *  stage across them and the plane. Its save is the project's only — a repo is saved from
   *  the Saving tab, where it says where the save goes (ADR 0051, amended 2026-09-25). */
  repos?: readonly RepoSaving[];
  /** A save of the project's is under way. */
  busy: boolean;
  /** An update the bar asked for is under way: the Saving view runs it, so the owner says so. */
  updating?: boolean;
  onOpen: () => void;
  onSave: () => void;
  /** Update from remote (qw348): what pressing `↓N` does. With it, the count is a button of
   *  its own beside the stage; without it, the count is part of the stage's button, as before. */
  onUpdate?: () => void;
  /** Why the save is off, when it is: a read-only project's sentence (#826), since a commit
   *  changes the committed tree and the core refuses it. Said as the button's tooltip. */
  off?: string;
};

/**
 * **The keyboard, when Save or Update goes** (#10977): a save that worked leaves nothing to save,
 * and an update nothing to bring in, so the button just pressed goes. Focus on an element that
 * goes is focus on the page, where the next key does nothing: it goes to the stage's button,
 * which always stays and says what the press came to. `held` is the button the keyboard was last
 * on here, kept while nothing else took the keyboard.
 */
function useKeyboardKept(stage: RefObject<HTMLButtonElement | null>) {
  const held = useRef<Element | null>(null);
  // After every draw: a button goes in any of them.
  useLayoutEffect(() => {
    if (held.current === null || held.current.isConnected) return;
    held.current = null;
    const lost = document.activeElement === null || document.activeElement === document.body;
    if (lost) stage.current?.focus();
  });
  return {
    onFocus: (event: FocusEvent) => {
      held.current = event.target;
    },
    onBlur: (event: FocusEvent) => {
      if (event.relatedTarget !== null) held.current = null;
    },
  };
}

/**
 * **The title bar's save indicator** (charter-app#294): the stage of the project in front, as
 * a button that opens its Saving tab, and — while there is anything to take — a save button
 * beside it. Both are `<button tabIndex={0}>`: the tag is what the drag handler stops at, and
 * the tab index is what WebKit's sequence needs (`TitleBar.tsx`).
 */
export function SaveIndicator(props: SaveShown | SaveStillReading) {
  const where = useRef<HTMLButtonElement>(null);
  const keyboard = useKeyboardKept(where);
  // **One button from reading to read** (#5325): the stage's button is the same element while
  // the standing is still coming, as its own mark, so the keyboard on it stays on it as it lands.
  if ("reading" in props)
    return (
      <span className="save-indicator" data-stage="reading" {...keyboard}>
        <StatusItem
          ref={where}
          variant="pill"
          aria-label="Saving: reading the project"
          tooltip="Reading the project"
          onPress={props.onOpen}
          data-testid="save-indicator-where"
          icon={<LoaderCircle aria-hidden="true" className="spinning" />}
        >
          <span className="save-indicator-words">Reading…</span>
        </StatusItem>
      </span>
    );
  const { saving, repos, busy, updating = false, onOpen, onSave, onUpdate, off } = props;

  const back = furthestBack(saving, repos ?? []);
  const { stage, incoming, red } = back;
  // A project that could not be fetched while its request is open (#5824 F8) says so in the
  // pill, as its own element the words' cap never cuts, and since when and why in its name and
  // tooltip.
  // While a save runs it says that alone: what was so before the press is being changed.
  const words = busy ? SAVING_NOW : back.words;
  const tip = busy ? SAVING_NOW : withStale(back.tip ?? back.said, saving);
  const name = busy ? SAVING_NOW : `Saving: ${withStale(back.said, saving)}`;
  // A red request is not a block, and it is still something wrong the bar must not draw as
  // "waiting": the mark is the alert, in the failed colour (ADR 0051, amended 2026-10-13).
  const alarm = !busy && (stage === "blocked" || red || holdsDefinite(saving.secrets));
  const Mark = alarm ? CircleAlert : stage === "saved" ? CircleCheck : CircleDot;
  // Words stay the pill's; only the mark takes the stage's colour.
  const tone = alarm ? "failed" : stage === "saved" && !busy ? "success" : "waiting";
  const waiting = stuckInTheBar(saving.waitsOn)?.waiting;
  // Where they wait on a held file, Update could only refuse, so the count opens Saving.
  const bringIn =
    waiting === undefined
      ? { said: updateSaid(incoming), press: onUpdate }
      : { said: `Open Saving: ${incoming} incoming, waiting on ${waiting}`, press: onOpen };
  return (
    <span
      className="save-indicator"
      data-stage={stage}
      data-checks={red ? "failed" : undefined}
      {...keyboard}
    >
      <StatusItem
        ref={where}
        variant="pill"
        tone={tone}
        aria-label={name}
        tooltip={tip}
        onPress={onOpen}
        data-testid="save-indicator-where"
        icon={
          busy ? (
            <LoaderCircle className="spinning" aria-hidden="true" />
          ) : (
            <Mark aria-hidden="true" />
          )
        }
      >
        <span className="save-indicator-words">{words}</span>
        {saving.stale != null && !busy && (
          <span className="save-indicator-stale" aria-hidden="true">
            · stale
          </span>
        )}
        {/* What came in, as its own element the words' cap never cuts (charter#403). Its
            meaning is in the button's name and title, which say "N incoming" in full. */}
        {incoming > 0 && onUpdate === undefined && (
          <span className="save-indicator-incoming" aria-hidden="true">
            ↓{incoming}
          </span>
        )}
      </StatusItem>
      {/* The count as the Update button (qw348): pressing it brings the incoming commits in,
          from the Saving tab, where the progress and the result are said. */}
      {incoming > 0 && onUpdate !== undefined && (
        <StatusItem
          variant="pill"
          aria-label={bringIn.said}
          tooltip={bringIn.said}
          pending={updating}
          unavailable={busy}
          onPress={bringIn.press}
          className="save-indicator-incoming"
        >
          ↓{incoming}
        </StatusItem>
      )}
      {savable(saving) && (
        <StatusItem
          variant="pill"
          aria-label="Save the project"
          tooltip={off ?? "Save the project"}
          pending={busy}
          unavailable={updating}
          isDisabled={off !== undefined}
          onPress={onSave}
          data-testid="save-indicator-save"
          icon={<Save aria-hidden="true" />}
        />
      )}
    </span>
  );
}

/** What the pill says while a save runs. */
const SAVING_NOW = "Saving…";

/**
 * The furthest-back stage across the plane and its repos (ADR 0051), and how the title bar
 * says it: the plane's own words when the plane is that far back, else how many repos are.
 * A repo charter never saves (`off`) is not counted.
 *
 * `words` is the stage alone and `incoming` how many commits came in and were not pulled, so
 * the bar can draw the count as its own `↓N` beside words it caps (charter#403, ADR 0054).
 * `said` is both together, for the button's name and title.
 *
 * `red` is whether the stage shown is a pushed save whose request is red: a check failed on
 * it, and purlis did not merge it (ADR 0051, amended 2026-10-13).
 */
export function furthestBack(
  saving: PlaneSaving,
  repos: readonly RepoSaving[],
): {
  stage: string;
  said: string;
  words: string;
  incoming: number;
  red: boolean;
  /** What the pill's tooltip says, where its words alone do not say what to do. */
  tip?: string;
} {
  const incoming = saving.behind ?? 0;
  const counted = repos.filter((repo) => repo.stage !== "off");
  const stage = counted.reduce(
    (far, repo) => (behindness(repo.stage) < behindness(far) ? repo.stage : far),
    saving.stage,
  );
  if (behindness(saving.stage) <= behindness(stage)) {
    // A block is said first: nothing is saved then. Else a key, in red, before any count.
    const stuck = stuckInTheBar(saving.waitsOn);
    const held = saving.stage === "blocked" ? undefined : heldInTheBar(saving.secrets);
    const words = stuck?.words ?? held?.key ?? withHeld(saving);
    const red = saving.stage === "pr-open" && requestIsRed(saving);
    return {
      stage,
      said: withIncoming(words, incoming),
      words,
      incoming,
      red,
      tip: stuck?.tip ?? resolveTip(saving) ?? held?.tip,
    };
  }
  const waiting = counted.filter((repo) => repo.stage === stage);
  const reds = stage === "pr-open" ? waiting.filter(requestIsRed) : [];
  if (reds.length > 0) {
    const noun = requestOf(reds);
    const words =
      reds.length === 1 ? `1 repo's ${noun} is red` : `${reds.length} repos' ${noun}s are red`;
    return { stage, said: withIncoming(words, incoming), words, incoming, red: true };
  }
  const n = waiting.length;
  const phrases: Record<string, [string, string]> = {
    blocked: ["blocked", "blocked"],
    changed: ["changed", "changed"],
    committed: ["committed, not pushed", "committed, not pushed"],
    "pr-open": [`waiting on its ${requestOf(waiting)}`, `waiting on their ${requestOf(waiting)}s`],
  };
  const [one, many] = phrases[stage] ?? [stage, stage];
  const words = n === 1 ? `1 repo ${one}` : `${n} repos ${many}`;
  return { stage, said: withIncoming(words, incoming), words, incoming, red: false };
}

/** Since when, and why, a project could not be fetched while its request is open (#5824 F8):
 *  the time alone today, the day with it before. */
export function staleSaid(stale: SaveStale, now: Date = new Date(clockNow())): string {
  const since = new Date(stale.since * 1000);
  const time = since.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const when =
    since.toDateString() === now.toDateString()
      ? time
      : `${since.toLocaleDateString([], { day: "numeric", month: "short" })}, ${time}`;
  return `Stale since ${when}: ${stale.why}`;
}

/** What git stopped part-way that a chat may not finish in the project's root: continuing
 *  any of these rewrites the tree, which its guard refuses there (A3c). A merge is the
 *  window's Continue, as a replay is (#5338), and unmerged files with no operation are a chat's
 *  to finish. */
const ONLY_GIT_FINISHES = new Set([
  "rebase",
  "merge",
  "am",
  "cherry-pick",
  "revert",
  "sequence",
  "bisect",
  // A resolve folder's (#5824 F7): its own Notice offers the chat, for its folder.
  "resolve",
]);

/** Whether a blocked save offers *Resolve in a chat*: never for a save's own replay that
 *  conflicted, nor for a stop only git in a terminal can finish (qw382). */
export function chatMaySettle(saving: PlaneSaving): boolean {
  return saving.toResolve == null && !ONLY_GIT_FINISHES.has(saving.stoppedBy ?? "");
}

/** Whether pressing Save could do anything: files to commit or held back, a blocked save, or
 *  commits a push would carry. Commits on a plane whose save stops at the commit are as far as
 *  a save goes, and a button that could only say "nothing to save" is not offered. */
export function savable(saving: PlaneSaving): boolean {
  return (
    saving.changed.length > 0 ||
    // A mended file waits for this press. Every held file counts, one no save takes included.
    (saving.secrets ?? []).length > 0 ||
    saving.stage === "blocked" ||
    (saving.stage === "committed" && saving.pushes)
  );
}

/** The stage, as the view and the title bar say it, and what came in and was not pulled. */
export function stageText(saving: PlaneSaving): string {
  return withIncoming(withHeld(saving), saving.behind ?? 0);
}

/** A stage's words and how many files the save holds back, which no stage counts. */
function withHeld(saving: PlaneSaving): string {
  const held = saving.secrets?.length ?? 0;
  if (held === 0 || (saving.waitsOn ?? []).length > 0) return stageWords(saving);
  const words = `${held} held back`;
  // Held files alone: nothing else is changed to count.
  return saving.stage === "changed" && saving.changed.length === 0
    ? `Saved · ${words}`
    : `${stageWords(saving)} · ${words}`;
}

/** A stage's words and what came in, as one sentence: the one place "N incoming" is phrased. */
function withIncoming(words: string, incoming: number): string {
  return incoming > 0 ? `${words} · ${incoming} incoming` : words;
}

/** `words`, and since when the project could not be fetched, where it could not. */
const withStale = (words: string, saving: PlaneSaving) =>
  saving.stale != null ? `${words} · ${staleSaid(saving.stale)}` : words;

/** "2 files conflict", as a sentence says it. */
const conflicting = (n: number) => (n === 1 ? "1 file conflicts" : `${n} files conflict`);

/** Whether a resolve is offered for files the window can name: its folder not made yet. */
const resolveWaits = (saving: PlaneSaving) =>
  saving.stage === "blocked" && saving.toResolve != null && saving.conflicts.length > 0;

/** The title bar's tooltip while saves wait on a resolve: that none reaches the team, and where
 *  to go. */
function resolveTip(saving: PlaneSaving): string | undefined {
  if (saving.stage !== "blocked") return undefined;
  if (saving.stoppedBy === "resolve")
    return "Every save of this project waits, so none reaches the team. Open Saving to finish the resolve or abort it.";
  if (!resolveWaits(saving)) return undefined;
  const n = saving.conflicts.length;
  return `This project's saves are not reaching the team: ${conflicting(n)} with ${saving.branch}. Open Saving to resolve ${n === 1 ? "it" : "them"}.`;
}

function stageWords(saving: PlaneSaving): string {
  switch (saving.stage) {
    case "blocked":
      if ((saving.waitsOn ?? []).length > 0)
        return "Blocked: this project's saves are not reaching the team";
      if (saving.stoppedBy === "resolve") return "Blocked: a resolve is open";
      if (resolveWaits(saving)) {
        const n = saving.conflicts.length;
        return `Resolve: ${n === 1 ? "1 file" : `${n} files`}`;
      }
      return `Blocked: ${saving.blocked ?? "the last save could not finish"}`;
    case "changed":
      return `${saving.changed.length} changed`;
    case "committed":
      return saving.ahead === null
        ? "Committed, not pushed"
        : `${saving.ahead} committed, not pushed`;
    case "pr-open":
      return requestWords(saving);
    default:
      return "Saved";
  }
}

function modeText(saving: PlaneSaving): string {
  const mode = saving.mode === null ? "Mode: not set" : `Mode: ${saving.mode} (${saving.modeFrom})`;
  const reach = !saving.pushes
    ? "a save commits and goes no further"
    : saving.mode === "pr" || saving.mode === "pr-merge"
      ? `a save pushes to this machine's save branch and keeps a ${saving.request} open into ${saving.branch}${
          saving.mode === "pr-merge"
            ? ", which purlis merges once every check on it has passed"
            : ""
        }`
      : `a save pushes to ${saving.branch}`;
  return `${mode} — ${reach}`;
}

function entryText(one: SaveEntry): string {
  const when = new Date((one.at ?? 0) * 1000).toLocaleString();
  const commit = one.commit === null ? "" : ` · ${one.commit.slice(0, 7)}`;
  const detail = one.detail === "" ? "" : ` — ${one.detail}`;
  const files = one.files === 1 ? "1 file" : `${one.files} files`;
  const outcome = one.outcome === "held" ? "held back" : one.outcome;
  return `${when} · ${one.trigger} · ${outcome} · ${files}${commit}${detail}`;
}

/**
 * **A project's unsaved mark** (charter-app#302), the dot on its button on the project rail
 * (#2915): whether it has work a save would take — files, a blocked save, commits a push would
 * carry — and what the Saving tab would say of it. Nothing when a save has nothing left to do.
 */
export function unsavedOf(
  saving: PlaneSaving | undefined,
): { blocked: boolean; says: string } | undefined {
  if (saving === undefined) return undefined;
  const blocked = saving.stage === "blocked" || holdsDefinite(saving.secrets);
  if (!blocked && !savable(saving)) return undefined;
  return { blocked, says: stageText(saving) };
}
