// PROTOTYPE (#10907), throwaway: never merged. The Asks view, and Updates with the setup inside it,
// for the choice of two views.
import { useEffect, useState } from "react";
import { ChevronDown, TriangleAlert } from "lucide-react";
import { List, ListRow } from "../../src/ui/list/List";
import { RowLabel, RowLead, RowTrail } from "../../src/ui/list/Row";
import { Button } from "../../src/ui/button/Button";
import { Mark } from "../calm/parts";
import { noticesIn, updatesIn } from "../whole/data";
import { openChat, set, wsOf, type Scope } from "../whole/store";
import { More, Parts, upTo99, useAll, useLook, type Group } from "../whole/ui";
import { AskList } from "./AskList";
import { Left } from "./Card";
import { keyTo } from "./place";
import { belongs, grave, inScope, shownIn, put, q, urgent, useQ } from "./queue";

const SCOPES: [Scope, string][] = [["chat", "In view"], ["workspace", "Workspace"], ["project", "Project"]];
export function Asks({ groups = [] }: { groups?: Group[] }) {
  const s = useAll();
  const all = useQ();
  const here = inScope(all.asks, s, all.scope);
  const every = inScope(all.asks, s, "project"), parts = SCOPES.map(([scope, says]) => [scope, says, shownIn(all.asks, s, scope)] as const), now = parts.find(([scope]) => scope === all.scope)!;
  // The end of the list says what waits beside the chosen view, the workspace first.
  const near = all.scope === "chat" ? inScope(all.asks, s, "workspace").filter((one) => !here.includes(one)).length : 0;
  const overs = all.ended.filter((one) => one.how === "over" && (one.ask.project !== s.project || belongs(one.ask, s, "project")));
  return (
    <>
      <header className="w-head">
        <h2>Asks</h2>
        <Came />
        <More label="More for Asks" groups={[{ rows: [{ id: "quiet", says: s.quiet ? "End Quiet" : "Quiet for an hour", act: () => set({ quiet: !s.quiet }) }] }, ...groups]} />
      </header>
      <div className="w-line w-scopes" data-none={every.length === 0 || undefined}>
        <Parts label="Whose asks" parts={parts} unit={["ask", "asks"]} now={all.scope} choose={(scope) => put({ scope })} />
        <More className="w-scope-menu" label={`Whose asks: ${SCOPES.find(([scope]) => scope === all.scope)![1]}`} icon={<><span>{now[1]}</span>{now[2] > 0 && <small>{upTo99(now[2])}</small>}<ChevronDown aria-hidden="true" /></>} groups={[{ rows: parts.map(([scope, says, n]) => ({ id: scope, says: n > 0 ? `${says}, ${upTo99(n)}` : says, act: () => put({ scope }) })) }]} />
      </div>
      {s.quiet && <div className="w-quiet"><span>Quiet: nothing hops or sounds</span><Button size="sm" onPress={() => set({ quiet: false })}>End</Button></div>}
      <AskList key={`${s.project} ${all.scope} ${all.scope === "project" ? "" : wsOf(s)}`} from="asks" asks={here} overs={overs} rest={near || every.length - here.length} restSays={near ? `${near} waiting in this workspace${every.length - here.length > near ? `, ${every.length - here.length - near} more in this project` : ""}` : undefined} onRest={() => put({ scope: near ? "workspace" : "project" })} />
    </>
  );
}

/** The list does not move under a hand: what comes is said here, and shown when it is pressed. */
function Came() {
  const all = useQ();
  const mine = all.came.flatMap((id) => all.asks.find((one) => one.id === id) ?? []);
  if (mine.length === 0) return null;
  const now = mine.filter((one) => urgent(one));
  const [first] = now.length ? [...now].sort((a, b) => a.until! - b.until!) : [...mine].sort((a, b) => Number(grave(b)) - Number(grave(a)));
  return (
    <button type="button" className="one-came" onClick={() => {
      put((was) => ({ turned: { ...was.turned, [first.id]: true } }));
      keyTo(() => { const card = document.querySelector<HTMLElement>(`[data-view="asks"] [data-ask="${first.id}"]`); card?.scrollIntoView({ block: "nearest" }); return card; });
    }}>{now.length > 0 && <Left until={Math.min(...now.map((one) => one.until!))} />}{now.length > 1 ? `, ${mine.length - 1} more` : mine.length > now.length ? `${now.length ? ", " : ""}${mine.length - now.length} new` : ""}, <b>show</b></button>
  );
}

/** Two views instead of three: the setup is a group on top of Updates, which Dismiss all spares. */
export function UpdatesWithSetup() {
  const s = useAll();
  const { theme } = useLook();
  const [gone, setGone] = useState(false);
  const [mended, setMended] = useState<string[]>([]);
  const setup = noticesIn(s.size).filter((one) => one.id !== "n1" && !mended.includes(one.id));
  const over = Object.values(s.chats).filter((one) => one.project === s.project && one.news && one.from !== undefined && s.chats[one.from] && s.chats[one.from].ws !== one.ws)
    .map((one) => ({ id: `over:${one.id}`, chat: one.id, name: one.name, says: `Finished in ${one.ws}, for ${s.chats[one.from!].name}`, when: "now", wrong: false, read: false }));
  const rows = [...over, ...updatesIn(s.project, s.size)];
  return (
    <>
      <header className="w-head"><h2>Updates</h2><More label="More for Updates" groups={[{ rows: [{ id: "gone", says: "Dismiss all updates", act: () => setGone(true) }] }]} /></header>
      <div className="w-scroll">
        {setup.length > 0 && <h3 className="w-group">Your setup</h3>}
        {setup.length > 0 && (
          <List aria-label="Your setup" onAction={(id) => setMended([...mended, String(id)])}>
            {setup.map((one) => (
              <ListRow key={one.id} id={one.id} textValue={one.subject} data-two="">
                <RowLead><span className="w-icon" data-wrong={one.wrong || undefined}><TriangleAlert aria-hidden="true" /></span></RowLead>
                <RowLabel><span className="w-first">{one.subject}</span><span className="w-second">{one.detail}</span></RowLabel>
              </ListRow>
            ))}
          </List>
        )}
        {!gone && <h3 className="w-group">From your chats</h3>}
        {!gone && (
          <List aria-label="From your chats" onAction={(id) => openChat(rows.find((one) => one.id === id)!.chat)}>
            {rows.map((one) => (
              <ListRow key={one.id} id={one.id} textValue={`${one.name}: ${one.says}`} data-two="" data-news={!one.read || undefined} data-quiet={one.read || undefined}>
                <RowLead><Mark who={s.chats[one.chat]?.who ?? "steward"} state={one.wrong ? "failed" : "ended"} theme={theme} /></RowLead>
                <RowLabel><span className="w-first">{one.name}</span><span className="w-second">{one.says}</span></RowLabel>
                <RowTrail>{one.when}</RowTrail>
              </ListRow>
            ))}
          </List>
        )}
      </div>
    </>
  );
}

/** What is said to a screen reader, once. */
export function Announcer() {
  const { said } = useQ();
  const [now, setNow] = useState("");
  useEffect(() => { setNow(said); const timer = setTimeout(() => q().said === said && setNow(""), 4000); return () => clearTimeout(timer); }, [said]);
  return <p className="sr-only" role="status">{now}</p>;
}
