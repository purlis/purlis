// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **An open chat's tasks, and going to one** (#9915, the phone design's "An open chat: its tasks, and
 * switching"): a line between the bar and the tabs that says how many tasks the chat has and how
 * they stand, or whose task it is, and a sheet with the whole tree.
 *
 * - **Only on a chat that has tasks or is one.** A task whose chat was closed stands at the top, as
 *   it does in the Chats tab.
 * - **The sheet starts at the chat at the top**, whichever chat you are in, so going up, down and
 *   across is the same press. The chat you are in is marked, in sight, and has the keyboard.
 * - **It opens unfolded** on the way to where you are, on that chat's own tasks, and on the way to
 *   every chat that waits for you. After that only a press folds or unfolds.
 * - **A press switches to that chat** and the sheet goes; on the chat you are in, it only goes.
 */
import { useMemo, useRef, useState } from "react";
import { ChevronRight, ListTree } from "lucide-react";
import { Button } from "../ui/button/Button";
import { Dialog } from "../ui/dialog/Dialog";
import { List } from "../ui/list/List";
import { treeOfRows } from "./Chats";
import {
  standingsOf,
  standingsSaid,
  tasksSaid,
  treesOf,
  waitsOn,
  wayTo,
  type Branch,
} from "./grouped";
import type { Chat, Shown, Snapshot } from "./home";
import { chatSaid } from "./said";
import { TaskCounts } from "./TaskCounts";

export function ChatTasks({
  chat,
  shown,
  onSwitch,
}: {
  chat: Chat;
  shown: Shown;
  /** Goes to another chat of the tree, in this one's place. */
  onSwitch: (chat: string) => void;
}) {
  const { snapshot } = shown;
  const [isOpen, setOpen] = useState(false);
  const way = useMemo(() => {
    const own = snapshot.chats.filter((one) => one.project === chat.project);
    return wayTo(chat.chat, treesOf(own, snapshot));
  }, [chat.chat, chat.project, snapshot]);
  const top = way[0];
  const at = way.at(-1);
  if (top === undefined || at === undefined || top.inside.length === 0) return null;
  const below = at.inside.length;
  const counts = standingsOf(at.inside, snapshot);
  const said = standingsSaid(counts);
  const words =
    at === top
      ? tasksSaid(below)
      : [`In ${chatSaid(top.chat)}`, below === 0 ? undefined : `${tasksSaid(below)} below`]
          .filter((part) => part !== undefined)
          .join(" · ");
  return (
    <div className="phone-tasks">
      <Button
        size="touch"
        variant="ghost"
        icon={<ListTree aria-hidden size={18} />}
        aria-haspopup="dialog"
        onPress={() => setOpen(true)}
      >
        {words}
        {said !== "" && <span className="sr-only">{`, ${said}`}</span>}
        {said !== "" && <TaskCounts counts={counts} />}
        <ChevronRight aria-hidden size={18} />
      </Button>
      {isOpen && (
        <TaskSheet
          chat={chat}
          way={way}
          top={top}
          shown={shown}
          onClose={() => setOpen(false)}
          onSwitch={onSwitch}
        />
      )}
    </div>
  );
}

/** What the sheet opens unfolded: the way to where you are, its own tasks, and the way to every
 *  chat that waits for you. */
function unfoldedAt(way: readonly Branch[], top: Branch, snapshot: Snapshot): Set<string> {
  const toWaiting = top.inside
    .filter((one) => waitsOn(one, snapshot))
    .flatMap((one) => wayTo(one.chat, [top]).slice(0, -1));
  return new Set([...way, ...toWaiting].map((one) => one.chat.chat));
}

function TaskSheet({
  chat,
  way,
  top,
  shown,
  onClose,
  onSwitch,
}: {
  chat: Chat;
  way: readonly Branch[];
  top: Branch;
  shown: Shown;
  onClose: () => void;
  onSwitch: (chat: string) => void;
}) {
  const [unfolded, setUnfolded] = useState(() => unfoldedAt(way, top, shown.snapshot));
  /** Whether it goes because a chat was switched to, whose own heading takes the keyboard. */
  const switches = useRef(false);
  return (
    <Dialog
      size="sheet"
      title={`${tasksSaid(top.inside.length)} in ${chatSaid(top.chat)}`}
      onClose={onClose}
      cancel={{ children: "Close" }}
      returnFocus={() => !switches.current}
      initialFocus={(dialog) => {
        const here = dialog.querySelector<HTMLElement>('[role="row"][aria-current]');
        here?.scrollIntoView?.({ block: "center" });
        return here;
      }}
    >
      <List
        aria-label="Tasks"
        size="touch"
        onAction={(key) => {
          const to = String(key);
          if (to === chat.chat) return onClose();
          switches.current = true;
          onSwitch(to);
        }}
      >
        {treeOfRows([top], shown, {
          isOpen: (id) => unfolded.has(id),
          onFold: (id, folded) =>
            setUnfolded((was) => {
              const now = new Set(was);
              if (folded) now.delete(id);
              else now.add(id);
              return now;
            }),
          workspace: top.chat.workspace,
          here: chat.chat,
        })}
      </List>
    </Dialog>
  );
}
