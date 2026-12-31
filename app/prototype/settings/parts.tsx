// PROTOTYPE (#10906), throwaway: never merged. A setting's row, the same in A and B: `settings.css`
// alone says where its help, control and state stand. Controls are the app's own families.
import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { Lock } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { Checkbox, CheckboxGroup } from "../../src/ui/choice/Checkbox";
import { Switch } from "../../src/ui/choice/Switch";
import { TextField } from "../../src/ui/field/Field";
import { Select } from "../../src/ui/select/Select";
import { Shape } from "../calm/Shape";
import { More, type Row as MenuRow } from "../whole/ui";
import { settingOf, type Setting } from "./data";
import type { Choices, V } from "./versions";
import { change, isSet, put, reset, takeBack, useSettings, valueOf } from "./state";

export const Drawn = createContext<{ v: V; choices: Choices }>(null as never);
export const useDrawn = () => useContext(Drawn);

/** Help: one sentence in view, the rest behind More. */
export function Help({ id, says, more, about }: { id?: string; says?: string; more?: string; about: string }) {
  const [open, setOpen] = useState(false);
  if (says === undefined) return null;
  return (
    <p className="sf-help" id={id}>
      {says}
      {open && ` ${more}`}
      {more !== undefined && (
        <>{" "}<button type="button" className="sf-more-words" aria-expanded={open} aria-label={`${open ? "Less" : "More"} about ${about}`} onClick={() => setOpen(!open)}>{open ? "Less" : "More"}</button></>
      )}
    </p>
  );
}

/** Why a value was not taken, under its control, with the way on where trying again can help. */
export function Why({ id, for: of }: { id?: string; for: string }) {
  const s = useSettings();
  const why = s.refused[of];
  if (why === undefined) return null;
  const again = s.again[of];
  return (
    <p className="sf-why" id={id}>
      <span>{why}</span>
      {again && <Button size="sm" onPress={again}>Try again</Button>}
    </p>
  );
}

/** What stands after a control: its work, its Undo, or whose value it is, which is also the way
 *  back. One at a time, so a row says one thing. */
export function After({ of, plain }: { of: string; plain?: ReactNode }) {
  const s = useSettings();
  const work = s.work[of];
  if (work?.shown) return <span className="sf-after"><Shape state="working" alone />{work.long ? "Still saving" : "Saving"}</span>;
  if (s.undo?.id === of) return <span className="sf-after"><Button size="sm" variant="ghost" onPress={takeBack} aria-label={`Undo, ${labelOf(of)}`}>Undo</Button></span>;
  if (s.told?.id === of) return <span className="sf-after">{s.told.says}</span>;
  return <span className="sf-after">{plain}</span>;
}
const labelOf = (id: string) => (/^(expects|devops|hosts|limits|grants)/.test(id) ? "the last change" : settingOf(id).label);

function Whose({ one }: { one: Setting }) {
  const s = useSettings();
  if (one.policy !== undefined) return null;
  if (isSet(s, one.id)) {
    const back = one.from === "project" ? `the project's, ${one.beneathSays}` : one.beneathSays;
    return (
      <Button size="sm" variant="ghost" className="sf-changed" tooltip={`Back to ${back}`} aria-label={`Changed. Reset ${one.label} to ${back}`} onPress={() => reset(one.id)}>
        <span className="sf-swap"><span>Changed</span><span>Reset</span></span>
      </Button>
    );
  }
  if (one.from === "project") return <span>From the project</span>;
  return null;
}

/** One setting. */
export function SettingRow({ id }: { id: string }) {
  const s = useSettings();
  const one = settingOf(id);
  const set = isSet(s, id);
  const refused = s.refused[id] !== undefined;
  const label = `sf-${id}`;
  const said = [one.help && `${label}-help`, one.policy && `${label}-policy`, refused && `${label}-why`].filter(Boolean).join(" ") || undefined;
  const rows: MenuRow[] = [
    ...(set ? [{ id: "reset", says: `Reset to ${one.beneathSays}`, act: () => reset(id) }] : []),
    { id: "key", says: "Copy key", act: () => copy(id, one.key) },
    ...(!set || one.policy ? [] : moves(id, one.label)),
  ];
  return (
    <div className="sf-row" data-setting={id} data-kind={one.kind} data-beneath={!set || undefined} data-policy={one.policy ? "" : undefined} data-aimed={s.aimed === id || undefined}>
      <div className="sf-words">
        <label id={label} htmlFor={`${label}-control`}>{one.label}</label>
        <Help id={`${label}-help`} says={one.help} more={one.more} about={one.label} />
      </div>
      <div className="sf-control">
        <Control one={one} label={label} said={said} refused={refused} />
        {one.policy && <p className="sf-note" id={`${label}-policy`}><Lock aria-hidden="true" /><span>{one.policy}</span></p>}
        <Why id={`${label}-why`} for={id} />
      </div>
      <More className="sf-dots" label={`More for ${one.label}`} groups={[{ rows }]} />
      <After of={id} plain={<Whose one={one} />} />
    </div>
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
    return <Switch {...tied} isSelected={value === true} isDisabled={one.policy !== undefined} onChange={(on) => change(one.id, on)} />;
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
  return <Typed one={one} tied={tied} refused={refused} value={String(value)} />;
}
/** What is typed is saved on Enter or on leaving; Esc puts back what is saved. */
function Typed({ one, tied, refused, value }: { one: Setting; tied: object; refused: boolean; value: string }) {
  const s = useSettings();
  const typed = s.typed[one.id];
  const box = useRef<HTMLDivElement>(null);
  const to = (words: string) => put((was) => ({ typed: { ...was.typed, [one.id]: words } }));
  return (
    <div ref={box} style={{ display: "contents" }}>
      <TextField
        {...tied} className="sf-field" value={typed ?? value} placeholder={one.placeholder} isInvalid={refused} onChange={to}
        onBlur={() => typed !== undefined && !refused && change(one.id, typed)}
        onKeyDown={(event: React.KeyboardEvent) => {
          if (event.key === "Enter") { event.preventDefault(); change(one.id, typed ?? value); }
          if (event.key === "Escape" && (typed !== undefined || refused)) {
            event.preventDefault();
            event.stopPropagation();
            put((was) => ({ typed: drop(was.typed, one.id), refused: drop(was.refused, one.id), again: drop(was.again, one.id) }));
          }
        }}
      />
    </div>
  );
}
const drop = <T,>(from: Record<string, T>, id: string) => Object.fromEntries(Object.entries(from).filter(([key]) => key !== id));

/** A row that is no setting: words, then whatever answers them. */
export function PlainRow({ id, name, help, more, children, after, state, kind = "plain" }: { kind?: "plain" | "value"; id: string; name: ReactNode; help?: string; more?: string; children?: ReactNode; after?: ReactNode; state?: "needs" }) {
  const s = useSettings();
  return (
    <div className="sf-row" data-setting={id} data-kind={kind} data-needs={state === "needs" || undefined} data-aimed={s.aimed === id || undefined}>
      <div className="sf-words">
        <h3 id={`sf-${id}`}>{state === "needs" && <Shape state="needs" alone />}{name}</h3>
        <Help says={help} more={more} about={typeof name === "string" ? name : id} />
      </div>
      <div className="sf-control">{children}<Why for={id} /></div>
      <span className="sf-dots" />
      <After of={id} plain={after} />
    </div>
  );
}

/** Comes into view, and takes the keyboard, when a way in from outside points at it. */
export function useAim(page: string) {
  const s = useSettings();
  useEffect(() => {
    if (s.aimed === null || !s.open) return;
    const row = document.querySelector<HTMLElement>(`[data-setting="${s.aimed}"]`);
    row?.scrollIntoView({ block: "center" });
    (row?.querySelector<HTMLElement>(".sf-control :is(button, input)"))?.focus({ preventScroll: true });
    const gone = setTimeout(() => put({ aimed: null }), 2400);
    return () => clearTimeout(gone);
  }, [s.aimed, s.open, page]);
}
