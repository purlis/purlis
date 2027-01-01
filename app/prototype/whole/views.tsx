// PROTOTYPE (#10905), throwaway: never merged. The views of both side columns.
import { vaultNow } from "./things";
import { VAULTS } from "./texts";
import { noRemote } from "./folder";
import { isFolder } from "./folder";
import { cutFor } from "./data";
import { askFor, startWith } from "./dialogs";
import { Shape, type State } from "../calm/Shape";
import { mainSays } from "../one/onlyhere";
import { Component, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { Archive, ArrowLeft, Bell, Book, Brain, Check, FileText, Folder, FolderOpen, FolderTree, GitBranch, GraduationCap, Hand, History, House, KeyRound, ListTodo, MessageSquare, NotebookText, Plus, Search, Sparkles, TriangleAlert, Users, CloudOff } from "lucide-react";
import { PERSONAS, PROJECTS, vaults } from "../world";
import { CalmTree, Mark, type Node } from "../calm/parts";
import { newFile, useFiles } from "../one/homes";
import { Button } from "../../src/ui/button/Button";
import { TextField } from "../../src/ui/field/Field";
import { List, ListRow } from "../../src/ui/list/List";
import { RowLabel, RowLead, RowTrail } from "../../src/ui/list/Row";
import { Menu, MenuItem, MenuTrigger } from "../../src/ui/menu/Menu";
import { Checkbox } from "../../src/ui/choice/Checkbox";
import { Radio, RadioGroup } from "../../src/ui/choice/Radio";
import { modalOf } from "../one/shapes";
import { menuAct, menuFor } from "./moves";
import { madeIn } from "./startat";
import { markOf, pieceBranches, rowSays } from "./finished";
import { BRANCHES, DAYS, FILES, ROOT_FILES, memoriesIn, noticesIn, sessionsIn, SKILLS, todosIn, updatesIn, type Ask, type File } from "./data";
import { atRoot, get, answer, asksOf, ends, showEnd, frontOf, goAsks, hold, moveView, openChat, saveAgain, say, set, showAsk, waitingAway, wsOf, type Scope, type Side, stopChat, isFork, isMade, listOf, startAs } from "./store";
import { WhoseFiles } from "./place";
import { Result } from "../notices/Panes";
import { Away } from "../one/leaders";
import { useQ } from "../notices/queue";
import { Chats } from "./Chats";
import { Icon, More, useAll, useLook, useSlot, type Group, Parts } from "./ui";
import { manyOn, openPage, tick } from "./pages";
import { Nothing } from "./rests";
import { EVENTS, leftBy, way, groupsOf } from "../one/ways";
import { useHeldRows, useWaits } from "../one/waits";

export type View = { id: string; name: string; side: Side; icon: ReactNode; more?: boolean };
const i = (Drawn: typeof Archive) => <Drawn aria-hidden="true" />;
export const VIEWS: View[] = [
  { id: "chats", name: "Chats", side: "left", icon: i(MessageSquare) },
  { id: "explorer", name: "Explorer", side: "left", icon: i(FolderTree) },
  { id: "search", name: "Search", side: "left", icon: i(Search) },
  { id: "repos", name: "Repos", side: "left", icon: i(GitBranch) },
  { id: "skills", name: "Skills", side: "left", icon: i(Sparkles) },
  { id: "asks", name: "Asks", side: "right", icon: i(Hand) },
  { id: "updates", name: "Updates", side: "right", icon: i(Bell) },
  { id: "notices", name: "Notices", side: "right", icon: i(TriangleAlert) },
  { id: "memory", name: "Memory", side: "right", icon: i(Archive) },
  { id: "todos", name: "Todos", side: "right", icon: i(ListTodo) },
  { id: "personas", name: "Personas", side: "right", icon: i(Users) },
  { id: "sessions", name: "Sessions", side: "right", icon: i(History), more: true },
  { id: "vaults", name: "Vaults", side: "right", icon: i(KeyRound), more: true },
];
/** One sign, one meaning: what ran is a clock running back, the bell is the notices alone, here and in
 *  a pane's head. Memory and Skills are on trial. */
export function signs(one: boolean, tried: boolean) {
  const to = (id: string, name: string, icon: ReactNode) => Object.assign(viewOf(id), { name, icon });
  to("updates", one ? "Log" : "Updates", i(one ? History : Bell));
  to("notices", "Notices", i(one ? Bell : TriangleAlert));
  to("sessions", "Sessions", i(one ? NotebookText : History));
  to("memory", "Memory", i(tried ? Brain : Archive));
  to("skills", "Skills", i(tried ? GraduationCap : Sparkles));
}
export const viewOf = (id: string) => VIEWS.find((one) => one.id === id)!;

/** A workspace made a minute ago has nothing yet, and says what comes there. */
const EMPTY_IN_NEW: Record<string, string> = {
  repos: "No repo yet. Chats change code in the repos you add.", explorer: "No files yet. They come with the first repo.",
  memory: "Nothing is remembered here yet.", todos: "No todos yet.",
};
/** One view in a column, whole or in its lower third. */
/** A view that breaks takes its own part, never the window. */
class Guard extends Component<{ name: string; children: ReactNode }, { broke: boolean }> {
  state = { broke: false };
  static getDerivedStateFromError() { return { broke: true }; }
  render() {
    return this.state.broke ? <section className="w-view" aria-label={this.props.name}><div className="w-empty"><p>{this.props.name} could not be drawn.</p><button type="button" className="w-rest" onClick={() => this.setState({ broke: false })}>Draw it again</button></div></section> : this.props.children;
  }
}
export const ViewIn = (props: { side: Side; id: string; low: boolean }) => <Guard key={props.id} name={viewOf(props.id).name}><ViewInside {...props} /></Guard>;
function ViewInside({ side, id, low }: { side: Side; id: string; low: boolean }) {
  const s = useAll();
  const last = VIEWS.filter((one) => one.side === side && !s.lows[side].includes(one.id)).length < 2;
  const place: Group = ends.on ? {
    rows: [
      ...(low ? [{ id: "up", says: "Move to the upper part", act: () => moveView(side, id, "top") }] : last ? [] : [{ id: "down", says: "Move to the lower part", act: () => moveView(side, id, "low") }]),
      { id: "gone", says: low ? "Fold the lower part" : "Hide this column", act: () => moveView(side, id, "gone") },
    ],
  } : {
    rows: [
      ...(id === "asks" ? [] : low
        ? [{ id: "up", says: "Show on top", act: () => moveView(side, id, "top") }]
        : [{ id: "down", says: "Show below", act: () => moveView(side, id, "low") }]),
      { id: "gone", says: "Close this view", act: () => moveView(side, id, "gone") },
    ],
  };
  const Drawn = DRAWN[id];
  const { bad, first } = useAll();
  const hasRepo = first?.code === "repo" || first?.code === "added";
  const folder = first?.code === "folder", empty = folder && !first.files?.length && !Object.values(s.chats).some((one) => one.here && one.edited);
  // Chats of a workspace made a minute ago may work in a repo already: then it stands there (177 S2).
  const works = Object.values(s.chats).some((one) => one.project === s.project && one.ws === wsOf(s) && one.at && cutFor(one));
  const { asks } = useSlot();
  return (
    <section className="w-view" data-view={id} data-low={low || undefined} aria-label={viewOf(id).name}>
      {id === "asks" && asks ? asks([place]) : folder && (id === "repos" || (id === "explorer" && empty)) ? <><Head name={id === "repos" ? "Versions" : viewOf(id).name} groups={[place]} /><div className="w-empty"><p>{id === "explorer" ? "No files yet. Chats write them here." : s.versions.length === 0 ? "No version yet." : `${s.versions.length} ${s.versions.length === 1 ? "version" : "versions"} of this folder, kept on this Mac.`}</p>{id === "repos" && <Button size="sm" onPress={() => askFor({ is: "versions" })}>Show versions</Button>}</div></> : bad && (id === "memory" || (id === "repos" && !hasRepo && (first || bad.how !== "offline")) || (id === "explorer" && first && !hasRepo && !folder)) ? <><Head name={viewOf(id).name} groups={[place]} /><Nothing of={id === "explorer" ? "repos" : id} bad={bad} /></> : isMade(s) && EMPTY_IN_NEW[id] && !(works && (id === "repos" || id === "explorer")) ? <><Head name={viewOf(id).name} groups={[place]} /><div className="w-empty"><p>{EMPTY_IN_NEW[id]}</p>{id === "repos" && <Button onPress={() => askFor({ is: "repo" })}>Add a repo</Button>}</div></> : <Drawn groups={[place]} low={low} />}
      {listOf(s, s.result) === id && <Result />}
    </section>
  );
}
type Props = { groups: Group[]; low: boolean };
function Head({ name, groups, count, children }: { name: string; groups: Group[]; count?: number; children?: ReactNode }) {
  return (
    <header className="w-head">
      <h2>{name}{count !== undefined && <span>{count}</span>}</h2>
      {(name === "Explorer" || name === "Repos") && <WhoseFiles />}
      {children}
      <More label={`More for ${name}`} groups={groups} />
    </header>
  );
}
const Two = ({ first, second }: { first: ReactNode; second: ReactNode }) => (
  <RowLabel><span className="w-first">{first}</span><span className="w-second">{second}</span></RowLabel>
);

// ---- Asks -------------------------------------------------------------------------------------
const SCOPES: [Scope, string][] = [["chat", "In view"], ["workspace", "Workspace"], ["project", "Project"]];
function Asks({ groups }: Props) {
  const s = useAll();
  const { theme, two } = useLook();
  const here = asksOf(s, s.scope);
  const every = asksOf(s, "project");
  const open = here.find((one) => one.id === s.openAsk) ?? here[0];
  const rest = every.length - here.length;
  return (
    <>
      <Head
        name="Asks" count={every.length || undefined}
        groups={[
          { rows: [
            { id: "quiet", says: s.quiet ? "End Quiet" : "Quiet for an hour", act: () => set({ quiet: !s.quiet }) },
          ] },
          ...groups,
        ]}
      />
      <div className="w-line w-scopes">
        <Parts label="Whose asks" parts={SCOPES} now={s.scope} choose={(scope) => set({ scope, openAsk: null })} />
      </div>
      {s.quiet && <div className="w-quiet"><span>Quiet: nothing hops or sounds</span><Button size="sm" onPress={() => set({ quiet: false })}>End</Button></div>}
      <div className="w-scroll w-cards">
        {here.length === 0 && (two ? <NoAsk every={every.length} /> : <div className="w-empty"><p>Nothing waits here.</p></div>)}
        {here.map((one) => one === open ? <AskCard key={one.id} ask={one} /> : (
          <button type="button" className="w-row" key={one.id} onClick={() => (two ? showAsk(one.id) : set({ openAsk: one.id }))}>
            {one.draw ? <span className="w-icon"><Shape state="needs" alone /></span> : one.kind === "save" ? <span className="w-icon" data-wrong=""><TriangleAlert aria-hidden="true" /></span> : <Mark who={s.chats[one.chat].who} state={two ? s.chats[one.chat].state : "needs"} theme={theme} />}
            <span className="w-two"><span className="w-first">{one.asks}</span><span className="w-second">{one.from ?? s.chats[one.chat]?.name ?? "This project"}</span></span>
            <span className="w-fact">{ageOf(one.age, two)}</span>
          </button>
        ))}
        {rest > 0 && (
          <button type="button" className="w-rest" onClick={() => (two ? showAsk(open?.id ?? null, "project") : set({ scope: "project", openAsk: open?.id ?? null }))}>
            {rest} more in this project<span aria-hidden="true">›</span>
          </button>
        )}
      </div>
      {/* The result, where it was answered, with whose it was. Nothing above it moves. */}
      {two && <div role="status" className="w-answered">{s.answered && <div key={s.answered.at}><b>{s.answered.says}</b><span>{s.answered.name}</span></div>}</div>}
    </>
  );
}
/** An empty scope never says that nothing waits while something does, here or in another project. */
function NoAsk({ every }: { every: number }) {
  const s = useAll();
  const away = waitingAway(s);
  const place = s.scope === "chat" ? "in view" : s.scope === "workspace" ? `in ${wsOf(s)}` : `in ${PROJECTS[s.project]}`;
  if (every === 0 && away.length === 0) return <div className="w-empty"><p>Nothing needs you.</p></div>;
  return (
    <>
      <div className="w-empty"><p>Nothing {every === 0 ? `in ${PROJECTS[s.project]}` : place} needs you.</p></div>
      {every === 0 && away.map(([project, n]) => (
        <button key={project} type="button" className="w-rest" onClick={() => goAsks(project)}>{n} in {PROJECTS[project]}<span aria-hidden="true">›</span></button>
      ))}
    </>
  );
}
/** From an hour up, in hours. */
const ageOf = (age: string, two: boolean) => (two && age.endsWith(" min") && parseInt(age, 10) >= 60 ? `${Math.floor(parseInt(age, 10) / 60)} h` : age);
export const AskCard = (props: { ask: Ask; inPane?: boolean }) => (props.ask.draw ? props.ask.draw() : <ChatAskCard {...props} />);
function ChatAskCard({ ask, inPane = false }: { ask: Ask; inPane?: boolean }) {
  const s = useAll();
  const { theme, two } = useLook();
  const chat = s.chats[ask.chat];
  const [reply, setReply] = useState("");
  const [sure, setSure] = useState(false);
  if (ask.kind === "save") return (
    <article className="w-ask" aria-label={ask.asks}>
      <h3>{ask.asks}</h3>
      <p>{ask.more}</p>
      <div className="w-answers">
        <Button onPress={saveAgain}>Save again</Button>
        <Button variant="ghost" onPress={() => say("GitHub said: main takes only pull requests")}>What it said</Button>
      </div>
    </article>
  );
  return (
    <article className="w-ask" aria-label={ask.asks}>
      <div className="w-asker">
        <button type="button" className="w-from" onClick={() => openChat(chat.id)}><Mark who={chat.who} state={two ? chat.state : undefined} theme={theme} /><span>{chat.name}</span></button>
        <More
          className="w-on-hover" label={`More for ${ask.asks}`}
          groups={[{ rows: [
            { id: "go", says: "Go to its chat", act: () => openChat(chat.id) },
            { id: "snooze", says: "Snooze for an hour", act: () => say("Snoozed for an hour") },
            { id: "stop", says: "Stop the chat", act: () => answer(ask, "Stopped", { inPane, stop: true }) },
          ] }]}
        />
        <span className="w-fact">{ageOf(ask.age, two)}</span>
      </div>
      <h3>{ask.asks}</h3>
      {ask.more && <p>{ask.more}</p>}
      {ask.exact && <code>{ask.exact}</code>}
      {ask.kind === "permission" && (
        <div className="w-answers">
          <Button variant="grants" onPress={() => answer(ask, "Allowed once", { inPane })}>Allow once</Button>
          <Button onPress={() => answer(ask, "Denied", { inPane })}>Deny</Button>
          <MenuTrigger>
            <Button>Other…</Button>
            <Menu aria-label="Other answers" onAction={(key) => answer(ask, String(key), { inPane })}>
              <MenuItem id="Allowed for this chat">Allow for this chat</MenuItem>
              <MenuItem id="Allowed in this project">Always allow in this project</MenuItem>
            </Menu>
          </MenuTrigger>
        </div>
      )}
      {ask.kind === "delete" && (
        <>
          {sure && <p>They are gone for good: git holds no copy.</p>}
          <div className="w-answers">
            {sure ? <Button variant="danger" onPress={() => answer(ask, "Deleted 214 files", { inPane })}>Delete 214 files</Button> : <Button variant="grants" onPress={() => { hold(); setSure(true); }}>Allow…</Button>}
            <Button onPress={() => answer(ask, "Denied", { inPane })}>Deny</Button>
          </div>
        </>
      )}
      {(ask.kind === "question" || ask.kind === "reply") && (
        <form className="w-reply" onSubmit={(event) => { event.preventDefault(); if (reply.trim()) answer(ask, "Answered", { inPane }); }}>
          <TextField aria-label="Your answer" placeholder="Answer" value={reply} onChange={setReply} />
          <Button type="submit" variant={reply.trim() === "" ? "secondary" : "primary"} unavailable={reply.trim() === ""}>Send</Button>
        </form>
      )}
    </article>
  );
}

// ---- The lists --------------------------------------------------------------------------------
const STATE: Partial<Record<State, string>> = { working: "Works again", needs: "Needs you", stuck: "Stuck? Nothing has moved for a while", waiting: "Waits for a chat", failed: "Failed", idle: "Idle", ended: "Finished its turn", hibernated: "Hibernated", doubt: "Finished, with a doubt" };
function Updates({ groups }: Props) {
  const s = useAll();
  const { theme } = useLook();
  const [read, setRead] = useState<ReadonlySet<string>>(new Set());
  const [gone, setGone] = useState(false);
  const { choices } = useLook();
  const [last, setLast] = useState<string | null>(null);
  const real = s.first !== null, rows = useMemo(() => (real ? [] : updatesIn(s.project, s.size)), [s.project, s.size, real]);
  const known = useQ();
  const every = [...known.ended.filter((one) => one.how === "answered"), ...known.ranOut].filter((one) => one.ask.project === s.project).sort((a, b) => b.at - a.at), pasts = s.past.filter((one) => one.project === s.project);
  const waits = useWaits(`log ${s.project}`, [...every.map((one) => `answer/${one.ask.id}`), ...pasts.map((one) => `past/${one.at}${one.says}`)], true);
  const answers = every.filter((one) => !waits.away.has(`answer/${one.ask.id}`));
  // One state of a chat in Chats, in Command K and here (47.6): its newest line says what it is now. Older lines are what happened then.
  const now = (one: (typeof rows)[number]): { state: State; says: string } => {
    const chat = s.chats[one.chat], is = chat && rows.find((two) => two.chat === one.chat) === one ? markOf(s, chat) : undefined;
    if (!chat || !is || (is === "ended" && !one.wrong)) return { state: one.wrong ? "failed" : "ended", says: one.says };
    return { state: is, says: (is === "idle" && !one.wrong) || (is === "failed" && one.wrong) ? one.says : rowSays(s, chat)?.says ?? STATE[is] ?? one.says };
  };
  // A record waits for nobody: nothing in it is unread.
  const log = choices.signs !== "was";
  return (
    <>
      <Head name={viewOf("updates").name} groups={[{ rows: log ? [{ id: "clear", says: "Clear the list", act: () => setGone(true) }] : [
        { id: "read", says: "Mark all read", act: () => setRead(new Set(rows.map((one) => one.id))) },
        { id: "clear", says: "Dismiss all", act: () => setGone(true) },
      ] }, ...groups]}>{waits.says}</Head>
      <div className="w-scroll" ref={waits.box}>
        {log && <Away />}
        {gone || (rows.length === 0 && answers.length === 0 && s.past.length === 0) ? <div className="w-empty"><p>{log ? "No chat has finished anything yet." : "Nothing new from your chats."}</p></div> : (
          <List aria-label={viewOf("updates").name} onAction={(id) => { setLast(String(id)); setRead(new Set([...read, String(id)])); openChat(rows.find((one) => one.id === id)?.chat ?? answers.find((one) => `answer/${one.ask.id}` === id)?.ask.chat ?? s.past.find((one) => `past/${one.at}${one.says}` === id)?.chat ?? ""); }}>
            {answers.map(({ ask, says, how, at, result, draft }) => (
              <ListRow key={ask.id} id={`answer/${ask.id}`} textValue={`${ask.short}: ${says}`} data-two="" data-answered="">
                <RowLead>{ask.chat && s.chats[ask.chat] ? <Mark who={s.chats[ask.chat].who} state={result?.wrong ? "failed" : undefined} theme={theme} /> : <span className="w-log-tick"><Check aria-hidden="true" /></span>}</RowLead>
                {how === "over" ? <Two first={`Ran out: ${ask.short}`} second={`The chat was told no, ${s.chats[ask.chat ?? ""]?.name ?? "this project"}`} /> : ask.kind === "permission" && /^Allow/.test(says)
                  ? <Two first={`You allowed ${ask.command ?? ask.short}`} second={`${result?.says ?? "It runs"}, ${s.chats[ask.chat ?? ""]?.name ?? "this project"}`} />
                  : <Two first={s.chats[ask.chat ?? ""]?.name ?? "This project"} second={`You: ${says.replaceAll("`", "")}, to “${ask.short}”${draft ? `. Your draft, not sent: ${draft}` : ""}`} />}
                <RowTrail>
                  {new Date(at).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" })}
                  {ask.chat && s.chats[ask.chat]?.state === "working" && <span className="one-log-more"><More label={`More for this answer to ${s.chats[ask.chat].name}`} groups={[{ rows: [{ id: "stop", says: "Stop this chat", act: () => stopChat(ask.chat!) }, { id: "go", says: "Go to the chat", act: () => openChat(ask.chat!) }] }]} /></span>}
                </RowTrail>
              </ListRow>
            ))}
            {pasts.filter((one) => !waits.away.has(`past/${one.at}${one.says}`)).map((one) => (
              <ListRow key={`past/${one.at}${one.says}`} id={`past/${one.at}${one.says}`} textValue={one.says} data-two="" data-wraps={one.second ? undefined : ""} data-answered="" data-past="">
                <RowLead>{one.chat && s.chats[one.chat] ? <Mark who={s.chats[one.chat].who} state="ended" theme={theme} /> : <span className="w-log-tick"><Check aria-hidden="true" /></span>}</RowLead>
                {one.second ? <Two first={one.says} second={one.second} /> : <RowLabel><span className="w-first">{one.says}</span></RowLabel>}
                <RowTrail>{new Date(one.at).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" })}</RowTrail>
              </ListRow>
            ))}
            {rows.map((one) => {
              const news = !one.read && !read.has(one.id);
              return (
                <ListRow key={one.id} id={one.id} textValue={`${one.name}: ${one.says}`} data-two="" current={choices.pick !== "was" && last === one.id && one.chat === frontOf(s)} data-news={(!log && news) || undefined} data-quiet={(!log && !news) || undefined}>
                  <RowLead><Mark who={s.chats[one.chat]?.who ?? "steward"} state={now(one).state} theme={theme} /></RowLead>
                  <Two first={one.name} second={now(one).says} />
                  <RowTrail>{one.when}</RowTrail>
                </ListRow>
              );
            })}
          </List>
        )}
      </div>
    </>
  );
}
/** Asked once, quietly, after the first chat. Both start empty, and nothing is sent before (18). */
function Reports() {
  const of = modalOf(18)!;
  const [chosen, setChosen] = useState<Record<string, string>>({});
  const done = (says: string) => { set({ reports: false }); say(says); };
  const all = of.fields.every((one) => chosen[one.label] !== undefined);
  return (
    <article className="w-ask w-reports">
      <h3>{of.title}</h3>
      {of.lines.slice(1).map((one) => <p key={one}>{one}</p>)}
      {of.fields.map((one) => (
        <RadioGroup key={one.label} aria-label={one.label} value={chosen[one.label] ?? null} onChange={(to) => setChosen({ ...chosen, [one.label]: to })}>
          <b aria-hidden="true">{one.label}</b><p>{one.help}</p>
          <div>{one.choices!.map((each) => <Radio key={each.label} value={each.label}>{each.label}</Radio>)}</div>
        </RadioGroup>
      ))}
      <button type="button" className="w-more-says" onClick={() => askFor({ is: "modal", row: 19 })}>See exactly what is sent</button>
      <div className="w-answers">
        <Button unavailable={!all} aria-describedby={all ? undefined : "w-reports-why"} onPress={() => done("Saved. You can change it in Settings, Reports")}>Save</Button>
        <Button variant="ghost" onPress={() => done("Nothing is sent. purlis asks another day")}>Not now</Button>
      </div>
      <p id="w-reports-why">{all ? "\u00a0" : "Choose for both first."}</p>
    </article>
  );
}
/** What only goes somewhere gives no right, so it has no wait (67.13). The notice stays until what it says is mended. */
const GOES: Record<string, () => void> = {
  "Add an email address": () => way.settings("you.accounts"), "Review the hosts": () => showEnd("right", "asks"),
  "Shorten the memory": () => showEnd("right", "memory"), "Link the skills": () => showEnd("left", "skills"),
};
function Notices({ groups }: Props) {
  const s = useAll();
  const [gone, setGone] = useState<string[]>([]);
  const { two } = useLook();
  const [open, setOpen] = useState<string | null>(null);
  // The refused save is an ask in the second round, so it is not said here too.
  const rows = (s.first ? [] : noticesIn(s.size)).filter((one) => !gone.includes(one.id) && !(two && one.id === "n1")).sort((a, b) => Number(b.wrong) - Number(a.wrong));
  const left = useSyncExternalStore(leftBy.listen, leftBy.get), waits = useWaits("notices", left.map(String), true);
  const came = left.filter((row) => !waits.away.has(String(row))).map((row) => EVENTS.find((one) => one.row === row)!);
  const drop = (row: number) => leftBy.put(leftBy.get().filter((one) => one !== row));
  const away = (id: string) => {
    setGone([...gone, id]);
    setOpen(null);
  };
  return (
    <>
      <Head name="Notices" groups={groups}>{waits.says}</Head>
      <div className="w-scroll w-cards" ref={waits.box}>
        {s.reports && <Reports />}
        {came.map((one) => open !== `came/${one.row}` ? (
          <button type="button" className="w-row" key={one.row} data-came={one.row} aria-expanded="false" onClick={() => setOpen(`came/${one.row}`)}>
            <span className="w-icon"><Bell aria-hidden="true" /></span>
            <span className="w-two"><span className="w-first">{one.subject}</span><span className="w-second">{one.detail}</span></span>
          </button>
        ) : (
          <article className="w-ask" key={one.row} data-came={one.row}>
            <h3>{one.subject}</h3>
            <p>{one.detail}</p>
            <div className="w-answers"><Button {...(one.act === "Fix" ? {} : { "data-reads": "" })} onPress={() => way.go(one.row)}>{one.act}</Button><Button data-no="" variant="ghost" onPress={() => drop(one.row)}>Dismiss</Button></div>
          </article>
        ))}
        {rows.length === 0 && came.length === 0 && !s.reports && <div className="w-empty"><p>Your setup is in order.</p></div>}
        {rows.map((one) => open === one.id ? (
          <article className="w-ask" key={one.id}>
            <h3>{one.subject}</h3>
            <p>{one.detail}</p>
            <div className="w-answers">
              <Button {...(["doctor", "pin"].includes(one.id) || GOES[one.way] ? { "data-reads": "" } : {})} onPress={() => { if (one.id === "doctor") return openPage("modal", "8"); if (one.id === "pin") return openPage("modal", "5"); const go = GOES[one.way]; if (go) return go(); away(one.id); say(`${one.subject}: mended`); }}>{one.way}</Button>
              <Button data-no="" variant="ghost" onPress={() => away(one.id)}>Dismiss</Button>
            </div>
          </article>
        ) : (
          <button type="button" className="w-row" key={one.id} onClick={() => setOpen(one.id)}>
            <span className="w-icon" data-wrong={one.wrong || undefined}><TriangleAlert aria-hidden="true" /></span>
            <span className="w-two"><span className="w-first">{one.subject}</span><span className="w-second">{one.detail}</span></span>
          </button>
        ))}
      </div>
    </>
  );
}
const RowMenu = ({ of, groups }: { of: string; groups: Group[] }) => <span className="one-log-more"><More label={`More for ${of}`} tab={false} groups={groups} /></span>;
/** Gone from its list at once, with Undo; the words say what it was. */
const dropped = (key: string, says: string) => { const was = get().hidden; set({ hidden: [...was, key] }); say(says, { hidden: was }, "foot"); };
type Line = { id: string; text: string; when?: string; who?: string; day?: string };
function Plain({ name, groups, rows, act, find, add, menu }: { name: string; groups: Group[]; rows: Line[]; /** What the second mouse button and the dots give for a row (67.7). */ menu: (one: Line) => Group[]; act: (id: string) => void; find?: boolean; add?: () => void }) {
  const { theme } = useLook();
  const [asked, setAsked] = useState("");
  const shown = rows.filter((one) => one.text.toLowerCase().includes(asked.toLowerCase()));
  const list = (some: Line[], label: string) => (
    <List aria-label={label} onAction={(id) => act(String(id))}>
      {some.map((one) => (
        <ListRow key={one.id} id={one.id} textValue={one.text}>
          {one.who && <RowLead><Mark who={one.who} theme={theme} /></RowLead>}
          <RowLabel>{one.text}</RowLabel>
          <RowTrail>{one.when}<RowMenu of={one.text} groups={menu(one)} /></RowTrail>
        </ListRow>
      ))}
    </List>
  );
  return (
    <>
      <Head name={name} groups={groups}>{add && <Icon aria-label={`Add to ${name}`} icon={<Plus aria-hidden="true" />} onPress={add} />}</Head>
      {find && <div className="w-line"><TextField aria-label={`Search ${name}`} placeholder={`Search ${name.toLowerCase()}`} icon={<Search aria-hidden="true" />} value={asked} onChange={setAsked} /></div>}
      <div className="w-scroll">
        {shown.length === 0 && <div className="w-empty"><p>{rows.length === 0 ? `No ${name.toLowerCase()} yet.` : "Nothing matches."}</p></div>}
        {rows.some((one) => one.day)
          ? DAYS.map(([day]) => {
              const some = shown.filter((one) => one.day === day);
              return some.length > 0 && <div key={day}><h3 className="w-group">{day}</h3>{list(some, day)}</div>;
            })
          : shown.length > 0 && list(shown, name)}
      </div>
    </>
  );
}
function Memory({ groups }: Props) {
  const s = useAll();
  const rows = (s.first ? [] : memoriesIn(s.size)).filter((one) => !s.hidden.includes(`memory:${one.id}`)), open = (id: string) => openPage("note", rows.find((one) => one.id === id)!.text);
  return <Plain name="Memory" groups={groups} rows={rows} find act={open} menu={(one) => [{ rows: [{ id: "open", says: "Open", act: () => open(one.id) }, { id: "editor", says: "Open in your editor", act: () => say(`${one.text} is open in your editor`) }] }, { rows: [{ id: "drop", says: "Delete", danger: true, act: () => dropped(`memory:${one.id}`, `Deleted the memory “${one.text}”`) }] }]} add={() => openPage("note", "New note", "Memory, not saved yet")} />;
}
/** A chat that was closed is here until it is opened again. */
const closedOf = (s: ReturnType<typeof get>) => Object.values(s.chats).filter((one) => one.project === s.project && !one.id.startsWith("page:") && !s.order.includes(one.id)).map((one) => ({ id: one.id, text: one.name.trim() || "No name", who: one.who, when: "closed" }));
function Sessions({ groups }: Props) {
  const s = useAll();
  const open = (id: string) => { if (s.chats[id]) return openChat(id); const one = sessionsIn(s.size).find((record) => record.id === id)!; openPage("note", one.text, `Session record, ${one.who}`); };
  return <Plain name="Sessions" groups={groups} rows={[...closedOf(s), ...(s.first ? [] : sessionsIn(s.size))]} find act={open} menu={(one) => [{ rows: [{ id: "open", says: "Open", act: () => open(one.id) }, ...(s.chats[one.id] ? [] : [{ id: "again", says: "Start from this record", act: () => startWith(`Go on with: ${one.text}`, one.text) }])] }]} />;
}
const Personas = ({ groups }: Props) => <Plain name="Personas" groups={groups} rows={(useAll().first ? ["steward"] : PERSONAS).map((one) => ({ id: one, text: one, who: one }))} act={(id) => openPage("persona", id)} add={() => way.go(116)} menu={(one) => [{ rows: [{ id: "open", says: "Open", act: () => openPage("persona", one.id) }, { id: "start", says: `Start a chat as ${one.id}`, act: () => startAs(one.id) }, { id: "edit", says: "Edit", act: () => openPage("file", `personas/${one.id}/persona.md`) }] }, { rows: groupsOf("persona", { name: one.id })[1].rows }]} />;
const studioAt = (skill: string) => { set({ skill }); openPage("skills", "all"); };
const Skills = ({ groups }: Props) => <Plain name="Skills" groups={groups} rows={(useAll().first ? [] : SKILLS.filter((one) => !get().hidden.includes(one))).map((one) => ({ id: one, text: one }))} act={studioAt} add={() => way.go(122)} menu={(one) => [{ rows: [{ id: "open", says: "Open", act: () => studioAt(one.id) }] }, ...groupsOf("skill", { name: one.id })]} />;
const Vaults = ({ groups }: Props) => <Plain name="Vaults" groups={groups} rows={(useAll().first ? [] : vaults).map((one) => ({ id: one.name, text: one.name, when: vaultNow(get().it, one.name) === "locked" ? "locked" : `${VAULTS[one.name].secrets.length} secrets` }))} act={(id) => openPage("vault", id)} add={() => way.go(88)} menu={(one) => [{ rows: [{ id: "open", says: "Open", act: () => openPage("vault", one.id) }, ...groupsOf("vault", { name: one.id })[0].rows.filter((row) => /signs in/.test(row.says))] }, { rows: groupsOf("vault", { name: one.id })[1].rows }]} />;
function Todos({ groups }: Props) {
  const s = useAll();
  const [typed, setTyped] = useState<string | null>(null), [mine, setMine] = useState<{ id: string; text: string }[]>([]);
  const add = () => { if (typed?.trim()) setMine([{ id: `own${mine.length}`, text: typed.trim() }, ...mine]); setTyped(null); };
  return (
    <>
      <Head name="Todos" groups={groups}><Icon aria-label="Add a todo" icon={<Plus aria-hidden="true" />} onPress={() => setTyped("")} /></Head>
      {typed !== null && <div className="w-line" onKeyDown={(event) => { if (event.key === "Enter") add(); if (event.key === "Escape") { event.stopPropagation(); setTyped(null); } }}><TextField autoFocus aria-label="New todo" placeholder="What is to be done" value={typed} onChange={setTyped} /></div>}
      <div className="w-scroll w-todos">
        {s.first && mine.length === 0 && <div className="w-empty"><p>No todos yet.</p></div>}
        {[...mine, ...(s.first ? [] : todosIn(s.size))].filter((one) => !s.hidden.includes(`todo:${one.text}`)).map((one) => (
          <div key={one.id} className="w-todo" data-done={s.hidden.includes(`done:${one.text}`) || undefined}>
            {/* Only the box ticks; the words open it (67.2). */}
            <Checkbox aria-label={`Done: ${one.text}`} isSelected={s.hidden.includes(`done:${one.text}`)} onChange={() => tick(one.text)} />
            <button type="button" onClick={() => openPage("note", one.text, "Todo")}>{one.text}</button>
            <RowMenu of={one.text} groups={[{ rows: [{ id: "open", says: "Open", act: () => openPage("note", one.text, "Todo") }, { id: "start", says: "Start a chat on it", act: () => startWith(one.text, one.text) }, { id: "done", says: s.hidden.includes(`done:${one.text}`) ? "Open it again" : "Mark as done", act: () => tick(one.text) }] }, { rows: [{ id: "drop", says: "Delete", danger: true, act: () => dropped(`todo:${one.text}`, `Deleted the todo “${one.text}”`) }] }]} />
          </div>
        ))}
      </div>
    </>
  );
}

// ---- Files and branches -----------------------------------------------------------------------
const turned = (open: Set<string>, id: string) => new Set(open.has(id) ? [...open].filter((one) => one !== id) : [...open, id]);
/** The rows as they were while they say the same: what is new elsewhere draws no row of a tree again. */
function useSame<T>(now: T): T {
  const kept = useRef(now), key = (some: unknown): string => JSON.stringify(some, (name, value) => (name === "icon" || name === "iconOpen" ? undefined : value));
  const said = key(now), had = useRef(said);
  if (had.current !== said) { had.current = said; kept.current = now; }
  return kept.current;
}
function Explorer({ groups }: Props) {
  const s = useAll();
  const { theme } = useLook();
  const [open, setOpen] = useState<Set<string>>(new Set(["src", "src/basket"]));
  const [chosen, setChosen] = useState("src/basket/keep.ts");
  const below = s.left.low === "repos";
  // The file of the pane in front, as Chats shows the chat of it.
  const front = frontOf(s);
  const shown = front?.startsWith("page:file:") ? front.slice(10) : undefined;
  const own = useFiles();
  const nodes = useSame(useMemo(() => {
    const made = (some: File[], at: string): Node[] => some.flatMap((one): Node[] => {
      const id = at + one.name;
      const under = one.under && made(one.under, `${id}/`);
      if (s.branch !== null && !one.changed && !under?.length) return [];
      if (s.hidden.includes(id)) return [];
      return [{ id, name: own.renamed[id] ?? one.name, icon: under ? <Folder aria-hidden="true" /> : <FileText aria-hidden="true" />, iconOpen: <FolderOpen aria-hidden="true" />, fact: one.changed ? "changed" : undefined, under }];
    });
    // In a folder without a repo: its own files, and what its chats wrote there.
    const mine = s.first?.code === "folder" || s.first?.files ? s.first.files ?? [] : undefined;
    const wrote = mine ? [...new Set(Object.values(s.chats).flatMap((one) => (one.here && one.edited ? [one.edited] : [])))].filter((name) => !mine.some((one) => one.name === name)) : [];
    const all = made(mine ? [...mine, ...wrote.map((name) => ({ name }))] : atRoot(s) ? ROOT_FILES : FILES, "");
    const basket = all.find((one) => one.id === "src")?.under?.find((one) => one.id === "src/basket");
    basket?.under?.push(...own.made.map((id): Node => ({ id, name: id.split("/").at(-1)!.trim(), icon: <FileText aria-hidden="true" />, fact: id.endsWith(" ") ? undefined : "new" })));
    return all;
  }, [s.branch, own, s.first, s.chats, s.hidden, atRoot(s)]));
  const held = useHeldRows(`files ${s.project} ${atRoot(s)} ${s.branch}`, nodes, open);
  const at = shown ?? chosen, tree = useMemo(() => (
        <CalmTree
          files label="Files" theme={theme} nodes={held.rows as Node[]} open={open} onFold={setOpen} chosen={at}
          acts={menuFor("file", "")} actsFor={(id) => (id === "src/basket/keep.ts" && !get().first ? menuFor("busyFile", id) : id.includes(".") ? undefined : ["New file"])}
          onAct={(says, id) => { menuAct(id === "src/basket/keep.ts" && !get().first ? "busyFile" : "file", says, id, { id, name: id.split("/").at(-1) }); }}
          onOpen={(id) => {
            if (!id.includes(".")) return setOpen(turned(open, id));
            setChosen(id);
            return openPage("file", id);
          }}
        />
    // eslint-disable-next-line react-hooks/exhaustive-deps
  ), [held.rows, open, at, theme]);
  return (
    <>
      <Head name="Explorer" groups={[{ rows: [{ id: "new", says: "New file", act: () => setTimeout(newFile, 200) }] }, ...groups]}>{held.says}</Head>
      {s.branch !== null && <div className="w-line"><Button onPress={() => openPage("diff", s.branch!)}>See its changes</Button></div>}
      {s.branch !== null && (
        <button type="button" className="w-back" onClick={() => { set({ branch: null, ...(below || ends.on ? {} : { left: { ...s.left, top: "repos" } }) }); if (ends.on) showEnd("left", "repos"); }}>
          <ArrowLeft aria-hidden="true" /><span>{below ? "All files" : "Repos"}</span><b>{s.branch}</b>
        </button>
      )}
      <div className="w-scroll" ref={held.box}>
        {tree}
      </div>
    </>
  );
}
const SAVE_ALL = "Save all…", ROOT_ACTS = ["Open in your editor", SAVE_ALL];
function Repos({ groups, low }: Props) {
  const { theme, choices } = useLook();
  const s = useAll(), { branch, discarded, first, hidden, chats } = s;
  const chosen = Object.entries(BRANCHES).flatMap(([repo, all]) => all.map((one) => `${repo}/${one.name}`)).find((one) => one.split("/")[1] === branch);
  const [open, setOpen] = useState<Set<string>>(new Set(["storefront", first?.repo ?? ""]));
  const nodes = useSame<Node[]>(atRoot(s) && !first ? [{ id: PROJECTS[s.project], name: PROJECTS[s.project], icon: <House aria-hidden="true" />, fact: s.saved ? "main" : "2 to save" }] : first?.repo ? [{ id: first.repo, name: first.repo, icon: <Book aria-hidden="true" />, under: Object.values(chats).flatMap((one) => { const name = /:new\d+$/.test(one.id) ? cutFor(one) : undefined; return name ? [{ id: `${first.repo}/${name}`, name, icon: <GitBranch aria-hidden="true" />, fact: one.edited ? "1 changed" : "from main" }] : []; }) }] : Object.entries(BRANCHES).filter(([repo]) => !hidden.includes(repo) && (!isMade(s) || isFork(s) || Object.values(chats).some((one) => one.ws === wsOf(s) && one.at?.repo === repo))).map(([repo, branches]): Node => ({
    id: repo, name: repo, icon: <Book aria-hidden="true" />, fact: repo === "storefront" && !noRemote(s) ? mainSays(s) : undefined,
    under: [...(repo === "storefront" && !isMade(s) ? pieceBranches(s).filter((one) => !hidden.includes(one.name)).map((one) => ({ id: `${repo}/${one.name}`, name: one.name, icon: <GitBranch aria-hidden="true" />, fact: one.fact })) : []), ...[...madeIn(repo, chats), ...(isMade(s) ? [] : branches)].filter((one) => !hidden.includes(one.name)).map((one) => ({ id: `${repo}/${one.name}`, name: one.name, icon: <GitBranch aria-hidden="true" />, fact: one.stale ? "stale" : one.changed && manyOn(one.name, discarded) ? `${manyOn(one.name, discarded)} changed` : undefined }))],
  })));
  const held = useHeldRows(`repos ${s.project} ${wsOf(s)}`, nodes, open);
  const pinned = low, tree = useMemo(() => (
        <CalmTree
          files label="Repos" theme={theme} nodes={held.rows as Node[]} open={open} onFold={setOpen} chosen={choices.pick === "was" ? undefined : chosen}
          acts={menuFor("repo", "")} actsFor={(id) => (id === PROJECTS[s.project] && atRoot(s) ? ROOT_ACTS : menuFor(id.includes("/") ? "branch" : "repo", id))}
          onAct={(says, id) => { if (says === SAVE_ALL) return askFor({ is: "modal", row: 76 }); menuAct(id.includes("/") ? "branch" : "repo", says, id, { id, name: id.split("/").at(-1) }); }}
          onOpen={(id) => {
            if (!id.includes("/") && atRoot(get())) return ends.on ? showEnd("left", "explorer") : set((s) => ({ left: { ...s.left, top: "explorer" } }));
            if (!id.includes("/")) return setOpen(turned(open, id));
            return set((s) => ({ branch: id.split("/")[1], left: pinned ? { top: "explorer", low: "repos" } : { ...s.left, top: "explorer" } }));
          }}
        />
  ), [held.rows, open, chosen, theme, choices.pick, pinned]);
  return (
    <>
      <Head name="Repos" groups={[{ rows: [...(atRoot(s) ? [] : [{ id: "add", says: "Add a repo…", act: () => askFor({ is: "repo" }) }]), { id: "save", says: "Save all…", act: () => askFor({ is: "modal", row: 76 }) }] }, ...groups]}>{held.says}</Head>
      {s.bad?.how === "offline" && <p className="w-offline" role="status"><CloudOff aria-hidden="true" /><span>No network. This is how it was last read. purlis tries again by itself.</span></p>}
      <div className="w-scroll" ref={held.box}>
        {tree}
      </div>
    </>
  );
}
const HITS = [
  ["src/basket/keep.ts", "const kept = read(device);"], ["src/basket/keep.ts", "if (kept.version < VERSION)"],
  ["src/basket/keep.test.ts", "keeps a basket kept on this device"], ["docs/basket.md", "A basket is kept for 30 days"],
];
const NONE_OPEN: ReadonlySet<string> = new Set();
function Find({ groups }: Props) {
  const real = useAll(), folder = isFolder(real), [asked, setAsked] = useState(real.first ? "" : "kept");
  const lines = folder ? Object.entries(real.texts).flatMap(([file, text]) => text.split("\n").filter((line) => line.trim()).map((line) => [file, line])) : HITS;
  const { choices } = useLook();
  const [last, setLast] = useState<string | null>(null);
  const hits = asked.trim() === "" ? [] : lines.filter((one) => one.join(" ").toLowerCase().includes(asked.toLowerCase()));
  const found = hits.map((one) => one.join(":")), held = useHeldRows(`found ${real.project} ${asked}`, useSame(hits.map(([file, line], at) => ({ id: `${found[at]}:${found.slice(0, at).filter((one) => one === found[at]).length}`, file, line }))), NONE_OPEN);
  return (
    <>
      <Head name="Search" groups={groups}>{held.says}</Head>
      <div className="w-line" ref={(line) => { /* Opened by a press on its icon: one types at once (60.9). */ if (line && !line.dataset.met) { line.dataset.met = "1"; if (document.activeElement?.closest("[data-view-icon]") || document.activeElement === document.body) requestAnimationFrame(() => line.querySelector("input")?.focus()); } }}><TextField aria-label="Search files" placeholder="Search files" icon={<Search aria-hidden="true" />} value={asked} onChange={setAsked} /></div>
      <div className="w-scroll" ref={held.box}>
        {held.rows.length === 0 ? <div className="w-empty"><p>{asked ? "Nothing matches." : "Type what to look for."}</p></div> : (
          <List aria-label="Found" onAction={(id) => { const one = held.rows.find((two) => two.id === id)!; setLast(one.id); openPage("file", one.file); }}>
            {held.rows.map(({ id, file, line }) => <ListRow key={id} id={id} textValue={line} current={choices.pick !== "was" && last === id} data-two=""><Two first={<span className="calm-mono">{line}</span>} second={file} /></ListRow>)}
          </List>
        )}
      </div>
    </>
  );
}
const DRAWN: Record<string, (props: Props) => ReactNode> = {
  chats: Chats, explorer: Explorer, search: Find, repos: Repos, skills: Skills, asks: Asks, updates: Updates, notices: Notices,
  memory: Memory, todos: Todos, personas: Personas, sessions: Sessions, vaults: Vaults,
};
