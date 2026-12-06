// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useState, useSyncExternalStore, type ReactNode } from "react";
import {
  commands,
  REPOS_MODEL_CHANGED,
  type PlaneId,
  type ReposModel,
  type ReposModelChanged,
  type SetAsideNotice,
} from "./bindings";
import { REVEAL_SAID } from "./actions";
import { Notice } from "./Notice";
import { listen, untilStopped } from "./here";
import {
  ASKING,
  FIRST_RETRY_MS,
  LAST_RETRY_MS,
  answered,
  failed,
  heard,
  retried,
  type Following,
  type Step,
} from "./reposViewFollow";

/**
 * **A folder purlis set aside, on the Explorer's notice line** (A4.3, #8160; R-641, D24.6,
 * D25.5, design §3.4, UI.8). Until X1 mounts Repos, this is where the person learns purlis set a
 * folder aside: one Notice per standing set-aside mark of the workspace, beside the read
 * refusal's, from `ReposModel.set_aside_notices` (R-628). Each says the set-aside sentence with
 * its path, then the next step, with **Reveal in {Finder}** (`folder_reveal`, R-124), which
 * names the mark and never a path, and **Dismiss**, which hides the line until the project is
 * next opened while the mark stands. Nothing is drawn once the Repos view is mounted
 * (`view_is_mounted`, D24.4): it says the same there. X1 retires this.
 */

/** **The next step** (R-641, a draft under D21.2): what the person does with a set-aside folder. */
export const SET_ASIDE_NEXT_STEP =
  "Take what you need from it, then delete it. purlis then finishes the removal by itself.";

/** What Dismiss does here, said as its tooltip. */
export const SET_ASIDE_DISMISS_SAYS = "Hides this until the project is next opened.";

/** The sentence, its path drawn as code where the sentence names it in backticks. */
function sentenceOf(notice: SetAsideNotice): ReactNode {
  const quoted = `\`${notice.path}\``;
  const at = notice.sentence.indexOf(quoted);
  if (at < 0) return notice.sentence;
  return (
    <>
      {notice.sentence.slice(0, at)}
      <code>{notice.path}</code>
      {notice.sentence.slice(at + quoted.length)}
    </>
  );
}

/**
 * **The lines** (R-641): one per notice of `workspace` that is not dismissed, in the model's
 * order, and none while `viewIsMounted`. A Reveal that the system refused says why on its line.
 */
export function SetAsideLines({
  notices,
  viewIsMounted,
  workspace,
  dismissed,
  onReveal,
  onDismiss,
}: {
  notices: readonly SetAsideNotice[];
  viewIsMounted: boolean;
  workspace: string;
  dismissed: ReadonlySet<string>;
  /** Reveal in {Finder} of `mark`: the refusal's sentence, or nothing where it was shown. */
  onReveal: (notice: SetAsideNotice) => Promise<string | undefined>;
  onDismiss: (notice: SetAsideNotice) => void;
}) {
  const [refused, setRefused] = useState<ReadonlyMap<string, string>>(new Map());
  if (viewIsMounted) return null;
  const shown = notices.filter((n) => n.ws === workspace && !dismissed.has(n.mark));
  return (
    <>
      {shown.map((notice) => {
        const why = refused.get(notice.mark);
        return (
          <Notice
            key={notice.mark}
            cause={`set-aside:${notice.mark}`}
            tone="attention"
            fixes={[
              {
                label: REVEAL_SAID,
                onPress: () => {
                  void onReveal(notice).then((said) =>
                    setRefused((was) => {
                      const next = new Map(was);
                      if (said === undefined) next.delete(notice.mark);
                      else next.set(notice.mark, said);
                      return next;
                    }),
                  );
                },
              },
            ]}
            onDismiss={() => onDismiss(notice)}
            dismissSays={SET_ASIDE_DISMISS_SAYS}
          >
            <span data-testid="set-aside-line">
              {sentenceOf(notice)} {SET_ASIDE_NEXT_STEP}
              {why !== undefined && (
                <>
                  {" "}
                  <span className="ui-text-secondary">{why}</span>
                </>
              )}
            </span>
          </Notice>
        );
      })}
    </>
  );
}

/** What the window holds of one project's set-aside notices. */
type Held = {
  notices: readonly SetAsideNotice[];
  viewIsMounted: boolean;
};

const NOTHING: Held = { notices: [], viewIsMounted: false };

/** Whether `answer` is a model with its list: what a stand-in core answers may not be. */
function isAModel(answer: unknown): answer is ReposModel {
  return (
    typeof answer === "object" &&
    answer !== null &&
    Array.isArray((answer as Partial<ReposModel>).set_aside_notices)
  );
}

/**
 * **One project's follow of the model**, shared by every Explorer of it in this window and
 * kept while one is drawn: asked once the window listens for the model's event, then kept by
 * each event in `generation` order (`reposViewFollow.ts`). The window then holds the Repos
 * view's model open (R-305), so it is sent the event. It lets go once the last Explorer of the
 * project is gone, after its last ask settled. Before X1 nothing else in the window holds it.
 */
class Follow {
  held: Held = NOTHING;
  private following: Following = ASKING;
  private readonly told = new Set<() => void>();
  private gone = false;
  private last: Promise<unknown> = Promise.resolve();
  private retry: ReturnType<typeof setTimeout> | undefined;
  private failures = 0;
  private readonly stop: () => void;

  constructor(private readonly plane: PlaneId) {
    const listening = listen<ReposModelChanged>(REPOS_MODEL_CHANGED, ({ payload }) => {
      if (this.gone || payload.plane !== plane) return;
      this.step(heard(this.following, payload));
    });
    this.stop = untilStopped(listening);
    const ask = () => !this.gone && this.ask();
    listening.then(ask, ask);
  }

  subscribe(tell: () => void): () => void {
    this.told.add(tell);
    return () => this.told.delete(tell);
  }

  get watched(): boolean {
    return this.told.size > 0;
  }

  private step({ following, ask }: Step) {
    this.following = following;
    const model = following.model;
    const next: Held =
      model === undefined
        ? this.held
        : { notices: model.set_aside_notices, viewIsMounted: model.view_is_mounted };
    if (next.notices !== this.held.notices || next.viewIsMounted !== this.held.viewIsMounted) {
      this.held = next;
      for (const tell of this.told) tell();
    }
    if (ask) this.ask();
  }

  private fails = () => {
    if (this.gone) return;
    this.following = failed(this.following);
    const wait = Math.min(FIRST_RETRY_MS * 2 ** this.failures, LAST_RETRY_MS);
    this.failures += 1;
    this.retry = setTimeout(() => {
      this.retry = undefined;
      if (!this.gone) this.step(retried(this.following));
    }, wait);
  };

  private ask() {
    clearTimeout(this.retry);
    this.retry = undefined;
    this.last = commands.reposModel(this.plane).then((answer) => {
      if (this.gone) return;
      if (answer.status !== "ok") return this.fails();
      this.failures = 0;
      // An answer that is no model (a stand-in core's) says nothing is set aside, and nothing
      // more is asked of it.
      if (!isAModel(answer.data)) return;
      this.step(answered(this.following, answer.data));
    }, this.fails);
  }

  end() {
    this.gone = true;
    clearTimeout(this.retry);
    this.stop();
    const plane = this.plane;
    void this.last.finally(() => commands.reposViewClosed(plane).catch(() => {}));
  }
}

const follows = new Map<PlaneId, Follow>();

/** Each project's dismissed marks, until it is next opened ({@link forgetDismissed}). */
const dismissedOf = new Map<PlaneId, ReadonlySet<string>>();
const dismissTold = new Set<() => void>();
const EMPTY: ReadonlySet<string> = new Set();

/** **The project was opened** (again): its dismissed lines come back while their marks stand. */
export function forgetDismissed(plane: PlaneId): void {
  if (!dismissedOf.delete(plane)) return;
  for (const tell of dismissTold) tell();
}

function dismiss(plane: PlaneId, mark: string): void {
  const was = dismissedOf.get(plane) ?? EMPTY;
  dismissedOf.set(plane, new Set([...was, mark]));
  for (const tell of dismissTold) tell();
}

/**
 * **`plane`'s set-aside notices, followed** while the caller is drawn, with what was dismissed
 * and the two presses. With no `plane` (a story's Explorer), nothing is asked and nothing drawn.
 */
export function useSetAsideNotices(plane: PlaneId | undefined) {
  const subscribe = useCallback(
    (tell: () => void) => {
      if (plane === undefined) return () => {};
      let follow = follows.get(plane);
      if (follow === undefined) {
        follow = new Follow(plane);
        follows.set(plane, follow);
      }
      const unsubscribe = follow.subscribe(tell);
      const held = follow;
      return () => {
        unsubscribe();
        // Let go after this turn's drawing, so an Explorer drawn again in its place (a split,
        // a moved view) keeps the one ask and the hold.
        setTimeout(() => {
          if (held.watched || follows.get(plane) !== held) return;
          follows.delete(plane);
          held.end();
        });
      };
    },
    [plane],
  );
  const held = useSyncExternalStore(subscribe, () =>
    plane === undefined ? NOTHING : (follows.get(plane)?.held ?? NOTHING),
  );
  const dismissed = useSyncExternalStore(
    useCallback((tell: () => void) => {
      dismissTold.add(tell);
      return () => dismissTold.delete(tell);
    }, []),
    () => (plane === undefined ? EMPTY : (dismissedOf.get(plane) ?? EMPTY)),
  );
  const onReveal = useCallback(
    async (notice: SetAsideNotice) => {
      if (plane === undefined) return undefined;
      const answer = await commands
        .folderReveal(plane, notice.ws, notice.mark)
        .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
      return answer.status === "ok" ? undefined : answer.error;
    },
    [plane],
  );
  const onDismiss = useCallback(
    (notice: SetAsideNotice) => plane !== undefined && dismiss(plane, notice.mark),
    [plane],
  );
  return { ...held, dismissed, onReveal, onDismiss };
}
