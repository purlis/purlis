// PROTOTYPE (#10909), throwaway: never merged. A list with a page, as one part, in a pane: Saving and Skill studio.
// Two columns stand where the pane has 640 px: the list 224, the page the rest. Under that the list goes first, alone, and a
// press opens the page over it with a way back. The pane decides, not the window, so it holds in a split too.
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ChevronLeft, ChevronRight, TriangleAlert } from "lucide-react";
import { Button, IconButton } from "../../src/ui/button/Button";
import { List, ListRow } from "../../src/ui/list/List";
import { RowLabel, RowTrail } from "../../src/ui/list/Row";
import { get, say, set } from "./store";
import { useAll } from "./ui";

type Item = { id: string; name: string; says: string; needs?: boolean };
const BOTH = 640;
export function ListPage({ label, items, first, page }: { label: string; items: Item[]; first: string; page: (id: string) => ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const [both, setBoth] = useState(true);
  const [on, setOn] = useState(first);
  const [inPage, setIn] = useState(false);
  useLayoutEffect(() => {
    const look = () => setBoth(box.current!.clientWidth >= BOTH);
    look();
    const seen = new ResizeObserver(look);
    seen.observe(box.current!);
    return () => seen.disconnect();
  }, []);
  const it = items.find((one) => one.id === on) ?? items[0];
  const to = (what: string) => requestAnimationFrame(() => box.current?.querySelector<HTMLElement>(what)?.focus());
  return (
    <div className="lp" ref={box} data-both={both || undefined}>
      {(both || !inPage) && (
        <List aria-label={label} className="lp-list">
          {items.map((one) => (
            <ListRow key={one.id} id={one.id} data-two="" textValue={`${one.name}, ${one.says}`} current={both && one.id === it.id ? "true" : undefined} onAction={() => { setOn(one.id); setIn(true); if (!both) to("h2"); }}>
              <RowLabel><span className="lp-two"><span>{one.name}</span><small>{one.needs && <TriangleAlert aria-hidden="true" />}{one.says}</small></span></RowLabel>
              {!both && <RowTrail><ChevronRight aria-hidden="true" /></RowTrail>}
            </ListRow>
          ))}
        </List>
      )}
      {(both || inPage) && (
        <section className="lp-page w-scroll" aria-label={it.name}>
          <header>
            {!both && <IconButton size="sm" variant="ghost" aria-label={`Back to ${label}`} icon={<ChevronLeft aria-hidden="true" />} onPress={() => { setIn(false); to('[role="row"]'); }} />}
            <h2 tabIndex={-1}>{it.name}</h2>
          </header>
          {page(it.id)}
        </section>
      )}
    </div>
  );
}

// ---- Saving -----------------------------------------------------------------------------------------------------
const FILES: [string, string, string, string[]][] = [
  ["prices", "prices.md", "Memory of steward", []],
  ["basket", "basket.md", "Memory", ["+ Baskets are kept for 30 days."]],
  ["steward", "persona.md", "Persona steward", ["- Answers in long texts.", "+ Answers short."]],
  ["session", "2026-12-30.md", "Session record", ["+ The basket survives a reload."]],
  ["review", "review/SKILL.md", "Skill", ["+ Read the tests first."]],
];
const MINE = "Prices are rounded half to even.", THEIRS = "Prices are rounded half up since November.";
const KEPT: Record<string, string> = { mine: "Yours is kept", theirs: "The other is kept", both: "Both are kept" };
export const toDecide = () => get().kept === null;
export function Saving() {
  const { kept } = useAll();
  const keep = (how: string) => { const before = { kept: get().kept }; set({ kept: how }); say(KEPT[how], before); };
  return (
    <ListPage
      label="What is saved" first="prices"
      items={FILES.map(([id, name, says]) => ({ id, name, says: id === "prices" ? (kept ? KEPT[kept] : "Changed in two places") : says, needs: id === "prices" && !kept }))}
      page={(id) => id === "prices" ? (
        <>
          <p>This memory was changed here and on another machine. Choose what is saved.</p>
          <div className="lp-sides">
            {([["mine", "Yours, 5 min ago", MINE], ["theirs", "From another machine, yesterday", THEIRS]] as const).map(([how, from, says]) => (
              <article key={how} data-on={kept === how || kept === "both" || undefined}><h3>{from}</h3><p>{says}</p><Button size="sm" aria-pressed={kept === how} onPress={() => keep(how)}>{how === "mine" ? "Keep yours" : "Keep the other"}</Button></article>
            ))}
          </div>
          <Button size="sm" variant="ghost" aria-pressed={kept === "both"} onPress={() => keep("both")}>Keep both, one under the other</Button>
        </>
      ) : <ol className="pg-code">{FILES.find(([one]) => one === id)![3].map((line) => <li key={line} data-is={line.startsWith("+") ? "new" : "gone"}><i /><b>{line[0]}</b><code>{line.slice(2)}</code></li>)}</ol>}
    />
  );
}

// ---- Skill studio ---------------------------------------------------------------------------------------------
const SKILLS: Record<string, { says: string; what: string; when: string; facts: [string, string][] }> = {
  "Review a pull request": { says: "Started 14 times", what: "Reads a change against what was asked, and says what is wrong, worst first.", when: "A person asks to review a branch or a pull request.", facts: [["Started when it should", "9 of 10"], ["Started when it should not", "0 of 8"], ["Used by", "steward, reviewer"]] },
  "Tidy the memory": { says: "Started 3 times", what: "Finds what is said twice and what is no longer true. Removes nothing without a yes.", when: "A person asks to tidy or prune the memory.", facts: [["Started when it should", "6 of 10"], ["Started when it should not", "1 of 8"], ["Used by", "steward"]] },
  "Write release notes": { says: "Never started", what: "Turns merged changes into notes a person reads.", when: "A person asks what a version brought.", facts: [["Started when it should", "Not tested"], ["Used by", "Nobody yet"]] },
};
export const Studio = () => (
  <ListPage
    label="Skills" first="Tidy the memory"
    items={Object.entries(SKILLS).map(([id, one]) => ({ id, name: id, says: one.says }))}
    page={(id) => {
      const one = SKILLS[id];
      return (
        <>
          <p>{one.what}</p>
          <h3>Starts when</h3><p>{one.when}</p>
          <h3>Its last test</h3>
          <dl className="pg-sheet">{one.facts.map(([name, says]) => <div key={name} className="pg-fact"><dt>{name}</dt><dd>{says}</dd></div>)}</dl>
          <div className="lp-acts"><Button size="sm" onPress={() => say(`Testing: ${id}`)}>Test again</Button><Button size="sm" variant="ghost" onPress={() => say("A chat would open with the skill")}>Improve it in a chat</Button></div>
        </>
      );
    }}
  />
);
export const savingFacts = () => [`${FILES.length} files`, toDecide() ? "1 to decide before it can be saved" : "Nothing to decide"];
export const skillFacts = () => [`${Object.keys(SKILLS).length} skills`, "1 never started"];
export function SaveNow() {
  const { kept } = useAll();
  return <Button size="sm" variant="primary" unavailable={kept === null} tooltip={kept === null ? "Decide prices.md first" : undefined} onPress={() => { if (kept) say(`Saved ${FILES.length} files`); }}>Save</Button>;
}
