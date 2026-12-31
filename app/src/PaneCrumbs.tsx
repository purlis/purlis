// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import {
  Fragment,
  useCallback,
  useLayoutEffect,
  useState,
  type ComponentProps,
  type FocusEvent,
  type ReactNode,
} from "react";
import { ChatShownState } from "./ChatRows";
import { ASKED_BY_YOU } from "./chatsTree";
import type { Crumbs } from "./tabChats";
import { Button } from "./ui/button/Button";
import { Tooltip } from "./ui/tooltip/Tooltip";

/**
 * **The way in the path the keyboard is on** (#10941), and what the path's element (`path`) and
 * each way's button (`way`) are handed to know it. A name the path had cut away is scrolled into it
 * once `App.css` has made the room.
 *
 * The button says whether the focus is the keyboard's, a frame after it takes it, or after a key: a
 * press alone opens nothing. **Once open it stays open until the focus leaves the path**: the button
 * takes its word back as a pointer goes down on it, and a name that went back then would go from
 * under the press. **A press that makes the name the one shown takes its button away**, focus and
 * all, and React says no blur for that, so the button's own going closes the path (`way`).
 */
function useWayInSight() {
  const [at, setAt] = useState<HTMLElement | null>(null);
  useLayoutEffect(() => {
    // Returns nothing: a newer engine's call answers a promise, which is no effect's clean-up.
    at?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  }, [at]);
  const way = useCallback(
    (button: HTMLElement | null) => () => setAt((now) => (now === button ? null : now)),
    [],
  );
  const look = ({ target }: { target: EventTarget }) =>
    requestAnimationFrame(() => {
      // Still there, too: the press may have taken it away within the frame.
      if (
        target instanceof HTMLElement &&
        target.isConnected &&
        target.matches("[data-focus-visible]")
      )
        setAt(target);
    });
  const path = {
    "data-keyboard": at === null ? undefined : "",
    onFocus: look,
    onKeyDown: look,
    onBlur: ({ currentTarget, relatedTarget }: FocusEvent<HTMLElement>) => {
      if (!currentTarget.contains(relatedTarget)) setAt(null);
    },
  };
  return { path, way };
}

/**
 * **A pane's breadcrumb, while its tab shows a task** (#1486, V100-34): `steward 4 › talk ·
 * working`, in the pane's existing top line. It is why
 * a person never types into the wrong chat: the session the tab is, the task on screen, and
 * what that task is doing. **A pane never shows a task without it.**
 *
 * **Each name before the last goes to that chat**, the session's own chat first: pressing it
 * switches the tab, as pressing the task's row did. The last is where the person is, and is a
 * name and no button. A task of a task shows its whole path (V100-41). A chat on the path that
 * has ended is a name and no button: there is nowhere to go.
 *
 * **A task that works in another workspace says so** (V100-40), `in <workspace>`, beside its
 * name: its tab is on the strip of the session that asked.
 *
 * **A task the person asked for themselves says so after its state** (#1492, V100-70), `working
 * · asked by you`, as its row does: the chat whose tab this is did not dispatch it.
 *
 * **The state is the one its row says** (#1484), from the one function. In a narrow pane the
 * names give way before it does (`App.css`, `.pane-crumbs`, which says how far that holds).
 *
 * **A way the narrow path has cut away comes back into it with the keyboard** (#10941), ring and
 * all, for as long as it has the focus. So does `asked by you`, a stop for its hint.
 *
 * **To a screen reader it is a list called "Chat path"**: each name is read once, as the button
 * or the text it is, and the one on screen is `aria-current`. The whole path is the tooltip.
 *
 * Drawn only while a pane shows a task. A session with no tasks has the top line it had.
 *
 * **Also for a task in a pane of its own** (#1489): its own tab, where it is why that tab is
 * not mistaken for a session's, and beside its session, where each side of the split says which
 * chat it is (the session's side by its name alone). A right-click on a task's breadcrumb is
 * its row's menu in the Chats list: whatever else is handed in goes on the list's element, so
 * a menu can make it its trigger.
 */
export function PaneCrumbs({
  crumbs,
  onShow,
  state,
  gone,
  ...rest
}: {
  crumbs: Crumbs;
  /** Switches the tab to that chat. */
  onShow: (session: number) => void;
  /** The state said after the path, where it is not the live one of the chat shown: a task
   *  that has ended says how it ended. */
  state?: ReactNode;
  /** The chats of the path that are not open any more: each is a name and no way. */
  gone?: (session: number) => boolean;
} & Omit<ComponentProps<"nav">, "children" | "className" | "title" | "aria-label">) {
  const inSight = useWayInSight();
  const last = crumbs.path.length - 1;
  const shown = crumbs.path[last];
  const path = crumbs.path.map((chat) => chat.name).join(" › ");
  const said = shown.byYou === true ? `${path}, ${ASKED_BY_YOU}` : path;
  return (
    <Tooltip tip={crumbs.elsewhere === null ? said : `${said} in ${crumbs.elsewhere}`}>
      <nav {...rest} className="pane-crumbs ui-text-meta" aria-label="Chat path">
        <span className="crumb-path" {...inSight.path}>
          {crumbs.path.map((chat, at) => (
            <Fragment key={chat.session}>
              {at === last ? (
                <span className="crumb shown" aria-current="page">
                  {chat.name}
                </span>
              ) : gone?.(chat.session) ? (
                <span className={at === 0 ? "crumb own" : "crumb between"}>{chat.name}</span>
              ) : (
                // The quiet ghost as words in the line (#3264): in the tab sequence, said out
                // loud, cut to an ellipsis where the line squeezes it.
                <Button
                  ref={inSight.way}
                  variant="quiet"
                  size="sm"
                  inline
                  className={at === 0 ? "crumb own" : "crumb between"}
                  onPress={() => onShow(chat.session)}
                >
                  {chat.name}
                </Button>
              )}
              {at < last && (
                <span className="crumb-sep" aria-hidden="true">
                  {" › "}
                </span>
              )}
            </Fragment>
          ))}
        </span>
        {crumbs.elsewhere !== null && <span className="crumb-where"> in {crumbs.elsewhere}</span>}
        <span className="crumb-sep" aria-hidden="true">
          {" · "}
        </span>
        {state ?? (
          <ChatShownState
            session={shown.session}
            shell={shown.shell}
            report={shown.report}
            outcome={shown.outcome}
            request={shown.request}
            harness={shown.harness}
          />
        )}
        {shown.byYou === true && (
          /* One box with its separator, so both give way together, before the state does. */
          <Tooltip tip="You asked for this task from this tab">
            <span className="crumb-by">
              <span aria-hidden="true">{" · "}</span>
              {ASKED_BY_YOU}
            </span>
          </Tooltip>
        )}
      </nav>
    </Tooltip>
  );
}
