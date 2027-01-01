// PROTOTYPE (#10906), throwaway: never merged. Dispatch's limits as rows, under one picker that says for
// whom the numbers are in force. Each number is a line of its own: its name, whose it is, its Undo and
// its refusal. What is in force is worked out as the core does (`in_force`, dispatchlimits.rs).
import { useState } from "react";
import { Lock } from "lucide-react";
import { Button } from "../../../src/ui/button/Button";
import { Select } from "../../../src/ui/select/Select";
import { get } from "../../whole/store";
import { useAll } from "../../whole/ui";
import { PERSONAS } from "../../world";
import { factsOf, workspacesHere } from "../data";
import { LIMITS as ALL, type Limit, type Row as Level } from "../data";
import { now, put, save, useSettings, type S } from "../state";
import { Changed, Counted, forget, Row, stand, Typed } from "./rows";

/** One ceiling more than A and B have, so a policy is seen to win over the project's own number. */
export const LIMITS: readonly Limit[] = ALL.map((one) => (one.word === "minutes-per-task" ? { ...one, get ceiling() { return factsOf.is ? undefined : 60; } } : one));
export const BY = "the platform team";
const said = (n: number | null) => (n === null ? "no cap" : n.toLocaleString("en-US"));
const levelOf = (s: S, id: string): Level => s.limits.find((one) => one.id === id) ?? { id, scope: id.split(":")[0] as "workspace", name: id.split(":")[1], values: {} };
const says = (level: Level) => (level.scope === "mine" ? "Me on this machine" : level.scope === "project" ? "Project" : level.name);
const from = (level: Level) => (level.scope === "project" ? "from the project" : `from ${level.name}`);

type Force = { n: number | null; whose: string; at: string | null };
/** The number in force for a chat, and who set it. */
export function inForce(s: S, limit: Limit, ws?: string, asking?: string, target?: string): Force {
  // The one limit that follows the persona dispatched to.
  const who = limit.word === "may-run-at-once" ? target : asking;
  const set = [who && `persona:${who}`, !limit.persona && ws && `workspace:${ws}`, !limit.persona && "project"]
    .flatMap((id) => (id ? s.limits.filter((one) => one.id === id && one.values[limit.word] !== undefined) : []))[0];
  let now_: Force = set ? { n: set.values[limit.word], whose: from(set), at: set.id } : { n: limit.unset, whose: "default", at: null };
  const mine = levelOf(s, "mine").values[limit.word];
  if (mine !== undefined && (now_.n === null || mine < now_.n)) now_ = { n: mine, whose: "yours", at: "mine" };
  if (limit.ceiling !== undefined && (now_.n === null || now_.n > limit.ceiling)) now_ = { n: limit.ceiling, whose: "policy", at: "policy" };
  return now_;
}
/** The same with this one level's own number left out: what an empty box takes. */
const under = (s: S, limit: Limit, level: Level) =>
  inForce({ ...s, limits: s.limits.map((one) => (one.id === level.id || one.id === "mine" ? { ...one, values: {} } : one)) }, { ...limit, ceiling: undefined }, level.scope === "workspace" ? level.name : undefined, level.scope === "persona" ? level.name : undefined, level.scope === "persona" ? level.name : undefined);

function wrong(words: string, limit: Limit, level: Level, below: number | null) {
  if (words === "") return undefined;
  if (!/^\d+$/.test(words)) return `“${words}” is not a number. Write a whole number, or empty it to take ${said(below)}.`;
  const n = Number(words);
  if (limit.ceiling !== undefined && n > limit.ceiling) return `${limit.label} is at most ${limit.ceiling} here. Locked by policy, set by the platform team.`;
  if (limit.word === "depth" && n > 8) return "Depth is never above 8.";
  if (level.scope === "mine" && below !== null && n > below) return `Me on this machine can only lower a limit, and it is ${said(below)} now.`;
}
const idOf = (limit: Limit, level: string) => (level === "project" ? `limits-${limit.word}` : `limits-${limit.word}@${level}`);
/** One number alone, on whatever else has changed by then. */
const only = (level: Level, limit: Limit, to: number | undefined) => (s: S) => {
  const { [limit.word]: _, ...rest } = levelOf(s, level.id).values;
  const next = { ...levelOf(s, level.id), values: to === undefined ? rest : { ...rest, [limit.word]: to } };
  return { limits: s.limits.some((one) => one.id === level.id) ? s.limits.map((one) => (one.id === level.id ? next : one)) : [...s.limits, next] };
};
function write(level: Level, limit: Limit, words: string) {
  const id = idOf(limit, level.id);
  const s = now();
  const was = levelOf(s, level.id).values[limit.word];
  const to = words.trim();
  if (to === (was === undefined ? "" : String(was)) && s.refused[id] === undefined) return forget(id);
  const refusal = wrong(to, limit, level, under(s, limit, level).n);
  put((all) => ({ typed: { ...all.typed, [id]: words } }));
  void save({ id, now: refusal ? {} : only(level, limit, to === "" ? undefined : Number(to)), was: refusal ? {} : only(level, limit, was), says: `${limit.label}, ${says(level)}, saved`, refusal }).then((ok) => ok && forget(id));
}

/** What is in force where a level's own number is not: said beside its box. */
function wins(s: S, limit: Limit, level: Level): string | undefined {
  const force = inForce(s, limit, level.scope === "workspace" ? level.name : undefined, level.scope === "persona" ? level.name : undefined, level.scope === "persona" ? level.name : undefined);
  const own = level.values[limit.word];
  if (level.scope !== "mine" && (force.at === "mine" || force.at === "policy")) return `${said(force.n)} in force, ${force.whose}`;
  if (level.scope === "mine") return own === undefined ? `the project's` : undefined;
  return own === undefined ? force.whose : undefined;
}
function Line({ limit, level, sub, menuMore, onLeft }: { limit: Limit; level: Level; sub?: boolean; menuMore?: { title: string; rows: { id: string; says: string; act: () => void }[] }; onLeft?: () => void }) {
  const s = useSettings();
  const id = idOf(limit, level.id);
  const label = `sf-${id}`;
  const own = level.values[limit.word];
  const below = under(s, limit, level);
  const name = sub ? (level.scope === "mine" ? says(level) : `In ${says(level)}`.replace(/^In /, level.scope === "persona" ? "As " : "In ")) : limit.label;
  const described = [!sub && `${label}-help`, !sub && limit.ceiling !== undefined && `${label}-note`, `${label}-whose`, s.refused[id] !== undefined && `${label}-why`].filter(Boolean).join(" ");
  const beside = wins(s, limit, level);
  return (
    <Row
      id={id} name={name} labels={`${label}-control`} sub={sub} kind="number" beneath={own === undefined}
      help={sub ? undefined : limit.word === "may-run-at-once" ? `${limit.help} It follows the persona dispatched to, not the one asking.` : limit.help}
      note={!sub && limit.ceiling !== undefined ? <><Lock aria-hidden="true" /><span>{`At most ${limit.ceiling}. Locked by policy, set by ${BY}.`}</span></> : undefined}
      whose={own === undefined ? undefined : <Changed of={id} label={sub ? `${limit.label}, ${says(level)}` : limit.label} back={said(below.n)} act={() => write(level, limit, "")} />}
      menuMore={menuMore}
    >
      <Counted says={beside && <span id={`${label}-whose`}>{beside}</span>}>
        <Typed id={id} number value={own === undefined ? "" : String(own)} placeholder={said(below.n)} save={(to) => write(level, limit, to)} left={onLeft} tied={{ id: `${label}-control`, "aria-label": sub || level.scope !== "project" ? `${limit.label}, ${says(level)}` : `${limit.label}, Project`, "aria-describedby": described }} />
      </Counted>
    </Row>
  );
}

/** One limit, for whom the picker names. */
export function LimitRow({ limit }: { limit: Limit }) {
  const s = useSettings();
  const all = useAll();
  const [added, setAdded] = useState<string[]>([]);
  const id = idOf(limit, "project");
  const [kind, name] = s.view.split(/:(.*)/s);
  if (kind === "chat") {
    const chat = all.chats[name];
    const help = limit.word === "may-run-at-once" ? `${limit.help} It follows the persona dispatched to, so this chat has one number for each.` : limit.help;
    const show = (level: string) => { put({ view: level === "policy" ? "project" : level }); stand(idOf(limit, level === "policy" ? "project" : level), { take: true }); };
    if (limit.word === "may-run-at-once") {
      const named = s.limits.filter((one) => one.scope === "persona" && one.values[limit.word] !== undefined);
      return (
        <>
          <Row id={id} name={limit.label} help={help}><span className="sf-said">By the persona asked</span></Row>
          {[...named.map((one) => one.name), null].map((target) => <InForce key={target ?? ""} id={`${id}@to:${target ?? "others"}`} sub name={target === null ? "Asking anyone else" : `Asking ${target}`} force={inForce(s, limit, chat.ws, chat.who, target ?? undefined)} show={show} label={limit.label} />)}
        </>
      );
    }
    return <InForce id={id} name={limit.label} label={limit.label} help={help} force={inForce(s, limit, chat.ws, chat.who)} show={show} />;
  }
  if (limit.persona && kind !== "persona" && kind !== "project")
    return <Row id={id} name={limit.label} help={limit.help}><span className="sf-said r2-grey">By persona</span></Row>;
  if (kind !== "project") return <Line limit={limit} level={levelOf(s, s.view)} />;
  const others = s.limits.filter((one) => one.id !== "project" && (one.values[limit.word] !== undefined || added.includes(one.id) || s.refused[idOf(limit, one.id)] !== undefined));
  const mine = [...others, ...added.filter((one) => !s.limits.some((each) => each.id === one)).map((one) => levelOf(s, one))];
  const add = (level: string) => { setAdded([...added, level]); setTimeout(() => stand(idOf(limit, level), { take: true }), 80); };
  const could = [...(limit.persona ? [] : workspacesHere().map((one) => `workspace:${one}`)), ...PERSONAS.map((one) => `persona:${one}`), ...(limit.persona ? [] : ["mine"])].filter((one) => !mine.some((each) => each.id === one));
  const menuMore = { title: "Another number for", rows: could.map((one) => ({ id: one, says: says(levelOf(s, one)), act: () => add(one) })) };
  return (
    <>
      {limit.persona
        ? <Row id={id} name={limit.label} help={limit.word === "may-run-at-once" ? `${limit.help} It follows the persona dispatched to, not the one asking.` : limit.help} menuMore={menuMore}><span className="sf-said r2-grey">{mine.length ? "By persona" : "No cap for any persona"}</span></Row>
        : <Line limit={limit} level={levelOf(s, "project")} menuMore={menuMore} />}
      {mine.map((one) => (
        <Line key={one.id} limit={limit} level={one} sub onLeft={() => setTimeout(() => { const s2 = now(); if (levelOf(s2, one.id).values[limit.word] === undefined && s2.refused[idOf(limit, one.id)] === undefined && s2.work[idOf(limit, one.id)] === undefined) setAdded((was) => was.filter((each) => each !== one.id)); }, 200)} />
      ))}
    </>
  );
}
/** A number to read, whose it is, and the way to where it is set. */
function InForce({ id, name, label, help, force, show, sub }: { id: string; name: string; label: string; help?: string; force: Force; show: (level: string) => void; sub?: boolean }) {
  return (
    <Row id={id} name={name} help={help} sub={sub} kind="force">
      <div className="r2-force">
        <span><b>{said(force.n)}</b>{force.n === null ? "" : `, ${force.whose}`}</span>
        {force.at === "policy" ? <Lock aria-hidden="true" /> : (
          <Button size="sm" variant="ghost" aria-label={`Change where it is set: ${label}${sub ? `, ${name}` : ""}`} onPress={() => show(force.at ?? "project")}>Change</Button>
        )}
      </div>
    </Row>
  );
}

/** For whom: over the limits, and a row like them. */
export function ForWhom() {
  const s = useSettings();
  const all = useAll();
  const chats = Object.values(all.chats).filter((one) => one.project === 0 && (one.state === "working" || one.state === "needs")).slice(0, 8);
  const options = [
    { value: "project", label: "Project" }, { value: "mine", label: "Me on this machine" },
    ...workspacesHere().map((one) => ({ value: `workspace:${one}`, label: one, group: "Workspaces" })),
    ...PERSONAS.map((one) => ({ value: `persona:${one}`, label: one, group: "Personas" })),
    ...chats.map((one) => ({ value: `chat:${one.id}`, label: one.name, group: "Open chats" })),
  ];
  const [kind, name] = s.view.split(/:(.*)/s);
  const chat = kind === "chat" ? get().chats[name] : undefined;
  return (
    <Row
      id="limits-for" name="In force for" labels="sf-limits-for-control"
      help={chat ? `What holds for this chat, as ${chat.who} in ${chat.ws}, and whose number each is.`
        : kind === "project" ? "The project's own numbers, with every other number under the limit it changes. The most specific one wins."
        : kind === "mine" ? "Kept on this machine only, and can only lower a limit."
        : kind === "persona" ? "An empty box takes the value shown in it, or the number of the chat's workspace where that has one." : "An empty box takes the value shown in it."}
    >
      <Select id="sf-limits-for-control" aria-labelledby="sf-limits-for" aria-describedby="sf-limits-for-help" className="sf-select" value={s.view} options={options} onValueChange={(view) => put({ view })} />
    </Row>
  );
}
