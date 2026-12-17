// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { createContext, useContext, useEffect, useState } from "react";
import type { AskPlaces } from "./bindings";
import { Choice, Field, SettingRow } from "./settings/components";
import { Dialog } from "./ui/dialog/Dialog";

/** Where the new chat works, as the dialog holds the pick. */
type Where = "here" | "branch" | "workspace";

/**
 * **The word the core reads for where a chat works** (`ask_persona_chat`'s `place`, #1453):
 * `here` for the asking chat's folder, `worktree` for a branch of its own, `workspace:<name>` for
 * another workspace. The same words a chat's own dispatch has, and nothing else: the dialog
 * names no folder and no branch.
 *
 * **A word is always sent** (#9733): left out, the persona's own default would decide, and a
 * person who picked this chat's folder would get a branch nobody merges. `undefined` is a
 * workspace still to be picked, which sends nothing.
 */
export function placeOf(where: Where, workspace: string): string | undefined {
  if (where === "here") return "here";
  if (where === "branch") return "worktree";
  return workspace === "" ? undefined : `workspace:${workspace}`;
}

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
 * **The person's pick wins; the persona's default only fills silence** (#9733). For a persona
 * that works on a branch of its own by default the branch is picked as the dialog opens, and the
 * dialog says so; where none can be cut, this chat's folder is, and it says why. The core says
 * all of that in one answer (`ask_places`), and nothing is asked until it has.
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
  workspaces,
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
  /** The project's other workspaces, by name: where else the new chat can work. */
  workspaces: readonly string[];
  /** Whether purlis is starting the chat right now, so the answer cannot be given twice. */
  asking: boolean;
  /** Where the task could work, as the core says it (`ask_places`), or `undefined` where it
   *  could not say: the dialog then opens on this chat's folder. */
  readPlaces: () => Promise<AskPlaces | undefined>;
  /** The core's sentence naming the open tasks already working at `place` with no branch of
   *  their own, or `undefined` where none does (`task_folder_shared`). */
  folderShared?: (place: string) => Promise<string | undefined>;
  /** `place` is the core's word for where it works ({@link placeOf}). */
  onAsk: (name: string, ask: string, place: string) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(prefill?.name ?? "");
  const [ask, setAsk] = useState(prefill?.ask ?? "");
  /** What the core said of the places, once it has; `places` is `undefined` where it could not. */
  const [read, setRead] = useState<{ places?: AskPlaces }>();
  useEffect(() => {
    let live = true;
    void readPlaces()
      .catch(() => undefined)
      .then((places) => {
        if (live) setRead({ places });
      });
    return () => {
      live = false;
    };
  }, [readPlaces]);
  const isolates = read?.places?.isolates === true;
  const noBranch = read?.places?.branch.refused ?? undefined;
  /** The person's pick, once they make one; until then the persona's default fills it. */
  const [picked, setPicked] = useState<Where>();
  const where: Where = picked ?? (isolates && noBranch === undefined ? "branch" : "here");
  const [workspace, setWorkspace] = useState("");
  /** Who already works where it would, for the place it is said of. */
  const [shared, setShared] = useState<{ place: string; says: string }>();
  // Another workspace is a pick that needs its second half before there is something to send.
  const place = read === undefined ? undefined : placeOf(where, workspace);
  useEffect(() => {
    if (folderShared === undefined || place === undefined || place === "worktree") return;
    let live = true;
    void folderShared(place)
      .then((says) => {
        if (live) setShared(says === undefined ? undefined : { place, says });
      })
      // A question that cannot be answered warns of nothing.
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [folderShared, place]);
  const ready = name.trim() !== "" && ask.trim() !== "" && place !== undefined && !asking;
  const send = () => {
    if (ready) onAsk(name, ask, place);
  };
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
      // A prefilled name leaves the question as the first thing to write.
      initialFocus={(dialog) => {
        const boxes = dialog.querySelectorAll<HTMLElement>(
          '[data-part="body"] input, [data-part="body"] textarea',
        );
        return (prefill?.name ? boxes[1] : boxes[0]) ?? boxes[0];
      }}
      main={{
        children: asking ? `Asking ${persona}…` : `Ask ${persona}`,
        reserve: [`Ask ${persona}`, `Asking ${persona}…`],
        isDisabled: !ready,
        onPress: send,
      }}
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
            value={where}
            onValueChange={(to) => setPicked(to as Where)}
            options={[
              {
                value: "here",
                label: "This chat's folder",
                says: (
                  <>
                    Beside <code>{chat}</code>, in the same files.
                  </>
                ),
              },
              {
                value: "branch",
                label: "A branch of its own there",
                says:
                  noBranch ??
                  "purlis cuts a new branch, in a folder of its own, from the repo this chat works in. Nothing is merged for it: its report names the branch.",
                disabled: noBranch !== undefined,
              },
              {
                value: "workspace",
                label: "Another workspace",
                says: "In that workspace's folder, with its todos, memory and session records.",
                disabled: workspaces.length === 0,
              },
            ]}
          />
        )}
      />
      {where === "workspace" && (
        <SettingRow
          label="Workspace"
          control={(ids) => (
            <Choice
              ids={ids}
              kind="select"
              value={workspace}
              unset="Choose a workspace"
              onValueChange={setWorkspace}
              options={workspaces.map((one) => ({ value: one, label: one }))}
            />
          )}
        />
      )}

      {shared !== undefined && shared.place === place && (
        <p className="honest" data-testid="ask-folder-shared">
          {shared.says}
        </p>
      )}

      {trouble && (
        <p className="trouble" role="alert">
          {trouble}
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
