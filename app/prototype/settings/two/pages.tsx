// PROTOTYPE (#10906), throwaway: never merged. Round two's pages as one list of sheets and rows. The
// search reads the same list, so a row that can be drawn can be found, of whatever kind it is.
import { useState, type ReactNode } from "react";
import { X } from "lucide-react";
import { Button, IconButton } from "../../../src/ui/button/Button";
import { TextField } from "../../../src/ui/field/Field";
import { Select } from "../../../src/ui/select/Select";
import { ControlBody, ControlCell, ControlColumn, ControlGroupHeading, ControlHead, ControlRow, ControlRowHeading, ControlTable } from "../../../src/ui/table/ControlTable";
import { PERSONAS } from "../../world";
import { workspacesHere } from "../data";
import { EXPECTED, factsOf, PAGES, settingOf, WHY, type Grant, type Level } from "../data";
import { EXPECTS_SAYS, ExpectedLines } from "../blocks";
import { Why } from "../parts";
import { allowExpected, isSet, now, put, save, goTo, takeBack, useSettings, type Allowed, type S } from "../state";
import { BY, ForWhom, LimitRow, LIMITS } from "./limits";
import { poolSheets, POOLS } from "./pools";
import { Row, SettingRow, stand, Stays } from "./rows";
import { THEME_PAGES } from "./theme";
import { TEXT_PAGE } from "./text";
import { Placed } from "../../one/placed";
import { askFor } from "../../whole/dialogs";
import { way } from "../../one/ways";
import { get, say, set as setWindow } from "../../whole/store";
import { useAll } from "../../whole/ui";
import { Switch } from "../../../src/ui/choice/Switch";

export type RowDef = {
  id: string;
  /** Every word it is found by. */
  words: string;
  /** Whether something in it is set here, and not left to its default. */
  set?: (s: S) => boolean;
  draw: () => ReactNode;
  /** Rows of one table are drawn together, by the ones that are wanted. */
  table?: "grants";
};
export type Sheet = { title: string; says?: string; more?: string; rows: RowDef[]; foot?: () => ReactNode; /** Its one row says it all: the title is for a screen reader. */ bare?: boolean; /** Pictures: they lie across, on no ground of their own. */ open?: boolean };
export type Page2 = { id: string; label: string; level: Level; sheets: (s: S) => Sheet[] };

export const setting = (id: string): RowDef => {
  const one = settingOf(id);
  return { id, words: [one.label, one.help, one.more, one.key, one.policy, ...(one.options ?? []).map((each) => each.label)].join(" "), set: (s) => isSet(s, id), draw: () => <SettingRow id={id} /> };
};
const levelsOf = (s: S, word: string) => s.limits.filter((one) => one.values[word] !== undefined);

const OWN: Record<string, (s: S) => RowDef[]> = {
  status: () => [{ id: "status", words: "Sandbox On for everyone in this project level", draw: () => <Row id="status" name="Sandbox" help="On for everyone in this project. Your own level turns it down for your chats alone."><span className="sf-said">On</span></Row> }],
  expects: (s) => factsOf.is ? [] : [{ id: "expects", words: `This project expects ${EXPECTS_SAYS} ${EXPECTED.map((one) => `${one.kind} ${one.target}`).join(" ")}`, set: () => s.expects === "allowed", draw: () => <Expects /> }],
  devops: (s) => factsOf.is ? [] : [{ id: "devops", words: "devops's hosts changed after you allowed them persona status.example.com", set: () => s.devops === "allowed", draw: () => <Devops /> }],
  hosts: (s) => [{ id: "hosts", words: `The project's own hosts name port network ${s.hosts.join(" ")}`, set: () => s.hosts.length > 0, draw: () => <Hosts /> }],
  limits: () => [
    { id: "limits-for", words: "In force for whom project workspace persona chat", draw: () => <ForWhom /> },
    ...LIMITS.map((one): RowDef => ({ id: `limits-${one.word}`, words: `${one.label} ${one.help} dispatch.limits.${one.word} ${one.ceiling ? `At most ${one.ceiling}. Locked by policy, set by ${BY}.` : ""}`, set: (all) => levelsOf(all, one.word).length > 0, draw: () => <LimitRow limit={one} /> })),
  ],
  grants: (s) => s.grants.filter((one) => !one.gone || s.undo?.id === `grants:${one.id}`).map((one): RowDef => ({ id: `grants:${one.id}`, table: "grants", words: `${one.from} may dispatch to ${one.to} ${one.where} ${comes(one)} grant`, set: () => true, draw: () => null })),
  profiles: () => factsOf.is ? [] : [["devops", "claude"], ["writer", "claude or evenings"]].map(([who, on]): RowDef => ({ id: `profiles:${who}`, words: `${who} harness profiles starts on ${on}`, set: () => true, draw: () => <Row id={`profiles:${who}`} name={who} help={`A chat dispatched to ${who} starts on ${on}, or not at all.`}><span className="sf-said">{on}</span></Row> })),
  why: () => WHY.map((one): RowDef => ({ id: `why:${one.title}`, words: `${one.title} write ${one.rows.flat().join(" ")}`, draw: () => <Written title={one.title} rows={one.rows} /> })),
};
const looser: RowDef = { id: "looser", words: "looser rules policy sandbox merge release accept loosen before", set: (s) => s.loosened, draw: () => <Looser /> };
/** The result first; the file's words are in the question. */
function Looser() {
  const { loosened } = useSettings();
  return (
    <Row id="looser" name="No sandbox, merges without your yes, pushes to release branches" help={loosened ? "Given. For every chat here." : "Not given. purlis's strict rules hold."}>
      {loosened ? <Button onPress={() => { put({ loosened: false }); say("Back to the rules before"); }}>Back to the rules before</Button> : <Button onPress={() => askFor({ is: "modal", row: 14 })}>Read and loosen…</Button>}
    </Row>
  );
}
/** For chats that work in the folder itself. Off keeps no more; what is kept goes only by its own button. */
const versionsRow: RowDef = { id: "versions", words: "versions of files keep go back delete versions folder without a repo", set: () => !get().keeps, draw: () => <VersionsRow /> };
function VersionsRow() {
  const { keeps, versions } = useAll();
  return (
    <Row id="versions" name="Keep versions of files" help="Before each turn of a chat that works in the folder itself. Versions are kept on this Mac. purlis sends them nowhere.">
      <div className="r2-pair">
        <Switch aria-label="Keep versions of files" isSelected={keeps} onChange={(on) => { setWindow({ keeps: on }); say(on ? "Versions are kept" : "No more versions are kept. Those you have stay"); }} />
        {versions.length > 0 && <Button size="sm" variant="ghost" onPress={() => askFor({ is: "versions", drop: true })}>Delete versions…</Button>}
      </div>
    </Row>
  );
}
const drawn = PAGES.map((page): Page2 => ({
  id: page.id, label: page.label, level: page.level,
  // Every ceiling is on its own limit's row, so a list of them again says nothing.
  sheets: (s) => [...page.sections.filter((one) => !one.blocks.some((block) => block.kind === "locks")).map((one) => ({
    title: one.title, says: one.says,
    rows: one.blocks.flatMap((block) => (block.kind === "setting" ? (block.id === "level-devops" && factsOf.is ? [] : [setting(block.id)]) : OWN[block.kind](s))),
    foot: one.blocks.some((block) => block.kind === "grants") ? () => <AddGrant /> : undefined,
  })), ...(page.id === "project.general" ? [{ title: "Versions", rows: [versionsRow] }] : []), ...(page.id === "project.sandbox" ? [...(factsOf.is && !factsOf.is.own ? [] : [{ title: "Looser rules this project asks for", rows: [looser] }]), { title: "Allowed by you", rows: [toAllowed("rules", "For a task, and for you on this machine", ["task", "you"])] }] : [])].filter((one: Sheet) => one.rows.length > 0 || one.foot !== undefined),
}));
/** One list, one Revoke. A revoked row stays until Settings closes or its Undo, so nothing under the pointer moves. */
const allowedRow = (one: Allowed): RowDef => ({ id: `allowed:${one.id}`, words: `${one.name} ${one.what} allowed approved revoke command task children rule`, set: () => true, draw: () => (
  <Row id={`allowed:${one.id}`} name={one.name} help={one.kind === "command" ? undefined : one.what} across={one.kind === "command" ? <p className="sf-target"><code>{one.what}</code></p> : undefined}>
    <Stays of={`allowed:${one.id}`}>{one.gone
      ? <div className="r2-pair"><span className="sf-said">Revoked</span><Button size="sm" variant="ghost" aria-label={`Undo: ${one.name}`} onPress={() => turnAllowed(one.id, false)}>Undo</Button></div>
      : <Button aria-label={`Revoke: ${one.name}, ${one.what}`} onPress={() => turnAllowed(one.id, true)}>Revoke</Button>}</Stays>
  </Row>
) });
const turnAllowed = (id: string, gone: boolean) => put((was) => ({ allowed: was.allowed.map((one) => (one.id === id ? { ...one, gone } : one)), said: gone ? "Revoked. It asks again next time" : "Allowed again" }));
const ALLOWED_PAGE: Page2 = { id: "you.allowed", label: "Allowed", level: "you", sheets: (s) => [
  { title: "Commands purlis may start", says: "One for each profile. A changed command asks again.", rows: s.allowed.filter((one) => one.kind === "command").map(allowedRow) },
  { title: "For a task and its children", says: "It ends with the task.", rows: s.allowed.filter((one) => one.kind === "task").map(allowedRow) },
  { title: "For you, on this machine", says: "Until you revoke it.", rows: s.allowed.filter((one) => one.kind === "you").map(allowedRow) },
  { title: "For everyone in this project", says: "Kept in purlis.toml, which your team sees. Until somebody revokes it.", rows: s.allowed.filter((one) => one.kind === "project").map(allowedRow) },
].filter((one) => one.rows.length > 0) };
/** The way to it, from the pages where a person looks first. */
const toAllowed = (id: string, name: string, kinds: readonly Allowed["kind"][]): RowDef => ({ id: `to:${id}`, words: `${name} allowed revoke`, draw: () => <ToAllowed id={id} name={name} kinds={kinds} /> });
function ToAllowed({ id, name, kinds }: { id: string; name: string; kinds: readonly Allowed["kind"][] }) {
  const n = useSettings().allowed.filter((one) => kinds.includes(one.kind) && !one.gone).length;
  return <Row id={`to:${id}`} name={name} help={n === 0 ? "None now." : `${n} now, each with its Revoke.`}><Button aria-label={`Show: ${name}`} onPress={() => goTo("you.allowed")}>Show</Button></Row>;
}
const PLACED: readonly Page2[] = [
  TEXT_PAGE,
  { id: "you.profiles", label: "Profiles", level: "you", sheets: () => [{ title: "What they start", bare: true, rows: [toAllowed("commands", "Commands purlis may start", ["command"])] }] },
  ALLOWED_PAGE,
  { id: "you.accounts", label: "Accounts", level: "you", sheets: () => [{ title: "An application of your organization's own", says: "Made by an owner of your organization or group, pinned on this machine. No application yet? An owner makes it once for everyone.", rows: [{ id: "application", words: "application forge host client id owner github gitlab", draw: () => <Row id="application" name="Its forge, and who owns it" across={<Placed row={82} more said="Pinned on this machine. Your next sign-in uses it." />}>{null}</Row> }] }] },
  { id: "project.extensions", label: "Extensions", level: "project", sheets: () => [
    { title: "Installed", rows: factsOf.is && !factsOf.is.own ? [] : [{ id: "extension:harbour", words: "harbour theme extension installed review remove", draw: () => <Extension /> }], foot: () => <div className="r2-add"><Button size="sm" onPress={() => way.go(120)}>Add an extension…</Button></div> },
    { title: "purlis's own themes", rows: ["Purlis Dark", "Purlis Light"].map((one) => ({ id: `own:${one}`, words: `${one} theme`, draw: () => <Row id={`own:${one}`} name={one}><span className="sf-said">Comes with purlis</span></Row> })) },
  ] },
  { id: "workspace.about", label: "About", level: "workspace", sheets: () => [{ title: "What it is for", says: "Its chats read it, and a fork inherits it.", rows: [{ id: "vision", words: "vision what it is for workspace.md charter", draw: () => <Row id="vision" name="The vision of checkout-flow" across={<Placed row={65} said="Saved in workspace.md. New chats read it." />}>{null}</Row> }] }] },
];
function Extension() {
  const [gone, setGone] = useState(false);
  return (
    <Row id="extension:harbour" name="Harbour theme" help="Drawing: Harbour" across={<p className="sf-target"><code>/work/extensions/harbour</code></p>}>
      <Stays of="extension:harbour">{gone
        ? <div className="r2-pair"><span className="sf-said">Removed</span><Button size="sm" variant="ghost" onPress={() => setGone(false)}>Undo</Button></div>
        : <div className="r2-pair"><Button onPress={() => way.go(120)}>Review</Button><Button onPress={() => setGone(true)}>Remove</Button></div>}</Stays>
    </Row>
  );
}
export const DRAWN: readonly Page2[] = [
  ...drawn, ...THEME_PAGES, ...PLACED,
  { id: "you.machine.pools", label: "Pools", level: "you", sheets: (s) => poolSheets(s, s.pool, s.tab) },
];
export const drawnOf = (id: string) => DRAWN.find((one) => one.id === id);

/** Every row of every page drawn, with the place it is on. */
export type Place = { page: Page2; under?: { pool: string; tab: string; says: string }; sheet: Sheet };
export function everyPlace(s: S): Place[] {
  return [
    ...[...drawn, ...THEME_PAGES, ...PLACED].flatMap((page) => page.sheets(s).map((sheet) => ({ page, sheet }))),
    ...POOLS.filter((one) => !s.removed.includes(one.name)).flatMap((one) => one.tabs.flatMap((tab) => poolSheets(s, one.name, tab.id).map((sheet) => ({ page: DRAWN.at(-1)!, under: { pool: one.name, tab: tab.id, says: `${one.name}, ${tab.label}` }, sheet })))),
  ];
}
/** The page a row that was refused is on, so the list can mark it. */
export const pageOfRow = (id: string) =>
  id.startsWith("allowed:") ? "you.allowed" : id.startsWith("theme:") ? `${id.slice(6)}.theme` : id.startsWith("pool:") ? "you.machine.pools" : id.startsWith("limits") || id.startsWith("grants") ? "project.dispatch" : id.startsWith("hosts") ? "project.sandbox"
    : PAGES.find((page) => page.sections.some((one) => one.blocks.some((block) => (block.kind === "setting" ? block.id === id : block.kind === id))))?.id;

// ---- A sheet --------------------------------------------------------------------------------------
export function SheetIn({ sheet, only }: { sheet: Sheet; only?: readonly string[] }) {
  const rows = only ? sheet.rows.filter((one) => only.includes(one.id)) : sheet.rows;
  const table = rows.filter((one) => one.table !== undefined).map((one) => one.id);
  return (
    <div className={sheet.open ? "r2-open" : "sf-rows"}>
      {rows.map((one) => (one.table === undefined ? <Drawn key={one.id} draw={one.draw} /> : null))}
      {table.length > 0 && <Grants only={table} />}
      {!only && sheet.foot && <Drawn draw={sheet.foot} />}
    </div>
  );
}
const Drawn = ({ draw }: { draw: () => ReactNode }) => <>{draw()}</>;

// ---- What this machine has not allowed ------------------------------------------------------------
const DECIDE = { css: ".sf-control button" };
function Allowed({ of, again }: { of: string; again: () => void }) {
  return (
    <div className="r2-pair">
      <span className="sf-said">Allowed on this machine</span>
      <Stays of={of}><Button size="sm" variant="ghost" onPress={again} aria-label={`Take back: ${of === "expects" ? "what this project expects" : "devops's hosts"}`}>Take back</Button></Stays>
    </div>
  );
}
function Expects() {
  const s = useSettings();
  return (
    <Row
      id="expects" name="This project expects" needs={s.expects === "waits"}
      help={s.expects === "allowed" ? "Every chat of this project has it from its next start." : EXPECTS_SAYS} more="The settings only say so: nothing is reachable until you allow it here."
      across={<ExpectedLines />}
    >
      {s.expects === "allowed" ? <Allowed of="expects" again={() => void save({ id: "expects", now: { expects: "not-now" }, was: { expects: "allowed" }, says: "Taken back. No new chat has it.", undoable: false })} /> : (
        <Stays of="expects" css={DECIDE.css}>
          <div className="r2-pair">
            <Button variant="grants" onPress={() => void allowExpected()}>Allow on this machine</Button>
            {s.expects === "waits" && <Stays of="expects" css={DECIDE.css}><Button onPress={() => put({ expects: "not-now", said: "Not now. It stays on this page." })}>Not now</Button></Stays>}
          </div>
        </Stays>
      )}
    </Row>
  );
}
export const DEVOPS_SAYS = "They changed after you allowed them on this machine, so a chat as devops reaches none of them.";
export const allowDevops = () => save({ id: "devops", now: { devops: "allowed" }, was: { devops: now().devops }, says: "Allowed on this machine" });
function Devops() {
  const s = useSettings();
  return (
    <Row
      id="devops" name="devops's hosts" needs={s.devops === "waits"}
      help={s.devops === "allowed" ? "The hosts devops's own settings name, for its chats alone." : DEVOPS_SAYS}
      across={<p className="sf-target"><code>status.example.com</code></p>}
    >
      {s.devops === "allowed" ? <Allowed of="devops" again={() => void save({ id: "devops", now: { devops: "refused" }, was: { devops: "allowed" }, says: "Taken back", undoable: false })} /> : (
        <Stays of="devops" css={DECIDE.css}>
          <div className="r2-pair">
            <Button variant="grants" onPress={() => void allowDevops()}>Allow again</Button>
            {s.devops === "waits" && <Stays of="devops" css={DECIDE.css}><Button onPress={() => put({ devops: "refused", said: "Not now. It stays on this page." })}>Not now</Button></Stays>}
          </div>
        </Stays>
      )}
    </Row>
  );
}

// ---- The project's own hosts ----------------------------------------------------------------------
function Hosts() {
  const s = useSettings();
  const [gone, setGone] = useState<string | null>(null);
  const words = s.typed["hosts-add"] ?? "";
  const add = async () => {
    const host = words.trim().toLowerCase();
    const refusal = host === "" ? "Write a host first, as registry.example.com."
      : /^[a-z]+:\/\//.test(host) || !/^[a-z0-9.-]+\.[a-z]{2,}(:\d+)?$/.test(host) ? `“${words.trim()}” is not a host. Write its name alone, as registry.example.com, with :port for a port of its own.`
      : s.hosts.includes(host) ? `${host} is in the list already.` : undefined;
    if (!(await save({ id: "hosts-add", now: {}, was: {}, says: `${host} added`, refusal, undoable: false }))) return;
    setGone(null);
    put((was) => ({ hosts: [...was.hosts, host], typed: { ...was.typed, "hosts-add": "" }, undo: { id: "hosts", back: (at) => ({ hosts: at.hosts.filter((one) => one !== host) }) } }));
    setTimeout(() => now().undo?.id === "hosts" && put({ undo: null }), 8000);
    stand("hosts", { css: ".sf-add input", take: true });
  };
  const take = (host: string) => {
    const at = s.hosts.indexOf(host);
    setGone(host);
    void save({ id: "hosts", now: (all) => ({ hosts: all.hosts.filter((one) => one !== host) }), was: (all) => ({ hosts: [...all.hosts.slice(0, at), host, ...all.hosts.slice(at)] }), says: `${host} removed` });
  };
  // A host taken away is said where it was, for as long as its Undo is.
  const undone = gone !== null && !s.hosts.includes(gone) && s.undo?.id === "hosts";
  return (
    <Row
      id="hosts" name="The project's own hosts" help="A name alone reaches it over https. A name with a port reaches that port alone."
      across={
        <>
          <ul className="sf-list">
            {s.hosts.map((one) => (
              <li key={one}>
                <code>{one}</code>
                <Stays of="hosts" css=".sf-add input"><IconButton size="sm" variant="ghost" className="sf-take" aria-label={`Remove ${one}`} icon={<X aria-hidden="true" />} onPress={() => take(one)} /></Stays>
              </li>
            ))}
          </ul>
          <form className="sf-add" onSubmit={(event) => { event.preventDefault(); void add(); }}>
            <TextField
              aria-label="A host to add" aria-describedby="sf-hosts-why" placeholder="registry.example.com" value={words} isInvalid={s.refused["hosts-add"] !== undefined}
              onChange={(to) => put((was) => ({ typed: { ...was.typed, "hosts-add": to }, refused: Object.fromEntries(Object.entries(was.refused).filter(([key]) => key !== "hosts-add")) }))}
            />
            <Button type="submit" pending={s.work["hosts-add"] !== undefined} pendingSays="Adding">Add</Button>
          </form>
          <Why id="sf-hosts-why" for="hosts-add" />
        </>
      }
    >
      <span className="sf-said">{undone ? `${gone} removed` : s.hosts.length === 0 ? "None" : s.hosts.length === 1 ? "1 host" : `${s.hosts.length} hosts`}</span>
    </Row>
  );
}

function Written({ title, rows }: { title: string; rows: readonly (readonly [string, string])[] }) {
  const [open, setOpen] = useState(false);
  return (
    <Row id={`why:${title}`} name={title} across={open ? <dl className="r2-list">{rows.map(([name, says]) => <div key={name}><dt>{name}</dt><dd>{says}</dd></div>)}</dl> : undefined}>
      <Button aria-expanded={open} aria-label={`${open ? "Hide" : "Show"}: ${title}`} onPress={() => setOpen(!open)}>{open ? "Hide" : `Show ${rows.length}`}</Button>
    </Row>
  );
}

// ---- The grants: a table, as every cell is a word --------------------------------------------------
const comes = (one: Grant) => (one.waiting ? "The project's, waiting for you" : one.whose === "project" ? "The project's" : "Me on this machine");
function Grants({ only }: { only: readonly string[] }) {
  const s = useSettings();
  const shown = s.grants.filter((one) => only.includes(`grants:${one.id}`));
  const change = (one: Grant, to: Partial<Grant>, says: string) =>
    void save({ id: `grants:${one.id}`, now: (all) => ({ grants: all.grants.map((each) => (each.id === one.id ? { ...each, ...to } : each)) }), was: (all) => ({ grants: all.grants.map((each) => (each.id === one.id ? one : each)) }), says });
  return (
    <div className="r2-wide" data-setting="grants">
      <ControlTable aria-label="Dispatch grants" className="sf-table sf-grants">
        <ControlHead>
          <ControlColumn>May dispatch to</ControlColumn><ControlColumn>In which workspace</ControlColumn><ControlColumn>Where it comes from</ControlColumn><ControlColumn actions hideName>Actions</ControlColumn>
        </ControlHead>
        {[...new Set(shown.map((one) => one.from))].map((who) => (
          <ControlBody key={who}>
            <ControlRow><ControlGroupHeading colSpan={4}>{who}</ControlGroupHeading></ControlRow>
            {shown.filter((one) => one.from === who).map((one) => {
              const id = `grants:${one.id}`;
              const next = { of: "grants", css: `[data-grant="${one.id}"] button` };
              return (
                <ControlRow key={one.id} data-grant={one.id} data-gone={one.gone || undefined} data-waiting={one.waiting || undefined}>
                  <ControlRowHeading>{one.to}</ControlRowHeading>
                  <ControlCell>{one.where}</ControlCell>
                  <ControlCell>{one.gone ? "Taken back. No new dispatch" : comes(one)}</ControlCell>
                  <ControlCell actions>
                    {s.undo?.id === id
                      // Once Undo has gone from a grant taken back, its row has too.
                      ? <Stays key="undo" {...next} or="grants-add"><Button size="sm" variant="ghost" onPress={takeBack} aria-label={`Undo: ${who} to ${one.to}`}>Undo</Button></Stays>
                      : one.waiting
                        ? <Stays key="accept" {...next}><Button size="sm" variant="grants" aria-label={`Accept ${who} to ${one.to}`} onPress={() => change(one, { waiting: false }, `${who} may dispatch to ${one.to}`)}>Accept</Button></Stays>
                        : one.gone ? null : <Stays key="back" {...next}><Button size="sm" variant="ghost" className="sf-take" aria-label={`Take back ${who} to ${one.to}`} onPress={() => change(one, { gone: true }, "Taken back. Tasks at work go on.")}>Take back</Button></Stays>}
                  </ControlCell>
                </ControlRow>
              );
            })}
          </ControlBody>
        ))}
      </ControlTable>
      {shown.map((one) => <Why key={one.id} for={`grants:${one.id}`} />)}
    </div>
  );
}
/** A new grant: rows like any other, until its button. */
function AddGrant() {
  const s = useSettings();
  const [open, setOpen] = useState(false);
  const [form, setForm] = useState({ from: "steward", to: "builder", whose: "you", where: "" });
  const shut = () => { setOpen(false); put((was) => ({ refused: Object.fromEntries(Object.entries(was.refused).filter(([key]) => key !== "grants-add")) })); stand("grants-add", { take: true }); };
  const add = async () => {
    const where = form.where ? `In ${form.where}` : "Any workspace";
    const has = s.grants.filter((one) => !one.gone);
    const refusal = form.from === form.to ? "A persona needs no grant to dispatch to itself."
      : has.some((one) => one.from === form.from && one.to === form.to && one.where === where) ? `${form.from} may dispatch to ${form.to} there already.` : undefined;
    const id = `g${Date.now()}`;
    if (await save({ id: "grants-add", now: refusal ? {} : (all) => ({ grants: [...all.grants, { id, from: form.from, to: form.to, whose: form.whose as "you", where }] }), was: refusal ? {} : (all) => ({ grants: all.grants.filter((one) => one.id !== id) }), says: "Grant added", refusal })) shut();
  };
  const people = PERSONAS.map((one) => ({ value: one, label: one }));
  const pick = (key: keyof typeof form, name: string, options: { value: string; label: string }[]) => (
    <Row id={`grant-new:${key}`} name={name} labels={`grant-${key}-control`}><Select id={`grant-${key}-control`} aria-labelledby={`sf-grant-new:${key}`} className="sf-select" value={form[key]} options={options} onValueChange={(to) => setForm({ ...form, [key]: to })} /></Row>
  );
  if (!open)
    return <Row id="grants-add" name="Another grant" help="Taking one back stops new dispatches only."><Button onPress={() => { setOpen(true); setTimeout(() => stand("grant-new:from", { take: true }), 60); }}>Add a grant…</Button></Row>;
  return (
    <form className="r2-form" aria-label="A new grant" onSubmit={(event) => { event.preventDefault(); void add(); }}>
      {pick("from", "Chats running as", people)}{pick("to", "May dispatch to", people)}
      {pick("whose", "For whom", [{ value: "you", label: "me on this machine" }, { value: "project", label: "everyone in this project" }])}
      {pick("where", "In which workspace", [{ value: "", label: "Any workspace" }, ...workspacesHere().map((one) => ({ value: one, label: one }))])}
      <Row id="grants-add" name="" plain><div className="r2-pair"><Button type="submit" variant="primary" pending={s.work["grants-add"] !== undefined} pendingSays="Adding">Add grant</Button><Button onPress={shut}>Cancel</Button></div></Row>
    </form>
  );
}
