// PROTOTYPE (#10913), throwaway: never merged. The few parts #10900 adds to the app's families.
// Buttons, fields, selects, switches and menus have no part here: use the app's own from `src/ui`
// under `[data-calm]`, and `calm.css` draws them.
import { useMemo, type CSSProperties, type ReactNode } from "react";
import { Ellipsis } from "lucide-react";
import { Button, IconButton } from "../../src/ui/button/Button";
import { RowLabel, RowLead, RowTrail } from "../../src/ui/list/Row";
import { Menu, MenuItem, MenuTrigger } from "../../src/ui/menu/Menu";
import { Tree, TreeRow, type Key } from "../../src/ui/tree/Tree";
import { initialsOf } from "../../src/PersonaMark";
import type { Theme } from "../../src/theme/theme";
import { tinted } from "./themes";
import { isQuiet, SAID, Shape, type State } from "./Shape";
import { lineStyle, linesOf } from "./lines";

/** Colours a persona gets by itself: never red or orange, which mean something. */
// Not pink: the engine holds an accent apart from danger, and in dark that leaves pink grey.
const OWN = ["purple", "blue", "teal", "green"];
const colourOf = (who: string) => OWN[[...who].reduce((sum, one) => sum + one.charCodeAt(0), 0) % OWN.length];

/** A persona's mark, lit or outlined, with its chat's state in the cut corner. */
export function Mark({ who, state, theme, colour }: { who: string; state?: State; theme: Theme; colour?: string }) {
  return (
    <span className="calm-mark" data-state={state}>
      <span
        className="calm-who"
        data-initials={initialsOf(who)}
        data-short={initialsOf(who)[0]}
        style={tinted(theme, colour ?? colourOf(who), ["accent.base"]) as CSSProperties}
        aria-hidden="true"
      />
      {state !== undefined && <Shape state={state} />}
    </span>
  );
}

/** One row of a tree, as data. */
export type Node = {
  id: string;
  name: string;
  who?: string;
  state?: State;
  /** There is something you have not looked at. */
  news?: boolean;
  /** One fact, as plain words. */
  fact?: string;
  /** A second line, only while there is something to say. */
  second?: { says: string; act?: string; grave?: boolean; go?: () => void };
  /** It is open in another pane: a small picture of where. Only the last round draws it. */
  beside?: ReactNode;
  /** Its context is nearly used up. Only the last round draws it. */
  full?: boolean;
  /** Stands in the mark's place: a file's icon. */
  icon?: ReactNode;
  /** The icon while its rows are shown. */
  iconOpen?: ReactNode;
  under?: Node[];
  /** All under it is over: nothing in it waits for you. */
  over?: boolean;
};

export type CalmTreeProps = {
  label: string;
  nodes: readonly Node[];
  theme: Theme;
  open: ReadonlySet<string>;
  onFold: (open: Set<string>) => void;
  chosen?: string;
  /** A press on the row, or Enter. It never folds. */
  onOpen: (id: string) => void;
  /** The state in the mark's corner (the rule), or at the row's end. */
  stateAt?: "mark" | "end";
  chevron?: "hover" | "always";
  /** Files: the chevron in front, 24 high, straight lines. */
  files?: boolean;
  /** ⋯'s rows; none draws no ⋯. */
  acts?: readonly string[];
  onAct?: (act: string, id: string) => void;
  /** Other rows in ⋯ for one row, such as a group's; `undefined` leaves it `acts`. */
  actsFor?: (id: string) => readonly string[] | undefined;
  /** Only the rows in sight are drawn. The tree then needs a height of its own. */
  inPart?: boolean;
  /** A folded row with something that waits says a hand and how many wait, never all it holds. */
  hand?: boolean;
  /** What waits under a folded row: since when, and the way to it. */
  waitsFor?: (ids: string[]) => { says: string; go: () => void } | undefined;
  className?: string;
};

const count = (node: Node): number => (node.under ?? []).reduce((sum, one) => sum + Number(!one.over) + count(one), 0);
/** The loudest state under a folded row, where it needs you: it must not hide. */
const LOUD: readonly State[] = ["needs", "stuck", "failed"];
function loudest(node: Node): State | undefined {
  const all: State[] = [];
  const walk = (one: Node) => (one.under ?? []).forEach((below) => (below.state && all.push(below.state), walk(below)));
  walk(node);
  return LOUD.find((one) => all.includes(one));
}

const LOUDEST = (state: State | undefined) => state !== undefined && LOUD.includes(state);
/** How many under it wait for you. */
const waits = (node: Node): number => node.over ? 0 : (node.under ?? []).reduce((sum, one) => sum + Number(one.state === "needs") + waits(one), 0);
const failed = (node: Node): number => node.over ? 0 : (node.under ?? []).reduce((sum, one) => sum + Number(LOUDEST(one.state) && one.state !== "needs") + failed(one), 0);
const asking = (node: Node): string[] => (node.under ?? []).flatMap((one) => [...(one.state === "needs" ? [one.id] : []), ...asking(one)]);

/** The rows of a tree on the app's own `Tree`, so its keys are the window's. */
export function CalmTree({
  label, nodes, theme, open, onFold, chosen, onOpen, stateAt = "mark", chevron = "hover",
  files = false, acts, onAct, actsFor, inPart = false, hand = false, waitsFor, className,
}: CalmTreeProps) {
  const lines = useMemo(() => {
    const ids: string[] = [];
    const levels: number[] = [];
    const walk = (list: readonly Node[], level: number) => {
      for (const one of list) {
        ids.push(one.id);
        levels.push(level);
        if (one.under?.length && open.has(one.id)) walk(one.under, level + 1);
      }
    };
    walk(nodes, 0);
    const drawn = linesOf(levels);
    return new Map(ids.map((id, at) => [id, drawn[at]]));
  }, [nodes, open]);

  const row = (node: Node): ReactNode => {
    const line = lines.get(node.id);
    const parent = (node.under?.length ?? 0) > 0;
    const folded = parent && !open.has(node.id);
    const waiting = hand && folded ? waits(node) : 0;
    const wrong = hand && folded && waiting === 0 ? failed(node) : 0;
    const asked = waiting > 0 ? waitsFor?.(asking(node)) : undefined;
    const below = hand ? (waiting > 0 ? "needs" as const : wrong > 0 ? loudest(node) : undefined) : folded && !files ? loudest(node) : undefined;
    const said = [node.who, node.state && SAID[node.state], node.news && "to read", below && (hand ? (waiting > 0 ? `${waiting} under it ${waiting === 1 ? "waits" : "wait"} for you` : `${wrong} under it went wrong`) : `${SAID[below]} below`), node.beside !== undefined && "open in another pane", node.full && "context nearly used up", node.fact].filter(Boolean).join(", ");
    return (
      <TreeRow
        key={node.id}
        id={node.id}
        textValue={node.name}
        description={said}
        current={chosen === node.id}
        onAction={() => onOpen(node.id)}
        style={line && lineStyle(line)}
        data-row={node.id}
        data-two={node.second ? "" : undefined}
        data-turn={line && line.drawn > 0 ? "" : undefined}
        data-quiet={(isQuiet(node.state) && !node.news) || undefined}
        data-news={node.news || undefined}
        data-below={below}
        data-waits={hand ? waiting + Number(node.state === "needs") : undefined}
        data-state-end={(stateAt === "end" && node.state !== undefined) || undefined}
        content={
          <>
            {(node.who !== undefined || node.icon !== undefined) && (
              <RowLead>
                {node.who === undefined ? ((parent && !folded && node.iconOpen) || node.icon) : (
                  <Mark who={node.who} state={stateAt === "mark" ? node.state : undefined} theme={theme} />
                )}
              </RowLead>
            )}
            <RowLabel>{node.second ? (
              <>
                <span className="calm-line-1">{node.name}</span>
                <span className="calm-line-2" data-grave={node.second.grave || undefined}>{node.second.says}{node.second.act && <> <button type="button" tabIndex={-1} onPointerDown={(event) => event.stopPropagation()} onClick={(event) => { event.stopPropagation(); node.second!.go?.(); }}>{node.second.act}</button></>}</span>
              </>
            ) : node.name}</RowLabel>
            {/* No column where there is nothing to say: the name takes it. */}
            {((folded && !files) || node.fact !== undefined || node.beside !== undefined || node.full || (stateAt === "end" && node.state !== undefined)) && (
            <RowTrail>
              {node.beside !== undefined && <span className="calm-beside">{node.beside}</span>}
              {node.full && <span className="calm-beside calm-full"><svg viewBox="0 0 14 14" aria-hidden="true"><circle cx="7" cy="7" r="5.75" fill="none" stroke="currentColor" strokeWidth="1.5" /><path d="M7 7V3.500A3.500 3.500 0 1 1 3.500 7z" fill="currentColor" /></svg></span>}
              {folded && !files ? asked ? (
                <Button size="sm" variant="ghost" className="calm-asked" excludeFromTabOrder aria-label={`Waits for you${asked.says && `, ${asked.says}`}. Go to the ask`} onPress={asked.go}><Shape state="needs" alone /><span className="calm-since">{asked.says}</span></Button>
              ) : (
                <>
                  {below && <Shape state={below} alone />}
                  <span>{waiting || wrong || count(node)}<span className="sr-only"> under it</span></span>
                </>
              ) : (
                node.fact !== undefined && <span className="calm-fact">{node.fact}</span>
              )}
              {stateAt === "end" && node.state !== undefined && <Shape state={node.state} alone />}
            </RowTrail>
            )}
            {acts !== undefined && (
              <span className="calm-more">
                <MenuTrigger>
                  <IconButton size="sm" variant="ghost" excludeFromTabOrder aria-label={`More for ${node.name}`} icon={<Ellipsis aria-hidden="true" />} />
                  <Menu aria-label={`More for ${node.name}`} onAction={(key) => onAct?.(String(key), node.id)}>
                    {(actsFor?.(node.id) ?? acts).map((one) => <MenuItem key={one} id={one}>{one}</MenuItem>)}
                  </Menu>
                </MenuTrigger>
              </span>
            )}
          </>
        }
      >
        {node.under?.map(row)}
      </TreeRow>
    );
  };

  return (
    <div data-calm-own="" data-files={files ? "" : undefined} data-chevron={chevron} style={{ display: "contents" }}>
      <Tree
        aria-label={label}
        twist={files ? "lead" : "trail"}
        className={className}
        drawnInPart={inPart}
        expandedKeys={open}
        onExpandedChange={(keys: Set<Key>) => onFold(new Set([...keys].map(String)))}
      >
        {nodes.map(row)}
      </Tree>
    </div>
  );
}
