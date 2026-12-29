// PROTOTYPE (#10907), throwaway: never merged. The Asks view, and Updates with the setup inside it,
// for the choice of two views.
import { useEffect, useState } from "react";
import { TriangleAlert } from "lucide-react";
import { List, ListRow } from "../../src/ui/list/List";
import { RowLabel, RowLead, RowTrail } from "../../src/ui/list/Row";
import { Button } from "../../src/ui/button/Button";
import { Mark } from "../calm/parts";
import { noticesIn, updatesIn } from "../whole/data";
import { openChat, set, wsOf, type Scope } from "../whole/store";
import { More, Pick, useAll, useLook, type Group } from "../whole/ui";
import { AskList } from "./AskList";
import { belongs, inScope, put, q, useQ } from "./queue";

const SCOPES: [Scope, string][] = [["chat", "In view"], ["workspace", "Workspace"], ["project", "Project"]];
export function Asks({ groups = [] }: { groups?: Group[] }) {
  const s = useAll();
  const all = useQ();
  const here = inScope(all.asks, s, all.scope);
  const every = inScope(all.asks, s, "project");
  const overs = all.ended.filter((one) => one.how === "over" && belongs(one.ask, s, "project"));
  return (
    <>
      <header className="w-head">
        <h2>Asks{every.length > 0 && <span>{every.length}</span>}</h2>
        <More label="More for Asks" groups={[{ rows: [{ id: "quiet", says: s.quiet ? "End Quiet" : "Quiet for an hour", act: () => set({ quiet: !s.quiet }) }] }, ...groups]} />
      </header>
      <div className="w-line w-scopes" role="group" aria-label="Whose asks">
        {SCOPES.map(([scope, says]) => <Pick key={scope} on={all.scope === scope} says={says} act={() => put({ scope })} />)}
      </div>
      {s.quiet && <div className="w-quiet"><span>Quiet: nothing hops or sounds</span><Button size="sm" onPress={() => set({ quiet: false })}>End</Button></div>}
      <AskList key={`${s.project} ${all.scope} ${all.scope === "project" ? "" : wsOf(s)}`} from="asks" asks={here} overs={overs} rest={every.length - here.length} onRest={() => put({ scope: "project" })} />
    </>
  );
}

/** Two views instead of three: the setup is a group on top of Updates, which Dismiss all spares. */
export function UpdatesWithSetup() {
  const s = useAll();
  const { theme } = useLook();
  const [gone, setGone] = useState(false);
  const [mended, setMended] = useState<string[]>([]);
  const setup = noticesIn(s.size).filter((one) => one.id !== "n1" && !mended.includes(one.id));
  const rows = updatesIn(s.project, s.size);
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
