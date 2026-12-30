// PROTOTYPE (#10905), throwaway: never merged. ⌘K: everything that is one step away, by name.
import { useEffect, useRef, useState } from "react";
import { Search } from "lucide-react";
import { askFor } from "./dialogs";
import { findInPane } from "../notices/Term";
import { clearFinished, closePane, handled, frontOf, get, moveView, openChat, pinTab, pressView, running, say, set, showAsks, split, startChat, stopAll, stopChat, stopTree, tabOf, tabsOf, tileAll, toggleLow, toTerminal, under, workspacesOf, ends, showEnd } from "./store";
import { toNext, toOrigin } from "../one/leaders";
import { PROJECTS } from "../world";
import { VIEWS } from "./views";
import { leastOf } from "./fold";
import { useLook, useSlot } from "./ui";
import { openPage } from "./pages";

export function Palette() {
  const [asked, setAsked] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const back = useRef(document.activeElement as HTMLElement | null);
  const s = get();
  const front = frontOf(s);
  const { two } = useLook();
  const tab = tabOf(s);
  const slot = useSlot();
  const all: [string, string, () => void][] = [
    ["Open Asks", "⌘⇧I", slot.showAsks ?? showAsks],
    ["New chat", "⌘N", startChat],
    ["Start a chat with choices…", "", () => askFor({ is: "start" })],
    ["New workspace…", "", () => askFor({ is: "workspace" })],
    ["Find in the pane", "⌘F", findInPane],
    ["Saving", "", () => openPage("saving", "all")], ["Skill studio", "", () => openPage("skills", "all")],
    ["Next chat that needs you, or is to read", "", toNext], ["Back to where you were", "", toOrigin],
    ...(front && s.chats[front]?.news ? [["Done with this chat", "⌘⇧D", () => handled(front)] as [string, string, () => void]] : []),
    ...(front ? ([
      ["Split to the right", "", () => split(front, "row")], ["Split below", "", () => split(front, "column")], ...(front.startsWith("page:") ? [] : [["Stop this chat", "", () => stopChat(front)] as [string, string, () => void]]),
      ...(two && under(s, front).length > 0 ? [["Stop this chat and everything under it", `${under(s, front).length} under it`, () => stopTree(front)]] : []),
      ...(two ? [["Close this pane", "", () => closePane(front)]] : []),
    ] as [string, string, () => void][]) : []),
    ...(two ? ([
      ...(tabsOf(s).length > 1 ? [["Tile all", "", () => tileAll(Math.floor((document.querySelector(".w-panes")!.clientWidth + 8) / (leastOf(innerWidth < 1200 ? 60 : 40).width + 8)))]] : []),
      [s.noRail ? "Show the projects" : "Hide the projects", "", () => set({ noRail: !s.noRail })],
      ...(tab ? [[tab.pinned ? "Unpin this tab" : "Pin this tab", "", () => pinTab(tab.id)]] : []),
    ] as [string, string, () => void][]) : []),
    ["Dispatches of this project", "", () => openPage("table", "all")],
    ["Show or hide the lower view", "⌘J", () => toggleLow("left")],
    ...VIEWS.flatMap((one): [string, string, () => void][] => [
      [`Show ${one.name}`, "", () => ends.on ? showEnd(one.side, one.id) : s[one.side].top !== one.id && pressView(one.side, one.id)],
      ...(one.id === "asks" ? [] : [[ends.on ? `Move ${one.name} to the lower part` : `Show ${one.name} below`, "", () => (ends.on && s.lows[one.side].includes(one.id)) || moveView(one.side, one.id, "low")] as [string, string, () => void]]),
    ]),
    ...(ends.on ? [] : [["Mark all updates read", "", () => say("All updates are read")] as [string, string, () => void]]), ["Snooze all asks", "", () => say("Snoozed for an hour")],
    ["Clear finished chats", "", two ? clearFinished : () => say("Finished chats cleared from the list")], ["Copy the project's path", "", () => say("Copied the path")],
    [s.stopped === null ? `Stop ${PROJECTS[s.project]}: ${running(s, true).length} chats` : "Start again what was stopped", "", () => stopAll(true)], ...(s.stopped === null ? [[`Stop everything: ${running(s, false).length} chats, in every project`, "", () => stopAll()] as [string, string, () => void]] : []),
    ...workspacesOf(s).map((one): [string, string, () => void] => [`Go to ${one}`, "Workspace", () => { set({ ws: { ...s.ws, [s.project]: one } }); toTerminal(); }]),
    ...PROJECTS.slice(0, s.size.projects).flatMap((one, at): [string, string, () => void][] => (at === s.project ? [] : [[`Go to ${one}`, "Project", () => { set({ project: at }); toTerminal(); }]])),
    ...Object.values(s.chats).filter((one) => one.project === s.project).map((one): [string, string, () => void] => [one.name, one.ws, () => openChat(one.id)]),
  ];
  const shown = all.filter(([says]) => says.toLowerCase().includes(asked.toLowerCase())).slice(0, 60);
  const close = () => {
    set({ palette: false });
    if (two && back.current === document.body) toTerminal();
    back.current?.focus();
  };
  const run = (one: (typeof all)[number] | undefined) => {
    if (one === undefined) return;
    close();
    one[2]();
  };
  useEffect(() => { list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }); }, [at]);
  return (
    <div className="w-scrim" onPointerDown={(event) => event.target === event.currentTarget && close()}>
      <div className="w-palette" role="dialog" aria-modal="true" aria-label="Do anything">
        <label><Search aria-hidden="true" />
          <input
            // eslint-disable-next-line jsx-a11y/no-autofocus
            autoFocus role="combobox" aria-expanded="true" aria-controls="w-found" aria-activedescendant={`w-found-${at}`} aria-label="Do anything" placeholder="Do or find anything" value={asked}
            onChange={(event) => { setAsked(event.target.value); setAt(0); }}
            onKeyDown={(event) => {
              if (event.key === "Escape") return close();
              if (event.key === "Tab") return event.preventDefault();
              if (event.key === "Enter") return run(shown[at]);
              const to = { ArrowDown: 1, ArrowUp: -1 }[event.key];
              if (to === undefined) return undefined;
              event.preventDefault();
              return setAt((at + to + shown.length) % Math.max(1, shown.length));
            }}
          />
        </label>
        <div role="listbox" id="w-found" aria-label="Found" ref={list}>
          {shown.map((one, n) => (
            <div key={n} id={`w-found-${n}`} role="option" aria-selected={n === at} onPointerMove={() => n !== at && setAt(n)} onClick={() => run(one)}><span>{one[0]}</span><span>{one[1]}</span></div>
          ))}
          {shown.length === 0 && <p className="w-empty">Nothing is called that.</p>}
        </div>
      </div>
    </div>
  );
}
