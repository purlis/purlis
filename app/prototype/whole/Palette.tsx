// PROTOTYPE (#10905), throwaway: never merged. ⌘K: everything that is one step away, by name.
import { standOf } from "../one/stands";
import { mainSays } from "../one/onlyhere";
import { leaveFor } from "./first";
import { keptProjects } from "../one/worlds";
import { stepText } from "../settings/two/text";
import { isFolder, noRemote } from "./folder";
import { menuAct, menuFor } from "./moves";
import { worksOn } from "./data";
import { goTo } from "../settings/state";
import { LISTED } from "../settings/data";
import { groupsOf, way } from "../one/ways";
import { useEffect, useRef, useState } from "react";
import { Search } from "lucide-react";
import { pressStop, askFor, stopAsks } from "./dialogs";
import { findInPane } from "../notices/Term";
import { atRoot, goWs, back as wayBack, besideTab, hibernate, panesOf, lately, moveTab, projectsOf, emptyTab, showTab, wsOf, clearFinished, closePane, handled, frontOf, get, moveView, openChat, pinTab, pressView, wouldStop, say, set, showAsks, split, stopChat, tabOf, tabsOf, tileAll, toggleLow, toTerminal, under, workspacesOf, ends, showEnd, keyTo, stopAll } from "./store";
import { toNext, toOrigin } from "../one/leaders";
import { PROJECTS, ROOT } from "../world";
import { VIEWS } from "./views";
import { leastOf } from "./fold";
import { useLook, useSlot } from "./ui";
import { called, FILES, type Chat } from "./data";
import { SAID } from "../calm/Shape";
import { Lead } from "./Tabs";
import { openPage } from "./pages";
import { choicesOf, newFile, renameChat, second, SECOND } from "../one/homes";

/** Its field, else its list, else what it can do. */
const toView = (id: string) => keyTo(...[`input`, `:is([role="treegrid"], [role="grid"], [role="tree"]) [tabindex="0"]`, `:is([role="treegrid"], [role="grid"], [role="tree"])`, `.w-scroll :is(button, a, [tabindex="0"])`, `button`].map((css) => `[data-view="${id}"] ${css}`));
/** What the branch of the chat in front lets you do, in the words of its menu. */
const branchLines = (front: string): [string, string, () => void][] => {
  const place = worksOn(get().chats[front]);
  if (!place) return [];
  const id = place.join("/");
  return menuFor("branch", id).filter((one) => !one.startsWith("Go to") && !(noRemote(get()) && /Push|pull request/.test(one))).map((one) => [`${one.replace("…", "")}: ${place[1]}${one.endsWith("…") ? "…" : ""}`, "", () => { menuAct("branch", one, id, { id, name: place[1] }); }]);
};
/** What only stood in the head of a pane, for the pane with the keyboard (attack 46, M3): it says whose it is, for three may stand beside each other. */
const headLines = (front: string): [string, string, () => void][] => {
  const chat = get().chats[front], of = { chat: front, name: chat.name }, tab = tabOf(get());
  const task = chat.from === undefined ? [] : groupsOf("task", of).flatMap((one) => one.rows).filter((one) => !/its (branch|folder)/.test(one.says)).map((one): [string, string, () => void] => [/task/.test(one.says) ? one.says : `Its task: ${one.says}`, chat.name, () => one.act()]);
  return [...task, ...(chat.open ? [] : [["Restart without the sandbox…", chat.name, () => askFor({ is: "modal", row: 42, name: chat.name, chat: front })] as [string, string, () => void]]), ["Hibernate this chat", chat.name, () => hibernate(front)],
    ...(tab && panesOf(tab.tree).length > 1 ? [["Move this pane to its own tab", chat.name, () => { closePane(front); openChat(front); }] as [string, string, () => void]] : [])];
};
const NAMES: Record<string, string> = { tabs: "Find a tab", places: "Find a file or a project" };
export function Palette() {
  const [asked, setAsked] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const s = get();
  const front = frontOf(s);
  const { two } = useLook();
  const tab = tabOf(s);
  const slot = useSlot();
  type Line = [string, string, () => void, Chat?];
  const chatLine = (one: Chat): Line => [called(one, s.wrote), one.project === s.project ? (one.ws === wsOf(s) ? "" : one.ws) : PROJECTS[one.project], () => openChat(one.id), one];
  const chats = Object.values(s.chats).filter((one) => !one.id.startsWith("page:"));
  const step = typeof s.among === "number" ? SECOND[s.among] : undefined;
  const files = (all: typeof FILES, at = ""): string[] => all.flatMap((one) => (one.under ? files(one.under, `${at}${one.name}/`) : [`${at}${one.name}`]));
  const others = projectsOf(s).map((_, n) => n).filter((n) => n !== s.project), rank = (n: number) => { const is = lately.indexOf(n); return is < 0 ? 99 : is; };
  const beside = keptProjects().map((one): Line => [one.name, "Project", one.go]), justCame = lately[0] === -1;
  const places: Line[] = [
    ...(justCame ? beside : []),
    ...others.sort((a, b) => rank(a) - rank(b)).map((n): Line => [PROJECTS[n], "Project", () => { set({ project: n }); toTerminal(); }]),
    ...(justCame ? [] : beside),
    ...(isFolder(s) ? (s.first?.files ?? []).map((one) => one.name) : files(FILES)).map((path): Line => [path.split("/").at(-1)!, path.split("/").slice(0, -1).join("/"), () => openPage("file", path)]),
  ];
  const all: Line[] = s.among === "places" ? places : typeof s.among === "number" ? (step!.typed ? (asked.trim() ? [[step!.typed(asked.trim()), "", () => say(step!.done(asked.trim()))]] : []) : choicesOf(s.among)) : s.among === "tabs" ? [...tabsOf(s)].sort((a, b) => Number(s.chats[b.focus].state === "needs") - Number(s.chats[a.focus].state === "needs")).map((one): Line => [called(s.chats[one.focus], s.wrote), "", () => showTab(one.id), s.chats[one.focus]]) : [
    ["Go to a file or a project…", "⌘P", () => setTimeout(() => set({ palette: true, among: "places" }), 30)],
    ["Open a folder…", "", () => leaveFor("pick")],
    ["Open Asks", "⌘⇧I", slot.showAsks ?? showAsks],
    ["Start a chat…", "⌘N", () => askFor({ is: "start" })], ["New tab", "⌘T", emptyTab],
    ["Text larger", "⌘+", () => stepText(1)], ["Text smaller", "⌘-", () => stepText(-1)],
    ["Help: keys and shortcuts", "", () => askFor({ is: "help" })],
    ...(isFolder(s) ? [["Versions of this folder…", "", () => askFor({ is: "versions" })] as [string, string, () => void]] : []),
    ...(isFolder(s) || atRoot(s) ? [] : [["Add a repo…", `To ${wsOf(s)}`, () => askFor({ is: "repo" })] as [string, string, () => void]]),
    ...(mainSays(s) && !noRemote(s) ? [["Push main…", mainSays(s)!, () => askFor({ is: "modal", row: 73, name: "main" })] as [string, string, () => void]] : []),
    ["New workspace…", "", () => askFor({ is: "workspace" })], ["New project…", "", () => leaveFor("create")],
    ...(standOf(s).at ? [] : [["Publish the project…", "", () => way.go(16)]] as [string, string, () => void][]), ...(atRoot(s) ? [] : [[`Publish the workspace ${wsOf(s)}…`, "", () => way.go(66, { name: wsOf(s) })], [`Delete the workspace ${wsOf(s)}…`, "", () => way.go(67, { name: wsOf(s) })]] as [string, string, () => void][]),
    ["Close the project…", "", () => way.go(17)], [`Go to the ${ROOT.toLowerCase()}`, PROJECTS[s.project], () => goWs(ROOT)],
    ...LISTED.map((one): [string, string, () => void] => [`Settings: ${one.label}`, one.level === "project" ? "This project" : "You", () => goTo(one.id)]),
    ["Find in the pane", "⌘F", findInPane],
    ["Save all…", "", () => askFor({ is: "modal", row: 76 })], ["Quit purlis", "", () => askFor({ is: "modal", row: 2 })],
    ["Use skill…", "", () => second(31)], ["Open vault…", "", () => second(90)], ["New file", "", () => { showEnd("left", "explorer"); setTimeout(newFile, 300); }],
    ["Updates", "", () => openPage("modal", "5")], ["About purlis", "", () => openPage("modal", "7")], ["Doctor", "", () => openPage("modal", "8")], ["Extensions", "", () => goTo("project.extensions")],
    ...(front && !front.startsWith("page:") ? [["Rename this chat", "", () => renameChat(front, true)], ["Hand this chat to…", "", () => askFor({ is: "hand", id: front })], ...headLines(front), ...branchLines(front), ["Links in this pane…", "", () => second(60)], ["Link to work item…", "", () => second(30)]] as [string, string, () => void][] : []),
    ["Saving", "", () => openPage("saving", "all")], ["Skill studio", "", () => openPage("skills", "all")],
    ["Next chat that needs you, or is to read", "", toNext], ["Back to where you were", "", toOrigin],
    ...(front && s.chats[front]?.news ? [["Read this chat, and go on", "⌘⇧D", () => handled(front)] as [string, string, () => void]] : []),
    ...(front ? ([
      ["Split to the right", "", () => split(front, "row")], ["Split below", "", () => split(front, "column")], ...(front.startsWith("page:") ? [] : [["Stop this chat", "", () => stopChat(front)] as [string, string, () => void]]),
      ...(two && under(s, front).length > 0 ? [["Stop this chat and everything under it", `${under(s, front).length} under it`, () => stopAsks(front)]] : []),
      ...(two ? [["Close this pane", "", () => closePane(front)]] : []),
    ] as [string, string, () => void][]) : []),
    ...(two ? ([
      ...(tabsOf(s).length > 1 ? [["Tile all", "", () => tileAll(Math.floor((document.querySelector(".w-panes")!.clientWidth + 8) / (leastOf(innerWidth < 1200 ? 60 : 40).width + 8)))]] : []),
      ...(tab ? [[tab.pinned ? "Unpin this tab" : "Pin this tab", "", () => pinTab(tab.id)], ...([[-1, "left"], [1, "right"]] as const).filter(([by]) => besideTab(tab.id, by)).map(([by, way]) => [`Move this tab ${way}`, "", () => moveTab(tab.id, by)])] as [string, string, () => void][] : []),
    ] as [string, string, () => void][]) : []),
    ["Dispatches of this project", "", () => openPage("table", "all")],
    ["Show or hide the lower view", "⌘J", () => toggleLow("left")],
    ...VIEWS.flatMap((one): [string, string, () => void][] => [
      [`Show ${one.name}`, "", () => { if (ends.on) showEnd(one.side, one.id); else if (s[one.side].top !== one.id) pressView(one.side, one.id); toView(one.id); }],
      ...(one.id === "asks" ? [] : [[ends.on ? `Move ${one.name} to the lower part` : `Show ${one.name} below`, "", () => (ends.on && s.lows[one.side].includes(one.id)) || moveView(one.side, one.id, "low")] as [string, string, () => void]]),
    ]),
    ...(ends.on ? [] : [["Mark all updates read", "", () => say("All updates are read")] as [string, string, () => void]]), [s.quiet ? "End Quiet" : "Quiet for an hour", "", () => set({ quiet: !s.quiet })],
    ["Clear finished chats", "", two ? clearFinished : () => say("Finished chats cleared from the list")], ["Copy the project's path", "", () => say("Copied the path")],
    [s.stopped === null ? `Stop ${PROJECTS[s.project]}: ${wouldStop(s, true).length} chats` : "Let chats start", "", () => pressStop(true)], ...(s.stopped === null ? [[`Stop everything: ${wouldStop(s, false).length} chats, in every project`, "", () => stopAll(false)] as [string, string, () => void]] : []),
    ...workspacesOf(s).map((one): [string, string, () => void] => [`Go to ${one}`, "Workspace", () => { set({ ws: { ...s.ws, [s.project]: one } }); toTerminal(); }]),
    ...PROJECTS.slice(0, s.size.projects).flatMap((one, at): [string, string, () => void][] => (at === s.project ? [] : [[`Go to ${one}`, "Project", () => { set({ project: at }); toTerminal(); }]])),
    // This workspace's, this project's, then every other project's.
    ...chats.filter((one) => one.project === s.project && one.ws === wsOf(s)).map(chatLine),
    ...chats.filter((one) => one.project === s.project && one.ws !== wsOf(s)).map(chatLine),
    ...chats.filter((one) => one.project !== s.project && one.project < s.size.projects).map(chatLine),
  ];
  // Words in any order, in the name, its parent's, the persona's and where it is.
  const words = asked.toLowerCase().split(/\s+/).filter(Boolean);
  const said = ([says, note, , chat]: Line) => `${says} ${note} ${chat ? `${chat.who} ${chat.from ? s.chats[chat.from]?.name ?? "" : ""}` : ""}`.toLowerCase();
  const fits = all.filter((one) => { const text = said(one); return words.every((word) => text.includes(word)); });
  // What begins with the words as they were typed comes first: "stop everything" is not "stop this chat and everything under it".
  const typed = asked.trim().toLowerCase(), begins = (one: Line) => typed !== "" && one[0].toLowerCase().startsWith(typed), found = fits.some(begins) ? [...fits.filter(begins), ...fits.filter((one) => !begins(one))] : fits;
  const shown = found.slice(0, 60);
  const close = () => {
    set({ palette: false, among: null });
    wayBack();
  };
  const run = (one: (typeof all)[number] | undefined) => {
    if (one === undefined) return;
    close();
    one[2]();
    // What had the keyboard may be gone with it (Close this pane, Tile all).
    setTimeout(() => { if (document.activeElement === document.body && !get().dialog) wayBack(); }, 200);
  };
  useEffect(() => { list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }); }, [at]);
  return (
    <div className="w-scrim" onPointerDown={(event) => event.target === event.currentTarget && close()}>
      <div className="w-palette" role="dialog" aria-modal="true" aria-label={step?.ask ?? NAMES[String(s.among)] ?? "Do anything"}>
        <label><Search aria-hidden="true" />
          <input
            // eslint-disable-next-line jsx-a11y/no-autofocus
            autoFocus role="combobox" aria-expanded="true" aria-controls="w-found" aria-activedescendant={`w-found-${at}`} aria-label={step?.ask ?? NAMES[String(s.among)] ?? "Do anything"} placeholder={step?.ask ?? NAMES[String(s.among)] ?? "Do or find anything"} value={asked}
            onChange={(event) => { setAsked(event.target.value); setAt(0); }}
            onKeyDown={(event) => {
              if (event.key === "Escape") return close();
              if (event.key === "Tab") return event.preventDefault();
              if (event.key === "Enter") { event.preventDefault(); return run(shown[at]); }
              const to = { ArrowDown: 1, ArrowUp: -1 }[event.key];
              if (to === undefined) return undefined;
              event.preventDefault();
              return setAt((at + to + shown.length) % Math.max(1, shown.length));
            }}
          />
        </label>
        <div role="listbox" id="w-found" aria-label="Found" ref={list}>
          {shown.map((one, n) => (
            <div key={n} id={`w-found-${n}`} role="option" aria-selected={n === at} onPointerMove={() => n !== at && setAt(n)} onClick={() => run(one)}>{one[3] && <Lead chat={one[3]} />}<span dir="auto">{one[0]}</span>{one[3]?.from && s.chats[one[3].from] && <small dir="auto">{s.chats[one[3].from].ws === one[3].ws ? "under" : "for"} {called(s.chats[one[3].from], s.wrote)}</small>}<span>{one[3] ? [SAID[one[3].state], one[1]].filter(Boolean).join(", ") : one[1]}</span></div>
          ))}
          {found.length > shown.length && <p className="w-found-more" role="status">{found.length - shown.length} more. Another word shows fewer.</p>}
          {shown.length === 0 && <p className="w-empty">{step?.typed ? "Type its key." : "Nothing is called that."}</p>}
        </div>
      </div>
    </div>
  );
}
