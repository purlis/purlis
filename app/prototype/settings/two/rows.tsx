// PROTOTYPE (#10906), throwaway: never merged. Round two's row: a name with its help under it, and one
// control in the column. What is not one control goes under the name, across the sheet. The word before
// the column is its work, its Undo, or whose value it is, and is the way back.
import { useLayoutEffect, useRef, type ReactNode } from "react";
import { Lock } from "lucide-react";
import { Button } from "../../../src/ui/button/Button";
import { Checkbox, CheckboxGroup } from "../../../src/ui/choice/Checkbox";
import { Switch } from "../../../src/ui/choice/Switch";
import { TextField } from "../../../src/ui/field/Field";
import { Select } from "../../../src/ui/select/Select";
import { Shape } from "../../calm/Shape";
import { More, type Row as MenuRow } from "../../whole/ui";
import { settingOf, type Setting } from "../data";
import { Help, Why } from "../parts";
import { change, isSet, now, put, reset, takeBack, useSettings, valueOf } from "../state";

const drop = <T,>(from: Record<string, T>, id: string) => Object.fromEntries(Object.entries(from).filter(([key]) => key !== id));
/** What was typed and why it was refused, both gone: what is saved shows again. */
export const forget = (id: string) => put((was) => ({ typed: drop(was.typed, id), refused: drop(was.refused, id), again: drop(was.again, id) }));

// ---- Where the keyboard stands --------------------------------------------------------------------
const rowOf = (id: string) => document.querySelector<HTMLElement>(`[data-setting="${CSS.escape(id)}"]`);
const CONTROL = ':is(button:not([disabled]), input:not([disabled]):not([type="radio"]), input[type="radio"]:checked)';
/** Puts the keyboard on a row's control, or on its name when no control is left. */
export function stand(id: string, { css, or, take = false }: { css?: string; /** Another row, where this one has nothing to stand on. */ or?: string; take?: boolean } = {}) {
  requestAnimationFrame(() => requestAnimationFrame(() => {
    // Only a keyboard that lost its place, unless told to take it.
    if (!take && document.activeElement !== null && document.activeElement !== document.body) return;
    const row = rowOf(id);
    const to = (css && row?.querySelector<HTMLElement>(css)) || row?.querySelector<HTMLElement>(`.sf-control ${CONTROL}`) || row?.querySelector<HTMLElement>(`.r2-across ${CONTROL}`) || row?.querySelector<HTMLElement>("h3") || (or && rowOf(or)?.querySelector<HTMLElement>(`.sf-control ${CONTROL}`)) || null;
    to?.focus({ preventScroll: true });
    to?.scrollIntoView({ block: "nearest" });
  }));
}
/** Round what may go while the keyboard is on it: an answer, an Undo, a Reset. The row takes it then. */
export function Stays({ of, css, or, children }: { of: string; css?: string; or?: string; children: ReactNode }) {
  const box = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const at = box.current;
    return () => { if (at?.contains(document.activeElement)) stand(of, { css, or }); };
  }, [of, css, or]);
  return <span ref={box} className="r2-stays">{children}</span>;
}

// ---- The word before the column -------------------------------------------------------------------
/** Set here, and the way back: under the pointer or the keyboard it says to what. */
export function Changed({ of, label, back, act }: { of: string; label: string; back: string; act: () => void }) {
  return (
    <Stays of={of}>
      <Button size="sm" variant="ghost" className="r2-changed" aria-label={`Changed. Reset to ${back}: ${label}`} onPress={act}>
        <span>Changed</span><span aria-hidden="true">Reset to {back}</span>
      </Button>
    </Stays>
  );
}
/** One thing at a time: its work, its Undo, that it was refused, or whose value it is. */
export function State({ of, label, children }: { of: string; label: string; children?: ReactNode }) {
  const s = useSettings();
  const work = s.work[of];
  const says = work?.shown ? <><Shape state="working" alone />{work.long ? "Still saving" : "Saving"}</>
    // An Allow has Take back in its place, which is the same way back and stays.
    : s.undo?.id === of && of !== "expects" && of !== "devops" ? <Stays of={of}><Button size="sm" variant="ghost" onPress={takeBack} aria-label={`Undo: ${label}`}>Undo</Button></Stays>
    : s.told?.id === of ? s.told.says
    : s.refused[of] !== undefined ? <span className="r2-strong">Not saved</span>
    : children;
  return <span className="sf-after">{says}</span>;
}

// ---- The row --------------------------------------------------------------------------------------
type RowProps = {
  id: string;
  /** Its name, and the control it is the label of. */
  name: string;
  labels?: string;
  help?: string;
  more?: string;
  /** A second line that is a fact and no help: a policy's ceiling. */
  note?: ReactNode;
  noteId?: string;
  needs?: boolean;
  /** One control, or one value. */
  children?: ReactNode;
  /** What is not one control. */
  across?: ReactNode;
  whose?: ReactNode;
  menu?: MenuRow[];
  menuMore?: { title: string; rows: MenuRow[] };
  sub?: boolean;
  kind?: string;
  beneath?: boolean;
  plain?: boolean;
};
export function Row({ id, name, labels, help, more, note, noteId, needs, children, across, whose, menu = [], menuMore, sub, kind, beneath, plain }: RowProps) {
  const s = useSettings();
  const label = `sf-${id}`;
  const hasMenu = menu.length > 0 || (menuMore?.rows.length ?? 0) > 0;
  return (
    <div className="sf-row" data-setting={id} data-kind={kind} data-sub={sub || undefined} data-beneath={beneath || undefined} data-needs={needs || undefined} data-aimed={s.aimed === id || undefined} data-plain={plain || undefined} data-given={whose === "From the project" || undefined}>
      <div className="sf-words">
        {name === "" ? null : labels === undefined
          ? <h3 id={label} tabIndex={-1}>{needs && <Shape state="needs" alone />}{name}</h3>
          : <label id={label} htmlFor={labels}>{name}</label>}
        {(help !== undefined || note !== undefined) && (
          <div className="r2-help">
            <Help id={`${label}-help`} says={help} more={more} about={name} />
            {note !== undefined && <p className="sf-note" id={noteId ?? `${label}-note`}>{note}</p>}
          </div>
        )}
      </div>
      <div className="sf-control">{children}<Why id={`${label}-why`} for={id} /></div>
      <div className="r2-state">
        <State of={id} label={name}>{whose}</State>
        {hasMenu && <More className="sf-dots" label={`More for ${name}`} groups={[{ rows: menu }, ...(menuMore ? [menuMore] : [])]} />}
      </div>
      {across !== undefined && <div className="r2-across">{across}</div>}
    </div>
  );
}

// ---- A setting ------------------------------------------------------------------------------------
/** What a way back leads to, in a word or two. */
const backTo = (one: Setting) => one.beneathSays ?? String(one.beneath);
export function SettingRow({ id }: { id: string }) {
  const s = useSettings();
  const one = settingOf(id);
  const set = isSet(s, id);
  const label = `sf-${id}`;
  const refused = s.refused[id] !== undefined;
  const said = [one.help && `${label}-help`, one.policy && `${label}-note`, refused && `${label}-why`].filter(Boolean).join(" ") || undefined;
  const back = () => { reset(id); stand(id, { take: true }); };
  return (
    <Row
      id={id} name={one.label} labels={`${label}-control`} help={one.help} more={one.more} kind={one.kind} beneath={!set}
      note={one.policy && <><Lock aria-hidden="true" /><span>{one.policy}</span></>}
      whose={one.policy !== undefined ? "By policy" : set ? <Changed of={id} label={one.label} back={backTo(one)} act={() => reset(id)} /> : one.from === "project" ? "From the project" : undefined}
      menu={[
        // Asked from its menu, the keyboard would go back to ⋯.
        ...(set ? [{ id: "reset", says: `Reset to ${backTo(one)}`, act: () => setTimeout(back, 60) }] : []),
        { id: "key", says: "Copy key", act: () => copy(id, one.key) },
        ...(!set || one.policy || id.startsWith("pool:") ? [] : moves(id, one.label)),
      ]}
    >
      <Control one={one} label={label} said={said} refused={refused} />
    </Row>
  );
}
/** What is set here goes to another level, and here what lies beneath it holds again. */
const HOMES = { you: "You, on this machine", project: "The project, for everyone", workspace: "This workspace alone" };
const moves = (id: string, label: string) => [{ id: "move", says: "Move to", act: () => undefined, under: [{ rows: (Object.keys(HOMES) as (keyof typeof HOMES)[]).filter((one) => !id.startsWith(one)).map((one) => ({ id: one, says: HOMES[one], act: () => { reset(id); put({ told: { id, says: `Moved to ${{ you: "You", project: "Project", workspace: "Workspace" }[one]}` }, said: `${label} is now set for ${HOMES[one].toLowerCase()}` }); } })) }] }];
function copy(id: string, key: string) {
  void navigator.clipboard?.writeText(key).catch(() => undefined);
  put({ told: { id, says: "Copied" }, said: `Copied ${key}` });
  setTimeout(() => put((s) => (s.told?.id === id ? { told: null } : {})), 2000);
}
function Control({ one, label, said, refused }: { one: Setting; label: string; said?: string; refused: boolean }) {
  const s = useSettings();
  const value = valueOf(s, one.id);
  const tied = { id: `${label}-control`, "aria-labelledby": label, "aria-describedby": said };
  if (one.kind === "switch")
    // Held by a policy it still takes the keyboard, and a press says why.
    return one.policy !== undefined
      ? <span className="r2-locked" onClick={() => put({ said: one.policy! })} onKeyUp={(event) => event.key === " " && put({ said: one.policy! })}><Switch {...tied} isSelected={value === true} isReadOnly tooltip={one.policy} /></span>
      : <Switch {...tied} isSelected={value === true} onChange={(on) => change(one.id, on)} />;
  if (one.kind === "select")
    return <Select {...tied} className="sf-select" value={String(value)} options={one.options!} isInvalid={refused} onValueChange={(to) => change(one.id, to)} />;
  if (one.kind === "checks") {
    const on = String(value).split(",");
    return (
      <CheckboxGroup id={tied.id} aria-labelledby={label} aria-describedby={said}>
        {one.options!.map((option, at) => (
          <Checkbox key={option.value} id={`${label}-${at}`} isSelected={on.includes(option.value)} onChange={(yes) => change(one.id, one.options!.map((each) => each.value).filter((each) => (each === option.value ? yes : on.includes(each))).join(","))}>
            {option.label}
          </Checkbox>
        ))}
      </CheckboxGroup>
    );
  }
  const box = <Typed id={one.id} value={isSet(s, one.id) || one.kind === "text" ? String(value) : ""} placeholder={one.kind === "number" ? String(one.beneath) : one.placeholder} number={one.kind === "number"} tied={tied} save={(to) => change(one.id, to)} />;
  return one.kind === "text" ? box : <Counted unit={one.unit} says={isSet(s, one.id) ? undefined : "default"}>{box}</Counted>;
}
/** A number, what it counts, and whose it is where it is not set here. */
export const Counted = ({ unit, says, children }: { unit?: string; says?: ReactNode; children: ReactNode }) => (
  <div className="r2-counted">{children}{(unit || says) && <span className="r2-whose">{unit}{unit && says ? ", " : ""}{says}</span>}</div>
);
/** What is typed is saved on Enter or on leaving; Esc puts back what is saved. Kept by its id, so a
 *  refused value is there again, and still refused, when its page is. */
export function Typed({ id, value, placeholder, number, tied, save, left }: { id: string; value: string; placeholder?: string; number?: boolean; tied: object; save: (to: string) => void; left?: () => void }) {
  const s = useSettings();
  const typed = s.typed[id];
  const refused = s.refused[id] !== undefined;
  return (
    <TextField
      {...tied} className={number ? "sf-number" : "sf-field"} inputMode={number ? "numeric" : undefined} value={typed ?? value} placeholder={placeholder} isInvalid={refused}
      // Being put right is no longer refused: leaving the box asks again.
      onChange={(words) => put((was) => ({ typed: { ...was.typed, [id]: words }, refused: drop(was.refused, id), again: drop(was.again, id) }))}
      onBlur={() => { const mine = now(); if (mine.typed[id] !== undefined && mine.refused[id] === undefined && mine.work[id] === undefined) save(mine.typed[id]); left?.(); }}
      onKeyDown={(event: React.KeyboardEvent) => {
        if (event.key === "Enter") { event.preventDefault(); save(typed ?? value); }
        if (event.key === "Escape" && (typed !== undefined || refused)) { event.preventDefault(); event.stopPropagation(); forget(id); }
      }}
    />
  );
}
