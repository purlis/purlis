// PROTOTYPE (#10909), throwaway: never merged. A list with a page, as one part, in a pane: Saving and Skill studio.
// Two columns stand where the pane has 640 px: the list 224, the page the rest. Under that the list goes first, alone, and a
// press opens the page over it with a way back. The pane decides, not the window, so it holds in a split too.
import { sized } from "../one/still";
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ChevronLeft, ChevronRight, TriangleAlert } from "lucide-react";
import { Button, IconButton } from "../../src/ui/button/Button";
import { List, ListRow } from "../../src/ui/list/List";
import { RowLabel, RowTrail } from "../../src/ui/list/Row";
import { get, say, set } from "./store";
import { useAll } from "./ui";
import { Placed } from "../one/placed";
import { More } from "./ui";
import { groupsOf, way } from "../one/ways";
import { standOf } from "../one/stands";

type Item = { id: string; name: string; says: string; needs?: boolean };
const BOTH = 640;
export function ListPage({ label, items, first, at = false, page }: { label: string; items: Item[]; first: string; /** One of them was pressed elsewhere: its page is there at once. */ at?: boolean; page: (id: string) => ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const [both, setBoth] = useState(true);
  const [on, setOn] = useState(first);
  const [inPage, setIn] = useState(at);
  useLayoutEffect(() => {
    const look = () => setBoth(box.current!.clientWidth >= BOTH);
    look();
    const seen = sized(look);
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
export function Saving() {
  const s = useAll();
  return s.first || s.saved ? <Stands /> : <ToDecide />;
}
/** A project that went out: where it is and who can read it stands here, and is no dialog of its own (67.16). */
function Stands() {
  const to = standOf(useAll());
  return <div className="pg-text"><h3>{to.title}</h3><p>{to.says}</p><p>Nothing waits to be saved.</p></div>;
}
function ToDecide() {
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
Object.assign(SKILLS, {
  "Explain a repo": { says: "Never started", what: "Walks a person through a repo: what is where, and how it runs.", when: "A person asks to explain or tour a repo.", facts: [["Started when it should", "Not tested"], ["Used by", "Nobody yet"]] },
  "Plan a migration": { says: "Started once", what: "Writes the steps of a move, and how to go back from each.", when: "A person asks to plan a move of data or code.", facts: [["Started when it should", "7 of 10"], ["Started when it should not", "0 of 8"], ["Used by", "builder"]] },
  "Take before and after pictures": { says: "Never started", what: "Takes the same page before a change and after it.", when: "A change is one that people see.", facts: [["Started when it should", "Not tested"], ["Used by", "Nobody yet"]] },
});
const GETS = "How chats get them";
export const Studio = () => {
  const { hidden, skill } = useAll();
  const [tests, setTests] = useState<Record<string, "now" | "done">>({});
  const test = (id: string) => { setTests((was) => ({ ...was, [id]: "now" })); say(`Testing: ${id}`); setTimeout(() => { setTests((was) => ({ ...was, [id]: "done" })); say(`Tested: ${id}`); }, 2600); };
  return (
  <ListPage
    key={skill} label="Skills" first={skill ?? "Tidy the memory"} at={skill !== undefined}
    items={[...Object.entries(SKILLS).filter(([id]) => !hidden.includes(id)).map(([id, one]) => ({ id, name: id, says: hidden.includes(`deprecated:${id}`) ? "Deprecated" : one.says })), { id: GETS, name: GETS, says: "24 listed, 6 hidden" }]}
    page={(id) => {
      if (id === GETS) return <><h3>Claude Code's skill budget</h3><Placed row={134} lines said="Changed. New chats get it; open chats offer a restart once." /><h3>The router</h3><Placed row={135} lines said="Changed. It is asked at a chat's start." /></>;
      const one = SKILLS[id];
      return (
        <>
          <p>{one.what}</p>
          <h3>Starts when</h3><p>{one.when}</p>
          <h3>{tests[id] === "done" ? "Its last test, just now" : "Its last test"}</h3>
          <dl className="pg-sheet">{one.facts.map(([name, says]) => <div key={name} className="pg-fact"><dt>{name}</dt><dd>{says}</dd></div>)}</dl>
          <div className="lp-acts"><Button size="sm" pending={tests[id] === "now"} pendingSays="Testing" onPress={() => test(id)}>Test again</Button><Button size="sm" variant="ghost" onPress={() => way.go(24)}>Improve it in a chat</Button><More label={`More for ${id}`} groups={groupsOf("skill", { name: id })} /></div>
          <h3>Who looks after it</h3><Placed key={id} row={130} lines said="Saved. People see it here." />
        </>
      );
    }}
  />
  );
};

// ---- The versions of a page that was made, beside the page itself (142) ------------------------------------------------
const VERSIONS: Record<string, { says: string; rows: [string, string][]; changed: string }> = {
  "Now": { says: "Regenerated today at 14:02", rows: [["Baskets kept", "1,204"], ["Lost at a reload", "3"], ["Kept a week", "88%"]], changed: "" },
  "Today at 09:15": { says: "3 other numbers than now", rows: [["Baskets kept", "1,180"], ["Lost at a reload", "41"], ["Kept a week", "71%"]], changed: "3 other numbers than now" },
  "Yesterday": { says: "One row less than now, 2 other numbers", rows: [["Baskets kept", "1,180"], ["Lost at a reload", "41"]], changed: "One row less than now, 2 other numbers" },
};
export const Versions = () => (
  <ListPage
    label="Versions of Basket report" first="Now" items={Object.entries(VERSIONS).map(([id, one]) => ({ id, name: id, says: one.says }))}
    page={(id) => {
      const one = VERSIONS[id];
      return (
        <>
          <p>{id === "Now" ? "This is what people see." : `${one.changed}.`}</p>
          <dl className="pg-sheet">{one.rows.map(([name, says]) => <div key={name} className="pg-fact"><dt>{name}</dt><dd>{says}</dd></div>)}</dl>
          {id !== "Now" && <div className="lp-acts"><Button size="sm" onPress={() => say(`Basket report shows ${id}`)}>Show this version</Button></div>}
          <p>purlis keeps your last 20 on this machine, never in the project. Earlier pages come from the project's saved history.</p>
        </>
      );
    }}
  />
);
export function SaveNow() {
  const { kept } = useAll();
  return <Button size="sm" variant="primary" unavailable={kept === null} tooltip={kept === null ? "Decide prices.md first" : undefined} onPress={() => { if (kept) say(`Saved ${FILES.length} files`); }}>Save</Button>;
}
