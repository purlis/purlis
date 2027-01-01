// PROTOTYPE (#10909), throwaway: never merged. The way in, as one part: a title, one line, what is chosen or typed, and a foot with
// the way back and one main answer. It ends in a chat that can work: from "Open a folder" that is the picker, one yes and the
// words. No name is asked for: the folder has one, and a workspace takes its repo's or its first words'.
// "Only on this Mac" is said once in full, when the project is made. After that it stands in the title bar.
import { plainAt, standOf } from "../one/stands";
import { arrives, goOpen, isOpen } from "../one/worlds";
import { keepVersion, textsOf } from "./folder";
import { factsOf, ownWs, presets, ROWS, type Facts } from "../settings/data";
import { put as putSettings } from "../settings/state";
import { askFor } from "./dialogs";
import { Goes, modalOf, TO_END } from "../one/shapes";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ChevronRight, CloudDownload, Folder, FolderGit2, FolderOpen, FolderPlus } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { TextField } from "../../src/ui/field/Field";
import { Working } from "../calm/Working";
import { PROJECTS, WORKSPACES } from "../world";
import { folderOf, folderSays, useDraft } from "./drafts";
import { back, get, say, set, startChat, tabOf, toTerminal, type First } from "./store";
import { useAll } from "./ui";
import type { File } from "./data";
import { forget } from "../notices/told";

export type Way = "launch" | "reopen" | "welcome" | "create" | "clone" | "signin" | "pick" | "trust";
/** The step at which the window was left. Its Back, "Don't open" and Escape lead to the window again, as it was. */
let left: Way | null = null;
export const wayTo = (way: Way | null) => { if (way === null) left = null; set({ way }); };
/** From the window: what is open stays. */
export const leaveFor = (way: Way) => { left = way; set({ way }); };
const stay = () => { wayTo(null); back(); };
/** One step back; from the step that was opened from the window, back to it. */
const backFrom = (here: Way) => () => (left === here ? stay() : wayTo("welcome"));
/** Where what a chat reads goes: to whoever makes the model of the programs this project uses. */
const leaves = (makers: string[]) => `What a chat reads goes to the maker of its model, here ${makers.join(" and ")}.`;

/** The folders this Mac has here, one of each kind. */
type Found = { /** The programs its chats run in, by the maker of their model. */ makers?: string[]; cloned?: boolean; from?: string; name: string; at: string; repos: string[]; files?: File[]; isRepo?: boolean; runs?: string[]; hosts?: string[] };
const FOLDERS: Found[] = [
  { name: "lantern", at: "~/code/lantern", repos: ["lantern"], isRepo: true, runs: ["npm install"], hosts: ["registry.example.com", "cdn.example.com", "api.example.com"] },
  { name: "work", at: "~/code/work", repos: ["storefront", "ledger-service", "parcel-api"], makers: ["Claude", "Codex"] },
  { name: "notes", at: "~/Documents/notes", repos: [], files: [{ name: "drafts", under: [{ name: "opening.md" }] }, { name: "essay.md" }, { name: "reading-list.md" }] },
];
let chosen: Found = FOLDERS[0];
/** What the page before opening says is what Settings has after it: one place. */
const factsFrom = (one: Found): Facts => ({ at: one.at, makers: one.makers ?? ["Claude"], hosts: one.hosts ?? [], runs: one.runs ?? [], own: (one.runs ?? []).length + (one.hosts ?? []).length > 0, commits: one.repos.length ? 42 : 0 });
/** The copy of a clone that was not opened: it is said, and can go. */
let copy: string | null = null;
/** Set by a clone that needs a sign-in: it goes on by itself. */
let after: "clone" | null = null;
/** How the program for the chats stands on this Mac, for the Try menu. */
export const harness = { is: "ready" as First["harness"] };

/** The invented project and its workspace take these names; without them, their own again. */
const [PROJECT, WORKSPACE] = [PROJECTS[0], WORKSPACES[0]];
export const nameThem = (project = PROJECT, workspace = WORKSPACE) => { PROJECTS[0] = project; WORKSPACES[0] = workspace; };

function Step({ title, says, children, back, main, note }: { /** The answers stay at the foot of a long one, with why they wait. */ note?: ReactNode; title: string; says?: string; children?: ReactNode; back?: [string, () => void]; main?: ReactNode }) {
  const head = useRef<HTMLHeadingElement>(null);
  // A step with a field has the keyboard in it; any other on its title, never on an answer that lets something run.
  useLayoutEffect(() => {
    const field = head.current!.closest(".wi-step")!.querySelector<HTMLInputElement>("input");
    (field ?? head.current!).focus();
    field?.setSelectionRange(field.value.length, field.value.length);
  }, [title]);
  const away = useRef(back); away.current = back;
  useEffect(() => {
    const key = (event: KeyboardEvent) => { if (event.key !== "Escape" || !away.current || get().dialog) return; event.preventDefault(); event.stopPropagation(); away.current[1](); };
    addEventListener("keydown", key, true);
    return () => removeEventListener("keydown", key, true);
  }, []);
  return (
    <section className="wi-step">
      <h1 ref={head} tabIndex={-1}>{title}</h1>
      {says && <p>{says}</p>}
      {children}
      {(back || main) && <footer data-long={note !== undefined || undefined}>{note}{back && <Button variant="ghost" onPress={back[1]}>{back[0]}</Button>}{main}</footer>}
    </section>
  );
}
const Go = ({ icon, name, says, act }: { icon: ReactNode; name: string; says: string; act: () => void }) => (
  <button type="button" className="wi-go" onClick={act}>{icon}<span><b>{name}</b><small>{says}</small></span><ChevronRight aria-hidden="true" /></button>
);

/** The first thing seen each day (1): the same words, list and two answers as today's dialog, as a page of the way in. */
function Reopen() {
  const of = modalOf(1)!;
  const go = () => { set({ way: null }); toTerminal(); };
  // After a first hour it is the chats of that hour, not the invented ones.
  const s = get(), mine = s.first ? s.order.map((id) => s.chats[id]).filter((one) => one.project === s.project && !one.id.startsWith("page:")) : null;
  const n = mine?.length ?? 7, chats = `${n} ${n === 1 ? "chat" : "chats"}`;
  return (
    // It starts programs, so Escape does nothing here, and it starts on its title.
    <Step title={mine ? `Reopen ${chats} from last time?` : of.title} says={(mine ? [`${chats} ${n === 1 ? "was" : "were"} open when purlis last quit.`, ...of.lines.slice(1)] : of.lines).filter((one) => !/^Start fresh/.test(one)).concat("Start fresh opens none of them: your chats stay in Sessions, and your files as they are.").join(" ")}>
      <Goes {...of.lists[0]} {...(mine ? { rows: mine.map((one) => ({ text: one.name.trim() || "No name", says: PROJECTS[one.project] })) } : {})} />
      <footer data-apart=""><Button variant="danger" onPress={() => { set((s) => { const closed = new Set(Object.values(s.chats).filter((one) => one.project === s.project && !one.id.startsWith("page:")).map((one) => one.id)); return { order: s.order.filter((id) => !closed.has(id)), tabs: s.tabs.filter((one) => one.project !== s.project) }; }); go(); say("Started fresh. Your chats are in Sessions", undefined, "foot"); }}>Start fresh</Button><Button variant="primary" onPress={go}>Reopen {chats}</Button></footer>
    </Step>
  );
}

function Launch() {
  const [slow, setSlow] = useState(false);
  useEffect(() => { const a = setTimeout(() => setSlow(true), 300), b = setTimeout(() => wayTo("welcome"), 2400); return () => { clearTimeout(a); clearTimeout(b); }; }, []);
  // The window is there at once; words come only when it takes long.
  return <div className="wi-launch" role="status">{slow && <><Working alone />Opening your projects…</>}</div>;
}

type In = (first: Omit<First, "chat" | "harness">, names: { project: string; workspace: string }, local: boolean, facts: Facts) => void;
const LATER = "First workspace";
function Create({ enter }: { enter: In }) {
  const name = useDraft("project");
  const [error, refuse] = useState<string>();
  const make = () => {
    const to = folderOf(name.value);
    if (!name.value.trim()) return refuse("Give it a name.");
    if (!to) return refuse("Its folder needs a letter or a digit, a to z or 0 to 9.");
    if (to === "harbour" || isOpen(`~/Projects/${to}`)) return refuse("There is a folder ~/Projects/harbour already. Open it, or choose another name.");
    name.done();
    enter({ code: "folder", repos: [], files: [], folder: `~/Projects/${to}` }, { project: name.value.trim(), workspace: LATER }, true, { at: `~/Projects/${to}`, makers: ["Claude"], hosts: [], runs: [], own: false, commits: 0 });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); make(); }}>
      <Step title="New project" back={["Back", backFrom("create")]} main={<Button type="submit" variant="primary">Make it</Button>}>
        <TextField label="Name" value={name.value} error={error} help={folderSays(name.value, "~/Projects/") ?? "Any name. Its folder is made from it."} spellCheck={false} onChange={(to) => { name.set(to); refuse(undefined); }} />
        <p className="wi-quiet">It is only on this Mac until you publish it. Chats work in its folder. You can add a repo later.</p>
        <dl className="pg-sheet wi-facts"><div className="pg-fact"><dt>Leaves this Mac</dt><dd>{leaves(["Claude"])}</dd></div><div className="pg-fact"><dt>Rules</dt><dd><Rules /></dd></div></dl>
      </Step>
    </form>
  );
}
/** The host and the name in an address, as git reads them. */
const hostIn = (address: string) => /^(?:https:\/\/|ssh:\/\/)?(?:[\w.-]+@)?([\w-]+(?:\.[\w-]+)+)(?::\d+)?[/:][\w./-]+$/.exec(address.trim())?.[1].toLowerCase();
const nameIn = (address: string) => folderOf(address.trim().replace(/\/$/, "").replace(/\.git$/, "").split(/[/:]/).at(-1) ?? "") ?? "lantern";
function Clone() {
  const from = useDraft("clone");
  const [error, refuse] = useState<string>();
  // Signed in for it: nothing is pressed or typed again.
  const [works, setWorks] = useState<"" | "cloning" | "signed">(() => (after === "clone" && from.value.trim() !== "" ? "signed" : ""));
  const go = () => {
    if (!/^(https:\/\/|git@)?[\w.-]+[/:][\w./-]+$/.test(from.value.trim())) return refuse("This is no address of a repo. It looks like example.com/team/project.");
    if (get().bad?.how === "offline") return refuse("There is no network. Your address is kept: press Clone again when it is back.");
    // One that is not public asks who you are first, and keeps what you typed.
    if (/private|\/me\//.test(from.value) && after !== "clone") { after = "clone"; return wayTo("signin"); }
    setWorks("cloning");
  };
  useEffect(() => {
    if (works === "") return undefined;
    const at = setTimeout(() => {
      const name = nameIn(from.value);
      chosen = { ...FOLDERS[0], name, at: `~/code/${name}`, repos: [name], cloned: true, from: plainAt(from.value) };
      from.done(); after = null; wayTo("trust");
    }, works === "signed" ? 2600 : 1600);
    return () => clearTimeout(at);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [works]);
  return (
    <form onSubmit={(event) => { event.preventDefault(); go(); }}>
      <Step title="Clone a project" back={["Back", () => { after = null; backFrom("clone")(); }]} main={<Button type="submit" variant="primary" pending={works !== ""} pendingSays="Cloning">Clone</Button>}>
        <TextField label="Address" value={from.value} error={error} placeholder="example.com/team/project" help={hostIn(from.value) ? `The copy goes to ~/code/${nameIn(from.value)}` : undefined} spellCheck={false} onChange={(to) => { from.set(to); refuse(undefined); }} />
        {works === "signed" ? <p role="status">Signed in. Cloning {from.value.trim()}</p>
          : <p className="wi-quiet">A private one asks you to sign in. <Button inline variant="ghost" className="wi-link" onPress={() => { if (!hostIn(from.value)) return refuse("Write the address first. The sign-in is with its host."); after = "clone"; wayTo("signin"); }}>Sign in first</Button></p>}
      </Step>
    </form>
  );
}
function SignIn() {
  const host = hostIn(useDraft("clone").value) ?? "the host of the address";
  const [waits, setWaits] = useState(false);
  useEffect(() => { if (!waits) return undefined; const at = setTimeout(() => { say("Signed in"); wayTo("clone"); }, 3000); return () => clearTimeout(at); }, [waits]);
  return (
    <Step
      title={`Sign in to ${host}`} says="Your browser asks for this code. purlis never sees your password." back={["Back", () => { after = null; wayTo("clone"); }]}
      main={<Button variant="primary" pending={waits} pendingSays="Waiting for the browser" onPress={() => setWaits(true)}>Open the browser</Button>}
    >
      <p className="wi-code" aria-label="Code: W D J B, 4 8 2 0">WDJB-4820</p>
    </Step>
  );
}
/** Stands in for the Mac's own picker, which a page cannot open. */
const Pick = () => (
  <Step title="Open a folder" says="The Mac's own picker comes here. Three folders stand in for it." back={["Back", backFrom("pick")]}>
    <div className="wi-goes">
      {FOLDERS.map((one) => <Go key={one.name} icon={one.isRepo ? <FolderGit2 aria-hidden="true" /> : <Folder aria-hidden="true" />} name={one.name} says={`${isOpen(one.at) ? "Open now. " : ""}${one.at}, ${one.isRepo ? "a repo" : one.repos.length ? `${one.repos.length} repos in it` : "no repo in it"}`} act={() => { if (isOpen(one.at)) { left = null; return goOpen(one.at); } chosen = one; wayTo("trust"); }} />)}
    </div>
  </Step>
);
/** New projects start on "watch" (the maintainer, 1 January): what is not stopped is said before the yes, with one press to the other way. */
const strict = { is: false };
function Rules() {
  const [on, turn] = useState(strict.is);
  return <><span>{on ? "Strict. What a rule forbids is stopped." : "Watch. Most rules only write down what a chat does, and stop nothing. Passwords and keys are still held back, and a merge waits for your yes."}</span><span><Button inline variant="ghost" className="wi-link" onPress={() => { strict.is = !on; turn(!on); }}>{on ? "Only watch" : "Stop what a rule forbids"}</Button></span></>;
}
/** Everything the yes is for, whole: a yes never covers something that is not there to be read. */
function Trust({ enter }: { enter: In }) {
  const { name, at, repos, isRepo, cloned } = chosen, facts_ = factsFrom(chosen), { runs, hosts, own } = facts_;
  const small = (says: string) => <small><code>{says}</code></small>;
  const facts: [string, ReactNode][] = [
    ["Adds", cloned ? `The repo ${name}. It is in ${at}, on this Mac. ${standOf({ published: null, local: false, first: { cloned, from: chosen.from } as First }).says}` : isRepo ? `The repo ${name}, as a copy. Nothing is written into your folder.` : repos.length ? `Nothing yet. You choose one of its ${repos.length} repos in the chat.` : "Nothing. It has no repo, so chats work in the folder itself."],
    ...(isRepo || repos.length ? [] : [["Versions", "Versions are kept on this Mac. purlis sends them nowhere."] as [string, ReactNode]]),
    // In sight, on every one of these pages: the text itself does leave (the first hour, third time, M1).
    ["Leaves this Mac", leaves([...facts_.makers])],
    // Purlis's own list is named too: Settings shows it, so the yes has to (the first hour, fourth time, 2).
    ["Chats may reach", <><span>{presets().slice(0, -1).join(", ")} and {presets().at(-1)!.toLowerCase()}, as in every project</span>{hosts.map((one) => <code key={one}>{one}</code>)}</>],
    ["Rules", <Rules key="rules" />],
    // What a yes lets happen, in plain words; the file's own words small below.
    ...(!own ? [] : [
      ["Starts by itself", <><span>One Claude chat, on your account {small("steward on claude")}</span><span>Its server, when you open it {small("npm run dev")}</span><span>Its install, when a chat starts {small(runs[0] ?? "npm install")}</span></>],
      ["Changes for every chat", <><span>Its own programs come before yours {small("PATH=/work/lantern/bin:/usr/local/bin:/usr/bin:/bin")}</span><span>They run as in development {small("NODE_ENV=development")}</span></>],
      ["Adds to every chat", <span>The plugin review-kit {small("review-kit@lantern-tools")}</span>],
      ["May run without asking you", <><span>Chats as builder {small("npm test, git status")}</span><span>Chats as reviewer {small("git diff, git log")}</span><span>Your first chat is a steward, so it asks you.</span></>],
      ["Brings a font", <span>Harbour, 48 KiB {small("themes/harbour/fonts/Harbour-Regular.woff2, sha-256 3f9a1c07be52")}</span>],
      // Nobody has accepted anything yet, so nothing is asked: purlis's own rules hold (152 M1).
      ["Asks for looser rules", <span>Not given: chats with no sandbox, merges without your yes, pushes to release branches. You can read them in Settings, Project.</span>],
    ] as [string, ReactNode][]),
  ];
  const yes = () => enter({ code: isRepo ? "repo" : repos.length ? "many" : "folder", repo: isRepo ? name : undefined, repos: isRepo ? [] : repos, files: chosen.files, folder: at, cloned, from: chosen.from }, { project: name, workspace: isRepo ? name : LATER }, false, facts_);
  // It opens at its top, on its title. Its yes waits until the end was in sight, and what is below is said beside it (161.4).
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const box = document.querySelector<HTMLElement>(".wi-main")!;
    const look = () => { if (box.scrollTop + box.clientHeight >= box.scrollHeight - 12) setSeen(true); };
    look();
    const size = new ResizeObserver(look);
    size.observe(box);
    // Its words too: a font that comes later makes them shorter, and nothing scrolls then.
    for (const one of box.children) size.observe(one);
    box.addEventListener("scroll", look);
    return () => { size.disconnect(); box.removeEventListener("scroll", look); };
  }, []);
  return (
    <Step
      title={`Open ${name}?`} says={own ? "It brings settings of its own. They come into force when you open it." : "It brings no settings of its own."}
      back={["Don't open", () => { if (cloned) { copy = at; if (left) left = "welcome"; return wayTo("welcome"); } return left ? stay() : wayTo("welcome"); }]} note={<span id="wi-more" className="wi-quiet" role="status">{seen ? "" : TO_END}</span>} main={<Button variant="grants" unavailable={!seen} aria-describedby={seen ? undefined : "wi-more"} onPress={yes}>Open project</Button>}
    >
      <dl className="pg-sheet wi-facts">{facts.map(([label, says]) => <div key={label} className="pg-fact"><dt>{label}</dt><dd>{says}</dd></div>)}</dl>
      {!own && <details className="wi-none"><summary>What was looked for</summary><p>Programs it starts, sites of its own, plugins, settings for every chat, what its personas may run, and fonts. It has none.</p></details>}
      {own && <p className="wi-judge">{modalOf(11)?.after?.[0]}</p>}
      <p className="wi-quiet">From {at}</p>
    </Step>
  );
}

function Copy() {
  const [at, setAt] = useState(copy), [gone, setGone] = useState(false);
  if (at === null) return null;
  return <p className="wi-quiet" role="status">{gone ? `Moved ${at} to the Trash. ` : `The copy stays in ${at}. `}{gone ? null : <Button inline variant="ghost" className="wi-link" onPress={() => { copy = null; setGone(true); setAt(at); }}>Move it to the Trash</Button>}</p>;
}
export function WayIn({ begin }: { begin: () => void }) {
  const { way, bad } = useAll(), offline = bad?.how === "offline";
  // The window behind it is not there yet, for the keyboard and a reader too.
  useLayoutEffect(() => { const window = document.querySelector<HTMLElement>(".w-window"); if (window) window.inert = way !== null; }, [way]);
  if (!way) return null;
  const enter: In = (first, names, local, facts) => {
    const beside = left !== null;
    arrives(first.folder ?? names.project, beside);
    left = null;
    nameThem(names.project, names.workspace);
    ownWs.is = names.workspace; factsOf.is = facts;
    // What stays open keeps what its terminals were told.
    if (!beside) forget();
    begin();
    // After it, for it puts Settings back to the invented team's.
    // An empty project has empty Settings: nobody set, allowed or granted anything yet.
    const none = ROWS.filter((one) => one.scope === "project" || one.scope === "mine").map((one) => ({ ...one, values: {} }));
    putSettings({ rows: none, limits: none, grants: [], set: {}, allowed: [], hosts: facts.hosts, loosened: false, expects: "not-now", devops: "allowed" });
    set({ way: null, local, published: null, bad: { how: "empty", at: Date.now() }, texts: textsOf(first.files), edits: [], out: [], versions: [], keeps: true });
    if (first.code === "folder") keepVersion("When you opened it");
    startChat();
    const chat = tabOf(get())!.focus;
    set((s) => ({ first: { ...first, chat, harness: harness.is }, chats: { ...s.chats, [chat]: { ...s.chats[chat], doing: first.code === "repo" ? "New branch from main" : "New" } } }));
    toTerminal();
  };
  return (
    <div className="wi" role="region" aria-label="The way in">
      <div className="wi-title" aria-hidden="true">purlis</div>
      <div className="wi-main" data-from="">
        {way === "launch" ? <Launch /> : way === "reopen" ? <Reopen /> : way === "create" ? <Create enter={enter} /> : way === "clone" ? <Clone /> : way === "signin" ? <SignIn /> : way === "pick" ? <Pick /> : way === "trust" ? <Trust enter={enter} /> : (
          <Step title="Welcome to purlis" says="Agents work on your files here, each in a chat of its own. A project keeps the chats, what they learn and their settings." back={left === "welcome" ? [`Back to ${PROJECTS[get().project]}`, stay] : undefined}>
            <div className="wi-goes" data-tree="">
              <Go icon={<FolderOpen aria-hidden="true" />} name="Open a folder" says="Your files, on this Mac" act={() => wayTo("pick")} />
              <Go icon={<CloudDownload aria-hidden="true" />} name="Clone a project" says={offline ? "Needs the network, and there is none now" : "One your team has already"} act={() => wayTo("clone")} />
              <Go icon={<FolderPlus aria-hidden="true" />} name="New project" says="Starts empty, on this Mac" act={() => wayTo("create")} />
            </div>
            <Copy />
          </Step>
        )}
      </div>
    </div>
  );
}
/** In the title bar, where "Saved" stands. */
export const OnlyHere = () => <Button variant="ghost" tooltip="Nothing of this project is kept anywhere else" onPress={() => askFor({ is: "modal", row: 16, name: PROJECTS[get().project] })}>{standOf(get()).title}</Button>;
