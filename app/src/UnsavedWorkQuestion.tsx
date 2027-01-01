// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The question a leave asks while work is unsaved** (#3683, #3929; spec #3679, the amendment's
 * S4): Keep editing, Discard and leave, or Save and leave.
 *
 * One question for every leave: a step inside a view that holds the work (the Skill studio's own,
 * `SkillEditInPlace.tsx`), and every close the window asks about through the registry
 * (`unsavedWork.ts`): a tab's, a pane's, a project's, a workspace's removal and a quit.
 */
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { AlertDialog } from "./ui/dialog/Dialog";
import { listed } from "./taskAsks";
import { keepEditing, useUnsavedWork, type UnsavedWork } from "./unsavedWork";

/**
 * **The question, as it is drawn**: about the work named `names`; Save and leave waits while what
 * the view's check found blocks the save (`blocked`), or the check is still to run (`checking`),
 * and `refused` says why the last save did not go through.
 */
export function LeaveQuestion({
  names,
  blocked = false,
  checking = false,
  moved = false,
  runs = false,
  saved = false,
  busy,
  refused,
  onKeep,
  onDiscard,
  onSave,
}: {
  names: readonly string[];
  /** Whether the view's check finds what keeps the work from being saved. */
  blocked?: boolean;
  /** Whether the view's check is still to look at the work as it is: Save and leave waits. */
  checking?: boolean;
  /** **What the work was made against changed under it** (a file changed on disk, #10005):
   *  only Keep editing and Discard and leave are offered. */
  moved?: boolean;
  /** **Some of it runs rather than waits to be saved** (a pool's sign-in, #10005): a leave ends
   *  it, and no Save and leave is offered. */
  runs?: boolean;
  /** **All of it is saved and the leave has not gone on** (#11035): Save and leave went through
   *  after the question had gone with its project. It says so, and leaves on a press. */
  saved?: boolean;
  busy: boolean;
  /** Why the last Save and leave did not save, in the core's words. */
  refused?: string;
  onKeep: () => void;
  onDiscard: () => void;
  onSave: () => void;
}) {
  const one = names.length === 1;
  // The answer last pressed: only it says it is at work (#9906); both stay unavailable.
  const [pressed, setPressed] = useState<"discard" | "save">();
  if (saved)
    return (
      // A dialog of its own, so a screen reader reads it as it takes the question's place.
      <AlertDialog
        key="saved"
        onClose={onKeep}
        title={`Your changes to ${listed(names)} are saved`}
        titleId="unsaved-leave"
        description="If you leave now, nothing is lost."
        cancel={{ children: "Keep editing" }}
        main={{ children: "Leave", onPress: onDiscard }}
      />
    );
  return (
    <AlertDialog
      // A save under way is waited for: an answer given meanwhile would race it.
      onClose={() => {
        if (!busy) onKeep();
      }}
      title={runs ? `Leave and end ${listed(names)}?` : `Save your changes to ${listed(names)}?`}
      titleId="unsaved-leave"
      description={
        runs
          ? one
            ? "It is still running. If you leave now, it ends."
            : "If you leave now, what isn't saved is lost and what runs ends."
          : moved
            ? `${one ? "The file" : "A file"} changed on disk since your edit began, so it can't be saved from here. Keep editing to choose what to keep, or discard your changes.`
            : blocked
              ? "You changed its text and haven't saved it, and it can't be saved as it is: the check found what stops it from loading. If you leave now, the changes are lost."
              : one
                ? "You changed its text and haven't saved it. If you leave now, the changes are lost."
                : "You changed their text and haven't saved it. If you leave now, the changes are lost."
      }
      cancel={{ children: "Keep editing", unavailable: busy }}
      alternative={{
        children: "Discard and leave",
        working: "Leaving…",
        variant: "danger",
        // Unavailable while either answer works, never disabled: the keyboard stays on the one
        // pressed, for a refusal.
        "aria-disabled": busy || undefined,
        "aria-busy": busy && pressed === "discard",
        onPress: () => {
          if (busy) return;
          setPressed("discard");
          onDiscard();
        },
      }}
      main={
        runs || moved
          ? undefined
          : {
              children: "Save and leave",
              working: "Leaving…",
              // eslint-disable-next-line purlis/button-at-work -- the view's check is still to run: what the save lacks
              isDisabled: blocked || checking,
              "aria-disabled": busy || undefined,
              "aria-busy": busy && pressed === "save",
              onPress: () => {
                if (busy) return;
                setPressed("save");
                onSave();
              },
            }
      }
    >
      {refused !== undefined && (
        <p className="trouble" role="alert" data-testid="unsaved-refused">
          {refused}
        </p>
      )}
    </AlertDialog>
  );
}

/**
 * **A close waiting on the person's answer about the work it would lose**: `then` carries the
 * close out, and `kept` is told where the answer was Keep editing.
 */
export type UnsavedAsk = {
  work: readonly UnsavedWork[];
  then: () => void;
  kept?: () => void;
};

/** How an ask's last Save and leave stands: under way, refused, in the core's words, or saved. */
type Saving = { busy: boolean; refused?: string; saved?: boolean };
const NOT_SAVING: Saving = { busy: false };

/**
 * **How each ask's save stands, by the ask, not the question drawn for it** (#11035): the question
 * goes while its project is behind another, and a save refused or made meanwhile is still said once
 * it is back.
 */
const savings = new WeakMap<UnsavedAsk, Saving>();
const savingHeard = new Set<() => void>();
const hearSaving = (hear: () => void) => {
  savingHeard.add(hear);
  return () => void savingHeard.delete(hear);
};
function setSaving(asked: UnsavedAsk, now: Saving) {
  savings.set(asked, now);
  for (const hear of savingHeard) hear();
}

/**
 * **The window's question about `asked`'s work** (#3929). Discard and leave goes on, and the work
 * goes with what holds it once the close is carried out (`unsavedWork.ts`), so a close whose own
 * question is then cancelled loses nothing. Save and leave saves each, and goes on once all are
 * saved: one that is not stays asked about, with why, and those saved are no longer named. Save
 * and leave waits while the views check whether the work could be saved as it is.
 * `onAnswered` takes the question down, before the close goes on.
 */
export function UnsavedWorkQuestion({
  asked,
  onAnswered,
}: {
  asked: UnsavedAsk;
  onAnswered: () => void;
}) {
  const { busy, refused, saved } = useSyncExternalStore(
    hearSaving,
    () => savings.get(asked) ?? NOT_SAVING,
  );
  const keys = new Set(asked.work.map((one) => one.key));
  // Only work still registered is saved: work saved or let go of elsewhere meanwhile is not
  // written again. It is still named, so the question never names nothing.
  const live = useUnsavedWork().filter((one) => keys.has(one.key));
  const named = live.length > 0 ? live : asked.work;
  const checks = useChecks(live);
  /** The ask it last answered: each ask is answered once, as what an answer shows (Settings, for
   *  a draft) can take the focus from it, which would close it again. A next ask drawn in its
   *  place is answered afresh. */
  const answered = useRef<UnsavedAsk>(undefined);
  const answer = (then: () => void) => {
    if (answered.current === asked) return;
    answered.current = asked;
    onAnswered();
    then();
  };
  /** Taken away unanswered, by an error in it (#11011) or with its project behind another: a save
   *  under way then leaves nothing. */
  const gone = useRef(false);
  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
    };
  }, []);
  return (
    <LeaveQuestion
      names={named.map((one) => one.name)}
      busy={busy}
      checking={checks === undefined}
      blocked={checks === false}
      moved={checks === "moved"}
      runs={named.some((one) => one.save === undefined)}
      // Work changed since is unsaved again, and asked about as ever.
      saved={saved && live.length === 0}
      refused={refused}
      onKeep={() => answer(() => keepEditing(named, asked.kept))}
      onDiscard={() => answer(asked.then)}
      onSave={() => {
        setSaving(asked, { busy: true });
        void (async () => {
          const why: string[] = [];
          for (const one of live) {
            if (one.save === undefined) continue;
            const said = await one.save().catch((err: unknown) => String(err));
            if (said !== undefined) why.push(live.length === 1 ? said : `${one.name}: ${said}`);
          }
          setSaving(asked, {
            busy: false,
            refused: why.length > 0 ? why.join(" ") : undefined,
            // Said only where the leave does not go on by itself.
            saved: why.length === 0 && gone.current,
          });
          if (why.length === 0 && !gone.current) answer(asked.then);
        })();
      }}
    />
  );
}

/**
 * **Whether every work in `work` could be saved as it is**, as each view checks it: `undefined`
 * while any is still checking, `"moved"` where what any was made against changed under it, and
 * asked again as the work changes. A view that cannot check is taken at its word: its save says
 * why where it is refused.
 */
function useChecks(work: readonly UnsavedWork[]): boolean | "moved" | undefined {
  const [checked, setChecked] = useState<{
    of: readonly UnsavedWork[];
    can: boolean | "moved";
  }>();
  // The list is a new one each render; what it holds changes only as the registry does.
  const [asked, setAsked] = useState(work);
  if (asked.length !== work.length || asked.some((one, at) => one !== work[at])) setAsked(work);
  useEffect(() => {
    let live = true;
    void Promise.all(
      asked.map((one) =>
        (one.check ?? (() => Promise.resolve<boolean | "moved">(true)))().catch(() => true),
      ),
    ).then((each) => {
      const can = each.includes("moved") ? "moved" : each.every((one) => one === true);
      if (live) setChecked({ of: asked, can });
    });
    return () => {
      live = false;
    };
  }, [asked]);
  return checked?.of === asked ? checked.can : undefined;
}
