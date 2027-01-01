// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { createContext, useContext, useEffect, useState } from "react";
import {
  asksRepo,
  onPool,
  placeOf,
  placePicked,
  repoOffered,
  runsAt,
  runsOnOf,
  runsOnOptions,
  runsOnSaid,
  type Where,
} from "./askWhere";
import type { AskPlaces, AskRunsOn } from "./bindings";
import { Choice, Field, SettingRow } from "./settings/components";
import { Dialog } from "./ui/dialog/Dialog";

/**
 * **Ask a persona…**, from a chat tab's menu, the palette, or a Notice that names the persona
 * to ask.
 *
 * You ask a persona for something from the chat you are in: a chat starts as that persona,
 * under this one, on what you typed. It runs with that persona's own sandbox, hosts and
 * vaults, and nothing this chat holds. Its report comes back to this chat, marked as started
 * by you. Nothing is asked of you first, because you are the one asking.
 *
 * **Where it works is one of three places** (#1453): this chat's folder, a branch of its own
 * that purlis cuts from the repo this chat works in (the window says *branch*, ADR 0072 §4),
 * or another workspace of the project. Nothing is merged for a branch of its own.
 *
 * **What a place still needs opens under the three** (#3912, #9727), so none of them moves: the
 * repo, where the workspace holds several; the other workspace, then a branch of its own there
 * and its repo. Until each is made, Ask is off and the summary says which one is missing.
 *
 * **Runs on** (#9727) is drawn where this machine keeps a pool. Its default says what it comes to
 * in the workspace picked, and a press that would run on a pool names the pool. A place or a
 * pool the core would refuse is off, with the core's own sentence.
 *
 * **The person's pick wins; the persona's default only fills silence** (#9733). For a persona
 * that works on a branch of its own by default the branch is picked as the dialog opens, and the
 * dialog says so; where none can be cut, this chat's folder is, and it says why. The core says
 * all of that in one answer (`ask_places`), and nothing is asked until it has. Where it can't,
 * it says why, and nothing is sent.
 *
 * **Tasks already working in the folder it would work in are named before it starts** (#1534):
 * there are no file locks between tasks, so the dialog says who works there with no branch of
 * its own, and that a branch of its own keeps them apart. It is said, never enforced.
 *
 * **It validates nothing but that there is something to send**, for `NewBranch`'s reason: what
 * a task may be called, whether the persona can run a chat, how many may run at once and
 * whether this chat works in a repo a branch can be cut from are the core's rules
 * (`ask_persona_chat`), so the window refuses what the core refuses and says the same sentence.
 */
export function AskPersona({
  persona,
  chat,
  prefill,
  from,
  trouble,
  asking,
  readPlaces,
  folderShared,
  onAsk,
  onCancel,
}: {
  /** The persona to ask. */
  persona: string;
  /** The chat it is asked from, as its tab shows it: where the report comes back. */
  chat: string;
  /** What the boxes start with, where whoever opened the dialog already knows. */
  prefill?: AskPrefill;
  /** `notice` when a Notice on the chat's pane opened it: the dialog then says why it is empty. */
  from?: AskFrom;
  /** Why the last attempt started nothing, in the core's sentence, unchanged. */
  trouble?: string;
  /** Whether purlis is starting the chat right now, so the answer cannot be given twice. */
  asking: boolean;
  /** Where the task could work and run, as the core says it (`ask_places`). It is refused with
   *  the core's own sentence. */
  readPlaces: () => Promise<AskPlaces>;
  /** The core's sentence naming the open tasks already working at `place` with no branch of
   *  their own, or `undefined` where none does (`task_folder_shared`). */
  folderShared?: (place: string) => Promise<string | undefined>;
  /** `place` is the core's word for where it works ({@link placeOf}), and `runsOn` where it
   *  runs, with the default the dialog showed. */
  onAsk: (name: string, ask: string, place: string, runsOn: AskRunsOn) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(prefill?.name ?? "");
  const [ask, setAsk] = useState(prefill?.ask ?? "");
  /** What the core said of the places, once it has, or why it could not. */
  const [read, setRead] = useState<{ places: AskPlaces } | { unread: string }>();
  // Read again after a refusal: what was refused may be a place that has changed since.
  useEffect(() => {
    let live = true;
    void readPlaces()
      .then((places) => ({ places }))
      .catch((why: unknown) => ({ unread: why instanceof Error ? why.message : String(why) }))
      .then((said) => {
        if (live) setRead(said);
      });
    return () => {
      live = false;
    };
  }, [readPlaces, trouble]);
  const places = read !== undefined && "places" in read ? read.places : undefined;
  const unread = read !== undefined && "unread" in read ? read.unread : undefined;
  const isolates = places?.isolates === true;
  const noBranch = places?.here.branch.refused ?? undefined;

  /** The person's pick, once they make one; until then the persona's default fills it. */
  const [picked, setPicked] = useState<Where>();
  const where: Where = picked ?? (isolates && noBranch === undefined ? "branch" : "here");
  const [repoPicked, setRepo] = useState<string>();
  /** The repo this chat works in is picked as the dialog opens: its branch is the likely one. */
  const repo = repoOffered(places?.here, repoPicked ?? places?.here.branch.stands_in ?? "");
  const [workspace, setWorkspace] = useState("");
  const [branchThere, setBranchThere] = useState(false);
  const [repoTherePicked, setRepoThere] = useState("");
  const [runsOn, setRunsOn] = useState("");

  const there = places && placePicked(places, workspace);
  const repoThere = repoOffered(there, repoTherePicked);
  const onBranchThere = branchThere && there?.branch.refused === null;
  const said = places && placeOf(places, { where, repo, workspace, branchThere, repoThere });
  const word = said && "word" in said ? said.word : undefined;
  /** The place picked, once it is: what Runs on's default is read for. */
  const at = where === "workspace" ? there : places?.here;
  const runs = at && runsAt(at, runsOn);
  const pool = runs?.pool;
  /** What this chat's folder would run on, for the line under it. */
  const herePool = places && runsAt(places.here, runsOn).pool;
  // The pool picked can't take a chat at the project's root, so that place is off until the
  // pool is changed.
  const hereOff =
    where === "workspace" && runs?.pool !== undefined && runs.value === onPool(runs.pool)
      ? (places?.here.no_pool ?? undefined)
      : undefined;
  const stuck = runs?.value === "" && at !== undefined && at.pool_refused !== null;
  const summary =
    said && "missing" in said
      ? said.missing
      : places === undefined && unread !== undefined && trouble !== undefined
        ? unread
        : trouble !== undefined && name.trim() === ""
          ? "Give the task a name."
          : trouble !== undefined && ask.trim() === ""
            ? "Write what to ask."
            : stuck
              ? "Choose where it runs."
              : pool === undefined
                ? undefined
                : `Runs on pool ${pool}.`;

  /** Who already works where it would, for the place it is said of. */
  const [shared, setShared] = useState<{ place: string; says: string }>();
  /** The folder it would share: none for a branch, which is a folder purlis cuts for it. */
  const folder = where === "branch" || (where === "workspace" && onBranchThere) ? undefined : word;
  useEffect(() => {
    if (folderShared === undefined || folder === undefined) return;
    let live = true;
    void folderShared(folder)
      .then((says) => {
        if (live) setShared(says === undefined ? undefined : { place: folder, says });
      })
      // A question that cannot be answered warns of nothing.
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [folderShared, folder]);
  /** Everything an ask needs is there: until it is, Ask is disabled. */
  const filled = name.trim() !== "" && ask.trim() !== "" && word !== undefined && !stuck;
  const ready = filled && !asking;
  const send = () => {
    if (ready && at && runs) onAsk(name, ask, word, runsOnOf(at, runs.value));
  };
  const onItsPool = pool === undefined ? "" : ` on pool ${pool}`;
  // The focus goes back, as the dialog closes, to where it was as it opened, as `EndingChat`'s
  // does.
  return (
    <Dialog
      onClose={onCancel}
      title={`Ask ${persona}`}
      subtitle={
        <>
          From <code>{chat}</code>
        </>
      }
      className="ask-persona"
      screen="dispatch_task"
      // The question is on its way, and closing this does not call it back.
      done={asking}
      // A prefilled name leaves the question as the first thing to write.
      initialFocus={(dialog) => {
        const boxes = dialog.querySelectorAll<HTMLElement>(
          '[data-part="body"] input, [data-part="body"] textarea',
        );
        return (prefill?.name ? boxes[1] : boxes[0]) ?? boxes[0];
      }}
      main={{
        children: asking ? `Asking ${persona}…` : `Ask ${persona}${onItsPool}`,
        reserve: [`Ask ${persona}${onItsPool}`, `Asking ${persona}…`],
        // Once a refusal has come, never disabled again (#9841): the places are read again, and
        // a read that fails or loses the place picked would disable Ask under the focus a
        // refusal leaves on it. It stays unavailable instead, with why in the summary.
        isDisabled: !filled && trouble === undefined,
        // Unavailable while it asks, never disabled: the keyboard stays on it, for a refusal
        // (#9822), as on Restart without the sandbox's answer.
        "aria-disabled": asking || (!filled && trouble !== undefined) || undefined,
        "aria-busy": asking,
        onPress: send,
      }}
      summary={summary}
    >
      <SettingRow
        label="Task name"
        help="What the task is called, on its tab and under this chat."
        control={(ids) => (
          <Field
            ids={ids}
            kind="text"
            value={name}
            placeholder="Check the queue"
            onChange={setName}
          />
        )}
      />
      <SettingRow
        label="What to ask"
        help={
          <>
            A task starts as {persona} on these words, with {persona}&apos;s own sandbox, hosts and
            vaults. Its report comes back to <code>{chat}</code>, marked as started by you.
            {/* Opened from a chat's Notice, the empty box is a question: the chat said what it
                wanted, and none of it is here. That is the rule, said once. */}
            {from === "notice" &&
              " Write the request yourself: the chat's own words are not copied here."}
          </>
        }
        control={(ids) => <Field ids={ids} kind="list" value={ask} minRows={4} onChange={setAsk} />}
      />

      <SettingRow
        label="Where it works"
        help={
          !isolates
            ? undefined
            : noBranch === undefined
              ? `${persona} works on a branch of its own unless you choose otherwise.`
              : `${persona} works on a branch of its own by default. None can be cut here, so this chat's folder is chosen.`
        }
        control={(ids) => (
          <Choice
            ids={ids}
            kind="radio"
            // Until the core has said which place is the persona's, none looks picked.
            value={places === undefined ? undefined : where}
            disabled={places === undefined}
            onValueChange={(to) => setPicked(to as Where)}
            options={[
              {
                value: "here",
                label: "This chat's folder",
                says: hereOff ?? (
                  <>
                    {herePool === undefined ? (
                      <>
                        Beside <code>{chat}</code>, in the same files.
                      </>
                    ) : (
                      `A copy of this workspace's code on pool ${herePool}, uncommitted work included. Its files are not the files here.`
                    )}
                    {places?.asker_on != null &&
                      ` This chat runs on pool ${places.asker_on}: the folder meant is the one on this machine, not the files there.`}
                  </>
                ),
                disabled: hereOff !== undefined,
              },
              {
                value: "branch",
                label: "A branch of its own there",
                says:
                  noBranch ??
                  `purlis cuts a new branch, in a folder of its own, from the repo ${asksRepo(places?.here) ? "you choose" : "this chat works in"}. Nothing is merged for it: its report names the branch.${
                    places?.asker_on == null
                      ? ""
                      : ` This chat runs on pool ${places.asker_on}: the repo meant is the one on this machine, not the files there.`
                  }`,
                disabled: noBranch !== undefined,
              },
              {
                value: "workspace",
                label: "Another workspace",
                says: "In that workspace's folder, with its todos, memory and session records.",
                disabled: places !== undefined && places.workspaces.length === 0,
              },
            ]}
          />
        )}
      />
      {where === "branch" && places && asksRepo(places.here) && (
        <SettingRow
          label="Repo"
          help={
            repo !== "" && repo === places.here.branch.stands_in
              ? "Cut from where this chat works in it."
              : "Cut from the branch its remote names as the default."
          }
          control={(ids) => (
            <Choice
              ids={ids}
              kind="select"
              value={repo}
              required
              unset="Choose a repo"
              onValueChange={setRepo}
              options={places.here.branch.repos.map((one) => ({ value: one, label: one }))}
            />
          )}
        />
      )}
      {where === "workspace" && (
        <SettingRow
          label="Workspace"
          control={(ids) => (
            <Choice
              ids={ids}
              kind="select"
              value={workspace}
              required
              unset="Choose a workspace"
              onValueChange={(to) => {
                setWorkspace(to);
                setRepoThere("");
              }}
              options={(places?.workspaces ?? []).map((one) => ({
                value: one.workspace ?? "",
                label: one.workspace ?? "",
                disabled: one.refused !== null,
                title: one.refused ?? undefined,
              }))}
            />
          )}
        />
      )}
      {where === "workspace" && there && (
        <SettingRow
          label="A branch of its own there"
          help={
            there.branch.refused ??
            `Cut from the branch the remote of ${
              asksRepo(there) ? "the repo you choose" : there.branch.repos[0]
            } names as the default. Nothing is merged for it.`
          }
          control={(ids) => (
            <Choice
              ids={ids}
              kind="toggle"
              checked={onBranchThere}
              disabled={there.branch.refused !== null}
              onCheckedChange={setBranchThere}
            />
          )}
        />
      )}
      {where === "workspace" && onBranchThere && asksRepo(there) && (
        <SettingRow
          label="Repo in that workspace"
          control={(ids) => (
            <Choice
              ids={ids}
              kind="select"
              value={repoThere}
              required
              unset="Choose a repo"
              onValueChange={setRepoThere}
              options={(there?.branch.repos ?? []).map((one) => ({ value: one, label: one }))}
            />
          )}
        />
      )}

      {places && at && runs && (places.pools.length > 0 || at.pool !== null || stuck) && (
        <SettingRow
          label="Runs on"
          help={runsOnSaid(at, runs, places.pools)}
          control={(ids) => (
            <Choice
              ids={ids}
              kind="select"
              value={runs.value}
              onValueChange={setRunsOn}
              options={runsOnOptions(at, places.pools)}
            />
          )}
        />
      )}

      {/* On a pool it works on a copy, so it shares no files with them. */}
      {shared !== undefined && shared.place === folder && pool === undefined && (
        <p className="honest" data-testid="ask-folder-shared">
          {shared.says}
        </p>
      )}

      {(trouble ?? unread) && (
        <p className="trouble" role="alert">
          {trouble ?? unread}
        </p>
      )}
    </Dialog>
  );
}

/** What the dialog's boxes start with. */
export type AskPrefill = { name?: string; ask?: string };

/** What opened the dialog, where that changes what it says: a Notice on a chat's pane. */
export type AskFrom = "notice";

/**
 * Opens **Ask {persona}** for chat `session`, with its boxes prefilled where the caller knows
 * what to ask: the one way into the dialog for anything that is not a row of the catalogue.
 *
 * A Notice on a chat's pane that names the persona to go to (a vault this chat's persona was
 * refused, which is tagged for another) calls this with that persona, so its button opens the
 * same dialog the tab's menu does and starts the same chat. Nothing starts until the dialog is
 * answered.
 */
export type OpenAskPersona = (
  session: number,
  persona: string,
  prefill?: AskPrefill,
  from?: AskFrom,
) => void;

const Opener = createContext<OpenAskPersona>(() => undefined);

/** Hands every pane of a project the way to open **Ask {persona}** ({@link OpenAskPersona}). */
export const AskPersonaOpener = Opener.Provider;

/** {@link OpenAskPersona}, for a Notice inside a project's panes. Outside one it opens nothing. */
export function useAskPersona(): OpenAskPersona {
  return useContext(Opener);
}
