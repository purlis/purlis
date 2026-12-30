// PROTOTYPE (#10905), throwaway: never merged. Every state of a row, in every list, D as it was beside
// A, B and C: `window.html?v=d&sheet=1`. The states are laid on by attribute, as React Aria writes them.
import { useLayoutEffect, useRef, type ReactNode } from "react";
import {
  Archive, Bell, BookMarked, Brain, Drama, FileText, FolderGit2, FolderTree, GitBranch, GraduationCap, Hand, History, IdCard, ListTodo, Logs, MessageSquare, Palette, Puzzle, ScrollText, Search, SlidersHorizontal, Sparkles, Users, Wrench,
} from "lucide-react";
import { CalmTree, Mark, type Node } from "../calm/parts";
import { List, ListRow } from "../../src/ui/list/List";
import { RowLabel, RowLead, RowTrail } from "../../src/ui/list/Row";
import { PanePicture, pickOf } from "./pick";
import type { Pane } from "./store";
import { useLook, Pick } from "./ui";
import type { Choices } from "./versions";

const COLUMNS = [["was", "D as it was"], ["a", "A Hugs the item"], ["b", "B Name and ring"], ["c", "C The pane's own piece"]] as const;
const LONG = "First-run screens for people who arrive from an invitation link";
const TWO_PANES: Pane = { kind: "split", dir: "row", share: 0.5, a: { kind: "chat", id: "front" }, b: { kind: "chat", id: "x" } };
/** One family, four deep. */
const family = (deep: boolean): Node[] => [{
  id: "one", name: deep ? "Fix the rounding on split invoices" : LONG, who: "analyst", state: "working", fact: deep ? undefined : "No sandbox",
  under: [{ id: "two", name: "Write the failing test first", who: "writer", state: "needs", under: [{ id: "three", name: "List the call sites", who: "devops", state: "idle",
    under: [{ id: "four", name: deep ? LONG : "Second reading", who: "reviewer", state: deep ? "failed" : "working", fact: deep ? "No sandbox" : undefined }] }] }],
}];
const ALL = new Set(["one", "two", "three", "four", "src", "src/basket", "src/basket/old"]);
const SELECTED = { "aria-current": "true", "data-selected": "true" };
const STATES: [string, Record<string, string>, boolean?][] = [
  ["Selected", SELECTED],
  ["Hovered", { "data-hovered": "true" }],
  ["Pressed", { "data-hovered": "true", "data-pressed": "true" }],
  ["Selected and hovered", { ...SELECTED, "data-hovered": "true" }],
  ["Keyboard on it", { "data-focus-visible": "true" }],
  ["Selected, keyboard on it", { ...SELECTED, "data-focus-visible": "true" }],
  ["Selected, keyboard elsewhere", SELECTED, true],
  ["Open in another pane", {}],
];
/** Lays attributes on the rows it names, after every draw. */
function Laid({ on, away, view = "chats", children }: { on: Record<string, Record<string, string>>; away?: boolean; view?: string; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const lay = () => {
      for (const [id, all] of Object.entries(on))
        for (const row of box.current?.querySelectorAll(`[data-row="${id}"]`) ?? [])
          for (const [name, value] of Object.entries(all)) if (row.getAttribute(name) !== value) row.setAttribute(name, value);
    };
    lay();
    const at = setInterval(lay, 200);
    return () => clearInterval(at);
  });
  return <div ref={box} className="w-cell" data-away={away || undefined}><div className="w-view" data-view={view}>{children}</div></div>;
}
const none = () => undefined;
const page = <FileText aria-hidden="true" />;

export function Sheet() {
  const { theme, choices } = useLook();
  const tree = (label: string, nodes: Node[], files = false) => (
    <CalmTree label={label} theme={theme} files={files} hand={!files} acts={files ? undefined : ["Stop"]} open={ALL} onFold={none} onOpen={none} nodes={nodes} />
  );
  const parts: (readonly [string, ReactNode])[] = [
    ["Depth 1, long name, a mark at the end", <Laid key="1" on={{ one: SELECTED }}>{tree("Depth 1", family(false))}</Laid>],
    ["Depth 4, long name, a mark at the end; depth 2 hovered", <Laid key="4" on={{ four: SELECTED, two: { "data-hovered": "true" } }}>{tree("Depth 4", family(true))}</Laid>],
    ...STATES.map(([says, laid, away]) => [says, (
      <Laid key={says} on={{ s: laid }} away={away}>
        {tree(says, [{ id: "s", name: LONG, who: "analyst", state: "working", beside: says === "Open in another pane" ? <PanePicture tree={TWO_PANES} id="x" /> : undefined }])}
      </Laid>
    )] as const),
    ["Files, depth 4; the one below hovered", (
      <Laid key="f" view="explorer" on={{ keep: SELECTED, price: { "data-hovered": "true" } }}>
        {tree("Files", [{ id: "src", name: "src", under: [{ id: "src/basket", name: "basket", under: [{ id: "src/basket/old", name: "old", under: [
          { id: "keep", name: "keep-on-this-device-for-30-days.ts", icon: page, fact: "changed" }, { id: "price", name: "price.ts", icon: page },
        ] }] }] }], true)}
      </Laid>
    )],
    ["Files, depth 1", <Laid key="f1" view="explorer" on={{ "package.json": SELECTED }}>{tree("Files at the top", ["package.json", "README.md"].map((one) => ({ id: one, name: one, icon: page })), true)}</Laid>],
    ["Log", (
      <Laid key="u" on={{ u1: SELECTED }}>
        <List aria-label="Log">
          {([["u1", "Move the search index to the new shards", "Done: 38 tests pass", "ended"], ["u2", "Address form", "Its tests fail", "failed"]] as const).map(([id, name, says, state]) => (
            <ListRow key={id} id={id} textValue={name} data-row={id} data-two="">
              <RowLead><Mark who="builder" state={state} theme={theme} /></RowLead>
              <RowLabel><span className="w-first">{name}</span><span className="w-second">{says}</span></RowLabel>
              <RowTrail>12 min</RowTrail>
            </ListRow>
          ))}
        </List>
      </Laid>
    )],
    ["Search results", (
      <Laid key="h" on={{ h1: SELECTED }}>
        <List aria-label="Found">
          {[["h1", "const kept = read(device);"], ["h2", "if (kept.version < VERSION)"]].map(([id, line]) => (
            <ListRow key={id} id={id} textValue={line} data-row={id} data-two="">
              <RowLabel><span className="w-first"><span className="calm-mono">{line}</span></span><span className="w-second">src/basket/keep.ts</span></RowLabel>
            </ListRow>
          ))}
        </List>
      </Laid>
    )],
    ["A choice of three", <div key="p" className="w-line w-scopes">{["You", "Project", "Workspace"].map((one, at) => <Pick key={one} on={at === 1} says={one} act={() => undefined} />)}</div>],
    ["Settings' side list", (
      <Laid key="g" on={{ g2: SELECTED }}>
        <div className="w-settings">
          <List aria-label="Settings">
            {([["g1", "General", SlidersHorizontal], ["g2", "Appearance", Palette], ["g3", "Notifications", Bell], ["g4", "Personas", Users]] as const).map(([id, name, Drawn]) => (
              <ListRow key={id} id={id} textValue={name} data-row={id}><RowLead><Drawn aria-hidden="true" /></RowLead><RowLabel>{name}</RowLabel></ListRow>
            ))}
          </List>
        </div>
      </Laid>
    )],
  ];
  return (
    <div className="w-sheet"><div className="w-sheet-in" role="main">
      <span />{COLUMNS.map(([key, says]) => <h2 key={key}>{says}</h2>)}
      {parts.map(([says, drawn]) => [
        <h3 key={says}>{says}</h3>,
        ...COLUMNS.map(([key]) => (
          <div key={`${says}${key}`} className="w-window" data-frame="lifted" data-two="" data-work="none" data-marks="out" data-sheet={key} data-says-it={says} {...(key === "was" ? {} : pickOf({ ...choices, pick: key } as Choices))}>{drawn}</div>
        )),
      ])}
    </div></div>
  );
}

/** `?sheet=signs`: every icon of the rail in a row, with what else it could be. */
const SIGNS: [string, string, [string, typeof Bell][]][] = [
  ["Chats", "Messages. Kept", [["MessageSquare", MessageSquare]]],
  ["Explorer", "Files in folders. Kept", [["FolderTree", FolderTree]]],
  ["Search", "Search. Kept", [["Search", Search]]],
  ["Repos", "Branches, to who knows git. Kept", [["GitBranch", GitBranch], ["FolderGit2", FolderGit2]]],
  ["Skills", "Something made by AI. In doubt", [["Sparkles", Sparkles], ["GraduationCap", GraduationCap], ["Puzzle", Puzzle], ["Wrench", Wrench]]],
  ["Asks", "Stop, or wait: it needs you. Kept", [["Hand", Hand]]],
  ["Log", "What happened before", [["History", History], ["Logs", Logs], ["ScrollText", ScrollText]]],
  ["Notices", "Something to know. Kept, and only here", [["Bell", Bell]]],
  ["Memory", "Things put away. In doubt", [["Archive", Archive], ["Brain", Brain], ["BookMarked", BookMarked]]],
  ["Todos", "A list to tick. Kept", [["ListTodo", ListTodo]]],
  ["Personas", "People, a team. Close enough", [["Users", Users], ["IdCard", IdCard], ["Drama", Drama]]],
];
export function Signs() {
  return (
    <div className="w-sheet"><div className="w-signs" role="main">
      <p className="w-signs-row">{SIGNS.map(([name, , [[, Drawn]]]) => <Drawn key={name} aria-label={name} />)}</p>
      <p className="w-signs-row">{SIGNS.map(([name, , all]) => { const Drawn = (all.find(([says]) => ["GraduationCap", "Brain"].includes(says)) ?? all[0])[1]; return <Drawn key={name} aria-label={name} />; })}</p>
      {SIGNS.map(([name, guess, all]) => (
        <div key={name}><b>{name}</b><span>{guess}</span>{all.map(([says, Drawn], at) => <span key={says} data-first={at === 0 || undefined}><Drawn aria-hidden="true" />{says}</span>)}</div>
      ))}
    </div></div>
  );
}
