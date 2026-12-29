// PROTOTYPE (#10906), throwaway: never merged. The parts of a page that are no single setting: the
// limits, the grants, a list with a form, what a project expects, and what an administrator holds.
import { Fragment, useState, useSyncExternalStore } from "react";
import { X } from "lucide-react";
import { Button, IconButton } from "../../src/ui/button/Button";
import { Disclosure } from "../../src/ui/disclosure/Disclosure";
import { TextField } from "../../src/ui/field/Field";
import { Select } from "../../src/ui/select/Select";
import { ControlBody, ControlCell, ControlColumn, ControlGroupHeading, ControlHead, ControlRow, ControlRowHeading, ControlTable } from "../../src/ui/table/ControlTable";
import { More } from "../whole/ui";
import { PERSONAS, WORKSPACES } from "../world";
import { EXPECTED, LIMITS, LOCKS, PROFILES, rowSays, SETTINGS, WHY, type Block, type Grant, type Limit, type Row } from "./data";
import { After, Help, PlainRow, SettingRow, useDrawn, Why } from "./parts";
import { allowExpected, now, put, save, useSettings } from "./state";

/** Six columns of numbers do not fit under 800: the limits are rows there, in both versions. */
const thin = matchMedia("(max-width: 800px)");
const useNarrow = () => useSyncExternalStore((heard) => (thin.addEventListener("change", heard), () => thin.removeEventListener("change", heard)), () => thin.matches);

export function BlockIn({ block }: { block: Block }) {
  const { choices } = useDrawn();
  const narrow = useNarrow();
  switch (block.kind) {
    case "setting": return <SettingRow id={block.id} />;
    case "status": return <PlainRow id="status" kind="value" name="Sandbox" help="On for everyone in this project. Your own level turns it down for your chats alone."><span className="sf-said">On</span></PlainRow>;
    case "expects": return <Expects />;
    case "devops": return <Devops />;
    case "hosts": return <Hosts />;
    case "limits": return choices.limits === "limit" || narrow ? <ByLimit /> : <ByLevel />;
    case "grants": return <Grants />;
    case "profiles": return <Lines lines={PROFILES} />;
    case "locks": return <Lines lines={LOCKS} />;
    case "why": return <div className="sf-wide">{WHY.map((one) => (
      <Disclosure key={one.title} label={one.title}>
        <dl className="sf-why-list">{one.rows.map(([name, says]) => <div key={name}><dt>{name}</dt><dd>{says}</dd></div>)}</dl>
      </Disclosure>
    ))}</div>;
  }
}
const Lines = ({ lines }: { lines: readonly string[] }) => <div className="sf-wide sf-lines">{lines.map((one) => <p key={one}>{one}</p>)}</div>;

// ---- What the project expects, and what changed --------------------------------------------------
export const EXPECTS_SAYS = "What this project's settings say its chats need, and this machine has not allowed.";
export const ExpectedLines = () => <>{EXPECTED.map((one) => <p key={one.target} className="sf-target">{one.kind} <code>{one.target}</code></p>)}</>;
function Expects() {
  const s = useSettings();
  if (s.expects === "allowed")
    return (
      <PlainRow id="expects" name="This project expects" help="Every chat of this project has it from its next start.">
        <ExpectedLines /><span className="sf-said">Allowed on this machine</span>
      </PlainRow>
    );
  return (
    <PlainRow id="expects" name="This project expects" state={s.expects === "waits" ? "needs" : undefined} help={EXPECTS_SAYS} more="The settings only say so: nothing is reachable until you allow it here.">
      <ExpectedLines />
      <div className="sf-answers">
        <Button variant="grants" onPress={() => void allowExpected()}>Allow on this machine</Button>
        {s.expects === "waits" && <Button onPress={() => put({ expects: "not-now", said: "Not now. It stays on this page." })}>Not now</Button>}
      </div>
    </PlainRow>
  );
}
function Devops() {
  const s = useSettings();
  return (
    <PlainRow
      id="devops" name="devops's hosts"
      help={s.devops === "allowed" ? "The hosts devops's own settings name, for its chats alone." : "They changed after you allowed them on this machine, so a chat as devops reaches none of them."}
    >
      <p className="sf-target"><code>status.example.com</code></p>
      {s.devops === "allowed" ? <span className="sf-said">Allowed on this machine</span> : (
        <div className="sf-answers"><Button variant="grants" onPress={() => void save({ id: "devops", now: { devops: "allowed" }, was: { devops: s.devops }, says: "Allowed on this machine" })}>Allow again</Button></div>
      )}
    </PlainRow>
  );
}

// ---- A list with a form: saved by its button -----------------------------------------------------
function Hosts() {
  const s = useSettings();
  const [words, setWords] = useState("");
  const work = s.work["hosts-add"] !== undefined;
  const add = async () => {
    const host = words.trim().toLowerCase();
    const refusal = host === "" ? "Write a host first, as registry.example.com."
      : /^[a-z]+:\/\//.test(host) || !/^[a-z0-9.-]+\.[a-z]{2,}(:\d+)?$/.test(host) ? `“${words.trim()}” is not a host. Write its name alone, as registry.example.com, with :port for a port of its own.`
      : s.hosts.includes(host) ? `${host} is in the list already.` : undefined;
    const taken = await save({ id: "hosts-add", now: {}, was: {}, says: `${host} added`, refusal, undoable: false });
    if (!taken) return;
    put((was) => ({ hosts: [...was.hosts, host], undo: { id: "hosts", back: { hosts: was.hosts } } }));
    setTimeout(() => now().undo?.id === "hosts" && put({ undo: null }), 8000);
    setWords("");
  };
  return (
    <PlainRow id="hosts" name="The project's own hosts" help="A name alone reaches it over https. A name with a port reaches that port alone.">
      <ul className="sf-list">
        {s.hosts.map((one) => (
          <li key={one}>
            <code>{one}</code>
            <IconButton size="sm" variant="ghost" className="sf-take" aria-label={`Remove ${one}`} icon={<X aria-hidden="true" />} onPress={() => void save({ id: "hosts", now: { hosts: s.hosts.filter((each) => each !== one) }, was: { hosts: s.hosts }, says: `${one} removed` })} />
          </li>
        ))}
      </ul>
      <form className="sf-add" onSubmit={(event) => { event.preventDefault(); void add(); }}>
        <TextField aria-label="A host to add" aria-describedby="sf-hosts-why" placeholder="registry.example.com" value={words} onChange={(to) => { setWords(to); if (s.refused["hosts-add"]) put((was) => ({ refused: { ...was.refused, "hosts-add": undefined as never } })); }} isInvalid={s.refused["hosts-add"] !== undefined} />
        <Button type="submit" pending={work} pendingSays="Adding">Add</Button>
      </form>
      <Why id="sf-hosts-why" for="hosts-add" />
    </PlainRow>
  );
}

// ---- The limits -----------------------------------------------------------------------------------
/** What a row takes where nothing is set in it: the level under it, then purlis's own number. */
const beneath = (rows: readonly Row[], row: Row, limit: Limit) => (row.scope === "project" ? undefined : rows.find((one) => one.id === "project")?.values[limit.word]) ?? limit.unset;
const shown = (n: number | null) => (n === null ? "no cap" : n.toLocaleString("en-US"));
const wrong = (words: string, limit: Limit, row: Row, under: number | null) => {
  if (words === "") return undefined;
  if (!/^\d+$/.test(words)) return `“${words}” is not a number. Write a whole number, or empty it to take ${shown(under)}.`;
  const n = Number(words);
  if (limit.ceiling !== undefined && n > limit.ceiling) return `${limit.label} is at most ${limit.ceiling} here. Locked by policy, set by the platform team.`;
  if (limit.word === "depth" && n > 8) return "Depth is never above 8.";
  if (row.scope === "mine" && under !== null && n > under) return `Me on this machine can only lower a limit, and it is ${shown(under)} now.`;
};
function writeLimit(row: Row, limit: Limit, words: string, id: string) {
  const { rows } = now();
  const refusal = wrong(words, limit, row, beneath(rows, row, limit));
  const { [limit.word]: _, ...rest } = row.values;
  const values = words === "" ? rest : { ...rest, [limit.word]: Number(words) };
  return save({ id, now: refusal ? {} : { rows: rows.map((one) => (one.id === row.id ? { ...one, values } : one)) }, was: refusal ? {} : { rows }, says: `${limit.label}, ${rowSays(row)}, saved`, refusal });
}
function NumberIn({ row, limit, of, describedBy }: { row: Row; limit: Limit; of: string; describedBy?: string }) {
  const s = useSettings();
  const set = row.values[limit.word];
  const [words, setWords] = useState<string>();
  const [bad, setBad] = useState(false);
  const value = words ?? (set === undefined ? "" : String(set));
  const commit = async () => {
    if (words === undefined || (words.trim() === (set === undefined ? "" : String(set)) && !bad)) return setWords(undefined);
    const ok = await writeLimit(row, limit, words.trim(), of);
    setBad(!ok);
    if (ok) setWords(undefined);
  };
  return (
    <TextField
      className="sf-number" inputMode="numeric" aria-label={`${limit.label}, ${rowSays(row)}`} aria-describedby={bad ? `${of}-why` : describedBy} isInvalid={bad}
      placeholder={shown(beneath(s.rows, row, limit))} value={value} onChange={(to) => { setWords(to); setBad(false); }} onBlur={() => !bad && void commit()}
      onKeyDown={(event: React.KeyboardEvent) => {
        if (event.key === "Enter") { event.preventDefault(); void commit(); }
        if (event.key === "Escape" && words !== undefined) { event.preventDefault(); event.stopPropagation(); setWords(undefined); setBad(false); put((was) => ({ refused: Object.fromEntries(Object.entries(was.refused).filter(([key]) => key !== of)) })); }
      }}
    />
  );
}
/** A workspace or a persona with no row of its own yet. */
const free = (rows: readonly Row[]) => [
  ...WORKSPACES.map((name) => ({ id: `workspace:${name}`, scope: "workspace" as const, name })), ...PERSONAS.map((name) => ({ id: `persona:${name}`, scope: "persona" as const, name })),
].filter((one) => !rows.some((row) => row.id === one.id));

function ByLevel() {
  const s = useSettings();
  const [more, setMore] = useState("");
  const cols = LIMITS.filter((one) => !["quiet-note-minutes", "one-command-note-minutes", "may-dispatch", "messages-per-minute"].includes(one.word));
  const rest = LIMITS.filter((one) => !cols.includes(one));
  const project = s.rows.find((one) => one.id === "project")!;
  // The table's one place for its work and its Undo, whichever row it is about.
  const working = [...Object.keys(s.work), s.undo?.id ?? ""].find((one) => one.startsWith("limits")) ?? "limits";
  const add = () => {
    const one = free(s.rows).find((each) => each.id === more);
    if (!one) return;
    void save({ id: "limits", now: { rows: [...s.rows.slice(0, -1), { ...one, values: {} }, s.rows.at(-1)!] }, was: { rows: s.rows }, says: `An override for ${one.name} added` });
    setMore("");
  };
  return (
    <div className="sf-wide sf-block" data-setting="limits">
      <Help says="An empty box takes the value shown in it. The most specific row wins." more="A persona's over a workspace's over the project's. A 0 switches dispatch off. Me on this machine is kept on this machine only, and can only lower a limit." about="how the limits add up" />
      <ControlTable aria-label="Limits" className="sf-table" fixed>
        <ControlHead>
          <ControlColumn width={200}>Level</ControlColumn>
          {cols.map((one) => <ControlColumn key={one.word} align="end" whole={one.label} about={one.help}>{one.short}</ControlColumn>)}
          <ControlColumn actions hideName width={40}>Actions</ControlColumn>
        </ControlHead>
        <ControlBody>
          {s.rows.map((row) => (
            <Fragment key={row.id}>
            <ControlRow>
              <ControlRowHeading><span className="sf-level">{row.name}</span>{(row.scope === "workspace" || row.scope === "persona") && <span className="sf-kind">{row.scope}</span>}</ControlRowHeading>
              {cols.map((one) => <ControlCell key={one.word} align="end">{one.persona && row.scope !== "persona" ? <span className="sf-none" aria-label="Not at this level">–</span> : <NumberIn row={row} limit={one} of={`limits:${row.id}`} />}</ControlCell>)}
              <ControlCell actions>{(row.scope === "workspace" || row.scope === "persona") && (
                <IconButton size="sm" variant="ghost" className="sf-take" aria-label={`Remove the override for ${row.name}`} icon={<X aria-hidden="true" />} onPress={() => void save({ id: "limits", now: { rows: s.rows.filter((one) => one !== row) }, was: { rows: s.rows }, says: `The override for ${row.name} is gone` })} />
              )}</ControlCell>
            </ControlRow>
            {s.refused[`limits:${row.id}`] && <ControlRow className="sf-why-row"><ControlCell colSpan={cols.length + 2}><Why id={`limits:${row.id}-why`} for={`limits:${row.id}`} /></ControlCell></ControlRow>}
            </Fragment>
          ))}
        </ControlBody>
      </ControlTable>
      <div className="sf-foot">
        <Select aria-label="Override for" value={more} options={[{ value: "", label: "Add an override for…" }, ...free(s.rows).map((one) => ({ value: one.id, label: one.name, group: one.scope === "workspace" ? "Workspaces" : "Personas" }))]} onValueChange={setMore} />
        {more !== "" && <Button onPress={add}>Add</Button>}
        <After of={working} />
      </div>
      <Why for="limits" />
      <Disclosure label={`${rest.length} more limits`}>
        <div className="sf-rows">{rest.map((one) => <LimitRow key={one.word} limit={one} project={project} />)}</div>
      </Disclosure>
    </div>
  );
}

/** One limit as a setting's own row: the project's number, and the levels that differ under it. */
function LimitRow({ limit, project }: { limit: Limit; project: Row }) {
  const s = useSettings();
  const of = `limits-${limit.word}`;
  const [added, setAdded] = useState<string[]>([]);
  const others = s.rows.filter((one) => one.id !== "project" && (one.values[limit.word] !== undefined || added.includes(one.id)));
  const add = (id: string) => {
    if (!s.rows.some((one) => one.id === id)) put({ rows: [...s.rows.slice(0, -1), { ...free(s.rows).find((one) => one.id === id)!, values: {} }, s.rows.at(-1)!] });
    setAdded([...added, id]);
    requestAnimationFrame(() => requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-setting="${of}"] [data-level="${id}"] input`)?.focus()));
  };
  const could = [...s.rows.filter((one) => one.id !== "project" && !others.includes(one)), ...free(s.rows)].filter((one) => !limit.persona || one.scope === "persona");
  return (
    <div className="sf-row" data-setting={of} data-kind="number">
      <div className="sf-words"><h3>{limit.label}</h3><Help id={`${of}-help`} says={limit.help} about={limit.label} /></div>
      <div className="sf-control">
        {limit.persona ? <span className="sf-said">By persona</span> : <NumberIn row={project} limit={limit} of={of} describedBy={`${of}-help`} />}
        {others.map((row) => <div className="sf-other" key={row.id} data-level={row.id}><span>{row.name}</span><NumberIn row={row} limit={limit} of={of} describedBy={`${of}-help`} /></div>)}
        <Why id={`${of}-why`} for={of} />
      </div>
      <More
        className="sf-dots" label={`More for ${limit.label}`}
        groups={[
          { rows: limit.persona || project.values[limit.word] === undefined ? [] : [{ id: "reset", says: `Reset to ${shown(limit.unset)}`, act: () => void writeLimit(project, limit, "", of) }] },
          { title: "Another number for", rows: could.map((one) => ({ id: one.id, says: rowSays(one as Row), act: () => add(one.id) })) },
        ]}
      />
      <After of={of} plain={project.values[limit.word] !== undefined && !limit.persona ? (
        <Button size="sm" variant="ghost" className="sf-changed" aria-label={`Changed. Reset ${limit.label} to ${shown(limit.unset)}`} onPress={() => void writeLimit(project, limit, "", of)}><span className="sf-swap"><span>Changed</span><span>Reset</span></span></Button>
      ) : undefined} />
    </div>
  );
}
function ByLimit() {
  const s = useSettings();
  const project = s.rows.find((one) => one.id === "project")!;
  return <>{LIMITS.map((one) => <LimitRow key={one.word} limit={one} project={project} />)}</>;
}

// ---- The grants -----------------------------------------------------------------------------------
function Grants() {
  const s = useSettings();
  const [form, setForm] = useState({ from: "steward", to: "builder", whose: "you", where: "" });
  const [open, setOpen] = useState(false);
  const from = [...new Set(s.grants.map((one) => one.from))];
  const write = (grants: readonly Grant[], says: string) => save({ id: "grants", now: { grants }, was: { grants: s.grants }, says });
  const add = async () => {
    const same = form.from === form.to ? "A persona needs no grant to dispatch to itself."
      : s.grants.some((one) => one.from === form.from && one.to === form.to && one.where === (form.where ? `In ${form.where}` : "Any workspace")) ? `${form.from} may dispatch to ${form.to} there already.` : undefined;
    const grants = [...s.grants, { id: `g${Date.now()}`, from: form.from, to: form.to, whose: form.whose as "you", where: form.where ? `In ${form.where}` : "Any workspace" }];
    if (await save({ id: "grants-add", now: same ? {} : { grants }, was: same ? {} : { grants: s.grants }, says: "Grant added", refusal: same, undoable: false })) setOpen(false);
  };
  const people = PERSONAS.map((one) => ({ value: one, label: one }));
  const pick = (key: keyof typeof form, label: string, options: { value: string; label: string }[]) => (
    <div className="sf-pick"><label id={`grant-${key}`} htmlFor={`grant-${key}-control`}>{label}</label><Select id={`grant-${key}-control`} aria-labelledby={`grant-${key}`} value={form[key]} options={options} onValueChange={(to) => setForm({ ...form, [key]: to })} /></div>
  );
  return (
    <div className="sf-wide sf-block" data-setting="grants">
      <Help says="Taking one back stops new dispatches only." more="A task at work goes on until it ends or you stop it." about="taking a grant back" />
      <ControlTable aria-label="Dispatch grants" className="sf-table sf-grants">
        <ControlHead>
          <ControlColumn>May dispatch to</ControlColumn><ControlColumn>In which workspace</ControlColumn><ControlColumn>Where it comes from</ControlColumn><ControlColumn actions hideName>Actions</ControlColumn>
        </ControlHead>
        {from.map((who) => (
          <ControlBody key={who}>
            <ControlRow><ControlGroupHeading colSpan={4}>{who}</ControlGroupHeading></ControlRow>
            {s.grants.filter((one) => one.from === who).map((one) => (
              <ControlRow key={one.id} data-waiting={one.waiting || undefined}>
                <ControlRowHeading>{one.to}</ControlRowHeading>
                <ControlCell>{one.where}</ControlCell>
                <ControlCell>{one.waiting ? "The project's, waiting for you" : one.whose === "project" ? "The project's" : "Me on this machine"}</ControlCell>
                <ControlCell actions>{one.waiting
                  ? <Button size="sm" variant="grants" aria-label={`Accept ${who} to ${one.to}`} onPress={() => void write(s.grants.map((each) => (each === one ? { ...one, waiting: false } : each)), `${who} may dispatch to ${one.to}`)}>Accept</Button>
                  : <Button size="sm" variant="ghost" className="sf-take" aria-label={`Take back ${who} to ${one.to}`} onPress={() => void write(s.grants.filter((each) => each !== one), "Taken back")}>Take back</Button>}
                </ControlCell>
              </ControlRow>
            ))}
          </ControlBody>
        ))}
      </ControlTable>
      {open ? (
        <form className="sf-form" aria-label="A new grant" onSubmit={(event) => { event.preventDefault(); void add(); }}>
          <div className="sf-picks">
            {pick("from", "Chats running as", people)}{pick("to", "May dispatch to", people)}
            {pick("whose", "For whom", [{ value: "you", label: "me on this machine" }, { value: "project", label: "everyone in this project" }])}
            {pick("where", "In which workspace", [{ value: "", label: "Any workspace" }, ...WORKSPACES.map((one) => ({ value: one, label: one }))])}
          </div>
          <div className="sf-foot"><Button type="submit" variant="primary" pending={s.work["grants-add"] !== undefined} pendingSays="Adding">Add grant</Button><Button onPress={() => setOpen(false)}>Cancel</Button></div>
          <Why for="grants-add" />
        </form>
      ) : <div className="sf-foot"><Button onPress={() => setOpen(true)}>Add a grant…</Button><After of="grants" /></div>}
      <Why for="grants" />
    </div>
  );
}
export const COUNT = SETTINGS.length;
